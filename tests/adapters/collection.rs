use crate::{Fixture, binary};
use rusqlite::Connection;
use serde_json::Value;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

pub(crate) fn repository_git(repo: &Path, args: &[&str]) -> String {
    checked(
        Command::new("git")
            .arg("-C")
            .arg(repo)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .args([
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=fixture@example.invalid",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .output()
            .unwrap(),
    )
    .trim()
    .to_owned()
}

pub(crate) fn command(f: &Fixture, repo: &Path, env: &str, action: &[&str]) -> Command {
    let mut c = Command::new(binary());
    c.arg("--server")
        .arg(&f.socket)
        .args(action)
        .arg("--repo")
        .arg(repo)
        .args(["--snapshot", "WORKTREE", "--env", env])
        .stdin(Stdio::null());
    c
}
pub(crate) fn checked(result: Output) -> String {
    assert!(
        result.status.success(),
        "{}: {}",
        result.status,
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8(result.stdout).unwrap()
}
pub(crate) fn database(f: &Fixture) -> Connection {
    Connection::open(f.root.join("controller/shardpacer.sqlite3")).unwrap()
}
pub(crate) fn await_value(f: &Fixture, sql: &str, expected: i64) {
    let until = Instant::now() + Duration::from_secs(30);
    let db = database(f);
    loop {
        let v: i64 = db.query_row(sql, [], |r| r.get(0)).unwrap();
        if v == expected {
            return;
        }
        assert!(
            Instant::now() < until,
            "{sql} yielded {v}; {}",
            std::fs::read_to_string(f.root.join("controller/service.log")).unwrap()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}
#[test]
fn cli_collects_parameters_subtests_and_preserves_a_shared_fixture() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("ordinary");
    std::fs::create_dir(&repo).unwrap();
    let source = r#"import os, pytest
@pytest.fixture(scope="session")
def shared():
    return []
@pytest.mark.parametrize("value", [pytest.param(23, id="a space")])
def test_one(value,shared):
    assert value == 23
    print("first-output")
    shared.append(os.getpid())
def test_two(subtests,shared):
    with subtests.test("session"):
        assert shared == [os.getpid()]
    with subtests.test("different"):
        assert False
"#;
    std::fs::write(repo.join("test_values.py"), source).unwrap();
    let env = &crate::common::pytest_python();
    let direct = Command::new(env)
        .args(["-m", "pytest", "--collect-only", "-q"])
        .current_dir(&repo)
        .output()
        .unwrap();
    let direct_ids: Vec<_> = checked(direct)
        .lines()
        .filter(|l| l.starts_with("test_values.py::"))
        .map(str::to_owned)
        .collect();
    let listed = checked(command(&f, &repo, env, &["test", "list"]).output().unwrap());
    assert_eq!(listed.lines().collect::<Vec<_>>(), direct_ids);
    let direct = Command::new(env)
        .args(["-m", "pytest", "-q"])
        .current_dir(&repo)
        .output()
        .unwrap();
    assert_eq!(direct.status.code(), Some(1));
    let submit = checked(
        command(&f, &repo, env, &["batch", "submit"])
            .args(["--all", "--single-session", "--request-id", "again"])
            .output()
            .unwrap(),
    );
    assert!(submit.trim().starts_with("b-"));
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active=0", 1);
    let db = database(&f);
    let mut query = db
        .prepare(
            "SELECT a.start, r.delivery
             FROM attempts a JOIN results r ON r.attempt_id = a.attempt_id
             WHERE a.batch_id = ?",
        )
        .unwrap();
    // A group runs in collection order, but each result commits when its own bytes arrive.
    let mut reports = std::collections::BTreeMap::new();
    let mut rows = query.query([submit.trim()]).unwrap();
    while let Some(row) = rows.next().unwrap() {
        let grant: String = row.get(0).unwrap();
        let delivery: String = row.get(1).unwrap();
        let start: shardpacer::domain::Start = serde_json::from_str(&grant).unwrap();
        let result: shardpacer::domain::Finish = serde_json::from_str(&delivery).unwrap();
        assert_eq!(result.key, start.key);
        let selector = start.selector.expect("granted pytest selector");
        let report = result.adapter_report.expect("pytest report");
        assert_eq!(report["nodeid"], selector);
        assert!(reports.insert(selector, report).is_none());
    }
    assert_eq!(reports.len(), 2, "{reports:?}");
    let first = &reports[&direct_ids[0]];
    let second = &reports[&direct_ids[1]];
    assert_eq!(first["outcome"], "passed");
    assert_eq!(second["outcome"], "failed");
    let reports = second["reports"].as_array().unwrap();
    let subs: Vec<_> = reports
        .iter()
        .filter(|r| r.get("subtest").is_some())
        .map(|r| r["outcome"].as_str().unwrap())
        .collect();
    assert_eq!(subs, ["passed", "failed"]);
    let re = checked(
        command(&f, &repo, env, &["batch", "submit"])
            .args(["--all", "--single-session", "--request-id", "again"])
            .output()
            .unwrap(),
    );
    assert_eq!(re, submit);
    std::fs::write(
        repo.join("test_broken.py"),
        "raise RuntimeError('broken collection')",
    )
    .unwrap();
    let failed = command(&f, &repo, env, &["--json", "batch", "submit"])
        .arg("--all")
        .output()
        .unwrap();
    assert_eq!(failed.status.code(), Some(2));
    let error: Value = serde_json::from_slice(&failed.stdout).unwrap();
    assert_eq!(error["type"], "collection_failed");
    assert!(
        error["diagnosis"]
            .as_str()
            .unwrap()
            .contains("broken collection")
    );
    assert_eq!(
        db.query_row("SELECT count(*) FROM batches", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
}
pub(crate) fn next(listener: &TcpListener, expected: &str) -> TcpStream {
    let until = Instant::now() + Duration::from_secs(30);
    let mut conn = loop {
        match listener.accept() {
            Ok((s, _)) => break s,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < until => {
                std::thread::sleep(Duration::from_millis(10))
            }
            Err(e) => panic!("waiting for {expected}: {e}"),
        }
    };
    conn.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut line = String::new();
    BufReader::new(&mut conn).read_line(&mut line).unwrap();
    assert_eq!(line.trim_end(), expected);
    conn
}
#[test]
fn inquiry_priority_selects_the_next_free_slot_and_list_uses_residual_capacity() {
    for priority in ["100", "0"] {
        let f = Fixture::new(1);
        f.add();
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        server.set_nonblocking(true).unwrap();
        let port = server.local_addr().unwrap().port();
        let setup = format!(
            "import socket\ndef tick(label):\n    with socket.create_connection(('127.0.0.1', {port}),timeout=25) as s:\n        s.sendall((label+'\\n').encode()); assert s.recv(1)==b'1'\n"
        );
        let a = f.root.join("a");
        let b = f.root.join("b");
        let l = f.root.join("l");
        for (dir, name, tests) in [
            (
                &a,
                "a",
                "def test_a(): tick('a1')\ndef test_b(): tick('a2')",
            ),
            (&b, "b", "def test_c(): tick('b1')"),
            (&l, "l", "def test_only_listed(): pass"),
        ] {
            std::fs::create_dir(dir).unwrap();
            std::fs::write(dir.join("test_normal.py"), format!("{setup}\n{tests}\n")).unwrap();
            std::fs::write(dir.join("conftest.py"),format!("{setup}\ndef pytest_collection_finish(session):\n    if session.config.option.collectonly: tick('collect-{name}')\n")).unwrap();
        }
        let start = |dir: &Path, action: &[&str], extra: &[&str]| {
            command(&f, dir, &crate::common::pytest_python(), action)
                .args(extra)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap()
        };
        let batch_a = start(&a, &["batch", "submit"], &["--all"]);
        next(&server, "collect-a").write_all(b"1").unwrap();
        let first = checked(batch_a.wait_with_output().unwrap());
        assert!(first.trim().starts_with("b-"));
        let mut running = next(&server, "a1");
        let list = start(&l, &["test", "list"], &[]);
        let submit = start(&b, &["batch", "submit"], &["--all", "--priority", priority]);
        await_value(&f, "SELECT count(*) FROM collection_queue", 2);
        running.write_all(b"1").unwrap();
        let sequence = if priority == "100" {
            ["collect-b", "b1", "a2", "collect-l"]
        } else {
            ["a2", "collect-b", "b1", "collect-l"]
        };
        for event in sequence {
            next(&server, event).write_all(b"1").unwrap();
        }
        assert!(checked(submit.wait_with_output().unwrap()).starts_with("b-"));
        assert_eq!(
            checked(list.wait_with_output().unwrap()).trim_end(),
            "test_normal.py::test_only_listed"
        );
    }
}

#[test]
fn short_tests_start_cold_then_share_a_session_with_individual_grants() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("plain");
    std::fs::create_dir(&repo).unwrap();
    std::fs::write(
        repo.join("pytest.ini"),
        "[pytest]\naddopts=--disable-plugin-autoload\n",
    )
    .unwrap();
    std::fs::write(
        repo.join("test_quick.py"),
        "def test_a(): pass\ndef test_b(): assert True\n",
    )
    .unwrap();
    fn submit(f: &Fixture, repo: &Path) {
        checked(
            command(
                f,
                repo,
                &crate::common::pytest_python(),
                &["batch", "submit"],
            )
            .arg("--all")
            .output()
            .unwrap(),
        );
    }
    submit(&f, &repo);
    await_value(&f, "SELECT count(*) FROM results", 2);
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    await_value(&f, "SELECT count(DISTINCT leader) FROM runner_parts", 2);
    assert_eq!(
        database(&f)
            .query_row("SELECT count(*) FROM optional_sessions", [], |row| row
                .get::<_, usize>(0))
            .unwrap(),
        0
    );
    submit(&f, &repo);
    await_value(&f, "SELECT count(*) FROM results", 4);
    let db = database(&f);
    assert_eq!(
        db.query_row("SELECT count(*) FROM optional_sessions", [], |r| r
            .get::<_, usize>(0))
            .unwrap(),
        1
    );
    assert_eq!(
        db.query_row("SELECT count(DISTINCT leader) FROM runner_parts", [], |r| r
            .get::<_, usize>(0))
            .unwrap(),
        3
    );
    // Only the two members of the optional session need a boundary journal.
    assert_eq!(db.query_row("SELECT count(*) FROM permitted_tests p JOIN runner_parts r ON r.attempt=p.attempt JOIN optional_sessions o USING(batch_id,unit_no)",[],|r|r.get::<_,usize>(0)).unwrap(),2);
    std::fs::write(
        repo.join("conftest.py"),
        "import pytest\n@pytest.fixture(autouse=True)\ndef clean_slate(): yield\n",
    )
    .unwrap();
    submit(&f, &repo);
    await_value(&f, "SELECT count(*) FROM results", 6);
    assert_eq!(
        db.query_row("SELECT count(DISTINCT leader) FROM runner_parts", [], |r| r
            .get::<_, usize>(0))
            .unwrap(),
        4
    );
}

#[test]
fn discovery_and_execution_select_the_runner_with_the_named_interpreter() {
    use shardpacer::protocol::{Reply, Request};
    let f = Fixture::new(1);
    f.add();
    let mut reg = f.registration.clone();
    reg.host = "second".to_owned().try_into().unwrap();
    let runner = f.root.join("second");
    reg.state = Some(runner.clone());
    std::fs::create_dir_all(runner.join("environments")).unwrap();
    std::os::unix::fs::symlink(
        crate::planning::python(),
        runner.join("environments/analysis"),
    )
    .unwrap();
    assert!(matches!(f.call(&Request::RunnerAdd(reg)),Reply::Runner(s) if s.status=="ready"));
    let repo = f.root.join("named");
    std::fs::create_dir(&repo).unwrap();
    std::fs::write(
        repo.join("test_selection.py"),
        "def test_selected(): pass\n",
    )
    .unwrap();
    let batch = checked(
        command(&f, &repo, "analysis", &["batch", "submit"])
            .arg("--all")
            .output()
            .unwrap(),
    );
    crate::planning::cli(&f, &["batch", "wait", batch.trim()]);
    let rows = database(&f)
        .query_row(
            "SELECT count(*),min(json_extract(start,'$.host_id')) FROM attempts WHERE batch_id=?",
            [batch.trim()],
            |r| Ok((r.get::<_, usize>(0)?, r.get::<_, String>(1)?)),
        )
        .unwrap();
    assert_eq!(rows, (1, "second".to_owned()));
}

/// A single-case batch must agree across both summaries and the attempt ledger.
pub(super) fn check_single_outcome(f: &Fixture, batch: &str, expected: &str) {
    for (command, key) in [
        ("tests", "status"),
        ("results", "outcome"),
        ("attempts", "outcome"),
    ] {
        let reply = Command::new(binary())
            .arg("--server")
            .arg(&f.socket)
            .args(["--json", "batch", command, batch.trim()])
            .output()
            .unwrap();
        let data: Value = serde_json::from_str(&checked(reply)).unwrap();
        assert_eq!(data[command].as_array().unwrap().len(), 1);
        assert_eq!(data[command][0][key], expected, "{command}: {data}");
        if command != "attempts" {
            assert_eq!(data["totals"][expected], 1, "{command}: {data}");
            assert_eq!(data["totals"]["passed"], u8::from(expected == "passed"));
        }
    }
}
