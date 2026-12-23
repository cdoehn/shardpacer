//! Compare discovery, per-test outcomes and recovery with native pytest.
use super::*;
use std::collections::BTreeMap;

fn query(f: &Fixture, id: &str, which: &str, expected: &Value) -> BTreeMap<String, Value> {
    let out = checked(
        Command::new(binary())
            .arg("--server")
            .arg(&f.socket)
            .args(["--json", "batch", which, id])
            .output()
            .unwrap(),
    );
    let body = serde_json::from_str::<Value>(&out).unwrap();
    assert_eq!(&body["totals"], expected, "{which}");
    body[which]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["selector"].as_str().unwrap().to_owned(), r.clone()))
        .collect()
}

#[test]
fn shard_uses_the_collected_configuration_instead_of_the_closest_ini() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("workspace");
    fs::create_dir_all(repo.join("nested")).unwrap();
    fs::write(
        repo.join("pytest.ini"),
        "[pytest]\naddopts=--maxfail=4 --strict-markers\nmarkers=regular: registered at the root\n",
    )
    .unwrap();
    fs::write(
        repo.join("nested/pytest.ini"),
        "[pytest]\naddopts=--maxfail=1 --strict-markers\n",
    )
    .unwrap();
    fs::write(
        repo.join("nested/test_case.py"),
        r#"from pathlib import Path
import pytest
@pytest.mark.regular
def test_bound(pytestconfig):
    assert pytestconfig.getoption('maxfail') == 4
    assert pytestconfig.inipath == Path.cwd() / 'pytest.ini'
    assert pytestconfig.rootpath == Path.cwd()
"#,
    )
    .unwrap();
    fs::write(repo.join("test_other.py"), "def test_another(): pass\n").unwrap();
    for (name, version) in [("min", "9.0.0"), ("ref", "9.2.0")] {
        let interpreter = registered_python(&f, name, version);
        let direct = checked(
            Command::new(interpreter)
                .current_dir(&repo)
                .args(["-m", "pytest", "-q", "-p", "no:cacheprovider"])
                .output()
                .unwrap(),
        );
        assert!(direct.contains("2 passed"), "{direct}");
        let id = complete(&f, &repo, name, &[]);
        let tests = rows(&f, &id);
        assert_eq!(tests.len(), 2);
        assert_eq!(tests[0].0, "nested/test_case.py::test_bound");
        for (_, _, _, report) in tests {
            assert_eq!(report["outcome"], "passed");
            assert_eq!(
                report["environment"]["configuration"],
                serde_json::json!({"root":".","file":"pytest.ini"})
            );
        }
    }
}

#[test]
fn public_results_distinguish_skip_xfail_and_xpass() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("outcomes");
    fs::create_dir(&repo).unwrap();
    fs::write(
        repo.join("test_flags.py"),
        r#"import pytest
def test_passed(): pass
def test_skipped(): pytest.skip('no optional data')
@pytest.mark.xfail(reason='not implemented')
def test_xfail(): assert False
@pytest.mark.xfail(reason='fixed now')
def test_xpass(): pass
"#,
    )
    .unwrap();
    let expected =
        serde_json::json!({"passed":1,"skipped":1,"xfail":1,"xpass":1,"xpass_strict":0,"failed":0});
    for (name, version) in [("min", "9.0.0"), ("ref", "9.2.0")] {
        let interpreter = registered_python(&f, name, version);
        let direct = checked(
            Command::new(interpreter)
                .current_dir(&repo)
                .args(["-m", "pytest", "-q", "-p", "no:cacheprovider"])
                .output()
                .unwrap(),
        );
        for label in ["1 passed", "1 skipped", "1 xfailed", "1 xpassed"] {
            assert!(direct.contains(label), "{direct}");
        }
        let id = complete(&f, &repo, name, &["--single-session"]);
        let states = query(&f, &id, "tests", &expected);
        let results = query(&f, &id, "results", &expected);
        assert_eq!((states.len(), results.len()), (4, 4));
        for (status, reason) in [
            ("passed", None),
            ("skipped", Some("no optional data")),
            ("xfail", Some("not implemented")),
            ("xpass", Some("fixed now")),
        ] {
            let selector = format!("test_flags.py::test_{status}");
            for (row, key) in [
                (&states[&selector], "status"),
                (&results[&selector], "outcome"),
            ] {
                assert_eq!(row[key], status, "{row}");
                if let Some(reason) = reason {
                    assert!(row["reason"].as_str().unwrap().contains(reason), "{row}");
                }
            }
        }
    }
}

#[test]
fn no_ini_remains_unconfigured_across_shards_and_supported_pytest_versions() {
    let f = Fixture::new(1);
    f.add();
    for (name, version) in [("min", "9.0.0"), ("ref", "9.2.0")] {
        let interpreter = registered_python(&f, name, version);
        let repo = f.root.join(format!("checkout-{name}"));
        fs::create_dir_all(repo.join("nested")).unwrap();
        fs::write(
            repo.join("nested/pytest.ini"),
            "[pytest]\naddopts=--maxfail=1\n",
        )
        .unwrap();
        fs::write(
            repo.join("nested/test_example.py"),
            r#"from pathlib import Path
def test_bound(pytestconfig):
    assert pytestconfig.rootpath == Path.cwd()
    assert pytestconfig.inipath is None
    assert not pytestconfig.getoption('maxfail')
"#,
        )
        .unwrap();
        fs::write(repo.join("test_other.py"), "def test_another(): pass\n").unwrap();
        let direct = checked(
            Command::new(interpreter)
                .current_dir(&repo)
                .args(["-m", "pytest", "-q", "-p", "no:cacheprovider"])
                .output()
                .unwrap(),
        );
        assert!(direct.contains("2 passed"), "{direct}");
        let id = complete(&f, &repo, name, &[]);
        let tests = rows(&f, &id);
        assert_eq!(tests.len(), 2);
        assert_eq!(tests[0].0, "nested/test_example.py::test_bound");
        for (_, _, _, report) in tests {
            assert_eq!(report["outcome"], "passed");
            assert_eq!(
                report["environment"]["configuration"],
                serde_json::json!({"root":".","file":null})
            );
            assert_eq!(report["environment"]["maxfail"], 0);
        }
    }
}

#[test]
fn configuration_outside_snapshot_fails_before_acceptance() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("outside");
    fs::create_dir(&repo).unwrap();
    fs::write(
        repo.join("test_example.py"),
        "def test_must_not_start(): assert False\n",
    )
    .unwrap();
    fs::write(
        repo.join("conftest.py"),
        r#"from pathlib import Path
def pytest_configure(config):
    other = Path('/tmp/unbound.ini')
    other.write_text('[pytest]\n')
    config._inipath = other
"#,
    )
    .unwrap();
    let result = command(
        &f,
        &repo,
        "/usr/bin/python3",
        &["--json", "batch", "submit"],
    )
    .arg("--all")
    .output()
    .unwrap();
    assert_eq!(result.status.code(), Some(2), "{result:?}");
    let reason: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(reason["type"], "collection_failed");
    assert!(
        reason["diagnosis"]
            .as_str()
            .unwrap()
            .contains("outside snapshot"),
        "{reason}"
    );
    assert_eq!(
        database(&f)
            .query_row("SELECT count(*) FROM attempts", [], |row| row
                .get::<_, usize>(0))
            .unwrap(),
        0
    );
}

#[test]
fn strict_xpass_phase_errors_and_learning_survive_controller_restart() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("restart");
    fs::create_dir(&repo).unwrap();
    fs::write(
        repo.join("test_native.py"),
        r#"import pytest
def test_good(): pass
def test_skipped(): pytest.skip('no optional data')
@pytest.mark.xfail(reason='pending')
def test_xfail(): assert False
@pytest.mark.xfail(strict=True, reason='resolved')
def test_strict(): pass
@pytest.fixture
def broken(): raise RuntimeError('setup failed')
def test_setup(broken): pass
@pytest.fixture
def cleanup():
    yield
    raise RuntimeError('cleanup failed')
def test_teardown(cleanup): pass
def test_call(): assert False
"#,
    )
    .unwrap();
    let id = checked(
        command(&f, &repo, "/usr/bin/python3", &["batch", "submit"])
            .arg("--all")
            .output()
            .unwrap(),
    )
    .trim()
    .to_owned();
    let wait = || {
        Command::new(binary())
            .arg("--server")
            .arg(&f.socket)
            .args(["batch", "wait", &id])
            .output()
            .unwrap()
            .status
            .code()
    };
    assert_eq!(wait(), Some(1));
    let expected =
        serde_json::json!({"passed":1,"skipped":1,"xfail":1,"xpass":0,"xpass_strict":1,"failed":3});
    let before = query(&f, &id, "results", &expected);
    assert_eq!(before.len(), 7);
    let status = query(&f, &id, "tests", &expected);
    for (selector, outcome) in [
        ("good", "passed"),
        ("skipped", "skipped"),
        ("xfail", "xfail"),
        ("strict", "xpass_strict"),
        ("setup", "failed"),
        ("teardown", "failed"),
        ("call", "failed"),
    ] {
        let name = format!("test_native.py::test_{selector}");
        assert_eq!(before[&name]["outcome"], outcome);
        assert_eq!(status[&name]["status"], outcome);
    }
    assert!(
        before["test_native.py::test_strict"]["reason"]
            .as_str()
            .unwrap()
            .contains("resolved")
    );
    for (test, detail) in [
        ("setup", "setup failed"),
        ("call", "assert False"),
        ("teardown", "cleanup failed"),
    ] {
        let name = format!("test_native.py::test_{test}");
        assert_eq!(before[&name]["reason"], status[&name]["reason"]);
        assert!(
            before[&name]["reason"].as_str().unwrap().contains(detail),
            "{name} {:?}",
            before[&name]["reason"]
        );
    }
    let samples = || {
        let db = database(&f);
        let mut stmt=db.prepare("SELECT k.nodeid,l.samples FROM learning_latest l JOIN runtime_keys k ON k.runtime_key=l.test ORDER BY 1").unwrap();
        stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, u64>(1)?))
        })
        .unwrap()
        .collect::<rusqlite::Result<Vec<_>>>()
        .unwrap()
    };
    assert_eq!(samples(), [("test_native.py::test_good".to_owned(), 1)]);
    f.stop_controller();
    assert_eq!(
        database(&f)
            .execute("DELETE FROM batch_terminal WHERE batch_id=?", [&id])
            .unwrap(),
        1
    );
    f.start_controller();
    assert_eq!(wait(), Some(1));
    assert_eq!(query(&f, &id, "results", &expected), before);
    assert_eq!(query(&f, &id, "tests", &expected), status);
    assert_eq!(samples(), [("test_native.py::test_good".to_owned(), 1)]);
}
