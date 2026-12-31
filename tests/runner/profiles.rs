use crate::{
    Fixture, binary,
    collection::{checked, command, database},
};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn registered_python(f: &Fixture, label: &str, version: &str) -> PathBuf {
    let supplied = std::env::var_os(format!("SHARDPACER_TEST_PYTEST_{}", label.to_uppercase()))
        .map(PathBuf::from);
    let interpreter = supplied.unwrap_or_else(|| {
        let directory = f.root.join(format!("pytest-{version}"));
        checked(
            Command::new("uv")
                .args(["venv", "--python", "/usr/bin/python3"])
                .arg(&directory)
                .output()
                .expect("uv or SHARDPACER_TEST_PYTEST_MIN/REF required for the version matrix"),
        );
        let python = directory.join("bin/python");
        checked(
            Command::new("uv")
                .args(["pip", "install", "--python"])
                .arg(&python)
                .arg(format!("pytest=={version}"))
                .output()
                .unwrap(),
        );
        python
    });
    let environments = f.registration.state.as_ref().unwrap().join("environments");
    fs::create_dir_all(&environments).unwrap();
    std::os::unix::fs::symlink(&interpreter, environments.join(label)).unwrap();
    let observed = checked(
        Command::new(&interpreter)
            .args(["-m", "pytest", "--version"])
            .output()
            .unwrap(),
    );
    assert_eq!(observed.trim(), format!("pytest {version}"));
    interpreter
}
fn complete(f: &Fixture, repo: &Path, env: &str, extra: &[&str]) -> String {
    let id = checked(
        command(f, repo, env, &["batch", "submit"])
            .arg("--all")
            .args(extra)
            .output()
            .unwrap(),
    )
    .trim()
    .to_owned();
    checked(
        Command::new(binary())
            .arg("--server")
            .arg(&f.socket)
            .args(["batch", "wait", &id])
            .output()
            .unwrap(),
    );
    id
}
fn rows(f: &Fixture, id: &str) -> Vec<(String, String, Value, Value)> {
    let db = database(f);
    let mut query=db.prepare("SELECT a.test_id,a.original,r.delivery FROM full_attempts a JOIN results r USING(attempt_id) WHERE a.batch_id=? ORDER BY json_extract(a.start,'$.selector')").unwrap();
    query
        .query_map([id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .unwrap()
        .map(|r| {
            let (id, raw, res) = r.unwrap();
            let start: Value = serde_json::from_str(&raw).unwrap();
            let finish: Value = serde_json::from_str(&res).unwrap();
            (
                start["selector"].as_str().unwrap().to_owned(),
                id,
                start["identity"]["parameters"].clone(),
                finish["adapter_report"].clone(),
            )
        })
        .collect()
}
#[test]
fn separate_batches_reuse_only_imported_snapshot_bytecode() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("plain-python");
    fs::create_dir(&repo).unwrap();
    let python =
        std::env::var("SHARDPACER_TEST_PYTEST").unwrap_or_else(|_| "/usr/bin/python3".into());
    fs::write(
        repo.join("regular.py"),
        "def value():\n    return 'snapshot-code-probe-751'\n",
    )
    .unwrap();
    fs::write(repo.join("unused.py"), "unused = True\n").unwrap();
    fs::write(
        repo.join("test_import.py"),
        r#"def test_import():
    import json, pytest, sys
    calls = []
    def observe(event, args):
        if event == 'compile' and str(args[1]).endswith('/regular.py'):
            calls.append('compiled')
        if event == 'marshal.loads' and b'snapshot-code-probe-751' in args[0]:
            calls.append('loaded')
    sys.addaudithook(observe)
    import regular
    assert regular.value() == 'snapshot-code-probe-751'
    assert len(calls) == 1, calls
    print('observed_' + calls[0])
    print('normal_paths=' + '|'.join((json.__cached__, pytest.__cached__)))
"#,
    )
    .unwrap();
    let reference = checked(Command::new(&python).args(["-c", "import json,pytest; print('normal_paths='+'|'.join((json.__cached__,pytest.__cached__)))"]).output().unwrap());
    let root = f.registration.state.as_ref().unwrap();
    let db = rusqlite::Connection::open(root.join("runner.sqlite3")).unwrap();
    let mut measurements = Vec::new();
    for expected in ["observed_compiled", "observed_loaded"] {
        let id = complete(&f, &repo, &python, &[]);
        let records = rows(&f, &id);
        assert_eq!(records.len(), 1);
        let delivery = records[0].3.to_string();
        assert!(
            delivery.contains(expected) && delivery.contains(reference.trim()),
            "{delivery}"
        );
        // A bytecode hit measures an import. Reused SSH bytes measure source
        // content, including files that Python never imported.
        let counts: (i64,i64,i64,i64,i64) = db.query_row(
            "SELECT hits,misses,recompilations,transferred,reused FROM snapshot_bytecode_stats CROSS JOIN source_cache_bytes",
            [], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?)),
        ).unwrap();
        measurements.push(counts);
    }
    let [cold, warm] = measurements.as_slice() else {
        unreachable!()
    };
    assert!(cold.1 > 0 && cold.2 > 0 && cold.3 > 0, "{cold:?}");
    assert!(warm.0 > cold.0 && warm.4 > cold.4, "{cold:?} -> {warm:?}");
    assert_eq!(cold.3, warm.3, "warm batch transferred new source bytes");
    let snapshot = fs::read_dir(root.join("code-cache/snapshots"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let profiles = fs::read_dir(snapshot.join("bytecode"))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let mut regular = 0;
    for profile in profiles {
        let entries = profile.path();
        let name = entries.file_name().unwrap().to_str().unwrap();
        let root = snapshot.join("bytecode");
        if shardpacer_cache_format::entry(&root, name, Path::new("regular.py")).is_file() {
            regular += 1;
        }
        assert!(!shardpacer_cache_format::entry(&root, name, Path::new("unused.py")).exists());
    }
    assert_eq!(regular, 1);
    assert!(!snapshot.join("tree/__pycache__").exists());
    assert!(!repo.join("__pycache__").exists());
}

#[test]
fn registered_interpreters_preserve_reference_semantics_and_distinct_runtime_profiles() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    let a = registered_python(&f, "min", "9.0.0");
    let b = registered_python(&f, "ref", "9.2.0");
    fs::write(repo.join("conftest.py"), "pytest_plugins=['app_plugin']\n").unwrap();
    fs::write(
        repo.join("app_plugin.py"),
        "import pytest\n@pytest.fixture\ndef marker(): return 'loaded'\n",
    )
    .unwrap();
    fs::write(repo.join("test_values.py"),"import pytest\n@pytest.mark.parametrize('v',[pytest.param(1,id='same'),pytest.param('1',id='same')])\ndef test_values(v,marker,subtests):\n    assert marker=='loaded'\n    with subtests.test('typed'): assert type(v) in (str,int)\n").unwrap();
    let mut captures = Vec::new();
    for (name, version, python) in [
        ("min", "9.0.0", &a),
        ("ref", "9.2.0", &b),
        ("min", "9.0.0", &a),
    ] {
        let direct = checked(
            Command::new(python)
                .args(["-m", "pytest", "--collect-only", "-q"])
                .current_dir(&repo)
                .output()
                .unwrap(),
        );
        let ids = direct
            .lines()
            .filter(|l| l.starts_with("test_values.py::"))
            .collect::<Vec<_>>();
        let output = checked(
            Command::new(python)
                .args(["-m", "pytest", "-q"])
                .current_dir(&repo)
                .output()
                .unwrap(),
        );
        assert!(output.contains("2 passed"), "{output}");
        let record = rows(&f, &complete(&f, &repo, name, &["--single-session"]));
        assert_eq!(ids, record.iter().map(|x| x.0.as_str()).collect::<Vec<_>>());
        assert_ne!(record[0].1, record[1].1);
        assert_eq!(record[0].2["v"]["kind"], "int");
        assert_eq!(record[1].2["v"]["kind"], "str");
        for (_, _, _, report) in &record {
            assert_eq!(report["environment"]["pytest"], version);
            assert_eq!(report["outcome"], "passed");
            assert!(
                report["reports"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|r| r.get("subtest").is_some() && r["outcome"] == "passed")
            );
        }
        let profile = record[0].3["environment"]["profile_sha256"]
            .as_str()
            .unwrap()
            .to_string();
        captures.push((record[0].1.clone(), profile));
    }
    assert_eq!(captures[0], captures[2]);
    assert_eq!(captures[0].0, captures[1].0);
    assert_ne!(captures[0].1, captures[1].1);
}
#[test]
fn unsupported_pytest_versions_and_required_xdist_are_diagnosed_before_admission() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    fs::write(
        repo.join("test_sample.py"),
        "def test_sample(): assert False\n",
    )
    .unwrap();
    for version in ["8.4.0", "10.0.0"] {
        fs::write(
            repo.join("conftest.py"),
            format!("import pytest\npytest.__version__='{version}'\n"),
        )
        .unwrap();
        let response = command(
            &f,
            &repo,
            "/usr/bin/python3",
            &["--json", "batch", "submit"],
        )
        .arg("--all")
        .output()
        .unwrap();
        assert_eq!(response.status.code(), Some(2));
        let reply: Value = serde_json::from_slice(&response.stdout).unwrap();
        let diagnostic = reply["diagnosis"].as_str().unwrap();
        assert!(
            diagnostic.contains(version) && diagnostic.contains(">=9.0.0,<10.0.0"),
            "{diagnostic}"
        );
        assert!(
            reply["collection_id"].is_string() && reply["snapshot"].is_string(),
            "{reply}"
        );
    }
    fs::remove_file(repo.join("conftest.py")).unwrap();
    fs::write(repo.join("pytest.ini"), "[pytest]\naddopts=-n 2\n").unwrap();
    let rejected = command(
        &f,
        &repo,
        "/usr/bin/python3",
        &["--json", "batch", "submit"],
    )
    .arg("--all")
    .output()
    .unwrap();
    assert_eq!(rejected.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&rejected.stdout).contains("xdist"));
    assert_eq!(
        database(&f)
            .query_row("SELECT count(*) FROM attempts", [], |row| row
                .get::<_, u32>(0))
            .unwrap(),
        0
    );
}

#[test]
fn same_source_across_checkouts_tracks_only_unambiguous_tests_on_the_exact_manifest() {
    let f = Fixture::new(1);
    f.add();
    let a = f.root.join("checkout-a");
    let b = f.root.join("checkout-b");
    const SOURCES: [(&str, &str); 5] = [
        (
            "pytest.ini",
            "[pytest]\naddopts=--disable-plugin-autoload\n",
        ),
        (
            "test_first.py",
            "import pytest\n@pytest.mark.parametrize('value',[pytest.param(1,id='n'),pytest.param(1,id='n'),pytest.param(object(),id='opaque')])\ndef test_value(value): assert value is not None\n",
        ),
        ("test_second.py", "def test_value(): assert True\n"),
        ("conftest.py", "import pytest\n"),
        ("component.py", "FLAG=True\n"),
    ];
    let set_origin = |dir: &Path, url: &str| {
        checked(
            Command::new("git")
                .current_dir(dir)
                .args(["config", "remote.origin.url", url])
                .output()
                .unwrap(),
        );
    };
    for dir in [&a, &b] {
        fs::create_dir(dir).unwrap();
        checked(
            Command::new("git")
                .current_dir(dir)
                .args(["init", "-q"])
                .output()
                .unwrap(),
        );
        set_origin(dir, "example:same-source");
        for (name, bytes) in SOURCES {
            fs::write(dir.join(name), bytes).unwrap();
        }
        fs::write(dir.join("data.txt"), "reference\n").unwrap();
    }
    let run = |dir: &Path| {
        rows(
            &f,
            &complete(&f, dir, "/usr/bin/python3", &["--single-session"]),
        )
    };
    let first = run(&a);
    let other_checkout = run(&b);
    assert_eq!(first.len(), 4);
    for (a, b) in first.iter().zip(&other_checkout) {
        assert_eq!(a.0, b.0);
        if a.0.contains("opaque") {
            assert_ne!(a.1, b.1);
        } else {
            assert_eq!(a.1, b.1);
        }
    }
    assert_eq!(
        first
            .iter()
            .map(|r| &r.1)
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        4
    );
    for name in ["test_first.py", "conftest.py", "component.py", "data.txt"] {
        let path = b.join(name);
        let old = fs::read(&path).unwrap();
        let mut changed = old.clone();
        changed.extend_from_slice(b"# changed\n");
        fs::write(&path, changed).unwrap();
        let changed = run(&b);
        assert!(
            first
                .iter()
                .zip(&changed)
                .all(|(a, b)| a.0 == b.0 && a.1 != b.1),
            "{name}"
        );
        fs::write(path, old).unwrap();
    }
    set_origin(&b, "example:a-different-source");
    assert!(first.iter().zip(run(&b)).all(|(a, b)| a.1 != b.1));
    set_origin(&b, "example:same-source");
    let restored = run(&b);
    assert_eq!(first[0].1, restored[0].1);
    let known=database(&f).query_row(
       "SELECT count(DISTINCT a.batch_id) FROM attempts a JOIN timings t USING(attempt_id) WHERE a.test_id=?",
       [&first[0].1],|r|r.get::<_,usize>(0)).unwrap();
    assert_eq!(known, 3);
}

#[test]
fn isolated_and_grouped_sessions_match_direct_pytest_for_each_report_and_outcome() {
    use std::collections::BTreeMap;
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("unmodified");
    fs::create_dir(&repo).unwrap();
    let source = r#"import pytest
def test_pass(): pass
def test_fail(): assert False
def test_skip(): pytest.skip('absent')
@pytest.mark.xfail(reason='known')
def test_xfail(): assert False
@pytest.mark.xfail(reason='fixed')
def test_xpass(): pass
@pytest.mark.xfail(strict=True, reason='unexpected')
def test_strict(): pass
@pytest.fixture
def setup_error(): raise ValueError('setup')
def test_setup(setup_error): pass
@pytest.fixture
def teardown_error():
    yield
    raise ValueError('teardown')
def test_teardown(teardown_error): pass
def test_subtests(subtests):
    with subtests.test('first'): assert True
    with subtests.test('second'): assert False
"#;
    fs::write(repo.join("test_cases.py"), source).unwrap();
    fs::write(repo.join("conftest.py"),r#"import json, os
def pytest_runtest_logreport(report):
    path=os.environ.get('DIRECT_REPORTS')
    if path:
        with open(path,'a') as log:
            print(json.dumps([report.nodeid,report.when,report.outcome,hasattr(report,'context')]),file=log)
"#).unwrap();
    let reference = f.root.join("direct.jsonl");
    let direct = Command::new("/usr/bin/python3")
        .args(["-m", "pytest", "-q"])
        .env("DIRECT_REPORTS", &reference)
        .current_dir(&repo)
        .output()
        .unwrap();
    assert_eq!(direct.status.code(), Some(1));
    let mut trace = BTreeMap::<String, Vec<Value>>::new();
    for line in fs::read_to_string(reference).unwrap().lines() {
        let event: Vec<Value> = serde_json::from_str(line).unwrap();
        trace
            .entry(event[0].as_str().unwrap().into())
            .or_default()
            .push(Value::Array(event[1..].to_vec()));
    }
    for grouped in [false, true] {
        let mut submit = command(&f, &repo, "/usr/bin/python3", &["batch", "submit"]);
        submit.arg("--all");
        if grouped {
            submit.arg("--single-session");
        }
        let id = checked(submit.output().unwrap()).trim().to_owned();
        let wait = Command::new(binary())
            .arg("--server")
            .arg(&f.socket)
            .args(["batch", "wait", &id])
            .output()
            .unwrap();
        assert_eq!(
            wait.status.code(),
            Some(1),
            "{}",
            String::from_utf8_lossy(&wait.stderr)
        );
        let observed = rows(&f, &id);
        assert_eq!(observed.len(), trace.len());
        let mut outcomes = std::collections::BTreeSet::new();
        for (selector, _, _, report) in observed {
            let stream = report["reports"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| serde_json::json!([r["when"], r["outcome"], r.get("subtest").is_some()]))
                .collect::<Vec<_>>();
            assert_eq!(trace[&selector], stream, "{selector}, grouped={grouped}");
            outcomes.insert(report["outcome"].as_str().unwrap().to_owned());
        }
        assert_eq!(
            outcomes,
            [
                "failed",
                "passed",
                "setup_error",
                "skipped",
                "teardown_error",
                "xfail",
                "xpass",
                "xpass_strict"
            ]
            .map(str::to_owned)
            .into()
        );
    }
    assert_eq!(
        fs::read_to_string(repo.join("test_cases.py")).unwrap(),
        source
    );
}

#[test]
fn explicit_group_keeps_pytest_state_and_member_receipts_across_transport_blocks() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("transport-group");
    fs::create_dir(&repo).unwrap();
    let python =
        std::env::var("SHARDPACER_TEST_PYTEST").unwrap_or_else(|_| "/usr/bin/python3".into());
    fs::write(
        repo.join("test_packets.py"),
        r#"import os, pytest
from pathlib import Path
@pytest.fixture(scope="session")
def group():
    yield [os.getpid(), []]
@pytest.mark.parametrize("i", range(20))
def test_item(i, group):
    assert group[0] == os.getpid()
    assert group[1] == list(range(i))
    group[1].append(i)
    print(f"member-{i}")
"#,
    )
    .unwrap();
    let direct = checked(
        Command::new(&python)
            .current_dir(&repo)
            .args(["-B", "-m", "pytest", "-q", "-p", "no:cacheprovider"])
            .output()
            .unwrap(),
    );
    assert!(direct.contains("20 passed"), "{direct}");
    for (limit, sizes) in [("32", vec![20]), ("8", vec![8, 8, 4])] {
        checked(
            Command::new(binary())
                .arg("--server")
                .arg(&f.socket)
                .args(["config", "set", "test_block_max_tests", limit])
                .output()
                .unwrap(),
        );
        let id = complete(&f, &repo, &python, &["--single-session"]);
        let db = database(&f);
        let mut stmt = db.prepare("SELECT count(*) FROM attempts a JOIN winners w USING(attempt_id)
            JOIN results r USING(attempt_id) WHERE a.batch_id=? AND json_extract(r.delivery,'$.outcome')='passed'
            AND json_extract(r.delivery,'$.runtime.quality')='measured'
            AND json_extract(r.delivery,'$.artifacts.stdout.sha256') IS NOT NULL
            AND json_extract(r.delivery,'$.artifacts.stderr.sha256') IS NOT NULL
            GROUP BY json_extract(a.start,'$.block_id') ORDER BY min(a.rowid)").unwrap();
        let delivered = stmt
            .query_map([&id], |r| r.get::<_, usize>(0))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        assert_eq!(delivered, sizes);
        let occupancies: usize = db
            .query_row(
                "SELECT count(DISTINCT json_extract(start,'$.occupancy_id'))
            FROM attempts WHERE batch_id=?",
                [&id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(occupancies, 1);
    }
}

#[test]
fn twelve_independent_tests_receive_three_blocks_at_safe_session_boundaries() {
    use std::io::{ErrorKind, Write};
    use std::net::TcpListener;
    use std::time::{Duration, Instant};

    let f = Fixture::new(1);
    f.add();
    let gate = TcpListener::bind("127.0.0.1:0").unwrap();
    gate.set_nonblocking(true).unwrap();
    let repo = f.root.join("compatible");
    fs::create_dir(&repo).unwrap();
    fs::write(
        repo.join("pytest.ini"),
        "[pytest]\naddopts=--disable-plugin-autoload\n",
    )
    .unwrap();
    fs::write(
        repo.join("test_00_gate.py"),
        format!("import os, socket\ndef test_00():\n    if 'SP_TEST_DIRECT_BASELINE' not in os.environ:\n        with socket.create_connection(('127.0.0.1',{}), timeout=40) as c:\n            assert c.recv(1)==b'G'\n", gate.local_addr().unwrap().port()),
    ).unwrap();
    // The gate is explicitly isolated from the measured work.
    fs::write(
        repo.join("test_quick.py"),
        (0..12)
            .map(|i| format!("def test_{i:02}(): assert True\n"))
            .collect::<String>(),
    )
    .unwrap();
    let python =
        std::env::var("SHARDPACER_TEST_PYTEST").unwrap_or_else(|_| "/usr/bin/python3".into());
    let cfg = |k: &str, v: &str| {
        checked(
            Command::new(binary())
                .arg("--server")
                .arg(&f.socket)
                .args(["config", "set", k, v])
                .output()
                .unwrap(),
        )
    };
    cfg("test_block_max_tests", "4");
    let direct = checked(
        Command::new(&python)
            .env("SP_TEST_DIRECT_BASELINE", "1")
            .current_dir(&repo)
            .args(["-B", "-m", "pytest", "-p", "no:cacheprovider", "-q"])
            .output()
            .unwrap(),
    );
    assert!(direct.contains("13 passed"), "{direct}");
    let mut warm = command(&f, &repo, &python, &["batch", "submit"]);
    warm.arg("--single-session");
    for i in 0..12 {
        warm.arg("--test")
            .arg(format!("test_quick.py::test_{i:02}"));
    }
    let warmup = checked(warm.output().unwrap());
    checked(
        Command::new(binary())
            .arg("--server")
            .arg(&f.socket)
            .args(["batch", "wait", warmup.trim()])
            .output()
            .unwrap(),
    );
    // Train the gate as well so it retains its first position in the known queue.
    let gate_id = checked(
        command(&f, &repo, &python, &["batch", "submit"])
            .args(["--test", "test_00_gate.py::test_00"])
            .output()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        match gate.accept() {
            Ok((mut peer, _)) => {
                peer.write_all(b"G").unwrap();
                break;
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock && Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10))
            }
            Err(e) => panic!("training gate failed: {e}"),
        }
    }
    checked(
        Command::new(binary())
            .arg("--server")
            .arg(&f.socket)
            .args(["batch", "wait", gate_id.trim()])
            .output()
            .unwrap(),
    );
    cfg("profiling_enabled", "1");
    for (mode, n, prefetch) in [
        ("0", 3usize, "0"),
        ("0", 3, "1"),
        ("1", 1, "0"),
        ("1", 1, "1"),
    ] {
        cfg("test_block_shared_pytest_session", mode);
        cfg("prefetch_enabled", prefetch);
        let id = checked(
            command(&f, &repo, &python, &["batch", "submit"])
                .args(["--all", "--group", "test_00_gate.py::test_00"])
                .output()
                .unwrap(),
        )
        .trim()
        .to_owned();
        let db = database(&f);
        let deadline = Instant::now() + Duration::from_secs(30);
        let mut running = loop {
            match gate.accept() {
                Ok((stream, _)) => break stream,
                Err(e) if e.kind() == ErrorKind::WouldBlock => {}
                Err(e) => panic!("test gate: {e}"),
            }
            assert!(Instant::now() < deadline, "no executing test at the gate");
            std::thread::sleep(Duration::from_millis(10));
        };
        if prefetch == "1" {
            let available = || {
                db.query_row(
                "SELECT EXISTS(SELECT 1 FROM profile_events e WHERE e.batch=?1 AND e.phase='prefetch_buffered'
                   AND e.block NOT IN (SELECT json_extract(start,'$.block_id') FROM attempts WHERE batch_id=?1
                                       AND json_extract(start,'$.selector')='test_00_gate.py::test_00'))",
                [&id], |r| r.get::<_,bool>(0)).unwrap()
            };
            while !available() {
                assert!(
                    Instant::now() < deadline,
                    "no buffered next block for shared={mode}"
                );
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        running.write_all(b"G").unwrap();
        checked(
            Command::new(binary())
                .arg("--server")
                .arg(&f.socket)
                .args(["batch", "wait", &id])
                .output()
                .unwrap(),
        );
        db.execute_batch("CREATE TEMP VIEW quick_attempts AS
            SELECT a.*, json_extract(start,'$.block_id') AS block, json_extract(start,'$.occupancy_id') AS occupancy
            FROM attempts a WHERE json_extract(start,'$.selector') GLOB 'test_quick.py::*'").unwrap();
        let profile_count = |phase: &str| {
            db.query_row(
                "SELECT count(*) FROM profile_events WHERE batch=?1 AND phase=?2
                 AND block IN (SELECT block FROM quick_attempts WHERE batch_id=?1)",
                rusqlite::params![id, phase],
                |r| r.get::<_, usize>(0),
            )
            .unwrap()
        };
        let actual: (usize,usize,usize,usize)=db.query_row(
            "SELECT count(*), count(DISTINCT occupancy), count(DISTINCT block), count(t.attempt)
             FROM quick_attempts a JOIN winners w USING(attempt_id)
             LEFT JOIN permitted_tests t ON t.attempt=a.attempt_id WHERE a.batch_id=?",
            [&id], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))
        ).unwrap();
        assert_eq!(actual, (12, n, 3, 12));
        let mut grants = db
            .prepare(
                "SELECT json_extract(a.start,'$.selector') FROM profile_events g
             JOIN quick_attempts a ON a.attempt_id=g.attempt
             WHERE g.batch=? AND g.phase='start_granted' ORDER BY g.started,g.id",
            )
            .unwrap();
        let observed = grants
            .query_map([&id], |r| r.get::<_, String>(0))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        let expected = (0..12)
            .map(|i| format!("test_quick.py::test_{i:02}"))
            .collect::<Vec<_>>();
        assert_eq!(
            observed, expected,
            "grant order shared={mode} prefetch={prefetch}"
        );
        let deadline = Instant::now() + Duration::from_secs(10);
        while profile_count("result_durable_ack") != 12
            || (prefetch == "1" && profile_count("prefetch_handoff") == 0)
        {
            assert!(
                Instant::now() < deadline,
                "incomplete trace for shared={mode} prefetch={prefetch}, durable={}, buffered={}, handed off={}, discarded={}",
                profile_count("result_durable_ack"),
                profile_count("prefetch_buffered"),
                profile_count("prefetch_handoff"),
                profile_count("prefetch_discarded")
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(profile_count("prefetch_handoff") > 0, prefetch == "1");
        assert_eq!(profile_count("prefetch_buffered") > 0, prefetch == "1");
        // The gated first test forces a ready buffer before this slot is released.
        // Neither the arrival nor the handoff should rebuild the remaining batch.
        let builds: usize = db.query_row(
            "SELECT count(*) FROM profile_events WHERE batch=?1 AND phase='scheduler_plan_build'",
            [&id], |r|r.get(0),
        ).unwrap();
        assert_eq!(
            builds, 1,
            "unexpected rebuild for shared={mode} prefetch={prefetch}"
        );
        // These real SSH fixtures share one kernel; compare stamps only within its boot clock.
        let mut blocks=db.prepare("SELECT g.block,count(DISTINCT g.attempt)
            FROM profile_events g JOIN profile_timeline s ON s.attempt=g.attempt AND s.phase='test_started'
            JOIN profile_events ack ON ack.attempt=g.attempt AND ack.phase='result_durable_ack'
            JOIN winners w ON w.attempt_id=g.attempt AND w.batch_id=g.batch AND w.test_id=g.test
            JOIN quick_attempts a ON a.attempt_id=g.attempt
            WHERE g.phase='start_granted' AND g.batch=?
              AND g.block=s.block AND s.block=ack.block
              AND g.occupancy=s.occupancy AND s.occupancy=ack.occupancy AND g.domain=s.domain AND s.domain=ack.domain
              AND g.ended<=s.started AND s.ended<=ack.started GROUP BY g.block").unwrap();
        let members = blocks
            .query_map([&id], |r| r.get::<_, usize>(1))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        assert_eq!(
            members,
            [4, 4, 4],
            "permit, execution and durable winner by block"
        );
        assert_eq!(profile_count("start_granted"), 12);
        assert_eq!(profile_count("block_package"), 3);
        assert_eq!(profile_count("followup_sent"), if n == 1 { 2 } else { 0 });
        if n == 1 {
            let at = |phase: &str| {
                let mut query = db
                    .prepare(
                        "SELECT ended FROM profile_events WHERE batch=?1 AND phase=?2
                         AND block IN (SELECT block FROM quick_attempts WHERE batch_id=?1) ORDER BY ended",
                    )
                    .unwrap();
                query
                    .query_map(rusqlite::params![id, phase], |r| r.get::<_, u64>(0))
                    .unwrap()
                    .collect::<rusqlite::Result<Vec<_>>>()
                    .unwrap()
            };
            let permitted = at("start_granted");
            let handoffs = at("followup_sent");
            assert!(permitted[4] <= handoffs[0] && handoffs[0] < permitted[5]);
            assert!(permitted[8] <= handoffs[1] && handoffs[1] < permitted[9]);
        }
        let count_runner = |phase: &str| {
            db.query_row(
                "SELECT count(*) FROM profile_timeline p JOIN quick_attempts a ON a.attempt_id=p.attempt
                 WHERE a.batch_id=? AND p.phase=? AND p.started<=p.ended AND p.attempt IS NOT NULL",
                rusqlite::params![id,phase], |r| r.get::<_,usize>(0)
            ).unwrap()
        };
        assert_eq!(count_runner("test_started"), 12);
        for phase in [
            "workspace_materialized",
            "python_preparation_started",
            "python_start",
            "collect",
            "python_preparation_finished",
        ] {
            assert_eq!(count_runner(phase), n, "{phase}");
        }

        let snap: String = db
            .query_row(
                "SELECT snapshot FROM batches WHERE batch_id=?",
                [&id],
                |r| r.get(0),
            )
            .unwrap();
        let manifest: shardpacer::snapshot::Snapshot = serde_json::from_reader(
            fs::File::open(
                f.registration
                    .state
                    .as_ref()
                    .unwrap()
                    .join("code-cache/snapshots")
                    .join(&snap)
                    .join("manifest"),
            )
            .unwrap(),
        )
        .unwrap();
        manifest.check().unwrap();
        let raw = fs::read(repo.join("test_quick.py")).unwrap();
        let file = &manifest.manifest.files["test_quick.py"];
        assert_eq!(file.digest, shardpacer::domain::digest(&raw));
        assert_eq!(file.length, raw.len() as u64);
        eprintln!(
            "block_release_check shared={mode} prefetch={prefetch} sessions={n} blocks={} durable={} ram_handoffs={}",
            members.len(),
            profile_count("result_durable_ack"),
            profile_count("prefetch_handoff")
        );
    }
}

#[test]
fn confirmation_channel_is_reused_within_one_occupancy_only() {
    use crate::collection::await_value;
    use std::os::unix::fs::PermissionsExt;
    let mut f = Fixture::new(1);
    // Count channels opened by the ready queue and both transfer consumers.
    // The real agent verifies every ACK and performs the final cleanup.
    let wrapper = f.root.join("count-confirmations");
    let log = f.root.join("confirm-channels");
    let shim = r#"#!/bin/sh
set -e
IFS= read -r first || exit 0
case "$first" in
  *'"type":"confirm"'*|*'"type":"fetch"'*) printf '%s\n' "$first" >> 'COUNT' ;;
esac
case "$first" in
  *'"type":"confirm"'*)
    if mv 'DIR/drop-next-reply' 'DIR/armed' 2>/dev/null; then
        # The real agent processes both ACKs, but only its first reply arrives.
        { printf '%s\n' "$first"; IFS= read -r next; printf '%s\n' "$next"; } |
        'BINARY' "$@" | {
            IFS= read -r response
            printf '%s\n' "$response"
            IFS= read -r lost
            printf '%s\n' "$lost" > 'DIR/lost-reply'
        }
        exit
    fi ;;
esac
{ printf '%s\n' "$first"; cat; } | 'BINARY' "$@"
"#;
    let quote = |s: &str| s.replace('\'', "'\\''");
    fs::write(
        &wrapper,
        shim.replace("COUNT", &quote(log.to_str().unwrap()))
            .replace("DIR", &quote(f.root.to_str().unwrap()))
            .replace("BINARY", &quote(binary())),
    )
    .unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o700)).unwrap();
    f.registration.binary = wrapper.to_str().unwrap().into();
    f.add();
    let repo = f.root.join("confirmations");
    fs::create_dir(&repo).unwrap();
    fs::write(
        repo.join("test_group.py"),
        r#"import pytest
@pytest.fixture(scope="module")
def sequence():
    yield []
@pytest.mark.parametrize("i", range(6))
def test_item(i, sequence):
    assert i == len(sequence)
    sequence.append(i)
"#,
    )
    .unwrap();
    let python = crate::planning::python();
    let mut previous = None;
    for run in 0..3 {
        if run == 2 {
            fs::write(f.root.join("drop-next-reply"), b"").unwrap();
        }
        let batch = complete(&f, &repo, &python, &["--single-session"]);
        await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active=1", 0);
        let db = database(&f);
        let (stored, occupancy): (usize, String) = db.query_row(
            "SELECT count(*), json_extract(start,'$.occupancy_id') FROM attempts a JOIN winners w USING(attempt_id)
             WHERE a.batch_id=? GROUP BY json_extract(start,'$.occupancy_id')",
            [&batch], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!(stored, 6);
        let frames = fs::read_to_string(&log)
            .unwrap()
            .lines()
            .map(|x| serde_json::from_str::<Value>(x).unwrap())
            .collect::<Vec<_>>();
        if run == 0 {
            // Initially empty output objects may require up to two concurrent fetches.
            assert!((1..=3).contains(&frames.len()), "{frames:?}");
            assert!(frames.iter().any(|m| m["type"] == "fetch"));
        } else {
            if run == 1 {
                assert_eq!(frames.len(), 1);
            } else {
                let lost: Value =
                    serde_json::from_slice(&fs::read(f.root.join("lost-reply")).unwrap()).unwrap();
                assert_eq!(lost["type"], "confirmed");
                assert_eq!(lost["occupancy"], occupancy);
                assert_eq!(
                    frames.len(),
                    2,
                    "one fresh channel after the lost confirmation"
                );
            }
            assert!(
                frames
                    .iter()
                    .all(|m| m["type"] == "confirm" && m["occupancy"] == occupancy)
            );
            assert_ne!(previous.as_ref(), Some(&occupancy));
        }
        for frame in &frames {
            let key = if frame["type"] == "fetch" {
                &frame["key"]
            } else {
                &frame["ack"]
            };
            assert_eq!(key["batch_id"], batch);
        }
        previous = Some(occupancy);
        fs::write(&log, b"").unwrap();
    }
}

#[test]
fn lone_surrogates_keep_a_lossless_distinct_identity_across_batches() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    registered_python(&f, "ref", "9.2.0");
    fs::write(repo.join("test_values.py"), r#"import pytest
@pytest.mark.parametrize("v", [pytest.param("\ud800",id="first"),pytest.param("\ufffd",id="second"),pytest.param(b"\xed\xa0\x80",id="third")])
def test_values(v):
    assert isinstance(v, (str, bytes))
"#).unwrap();
    let batch = || rows(&f, &complete(&f, &repo, "ref", &["--single-session"]));
    let first = batch();
    let second = batch();
    assert_eq!(first.len(), 3);
    assert_eq!(first[0].2["v"]["kind"], "str_surrogatepass");
    assert_eq!(first[0].2["v"]["value"], "eda080");
    assert_eq!(first[1].2["v"]["kind"], "str");
    assert_eq!(first[2].2["v"]["kind"], "bytes");
    assert_eq!(
        first
            .iter()
            .map(|r| &r.1)
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        3
    );
    for (a, b) in first.iter().zip(second) {
        assert_eq!(a.1, b.1);
        assert_eq!(a.2, b.2);
    }
}

#[test]
fn relocated_venvs_ignore_launcher_and_install_receipts_but_detect_code_and_plugins() {
    let f = Fixture::new(1);
    f.add();
    let base = registered_python(&f, "ref", "9.2.0");
    let repo = f.root.join("sample");
    fs::create_dir(&repo).unwrap();
    fs::write(repo.join("test_ok.py"), "def test_ok(): pass\n").unwrap();
    let run = |env: &Path| {
        let batch = complete(&f, &repo, env.to_str().unwrap(), &[]);
        database(&f).query_row(
           "SELECT json_extract(p.program,'$.fingerprint.profile_sha256'),c.environment FROM prepared_batches p JOIN attempts a USING(batch_id)
            JOIN learning_context c ON c.attempt=a.attempt_id WHERE p.batch_id=?",[batch],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?))).unwrap()
    };
    let setup = |name: &str| {
        let venv = f.root.join(name);
        checked(
            Command::new("cp")
                .arg("-a")
                .arg(base.parent().unwrap().parent().unwrap())
                .arg(&venv)
                .output()
                .unwrap(),
        );
        let python = venv.join("bin/python");
        let site = PathBuf::from(
            checked(
                Command::new(&python)
                    .args([
                        "-c",
                        "import sysconfig;print(sysconfig.get_path('purelib'))",
                    ])
                    .output()
                    .unwrap(),
            )
            .trim(),
        );
        assert!(site.starts_with(&venv));
        let meta = site.join("probe-1.0.dist-info");
        fs::create_dir(&meta).unwrap();
        fs::write(
            meta.join("METADATA"),
            "Metadata-Version: 2.1\nName: probe\nVersion: 1.0\n",
        )
        .unwrap();
        fs::write(meta.join("INSTALLER"), name).unwrap();
        fs::write(venv.join("bin/probe"), format!("#!{}\n", python.display())).unwrap();
        fs::write(meta.join("RECORD"),format!("../../../bin/probe,sha256={name},42\nprobe-1.0.dist-info/INSTALLER,sha256={name},10\nprobe.py,sha256=same,10\n")).unwrap();
        fs::write(site.join("probe.py"), "VERSION=1\n").unwrap();
        (python, meta)
    };
    let (a, _) = setup("first");
    let (b, meta) = setup("second");
    let first = run(&a);
    let moved = run(&b);
    assert_ne!(
        first.0, moved.0,
        "full execution fingerprints must retain installation evidence"
    );
    assert_eq!(first.1, moved.1);
    assert_eq!(
        database(&f)
            .query_row("SELECT samples FROM learning_latest", [], |r| r
                .get::<_, usize>(0))
            .unwrap(),
        2
    );
    fs::write(meta.parent().unwrap().join("probe.py"), "VERSION=2\n").unwrap();
    fs::write(meta.join("RECORD"), "probe.py,sha256=changed,10\n").unwrap();
    let changed = run(&b);
    assert_ne!(moved.1, changed.1);
    fs::write(meta.join("entry_points.txt"), "[pytest11]\nprobe = probe\n").unwrap();
    let plugin = run(&b);
    assert_ne!(changed.1, plugin.1);
    assert_eq!(first, run(&a));
}

fn artifact_map_session(n: usize) {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("long-parameters");
    fs::create_dir(&repo).unwrap();
    let python =
        std::env::var("SHARDPACER_TEST_PYTEST").unwrap_or_else(|_| "/usr/bin/python3".into());
    fs::write(
        repo.join("test_paths.py"),
        r#"import os, json, pytest
from pathlib import Path
N = NUMBER
@pytest.fixture(scope="session")
def paths():
    p = Path(os.environ["SHARDPACER_ARTIFACT_MAP_FILE"])
    assert "SHARDPACER_ARTIFACT_MAP" not in os.environ
    assert p.stat().st_mode & 0o777 == 0o400
    if N == 1000:
        assert p.stat().st_size > 131072
    with pytest.raises(OSError):
        p.open("wb")
    data = json.loads(p.read_bytes())
    assert len(set(data.values())) == len(data) == N
    return data
@pytest.mark.parametrize("i", range(N), ids=lambda i: str(i)+"x"*148)
def test_paths(i, request, paths):
    d = Path(os.environ["SHARDPACER_ARTIFACTS"])
    assert str(d) == paths[request.node.nodeid] == f"/run/shardpacer/member-{i}"
    assert not (d/"proof").exists()
    (d/"proof").write_text(str(i))
"#
        .replace("NUMBER", &n.to_string()),
    )
    .unwrap();
    let id = complete(&f, &repo, &python, &["--single-session"]);
    let db = database(&f);
    let observed: (usize,usize,usize)=db.query_row("SELECT count(*), count(DISTINCT a.test_id), count(DISTINCT json_extract(a.start,'$.occupancy_id')) FROM attempts a JOIN winners w USING(attempt_id) JOIN results r USING(attempt_id) WHERE a.batch_id=? AND json_extract(r.delivery,'$.outcome')='passed'",[id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap();
    assert_eq!(observed, (n, n, 1));
    crate::collection::await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
}

#[test]
fn private_artifact_paths_for_long_parameters() {
    artifact_map_session(4);
}

#[test]
#[ignore = "AK-138 full 1000-member pytest session, run explicitly for changes to large invocations"]
fn thousand_private_artifact_paths_for_long_parameters() {
    artifact_map_session(1000);
}
fn link_hook(root: &Path) {
    let bin = Path::new(binary()).parent().unwrap();
    let library = [
        "deps/libshardpacer_pytest.so",
        "libshardpacer_pytest.so",
        "../lib/shardpacer/_shardpacer_pytest.so",
    ]
    .into_iter()
    .map(|name| bin.join(name))
    .find(|p| p.is_file())
    .unwrap();
    std::os::unix::fs::symlink(library, root.join("_shardpacer_pytest.so")).unwrap();
}

#[test]
fn artifact_mapping_rejects_missing_swapped_duplicate_or_truncated_destinations_before_start() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    link_hook(root);
    let python =
        std::env::var("SHARDPACER_TEST_PYTEST").unwrap_or_else(|_| "/usr/bin/python3".into());
    fs::write(root.join("test_map.py"), "from pathlib import Path\ndef test_a(): Path('ran').touch()\ndef test_b(): Path('ran').touch()\n").unwrap();
    let a = "test_map.py::test_a";
    let b = "test_map.py::test_b";
    let one = "/run/shardpacer/member-0";
    let two = "/run/shardpacer/member-1";
    fs::write(
        root.join("expected"),
        serde_json::json!({
            (a):{"logical_path":a,"parameters":{},"artifact_dir":one},
            (b):{"logical_path":b,"parameters":{},"artifact_dir":two}
        })
        .to_string(),
    )
    .unwrap();
    fs::write(root.join("events"), "").unwrap();
    let valid = serde_json::json!({(a):one,(b):two}).to_string();
    for data in [
        None,
        Some("{".into()),
        Some(serde_json::json!({(a):one}).to_string()),
        Some(serde_json::json!({(a):two,(b):one}).to_string()),
        Some(serde_json::json!({(a):one,(b):one}).to_string()),
        Some(format!(r#"{{"{a}":"{two}","{a}":"{one}","{b}":"{two}"}}"#)),
        Some(valid.clone()),
    ] {
        let mut cmd = Command::new(&python);
        if let Some(raw) = &data {
            fs::write(root.join("map"), raw).unwrap();
            cmd.env("SHARDPACER_ARTIFACT_MAP_FILE", root.join("map"));
        }
        let output = cmd
            .current_dir(root)
            .env("SHARDPACER_EVENT_FILE", root.join("events"))
            .env("SHARDPACER_EXPECT_TESTS", root.join("expected"))
            .env("PYTEST_DISABLE_PLUGIN_AUTOLOAD", "1")
            .args([
                "-B",
                "-m",
                "pytest",
                "-p",
                "_shardpacer_pytest",
                "-q",
                "test_map.py",
            ])
            .output()
            .unwrap();
        let ok = data.as_ref() == Some(&valid);
        assert_eq!(
            output.status.success(),
            ok,
            "{data:?}: {} {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(root.join("ran").exists(), ok);
    }
}

#[test]
fn pytest_compatibility_binds_environment_and_one_seed_across_processes() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    registered_python(&f, "ref", "9.2.0");
    fs::write(
        repo.join("test_context.py"),
        r#"import os, pytest, shutil, subprocess, sys
from pathlib import Path
seed = int(os.environ["PYTHONHASHSEED"])
assert 0 < seed < 2**32
assert Path(os.environ["VIRTUAL_ENV"]) == Path(sys.prefix)
assert Path(shutil.which("python")).parent == Path(sys.prefix) / "bin"
assert Path('/etc/resolv.conf').read_bytes()
assert not Path('/run/systemd/private').exists()
assert not Path('/run/systemd/resolve/io.systemd.Resolve').exists()

@pytest.mark.parametrize('word', ['one', 'two'], ids=lambda word: str(hash(word)))
def test_seed(word):
    output = subprocess.check_output(['python','-c',
        'import sys; print(sys.prefix); print(hash(sys.argv[1]))', word], text=True)
    assert output.splitlines() == [sys.prefix, str(hash(word))]
"#,
    )
    .unwrap();
    let id = complete(&f, &repo, "ref", &["--no-retry"]);
    let db = database(&f);
    let seed: u32 = db.query_row("SELECT json_extract(program,'$.fingerprint.hash_seed') FROM prepared_batches WHERE batch_id=?", [&id],|r|r.get(0)).unwrap();
    assert_ne!(seed, 0);
    let results = rows(&f, &id);
    assert_eq!(results.len(), 2);
    for (_, _, _, report) in results {
        assert_eq!(report["environment"]["hash_seed"], seed);
        assert_eq!(report["outcome"], "passed");
    }
    assert_eq!(db.query_row("SELECT count(DISTINCT json_extract(start,'$.occupancy_id')) FROM attempts WHERE batch_id=?", [&id], |r|r.get::<_,usize>(0)).unwrap(),2);
}

#[test]
fn pytest_compatibility_keeps_complete_reports_despite_bad_timing_in_a_group() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    registered_python(&f, "min", "9.0.0");
    fs::write(
        repo.join("conftest.py"),
        r#"import pytest
@pytest.hookimpl(wrapper=True)
def pytest_runtest_makereport(item,call):
    report = yield
    if call.when == 'call':
        if item.name == 'test_negative': report.duration = -7.0
        if item.name == 'test_nan': report.duration = float('nan')
        if item.name == 'test_overflow': report.duration = 1e30
    return report
"#,
    )
    .unwrap();
    fs::write(
        repo.join("test_timing.py"),
        r#"import sys, types, time
def test_negative(): pass
def test_nan(): pass
def test_overflow(): pass
def test_module(monkeypatch):
    proxy = types.ModuleType('time')
    proxy.__dict__.update(vars(time))
    del proxy.monotonic_ns
    monkeypatch.setitem(sys.modules, 'time', proxy)
def test_last(): pass
"#,
    )
    .unwrap();
    let id = complete(&f, &repo, "min", &["--single-session", "--no-retry"]);
    let db = database(&f);
    let mut statement=db.prepare("SELECT b.selector,json_extract(r.delivery,'$.outcome'),json_extract(r.delivery,'$.runtime.quality') FROM winners w JOIN results r USING(attempt_id) JOIN batch_identities b USING(batch_id,test_id) WHERE w.batch_id=?").unwrap();
    let reports = statement
        .query_map([&id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })
        .unwrap()
        .collect::<rusqlite::Result<Vec<_>>>()
        .unwrap();
    assert_eq!(reports.len(), 5);
    for (selector, outcome, quality) in reports {
        assert_eq!(outcome, "passed");
        let valid = selector.ends_with("test_last") || selector.ends_with("test_module");
        assert_eq!(
            quality,
            if valid {
                "measured"
            } else {
                "incomplete/censored"
            },
            "{selector}"
        );
    }
    assert_eq!(
        db.query_row("SELECT count(*) FROM learning_latest", [], |r| r
            .get::<_, usize>(0))
            .unwrap(),
        2
    );
}

mod compatibility;
mod selection;

#[test]
fn rerun_failed_identifies_a_changed_pytest_profile_without_creating_a_batch() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    fs::write(repo.join("test_one.py"), "def test_fail(): assert False\n").unwrap();
    let original = registered_python(&f, "ref", "9.2.0");
    let other = registered_python(&f, "min", "9.0.0");
    let id = checked(
        command(&f, &repo, "ref", &["batch", "submit"])
            .arg("--all")
            .output()
            .unwrap(),
    )
    .trim()
    .to_owned();
    let cli = |args: &[&str]| {
        Command::new(binary())
            .arg("--server")
            .arg(&f.socket)
            .args(args)
            .output()
            .unwrap()
    };
    assert_eq!(cli(&["batch", "wait", &id]).status.code(), Some(1));
    let before = checked(cli(&["--json", "batch", "results", &id]));
    let link = f
        .registration
        .state
        .as_ref()
        .unwrap()
        .join("environments/ref");
    let point_to = |interpreter: &Path| {
        fs::remove_file(&link).unwrap();
        std::os::unix::fs::symlink(interpreter, &link).unwrap();
    };
    point_to(&other);
    let options = [
        "--json",
        "batch",
        "rerun-failed",
        &id,
        "--repo",
        repo.to_str().unwrap(),
        "--submit",
        "--request-id",
        "profile-change",
    ];
    let refused = cli(&options);
    assert_eq!(refused.status.code(), Some(2), "{refused:?}");
    let reply: Value = serde_json::from_slice(&refused.stdout).unwrap();
    let reason = reply["message"].as_str().unwrap();
    assert!(reason.contains("rerun environment changed"), "{reason}");
    assert!(reason.contains("batch submit"), "{reason}");
    assert!(!reason.contains("snapshot") && !reason.contains(repo.to_str().unwrap()));
    assert_eq!(checked(cli(&["--json", "batch", "results", &id])), before);
    let count = || {
        database(&f)
            .query_row("SELECT count(*) FROM batches", [], |row| {
                row.get::<_, usize>(0)
            })
            .unwrap()
    };
    assert_eq!(count(), 1);
    point_to(&original);
    let accepted: Value = serde_json::from_str(&checked(cli(&options))).unwrap();
    let next = accepted["batch_id"].as_str().unwrap();
    assert_ne!(id, next);
    assert_eq!(cli(&["batch", "wait", next]).status.code(), Some(1));
    assert_eq!(count(), 2);
}
