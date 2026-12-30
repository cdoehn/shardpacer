use crate::{
    Fixture, binary,
    collection::{await_value, checked, command, database},
};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn config(f: &Fixture, args: &[&str]) -> Output {
    Command::new(binary())
        .arg("--server")
        .arg(&f.socket)
        .arg("config")
        .args(args)
        .output()
        .unwrap()
}

fn run(f: &Fixture, repo: &Path, args: &[&str]) -> Vec<usize> {
    let python =
        std::env::var("SHARDPACER_TEST_PYTEST").unwrap_or_else(|_| "/usr/bin/python3".into());
    let id = checked(
        command(f, repo, &python, &["batch", "submit"])
            .arg("--all")
            .args(args)
            .output()
            .unwrap(),
    );
    checked(
        Command::new(binary())
            .arg("--server")
            .arg(&f.socket)
            .args(["batch", "wait", id.trim()])
            .output()
            .unwrap(),
    );
    await_value(f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    let db = database(f);
    let mut query=db.prepare("SELECT count(*) FROM attempts a JOIN winners w USING(attempt_id) JOIN results r USING(attempt_id)
        WHERE a.batch_id=? AND json_extract(r.delivery,'$.outcome')='passed'
        GROUP BY json_extract(a.start,'$.occupancy_id') ORDER BY min(a.rowid)").unwrap();
    query
        .query_map([id.trim()], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

#[test]
fn cold_parameters_share_one_invocation_per_function_only_when_enabled() {
    // Separate controllers and stores keep the second run cold as well.
    for enabled in [false, true] {
        let f = Fixture::new(1);
        f.add();
        let repo = f.root.join("application");
        fs::create_dir(&repo).unwrap();
        fs::write(
            repo.join("test_items.py"),
            r#"import pytest
@pytest.mark.parametrize('i',range(4))
def test_item(i): assert i < 4
@pytest.mark.parametrize('i',range(2))
def test_other(i): assert i < 2
"#,
        )
        .unwrap();
        if enabled {
            checked(config(&f, &["set", "bundle_unmeasured_parameters", "true"]));
        }
        let started = std::time::Instant::now();
        let sessions = run(&f, &repo, &[]);
        eprintln!(
            "First run: enabled={enabled} sessions={} elapsed_ms={}",
            sessions.len(),
            started.elapsed().as_millis()
        );
        if enabled {
            assert_eq!(sessions, [4, 2]);
        } else {
            assert_eq!(sessions, [1; 6]);
        }
    }
}

#[test]
fn automatic_pytest_bundle_observes_collection_order_across_modules() {
    let f = Fixture::new(2);
    f.add();
    let repo = f.root.join("stateful");
    fs::create_dir(&repo).unwrap();
    fs::write(
        repo.join("test_a.py"),
        r#"import builtins
def test_z_read():
    assert not hasattr(builtins, 'changed_by_test')
def test_a_write():
    builtins.changed_by_test = True
"#,
    )
    .unwrap();
    fs::write(
        repo.join("test_b.py"),
        r#"import builtins
def test_next_module():
    assert getattr(builtins, 'changed_by_test', False)
def test_independent(): pass
"#,
    )
    .unwrap();
    let direct = |names: &[&str]| {
        Command::new(crate::common::pytest_python())
            .current_dir(&repo)
            .args(["-B", "-m", "pytest", "-p", "no:cacheprovider", "-q"])
            .args(names)
            .output()
            .unwrap()
    };
    checked(direct(&[]));
    assert_eq!(
        direct(&["test_a.py::test_a_write", "test_a.py::test_z_read"])
            .status
            .code(),
        Some(1)
    );
    assert_eq!(run(&f, &repo, &["--single-session"]), [4]);
    // One long job occupies the first lane. The other lane ranks the
    // modifying test before the read and before the next module.
    let db = database(&f);
    assert_eq!(
        db.execute(
            "UPDATE learning_latest SET duration_ns=1000000000 *
        (SELECT CASE i.selector
          WHEN 'test_b.py::test_independent' THEN 24
          WHEN 'test_a.py::test_a_write' THEN 8
          WHEN 'test_b.py::test_next_module' THEN 4
          WHEN 'test_a.py::test_z_read' THEN 2 END
         FROM runtime_aliases r JOIN batch_identities i USING(test_id)
         WHERE r.runtime_key=learning_latest.test)",
            []
        )
        .unwrap(),
        4
    );
    let mut sizes = run(&f, &repo, &[]);
    sizes.sort_unstable();
    assert_eq!(sizes, [1, 3]);
    let mut query = db
        .prepare(
            "SELECT i.selector FROM attempts a JOIN batch_identities i USING(batch_id,test_id)
       WHERE a.batch_id=(SELECT batch_id FROM batches ORDER BY seq DESC LIMIT 1)
         AND i.selector!='test_b.py::test_independent' ORDER BY a.rowid",
        )
        .unwrap();
    let selected = query
        .query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .collect::<rusqlite::Result<Vec<_>>>()
        .unwrap();
    assert_eq!(
        selected,
        [
            "test_a.py::test_z_read",
            "test_a.py::test_a_write",
            "test_b.py::test_next_module"
        ]
    );
}

#[test]
fn independent_measured_items_share_one_real_process_until_disabled() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    fs::write(
        repo.join("test_items.py"),
        "import pytest\n@pytest.mark.parametrize('i',range(4))\ndef test_item(i): assert i<4\n",
    )
    .unwrap();
    assert_eq!(run(&f, &repo, &[]), [1, 1, 1, 1]);
    assert_eq!(run(&f, &repo, &[]), [4]);
    checked(config(&f, &["set", "bundle_max_tests", "1"]));
    assert_eq!(run(&f, &repo, &[]), [1, 1, 1, 1]);
    assert_eq!(run(&f, &repo, &["--single-session"]), [4]);
    let db = database(&f);
    let mut query = db
        .prepare("SELECT batch_id FROM batches ORDER BY seq")
        .unwrap();
    let ids = query
        .query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .collect::<rusqlite::Result<Vec<_>>>()
        .unwrap();
    assert_eq!(ids.len(), 4);
    for (batch, (starts, saved, single)) in
        ids.iter().zip([(4, 0, 0), (1, 3, 0), (4, 0, 0), (1, 0, 1)])
    {
        let view = crate::test_window(&f, batch, None);
        let counts = view
            .batches
            .iter()
            .find(|b| b.batch_id.as_str() == batch)
            .unwrap()
            .pytest
            .as_ref()
            .unwrap();
        assert_eq!(
            (
                counts.invocations,
                counts.avoided,
                counts.single_session,
                counts.discoveries
            ),
            (starts, saved, single, 1)
        );
        let p = view.tests.unwrap();
        assert_eq!((p.total, p.matches), (4, 4));
        for row in p.rows {
            assert_eq!(row.status, "Passed");
            assert!(row.phases.iter().all(Option::is_some));
            assert_eq!(row.total, Some(row.phases.into_iter().flatten().sum()));
            assert!(row.start.is_some() && row.end >= row.start);
        }
    }
}

#[test]
fn live_limits_validate_independently_and_survive_a_restart() {
    fn values(f: &Fixture) -> serde_json::Value {
        let text = checked(
            Command::new(binary())
                .arg("--server")
                .arg(&f.socket)
                .args(["--json", "config", "list"])
                .output()
                .unwrap(),
        );
        serde_json::from_str::<serde_json::Value>(&text).unwrap()["values"].clone()
    }
    let f = Fixture::new(1);
    let initial = values(&f);
    assert_eq!(initial["bundle_unmeasured_parameters"], 0);
    checked(config(&f, &["set", "bundle_unmeasured_parameters", "true"]));
    assert_eq!(initial["bundle_max_tests"], 1000);
    assert_eq!(initial["bundle_target_seconds"], 30);
    checked(config(&f, &["set", "bundle_max_tests", "175"]));
    assert_eq!(values(&f)["bundle_target_seconds"], 30);
    checked(config(&f, &["set", "bundle_target_seconds", "60"]));
    let before = values(&f);
    assert_eq!(before["bundle_unmeasured_parameters"], 1);
    assert_eq!(before["bundle_max_tests"], 175);
    assert_eq!(before["bundle_target_seconds"], 60);
    for (name, input) in [
        ("bundle_unmeasured_parameters", "2"),
        ("bundle_unmeasured_parameters", "invalid"),
        ("bundle_max_tests", "0"),
        ("bundle_max_tests", "-1"),
        ("bundle_max_tests", "1001"),
        ("bundle_max_tests", "2.5"),
        ("bundle_target_seconds", "0"),
        ("bundle_target_seconds", "-2"),
        ("bundle_target_seconds", "nan"),
        ("bundle_target_seconds", "18446744073709551616"),
    ] {
        assert!(!config(&f, &["set", name, input]).status.success());
    }
    f.stop_controller();
    f.start_controller();
    let after = values(&f);
    for key in [
        "bundle_unmeasured_parameters",
        "bundle_max_tests",
        "bundle_target_seconds",
        "test_block_max_tests",
        "test_block_target_duration",
    ] {
        assert_eq!(before[key], after[key]);
    }
}

#[test]
fn marked_isolation_required_groups_and_transport_windows_preserve_their_own_boundaries() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    fs::write(
        repo.join("pytest.ini"),
        "[pytest]\nmarkers = forked: requires an isolated process\n",
    )
    .unwrap();
    fs::write(repo.join("conftest.py"),"import pytest\n@pytest.fixture\ndef n():return 3\ndef pytest_collection_finish(session): pass\n").unwrap();
    fs::write(
        repo.join("test_group.py"),
        r#"import pytest
def test_a(n): assert n==3
def test_b(): pass
@pytest.mark.forked
def test_c(): pass
@pytest.mark.parametrize('i',range(4))
def test_item(i,n): assert i<=n
def test_z(): pass
"#,
    )
    .unwrap();
    checked(config(&f, &["set", "test_block_max_tests", "1"]));
    checked(config(&f, &["set", "test_block_target_duration", "1"]));
    assert_eq!(run(&f, &repo, &[]), [1; 8]);
    assert_eq!(run(&f, &repo, &[]), [2, 1, 5]);
    checked(config(&f, &["set", "bundle_max_tests", "2"]));
    let args = [
        "--group",
        "test_group.py::test_item[0]",
        "test_group.py::test_item[1]",
        "test_group.py::test_item[2]",
    ];
    assert_eq!(run(&f, &repo, &args), [2, 1, 3, 2]);
    checked(config(&f, &["set", "bundle_max_tests", "1"]));
    assert_eq!(run(&f, &repo, &args), [1, 1, 1, 3, 1, 1]);
}

#[test]
fn two_free_workers_bundle_only_their_own_share() {
    check_parallel_distribution(false);
}

#[test]
fn cold_parameters_leave_a_fair_share_for_the_next_worker() {
    check_parallel_distribution(true);
}

fn check_parallel_distribution(cold: bool) {
    let f = Fixture::new(2);
    f.add();
    let repo = f.root.join("parallel");
    fs::create_dir(&repo).unwrap();
    fs::write(repo.join("test_jobs.py"),"import time,pytest\n@pytest.mark.parametrize('i',range(12))\ndef test_job(i): time.sleep(0.03)\n").unwrap();
    if cold {
        checked(config(&f, &["set", "bundle_unmeasured_parameters", "true"]));
    } else {
        assert_eq!(run(&f, &repo, &["--single-session"]), [12]);
    }
    let sizes = run(&f, &repo, &[]);
    if cold {
        assert_eq!(sizes, [6, 6]);
    }
    assert_eq!(sizes.len(), 2, "{sizes:?}");
    assert!(sizes.iter().all(|n| *n > 1));
    assert_eq!(sizes.iter().sum::<usize>(), 12);
    let slots = database(&f)
        .query_row(
            "SELECT count(DISTINCT json_extract(start,'$.worker_id')) FROM attempts
        WHERE batch_id=(SELECT batch_id FROM batches ORDER BY seq DESC LIMIT 1)",
            [],
            |r| r.get::<_, usize>(0),
        )
        .unwrap();
    assert_eq!(slots, 2);
}

#[test]
fn actual_runtime_returns_only_unstarted_members_after_eighteen_and_fourteen_seconds() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("timed");
    fs::create_dir(&repo).unwrap();
    let module = repo.join("test_jobs.py");
    let jobs = "import time, pytest\n@pytest.mark.parametrize('i', range(6))\ndef test_job(i): ";
    fs::write(&module, format!("{jobs}pass\n")).unwrap();
    assert_eq!(run(&f, &repo, &["--single-session"]), [6]);
    let db = database(&f);
    // Only the forecast is seeded. The runner must measure the two actual
    // calls and signal a cut before setup of the third member.
    assert_eq!(
        db.execute("UPDATE learning_latest SET duration_ns=5000000000", [])
            .unwrap(),
        6
    );
    fs::write(&module, format!("{jobs}time.sleep([18,14,0,0,0,0][i])\n")).unwrap();
    let sizes = run(&f, &repo, &[]);
    assert_eq!(sizes.first(), Some(&2), "{sizes:?}");
    assert_eq!(sizes.iter().sum::<usize>(), 6);
    let batch: String = db
        .query_row(
            "SELECT batch_id FROM batches ORDER BY seq DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let counts: (usize,usize,usize,usize) = db.query_row(
        "SELECT count(*),count(p.attempt),count(d.attempt),count(r.durable)
         FROM attempts a LEFT JOIN permitted_tests p ON p.attempt=a.attempt_id
         LEFT JOIN deferred_attempts d ON d.attempt=a.attempt_id LEFT JOIN results r USING(attempt_id)
         WHERE a.batch_id=?", [&batch], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))
    ).unwrap();
    assert_eq!(counts, (10, 6, 4, 6));
    let counter:(u32,u32,u32,u32) = db.query_row("SELECT invocations,automatic,bundled_members,avoided FROM pytest_counts WHERE batch_id=?", [&batch],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).unwrap();
    assert_eq!(counter, (2, 2, 6, 4));
    let cut: u64 = db
        .query_row(
            "SELECT json_extract(b.request,'$.completed_test_ns') FROM boundary_decisions b
         JOIN deferred_boundaries d USING(leader,number) JOIN attempts a ON a.attempt_id=b.leader
         WHERE a.batch_id=? AND NOT b.allow",
            [&batch],
            |r| r.get(0),
        )
        .unwrap();
    assert!(cut >= 32_000_000_000, "{cut}");
    eprintln!("AK-142 pure_ns={cut} sessions={sizes:?} grants=6 deferred=4 durable=6");
}

#[test]
fn an_overlong_call_finishes_and_only_automatic_sessions_yield() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("overlong");
    fs::create_dir(&repo).unwrap();
    let module = repo.join("test_jobs.py");
    checked(config(&f, &["set", "bundle_target_seconds", "1"]));
    checked(config(&f, &["set", "test_block_max_tests", "1"]));
    fs::write(&module, "def test_a(): pass\ndef test_b(): pass\n").unwrap();
    assert_eq!(run(&f, &repo, &["--single-session"]), [2]);
    fs::write(
        &module,
        "import time\ndef test_a(): time.sleep(1.05)\ndef test_b(): pass\n",
    )
    .unwrap();
    assert_eq!(run(&f, &repo, &[]), [1, 1]);
    let db = database(&f);
    assert_eq!(
        db.query_row("SELECT count(*) FROM deferred_attempts", [], |r| r
            .get::<_, usize>(0))
            .unwrap(),
        1
    );
    assert_eq!(run(&f, &repo, &["--single-session"]), [2]);
    assert_eq!(
        run(
            &f,
            &repo,
            &["--group", "test_jobs.py::test_a", "test_jobs.py::test_b"]
        ),
        [2]
    );
    assert_eq!(
        db.query_row("SELECT count(*) FROM deferred_attempts", [], |r| r
            .get::<_, usize>(0))
            .unwrap(),
        1
    );
}

#[test]
fn urgent_discovery_preempts_only_the_unstarted_suffix_of_a_warm_bundle() {
    urgent_preemption(false);
}

#[test]
fn cold_parameters_yield_only_the_unstarted_suffix_to_a_higher_priority_batch() {
    urgent_preemption(true);
}

fn urgent_preemption(cold: bool) {
    use std::{io::Write, net::TcpListener};
    let f = Fixture::new(1);
    f.add();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let normal = f.root.join("normal");
    let urgent = f.root.join("urgent");
    for path in [&normal, &urgent] {
        fs::create_dir(path).unwrap();
    }
    let file = normal.join("test_main.py");
    fs::write(&file, "def test_a():pass\ndef test_c():pass\n").unwrap();
    assert_eq!(run(&f, &normal, &["--single-session"]), [2]);
    let setup = format!(
        "import socket\ndef tick(tag):\n    with socket.create_connection(('127.0.0.1',{port}),timeout=30) as s:\n        s.sendall(tag); assert s.recv(1)==b'1'\n"
    );
    let normal_source = if cold {
        checked(config(&f, &["set", "bundle_unmeasured_parameters", "true"]));
        format!(
            "{setup}import pytest\n@pytest.mark.parametrize('tag',[b'A',b'C'])\ndef test_cold(tag): tick(tag)\n"
        )
    } else {
        format!("{setup}def test_a():tick(b'A')\ndef test_c():tick(b'C')\n")
    };
    fs::write(&file, normal_source).unwrap();
    fs::write(
        urgent.join("test_other.py"),
        format!("{setup}def test_b():tick(b'B')\n"),
    )
    .unwrap();
    std::thread::scope(|scope| {
        let first = scope.spawn(|| run(&f, &normal, &[]));
        let mut a = crate::planning::step(&listener, b'A');
        let second = scope.spawn(|| run(&f, &urgent, &["--priority", "99"]));
        await_value(
            &f,
            "SELECT count(*) FROM collection_queue WHERE priority=99",
            1,
        );
        a.write_all(b"1").unwrap();
        for tag in *b"BC" {
            crate::planning::step(&listener, tag)
                .write_all(b"1")
                .unwrap();
        }
        assert_eq!(first.join().unwrap(), [1, 1]);
        assert_eq!(second.join().unwrap(), [1]);
    });
    let counts:(usize,usize,usize)=database(&f).query_row(
        "SELECT (SELECT count(*) FROM deferred_attempts),(SELECT count(*) FROM permitted_tests),count(*) FROM winners",
        [],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap();
    // The warm pair and A require the boundary channel. B and the requeued
    // C are standalone invocations, proven by the socket and their winners.
    assert_eq!(counts, (1, 3, 5));
    let db = database(&f);
    let mut statement=db.prepare("SELECT discoveries,invocations,automatic,bundled_members,avoided,single_session FROM batches JOIN pytest_counts USING(batch_id) ORDER BY seq").unwrap();
    let counters: Vec<[u32; 6]> = statement
        .query_map([], |r| {
            Ok([
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ])
        })
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(
        counters,
        [[1, 1, 0, 0, 0, 1], [1, 2, 1, 1, 0, 0], [1, 1, 0, 0, 0, 0]]
    );
}

#[test]
fn lost_individual_ack_during_an_automatic_bundle_replays_once_and_preserves_a_new_occupancy() {
    withheld_ack(false);
}

#[test]
fn cold_parameters_replay_only_the_missing_ack_and_protect_a_new_occupancy() {
    withheld_ack(true);
}

fn withheld_ack(cold: bool) {
    use crate::{
        fixtures::handoff::agent,
        planning::{cli, python, step},
    };
    use serde_json::json;
    use shardpacer::{
        domain::Finish,
        protocol::{Reply, Request},
    };
    use std::{io::Write, net::TcpListener};
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    let module = repo.join("test_items.py");
    let header = "import pytest\n@pytest.mark.parametrize('i',range(2))\n";
    if cold {
        checked(config(&f, &["set", "bundle_unmeasured_parameters", "true"]));
    } else {
        fs::write(&module, format!("{header}def test_item(i): pass\n")).unwrap();
        assert_eq!(run(&f, &repo, &[]), [1, 1]);
    }
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    fs::write(&module,format!("import socket\n{header}def test_item(i):\n    with socket.create_connection(('127.0.0.1',{port}),timeout=75) as sock:\n        sock.sendall(b'T')\n        assert sock.recv(1)==b'G'\n")).unwrap();
    let runner = rusqlite::Connection::open(f.root.join("runner/runner.sqlite3")).unwrap();
    runner.execute_batch("CREATE TRIGGER withhold_ack BEFORE UPDATE OF ack ON jobs WHEN OLD.ack IS NULL BEGIN SELECT RAISE(ABORT,'withheld ACK'); END;").unwrap();
    let submit = || {
        checked(
            command(&f, &repo, &python(), &["batch", "submit"])
                .arg("--all")
                .output()
                .unwrap(),
        )
        .trim()
        .to_owned()
    };
    let batch = submit();
    step(&listener, b'T').write_all(b"G").unwrap();
    let mut second = step(&listener, b'T');
    let db = database(&f);
    let joined = "FROM results r JOIN attempts a USING(attempt_id) WHERE a.batch_id=?";
    await_value(
        &f,
        &format!(
            "SELECT count(*) FROM results JOIN attempts USING(attempt_id) WHERE batch_id='{batch}'"
        ),
        1,
    );
    let (delivery, binding, occupancy): (String, String, String) = db
        .query_row(
            &format!("SELECT r.delivery,r.binding,json_extract(a.start,'$.occupancy_id') {joined}"),
            [&batch],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    let mut finish: Finish = serde_json::from_str(&delivery).unwrap();
    let attempt = finish.key.attempt_id.as_str();
    assert_eq!(
        runner
            .query_row(
                "SELECT count(*) FROM jobs WHERE occupancy=? AND ack IS NULL",
                [&occupancy],
                |r| r.get::<_, usize>(0)
            )
            .unwrap(),
        2
    );
    f.stop_controller();
    runner.execute_batch("DROP TRIGGER withhold_ack").unwrap();
    f.start_controller();
    let Reply::Ack(ack) = f.call(&Request::Result(finish.clone())) else {
        panic!("identical replay rejected")
    };
    assert_eq!(ack.binding_sha256, binding);
    finish.reason = Some("tampered".into());
    assert!(matches!(
        f.call(&Request::Result(finish.clone())),
        Reply::Error { .. }
    ));
    // A replay of the first receipt may clean only private files.
    let confirm = json!({"type":"confirm","ack":ack,"occupancy":occupancy});
    let receipt = agent(&f, confirm.clone());
    assert_ne!(receipt["type"], "failure", "{receipt}");
    assert_eq!(
        runner
            .query_row(
                "SELECT count(*) FROM jobs WHERE occupancy=? AND phase='running' AND ack IS NULL",
                [&occupancy],
                |r| r.get::<_, usize>(0)
            )
            .unwrap(),
        1
    );
    second.write_all(b"G").unwrap();
    cli(&f, &["batch", "wait", &batch]);
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    assert_eq!(db.query_row("SELECT count(*) FROM results JOIN timings USING(attempt_id) JOIN winners USING(attempt_id) WHERE attempt_id=? AND binding=? AND json_extract(runtime,'$.quality')='measured'",[attempt,&binding],|r|r.get::<_,usize>(0)).unwrap(),1);
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM winners WHERE batch_id=?",
            [&batch],
            |r| r.get::<_, usize>(0)
        )
        .unwrap(),
        2
    );
    let after_replay: serde_json::Value =
        serde_json::from_str(&cli(&f, &["--json", "batch", "show", &batch])).unwrap();
    let times = &after_replay["timing"];
    assert_eq!(times["preparation"]["measured"], 1);
    assert_eq!(times["selection"]["measured"], 1);
    assert_eq!(times["execution"]["measured"], 2);
    let next = submit();
    let mut active = step(&listener, b'T');
    let current: String = runner
        .query_row(
            "SELECT occupancy FROM jobs WHERE phase='running' LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_ne!(current, occupancy);
    assert_eq!(agent(&f, confirm.clone())["occupancy"], occupancy);
    let mut stale = confirm;
    stale["occupancy"] = json!(current);
    assert_eq!(agent(&f, stale)["type"], "failure");
    assert_eq!(agent(&f, json!({"type":"enable"}))["occupied"], 1);
    active.write_all(b"G").unwrap();
    step(&listener, b'T').write_all(b"G").unwrap();
    cli(&f, &["batch", "wait", &next]);
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
}

#[test]
fn cold_parameters_obey_isolation_groups_modules_and_count_limits() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    checked(config(&f, &["set", "bundle_unmeasured_parameters", "true"]));
    checked(config(&f, &["set", "test_block_max_tests", "1"]));
    checked(config(&f, &["set", "bundle_max_tests", "3"]));
    fs::write(
        repo.join("pytest.ini"),
        "[pytest]\nmarkers = forked: isolated\n",
    )
    .unwrap();
    let source =
        "import pytest\n@pytest.mark.parametrize('n',range(5))\ndef test_same(n): assert n < 5\n";
    fs::write(repo.join("test_one.py"), source).unwrap();
    fs::write(repo.join("test_two.py"),format!("{source}@pytest.mark.forked\n@pytest.mark.parametrize('n',range(2))\ndef test_isolated(n): pass\n")).unwrap();
    let group = [
        "--group",
        "test_two.py::test_same[1]",
        "test_two.py::test_same[2]",
        "test_two.py::test_same[3]",
        "test_two.py::test_same[4]",
    ];
    assert_eq!(run(&f, &repo, &group), [3, 2, 1, 4, 1, 1]);
}

#[test]
fn cold_parameters_honor_the_actual_time_limit_between_cases() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    checked(config(&f, &["set", "bundle_unmeasured_parameters", "true"]));
    checked(config(&f, &["set", "bundle_target_seconds", "1"]));
    fs::write(repo.join("test_cases.py"),"import pytest,time\n@pytest.mark.parametrize('i',range(3))\ndef test_job(i):\n    if i == 0: time.sleep(1.05)\n").unwrap();
    assert_eq!(run(&f, &repo, &[]), [1, 2]);
    await_value(&f, "SELECT count(*) FROM deferred_attempts", 2);
}

#[test]
fn cold_parameters_honor_a_single_case_limit_and_an_early_exit() {
    use crate::planning::{cli, python};
    for limit in ["1", "3"] {
        let f = Fixture::new(1);
        f.add();
        let repo = f.root.join("application");
        fs::create_dir(&repo).unwrap();
        checked(config(&f, &["set", "bundle_unmeasured_parameters", "true"]));
        checked(config(&f, &["set", "bundle_max_tests", limit]));
        fs::write(
            repo.join("test_cases.py"),
            "import pytest\n@pytest.mark.parametrize('i',range(3))\ndef test_job(i): pass\n",
        )
        .unwrap();
        if limit == "1" {
            assert_eq!(run(&f, &repo, &[]), [1, 1, 1]);
            continue;
        }
        fs::write(repo.join("conftest.py"),"import pytest\ndef pytest_runtest_logfinish(nodeid, location): pytest.exit('stop',returncode=0)\n").unwrap();
        let batch = checked(
            command(&f, &repo, &python(), &["batch", "submit"])
                .arg("--all")
                .output()
                .unwrap(),
        );
        let id = batch.trim();
        await_value(&f, "SELECT count(*) FROM batch_terminal", 1);
        assert_eq!(
            Command::new(binary())
                .arg("--server")
                .arg(&f.socket)
                .args(["batch", "wait", id])
                .output()
                .unwrap()
                .status
                .code(),
            Some(4)
        );
        await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
        let tests: serde_json::Value =
            serde_json::from_str(&cli(&f, &["--json", "batch", "tests", id])).unwrap();
        let rows = tests["tests"].as_array().unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0]["status"], "passed", "{tests}");
        assert!(
            rows[1..]
                .iter()
                .all(|row| row["status"] == "not_run" && row.get("attempt_id").is_none())
        );
        await_value(&f, "SELECT count(*) FROM winners", 1);
    }
}
