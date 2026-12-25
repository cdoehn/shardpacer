use crate::{
    Fixture, binary,
    collection::{await_value, checked, command},
    planning::python,
};
use serde_json::Value;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

pub(super) fn client(f: &Fixture, args: &[&str]) -> Output {
    Command::new(binary())
        .env("SHARDPACER_SERVER", &f.socket)
        .stdin(Stdio::null())
        .args(args)
        .output()
        .unwrap()
}
pub(super) fn query(f: &Fixture, args: &[&str]) -> Value {
    let output = Command::new(binary())
        .arg("--server")
        .arg(&f.socket)
        .arg("--json")
        .args(args)
        .output()
        .unwrap();
    serde_json::from_str(&checked(output)).unwrap()
}
fn register(f: &Fixture) {
    let r = &f.registration;
    checked(client(
        f,
        &[
            "runner",
            "add",
            "fixture",
            "--ssh",
            &r.ssh,
            "--known-hosts",
            r.known_hosts.to_str().unwrap(),
            "--slots",
            "1",
            "--binary",
            &r.binary,
            "--state-dir",
            r.state.as_ref().unwrap().to_str().unwrap(),
        ],
    ));
    assert_eq!(query(f, &["runner", "check", "fixture"])["host"], "fixture");
}
fn order(f: &Fixture, cmd: &[&str]) -> Value {
    let receipt = query(f, cmd);
    let id = receipt["id"].as_str().unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let r = query(f, &["clean", "status", id]);
        if r["state"] == "completed" {
            return r;
        }
        assert!(r["state"] != "failed" && Instant::now() < deadline, "{r}");
        std::thread::sleep(Duration::from_millis(15));
    }
}

#[test]
fn two_cli_clients_discover_wait_and_download_the_same_binary_after_restart() {
    let f = Fixture::new(1);
    register(&f);
    let repo = f.root.join("plain");
    std::fs::create_dir(&repo).unwrap();
    std::fs::write(repo.join("pytest.ini"), "[pytest]\naddopts = -s\n").unwrap();
    std::fs::write(
        repo.join("test_bytes.py"),
        r#"import os, pytest
@pytest.mark.parametrize("s", [pytest.param("x", id="a space")])
def test_bytes(s):
    os.write(2,bytes([0,47,255,10]))
    assert s == "x"
"#,
    )
    .unwrap();
    let env = python();
    let nodes = checked(
        command(&f, &repo, &env, &["test", "list"])
            .output()
            .unwrap(),
    );
    assert_eq!(nodes.trim(), "test_bytes.py::test_bytes[a space]");
    let mut direct = Command::new(&env);
    let collected = checked(
        direct
            .current_dir(&repo)
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .args([
                "-m",
                "pytest",
                "-p",
                "no:cacheprovider",
                "--collect-only",
                "-q",
            ])
            .output()
            .unwrap(),
    );
    assert_eq!(
        collected
            .lines()
            .filter(|n| n.contains("::"))
            .collect::<Vec<_>>(),
        [nodes.trim()]
    );
    let direct = Command::new(&env)
        .current_dir(&repo)
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .args(["-m", "pytest", "-p", "no:cacheprovider", "-q"])
        .output()
        .unwrap();
    assert!(direct.status.success());
    assert_eq!(direct.stderr, [0, 47, 255, 10]);
    let submit = || {
        let mut cmd = command(&f, &repo, &env, &["batch", "submit"]);
        cmd.args([
            "--test",
            nodes.trim(),
            "--priority",
            "17",
            "--request-id",
            "two-cli",
        ]);
        cmd
    };
    let id = checked(submit().output().unwrap());
    let batch = id.trim();
    assert!(batch.starts_with("b-") && id.lines().count() == 1);
    let repeated: Value =
        serde_json::from_str(&checked(submit().arg("--json").output().unwrap())).unwrap();
    assert_eq!(repeated["batch_id"], batch);
    let list = query(&f, &["batch", "list", "--repo", repo.to_str().unwrap()]);
    assert_eq!(list["batches"][0]["batch_id"], batch);
    assert_eq!(list["batches"][0]["batch_priority"], 17);
    checked(client(&f, &["batch", "wait", batch]));
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active=0", 1);
    for pass in 0..2 {
        let winners = query(&f, &["batch", "results", batch, "--test", nodes.trim()]);
        let winner = &winners["results"][0];
        assert_eq!(winner["outcome"], "passed");
        let attempt = winner["attempt_id"].as_str().unwrap();
        assert_eq!(
            query(&f, &["batch", "tests", batch])["tests"][0]["test_id"],
            winner["test_id"]
        );
        assert_eq!(
            query(&f, &["attempt", "logs", attempt])["key"]["attempt_id"],
            attempt
        );
        let receipt = &winner["artifacts"]["stderr"];
        assert_eq!(receipt["length"], 4);
        let file = f.root.join("download");
        checked(client(
            &f,
            &[
                "artifact",
                "get",
                receipt["sha256"].as_str().unwrap(),
                "--output",
                file.to_str().unwrap(),
            ],
        ));
        assert_eq!(std::fs::read(file).unwrap(), [0, 47, 255, 10]);
        if pass == 0 {
            f.stop_controller();
            f.start_controller();
        }
    }
    let slots = query(&f, &["config", "set", "slots", "2", "--runner", "fixture"]);
    assert_eq!(slots["values"]["slots"], 2);
    assert_eq!(
        query(&f, &["config", "get", "slots", "--runner", "fixture"])["values"]["slots"],
        2
    );
    let from_invalid = client(&f, &["config", "set", "slots", "0", "--runner", "fixture"]);
    assert_eq!(from_invalid.status.code(), Some(2));
    assert_eq!(query(&f, &["runner", "show", "fixture"])["slots"], 2);
    let first = order(
        &f,
        &[
            "clean",
            "timings",
            "--batch",
            batch,
            "--apply",
            "--request-id",
            "forget-time",
        ],
    );
    assert_eq!(first["sites"][0]["removed"], 1);
    assert_eq!(
        query(
            &f,
            &[
                "clean",
                "timings",
                "--batch",
                batch,
                "--apply",
                "--request-id",
                "forget-time"
            ]
        )["id"],
        first["id"]
    );
    assert_eq!(
        query(&f, &["timing", "list", "--repo", repo.to_str().unwrap()])["entries"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    let winner = &query(&f, &["batch", "results", batch])["results"][0];
    let attempt = winner["attempt_id"].as_str().unwrap();
    assert!(!query(&f, &["batch", "attempts", batch])["attempts"][0]["runtime"].is_null());
    let shield = f.root.join("unmanaged");
    std::fs::write(&shield, b"keep").unwrap();
    let preview = query(&f, &["clean", "tests", "--batch", batch]);
    assert_eq!(preview["state"], "preview");
    assert_eq!(preview["sites"].as_array().unwrap().len(), 2);
    let receipt = order(&f, &["clean", "tests", "--batch", batch, "--apply"]);
    assert!(
        receipt["sites"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| s["removed"] == 1)
    );
    assert!(
        query(&f, &["attempt", "show", attempt])["record"]["cleaned"]
            .as_bool()
            .unwrap()
    );
    assert_eq!(
        query(&f, &["batch", "tests", batch])["tests"][0]["status"],
        "cleaned"
    );
    assert!(
        query(&f, &["batch", "results", batch])["results"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    checked(client(&f, &["batch", "wait", batch]));
    let purge = order(&f, &["clean", "cache", "--runner", "fixture", "--apply"]);
    assert!(
        purge["sites"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["location"] == "runner:fixture" && s["removed"].as_u64().unwrap() >= 1)
    );
    assert_eq!(std::fs::read(shield).unwrap(), b"keep");
    assert!(repo.join("test_bytes.py").exists());
}

#[test]
fn reset_clears_the_registered_runner_and_keeps_its_personal_files() {
    let f = Fixture::new(1);
    register(&f);
    let runner = f.registration.state.as_ref().unwrap();
    let marker = runner.join("personal-file");
    std::fs::write(&marker, b"keep").unwrap();
    let legacy = runner.join("sources").join("a".repeat(64));
    let checkout = legacy.join("tree");
    std::fs::create_dir_all(&checkout).unwrap();
    std::fs::write(checkout.join("old.py"), b"pass").unwrap();
    let outside_tree = legacy.join("personal-note");
    std::fs::write(&outside_tree, b"preserve").unwrap();
    let counters = rusqlite::Connection::open(runner.join("runner.sqlite3")).unwrap();
    counters.execute_batch("CREATE TABLE IF NOT EXISTS snapshot_bytecode_stats(id INTEGER PRIMARY KEY, hits INTEGER, misses INTEGER, recompilations INTEGER);
        INSERT OR REPLACE INTO snapshot_bytecode_stats VALUES(1,3,7,2);").unwrap();
    let snapshot = query(&f, &["clean", "reset", "--all"]);
    assert_eq!(snapshot["state"], "preview");
    assert_eq!(snapshot["sites"].as_array().unwrap().len(), 2);
    let args = [
        "clean",
        "reset",
        "--all",
        "--apply",
        "--request-id",
        "reset-from-fixture",
    ];
    let receipt = query(&f, &args);
    let id = receipt["id"].as_str().unwrap();
    let deadline = Instant::now() + Duration::from_secs(12);
    loop {
        let out = client(&f, &["--json", "clean", "status", id]);
        if out.status.success() {
            let status: Value = serde_json::from_slice(&out.stdout).unwrap();
            assert_ne!(status["state"], "failed", "{status}");
            if status["state"] == "completed"
                && client(&f, &["config", "get", "prefetch_enabled"])
                    .status
                    .success()
            {
                break;
            }
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(12));
    }
    assert!(
        query(&f, &["runner", "list"])["hosts"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(query(&f, &args)["id"], id);
    assert_eq!(std::fs::read(marker).unwrap(), b"keep");
    assert!(!checkout.exists());
    assert_eq!(std::fs::read(outside_tree).unwrap(), b"preserve");
    assert!(
        !counters
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='snapshot_bytecode_stats')",
                [],
                |row| row.get::<_, bool>(0)
            )
            .unwrap()
    );
    assert!(f.registration.known_hosts.exists());
    register(&f);
}

#[test]
fn rejected_ssh_key_leaves_discovery_and_the_only_attempt_to_the_other_runner() {
    use crate::learning::attach;
    let f = Fixture::new(1);
    let mut broken = Fixture::new(1);
    register(&f);
    // The failed runner comes first in the inventory used for collection.
    attach(&f, &broken, "ahead");
    f.stop_controller();
    broken.replace_host_key(false);
    f.start_controller();
    let repo = f.root.join("unmodified");
    std::fs::create_dir(&repo).unwrap();
    std::fs::write(repo.join("test_ok.py"), "def test_ok(): pass\n").unwrap();
    let mut submit = command(&f, &repo, &python(), &["batch", "submit"]);
    let mut child = submit
        .arg("--all")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let limit = Instant::now() + Duration::from_secs(30);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() >= limit {
            let _ = child.kill();
            let _ = child.wait();
            panic!("healthy runner did not collect after its peer failed the SSH handshake");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let id = checked(child.wait_with_output().unwrap());
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active=0", 1);
    checked(client(&f, &["batch", "wait", id.trim()]));
    let db = crate::collection::database(&f);
    let counts:(i64,i64,i64)=db.query_row("SELECT count(*),sum(host='fixture'),(SELECT count(*) FROM winners) FROM runner_bookings",[],|row|Ok((row.get(0)?,row.get(1)?,row.get(2)?))).unwrap();
    assert_eq!(counts, (1, 1, 1));
    let log = std::fs::read_to_string(f.root.join("controller/service.log")).unwrap();
    assert!(log.contains("ssh_retry_pending"), "{log}");
    assert!(!log.contains("database writer stopped"), "{log}");
}

#[test]
fn offline_cleanup_resumes_on_the_pinned_runner_without_touching_a_later_batch() {
    use crate::learning::{attach, run_batch};
    let f = Fixture::new(1);
    let mut second = Fixture::new(1);
    register(&f);
    let repo = f.root.join("same-repo");
    std::fs::create_dir(&repo).unwrap();
    std::fs::write(
        repo.join("test_same.py"),
        "def test_same():\n    assert True\n",
    )
    .unwrap();
    let env = python();
    let first = run_batch(&f, &repo, &env);
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active=0", 1);
    checked(client(&f, &["runner", "remove", "fixture"]));
    attach(&f, &second, "second");
    let other = run_batch(&f, &repo, &env);
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active=0", 2);
    f.stop_controller();
    second.replace_host_key(false);
    f.start_controller();
    let command = [
        "clean",
        "tests",
        "--all",
        "--apply",
        "--request-id",
        "pinned-order",
    ];
    let receipt = query(&f, &command);
    let id = receipt["id"].as_str().unwrap();
    let until = Instant::now() + Duration::from_secs(30);
    loop {
        let r = query(&f, &["clean", "status", id]);
        let sites = r["sites"].as_array().unwrap();
        if sites
            .iter()
            .any(|s| s["location"] == "controller" && s["state"] == "done")
        {
            assert_eq!(r["state"], "pending", "{r}");
            assert!(sites.iter().any(|s| {
                s["location"] == "runner:second"
                    && s["state"] == "pending"
                    && s["detail"]
                        .as_str()
                        .is_some_and(|s| s.contains("ssh_retry_pending"))
            }));
            break;
        }
        assert!(Instant::now() < until, "{r}");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        query(&f, &["batch", "results", &first])["results"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(
        query(&f, &["batch", "results", &other])["results"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    register(&f);
    let newer = run_batch(&f, &repo, &env);
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active=0", 3);
    f.stop_controller();
    second.replace_host_key(true);
    f.start_controller();
    let done = order(&f, &command);
    assert_eq!(done["id"], id);
    assert_eq!(
        done["sites"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["location"] == "runner:second")
            .unwrap()["removed"],
        1
    );
    assert_eq!(
        query(&f, &["batch", "results", &newer])["results"][0]["outcome"],
        "passed"
    );
    let remaining = query(&f, &["timing", "list", "--repo", repo.to_str().unwrap()]);
    assert_eq!(remaining["entries"].as_array().unwrap().len(), 3);
    let collision = client(
        &f,
        &[
            "clean",
            "timings",
            "--all",
            "--apply",
            "--request-id",
            "pinned-order",
        ],
    );
    assert_eq!(collision.status.code(), Some(2));
}

#[test]
fn two_cli_inputs_roundtrip_thirty_thousand_utf8_ids_each_across_restart() {
    use std::io::Write;
    let f = Fixture::new(1);
    register(&f);
    let repo = f.root.join("many");
    std::fs::create_dir(&repo).unwrap();
    // Distinct modules exercise pytest's real collector while keeping each module's parameter set bounded.
    let mut ids = Vec::with_capacity(45_000);
    for module in 0..150 {
        let file = format!("test_native_command_line_prüfung_{module:03}.py");
        std::fs::write(repo.join(&file),"import pytest\n@pytest.mark.parametrize('n',range(300),ids=lambda n: 'slot '+str(n))\ndef test_named_item(n): assert n >= 0\n").unwrap();
        ids.extend((0..300).map(|p| format!("{file}::test_named_item[slot {p}]")));
    }
    let file = f.root.join("node IDs.txt");
    std::fs::write(&file, ids[..30_000].join("\n") + "\n").unwrap();
    let env = python();
    let mut batches = Vec::new();
    for (number, selected) in [&ids[..30_000], &ids[15_000..]].into_iter().enumerate() {
        let mut submit = command(&f, &repo, &env, &["batch", "submit"]);
        submit.args([
            "--priority",
            "42",
            "--request-id",
            &format!("many-{number}"),
            "--tests-from",
        ]);
        let stdout = if number == 0 {
            checked(submit.arg(&file).output().unwrap())
        } else {
            let mut child = submit
                .arg("-")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            let mut stdin = std::io::BufWriter::new(child.stdin.take().unwrap());
            for id in selected {
                writeln!(stdin, "{id}").unwrap();
            }
            drop(stdin);
            checked(child.wait_with_output().unwrap())
        };
        let id = stdout.trim().to_owned();
        assert!(id.starts_with("b-"));
        assert_eq!(client(&f, &["batch", "cancel", &id]).status.code(), Some(4));
        batches.push(id);
    }
    assert_ne!(batches[0], batches[1]);
    f.stop_controller();
    f.start_controller();
    for (id, selected) in batches.iter().zip([&ids[..30_000], &ids[15_000..]]) {
        let view = query(&f, &["batch", "tests", id]);
        let rows = view["tests"].as_array().unwrap();
        assert_eq!(rows.len(), selected.len());
        assert!(
            rows.iter()
                .zip(selected)
                .all(|(r, node)| r["selector"] == *node && r["test_id"].is_string())
        );
    }
}

#[test]
fn live_runner_joins_the_same_batch_and_both_cli_group_inputs_bind_the_same_session() {
    use crate::failfast::signal;
    use std::io::Write;
    let f = Fixture::new(1);
    let peer = Fixture::new(1);
    register(&f);
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let repo = f.root.join("grouped");
    std::fs::create_dir(&repo).unwrap();
    let port = listener.local_addr().unwrap().port();
    std::fs::write(repo.join("test_group.py"),format!("import socket, os\nseen=[]\ndef gate(label):\n    with socket.create_connection(('127.0.0.1',{port}),timeout=30) as c:\n        c.sendall((label+'\\n').encode()); assert c.recv(1)==b'X'\ndef test_a(): gate('group'); seen.append(os.getpid())\ndef test_b(): assert seen==[os.getpid()]\n")).unwrap();
    std::fs::write(
        repo.join("test_free.py"),
        "from test_group import gate\ndef test_c(): gate('independent')\n",
    )
    .unwrap();
    let env = python();
    let a = "test_group.py::test_a";
    let b = "test_group.py::test_b";
    let args = f.root.join("groups.json");
    std::fs::write(&args, serde_json::to_vec(&vec![vec![a, b]]).unwrap()).unwrap();
    let mut op = command(&f, &repo, &env, &["batch", "submit"]);
    let batch = checked(
        op.args([
            "--all",
            "--groups-from",
            args.to_str().unwrap(),
            "--request-id",
            "pinned-group",
        ])
        .output()
        .unwrap(),
    );
    let id = batch.trim();
    let (first, mut hold) = signal(&listener);
    let r = &peer.registration;
    checked(
        Command::new("ssh-add")
            .env("SSH_AUTH_SOCK", f.agent_socket())
            .arg(peer.root.join("client"))
            .output()
            .unwrap(),
    );
    checked(client(
        &f,
        &[
            "runner",
            "add",
            "second",
            "--ssh",
            &r.ssh,
            "--known-hosts",
            r.known_hosts.to_str().unwrap(),
            "--slots",
            "1",
            "--binary",
            &r.binary,
            "--state-dir",
            r.state.as_ref().unwrap().to_str().unwrap(),
        ],
    ));
    let (other, mut end) = signal(&listener);
    assert_ne!(first, other);
    let active = query(&f, &["batch", "attempts", id]);
    let hosts: std::collections::BTreeSet<_> = active["attempts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["host_id"].as_str().unwrap())
        .collect();
    assert_eq!(
        hosts,
        std::collections::BTreeSet::from(["fixture", "second"])
    );
    let before = query(&f, &["batch", "tests", id]);
    assert!(
        before["tests"]
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t["test_id"].is_string())
    );
    hold.write_all(b"X").unwrap();
    end.write_all(b"X").unwrap();
    checked(client(&f, &["batch", "wait", id]));
    let replay = checked(
        command(&f, &repo, &env, &["batch", "submit"])
            .args(["--all", "--request-id", "pinned-group", "--group", a, b])
            .output()
            .unwrap(),
    );
    assert_eq!(replay.trim(), id);
    let bad = command(&f, &repo, &env, &["batch", "submit"])
        .args(["--all", "--request-id", "pinned-group"])
        .output()
        .unwrap();
    assert_eq!(bad.status.code(), Some(2));
    assert_eq!(
        query(&f, &["batch", "results", id])["results"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
}

#[test]
fn scoped_timing_cleanup_rebuilds_the_latest_sample_and_keeps_history_separate() {
    use crate::{collection::database, learning::run_batch};
    let f = Fixture::new(1);
    register(&f);
    let repo = f.root.join("samples");
    std::fs::create_dir(&repo).unwrap();
    std::fs::write(repo.join("test_sample.py"), "def test_sample(): assert 1\n").unwrap();
    let env = python();
    let first = run_batch(&f, &repo, &env);
    let next = run_batch(&f, &repo, &env);
    let db = database(&f);
    let (id,ns):(String,u64)=db.query_row("SELECT a.test_id,json_extract(t.runtime,'$.nanos') FROM timings t JOIN attempts a USING(attempt_id) WHERE a.batch_id=?",[&next],|r|Ok((r.get(0)?,r.get(1)?))).unwrap();
    let source = repo.to_str().unwrap();
    query(
        &f,
        &[
            "timing",
            "remeasure",
            "--repo",
            source,
            "--test-id",
            &id,
            "--runner",
            "fixture",
            "--env",
            &env,
        ],
    );
    // Three runs distinguish the newest remaining value from an average.
    let third = run_batch(&f, &repo, &env);
    let clean_last = [
        "clean",
        "timings",
        "--batch",
        &third,
        "--test-id",
        &id,
        "--runner",
        "fixture",
    ];
    let preview = query(&f, &clean_last);
    assert_eq!(preview["state"], "preview");
    let mut apply = clean_last.to_vec();
    apply.push("--apply");
    order(&f, &apply);
    let pair: (u64, u64) = db
        .query_row("SELECT duration_ns,samples FROM learning_latest", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!(pair, (ns, 2));
    assert_eq!(
        query(&f, &["batch", "results", &third])["results"][0]["outcome"],
        "passed"
    );
    let selected = [
        "clean",
        "timings",
        "--batch",
        &first,
        "--test-id",
        &id,
        "--repo",
        source,
        "--runner",
        "fixture",
        "--apply",
    ];
    order(&f, &selected);
    let remaining: (u64, u64) = db
        .query_row(
            "SELECT cast(duration_ns as integer),samples FROM learning_latest WHERE test=(SELECT runtime_key FROM runtime_aliases WHERE test_id=?)",
            [&id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(remaining, (ns, 1));
    assert_eq!(
        db.query_row("SELECT count(*) FROM learning_marks", [], |r| r
            .get::<_, usize>(0))
            .unwrap(),
        0
    );
    assert_eq!(
        query(&f, &["batch", "results", &first])["results"][0]["outcome"],
        "passed"
    );
    let last = order(&f, &["clean", "timings", "--all", "--apply"]);
    assert_eq!(last["sites"][0]["removed"], 1);
    assert_eq!(
        db.query_row("SELECT count(*) FROM learning_latest", [], |r| r
            .get::<_, usize>(0))
            .unwrap(),
        0
    );
    let newer = run_batch(&f, &repo, &env);
    assert_eq!(
        query(&f, &["timing", "list", "--repo", source])["entries"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        query(&f, &["batch", "results", &newer])["results"][0]["test_id"],
        id
    );
}

#[test]
fn database_maintenance_reclaims_only_the_selected_idle_databases() {
    use rusqlite::Connection;
    let f = Fixture::new(1);
    register(&f);
    let (a, job) = f.grant("def test_case(): pass", "keep", "slot");
    f.start_attempt(&a, &job);
    f.until_released(&a);
    f.verify_pass(&a);
    let db = Connection::open(f.root.join("controller/shardpacer.sqlite3")).unwrap();
    let runner = Connection::open(f.root.join("runner/runner.sqlite3")).unwrap();
    let unused = |db: &Connection| {
        db.query_row("PRAGMA freelist_count", [], |row| row.get::<_, usize>(0))
            .unwrap()
    };
    for target in [&db, &runner] {
        target.execute_batch("CREATE TABLE scratch(x); INSERT INTO scratch VALUES(zeroblob(4194304)); DROP TABLE scratch;").unwrap();
        assert!(unused(target) > 500);
    }
    let preview = query(&f, &["clean", "database", "--runner", "fixture"]);
    assert_eq!(preview["state"], "preview");
    assert_eq!(preview["sites"].as_array().unwrap().len(), 1);
    assert_eq!(preview["sites"][0]["location"], "runner:fixture");
    assert_eq!(preview["sites"][0]["matched"], 1);
    assert!(unused(&runner) > 500);
    let args = [
        "clean",
        "database",
        "--runner",
        "fixture",
        "--apply",
        "--request-id",
        "db-work",
    ];
    let job = order(&f, &args);
    assert_eq!(job["id"], order(&f, &args)["id"]);
    assert!(unused(&runner) < 50 && unused(&db) > 500);
    let job = order(&f, &["clean", "database", "--all", "--apply"]);
    assert_eq!(job["sites"].as_array().unwrap().len(), 2);
    assert!(unused(&db) < 50);
    f.verify_pass(&a);
    f.until_released(&a);
    assert_eq!(
        db.query_row("SELECT count(*) FROM timings", [], |r| r.get::<_, usize>(0))
            .unwrap(),
        1
    );
}
