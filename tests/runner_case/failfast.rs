use super::{
    Fixture, binary,
    collection::{await_value, checked, command, database},
};
use serde_json::Value;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
fn submit(f: &Fixture, repo: &Path, args: &[&str]) -> String {
    checked(
        command(
            f,
            repo,
            &std::env::var("SHARDPACER_TEST_PYTEST").unwrap_or_else(|_| "/usr/bin/python3".into()),
            &["batch", "submit"],
        )
        .arg("--all")
        .args(args)
        .output()
        .unwrap(),
    )
    .trim_end()
    .to_owned()
}
fn status(f: &Fixture, id: &str) -> Vec<Value> {
    let out = Command::new(binary())
        .arg("--server")
        .arg(&f.socket)
        .args(["--json", "batch", "tests", id])
        .output()
        .unwrap();
    serde_json::from_str::<Value>(&checked(out)).unwrap()["tests"]
        .as_array()
        .unwrap()
        .clone()
}
fn wait(f: &Fixture, id: &str) -> Child {
    Command::new(binary())
        .arg("--server")
        .arg(&f.socket)
        .args(["--json", "batch", "wait", id])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}
fn finished(f: &Fixture, mut child: Child) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() >= deadline {
            let _ = child.kill();
            let db = database(f);
            let diag: String = db
                .query_row(
                    "SELECT group_concat(state||'/'||coalesce(reason,'')) FROM prepared_units",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            panic!(
                "batch still open: {diag} {}",
                std::fs::read_to_string(f.root.join("controller/service.log")).unwrap()
            );
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let out = child.wait_with_output().unwrap();
    assert_eq!(
        out.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&out.stdout).unwrap()["exit_code"],
        1
    );
}
#[test]
fn failure_limit_controls_the_batch_and_records_only_executed_tests() {
    for (flag, grouped, want) in [
        ("-x", true, 1),
        ("-x", false, 1),
        ("--maxfail=2", false, 2),
        ("--maxfail=0", false, 3),
    ] {
        let f = Fixture::new(1);
        f.add();
        let repo = f.root.join("ordinary");
        std::fs::create_dir(&repo).unwrap();
        std::fs::write(
            repo.join("pytest.ini"),
            format!("[pytest]\naddopts = {flag}\n"),
        )
        .unwrap();
        std::fs::write(
            repo.join("test_suite.py"),
            "def test_a(): assert False\ndef test_b(): assert False\ndef test_c(): pass\n",
        )
        .unwrap();
        let id = submit(&f, &repo, if grouped { &["--single-session"] } else { &[] });
        finished(&f, wait(&f, &id));
        let rows = status(&f, &id);
        assert_eq!(rows.len(), 3);
        for (index, row) in rows.iter().enumerate() {
            if index < want {
                assert_eq!(row["status"], if index == 2 { "passed" } else { "failed" });
            } else {
                assert_eq!(row["status"], "not_run");
                assert_eq!(row["reason"], "pytest_maxfail");
                assert!(row.get("attempt_id").is_none());
            }
        }
        let db = database(&f);
        assert_eq!(
            db.query_row("SELECT count(*) FROM timings", [], |r| r.get::<_, usize>(0))
                .unwrap(),
            want
        );
        assert_eq!(
            db.query_row("SELECT count(*) FROM results", [], |r| r.get::<_, usize>(0))
                .unwrap(),
            want
        );
    }
}
pub(super) fn signal(listener: &TcpListener) -> (String, TcpStream) {
    let until = Instant::now() + Duration::from_secs(30);
    let mut socket = loop {
        match listener.accept() {
            Ok((socket, _)) => break socket,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < until => {
                std::thread::sleep(Duration::from_millis(10))
            }
            Err(e) => panic!("waiting for test fixture: {e}"),
        }
    };
    let mut label = String::new();
    socket
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    BufReader::new(&mut socket).read_line(&mut label).unwrap();
    (label.trim_end().into(), socket)
}
#[test]
fn a_running_test_finishes_teardown_before_the_stopped_batch_becomes_terminal() {
    running_teardown(false, false);
}
#[test]
fn restart_replays_the_same_failure_and_preserves_a_running_teardown() {
    running_teardown(true, false);
}
#[test]
fn failure_during_teardown_preserves_a_late_shared_fixture_error() {
    running_teardown(false, true);
}
fn running_teardown(restart: bool, late_error: bool) {
    let f = Fixture::new(if restart { 1 } else { 2 });
    f.add();
    if restart {
        let mut second = f.registration.clone();
        second.host = "second-runner".to_owned().try_into().unwrap();
        second.state = Some(f.root.join("second-runner"));
        assert!(
            matches!(f.call(&shardpacer::protocol::Request::RunnerAdd(second)),shardpacer::protocol::Reply::Runner(s) if s.status=="ready")
        );
    }
    let repo = f.root.join("ordinary");
    std::fs::create_dir(&repo).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let late_python = if late_error { "True" } else { "False" };
    std::fs::write(repo.join("pytest.ini"), "[pytest]\naddopts = -x\n").unwrap();
    std::fs::write(
        repo.join("test_suite.py"),
        format!(
            r#"import pytest, socket
def signal(label):
    with socket.create_connection(('127.0.0.1',{port}),timeout=35) as s:
        s.sendall((label+'\n').encode()); assert s.recv(1)==b'1'
@pytest.fixture
def held():
    yield
    signal('teardown')
@pytest.fixture
def failed_fixture():
    yield
    signal('failure-teardown')
def test_fail(failed_fixture): signal('first'); assert False
@pytest.fixture(scope='session')
def shared():
    yield
    if {late_python}: raise RuntimeError('real shared teardown error')
def test_already_running(held,shared): signal('second')
def test_same_session_later(shared): assert False, 'unexpected start'
def test_another_unit(): assert False, 'unexpected start'
"#
        ),
    )
    .unwrap();
    let id = submit(
        &f,
        &repo,
        &[
            "--group",
            "test_suite.py::test_already_running",
            "test_suite.py::test_same_session_later",
        ],
    );
    let mut waiter = wait(&f, &id);
    let mut sockets = std::collections::BTreeMap::new();
    for _ in 0..2 {
        let (name, s) = signal(&listener);
        sockets.insert(name, s);
    }
    if restart {
        assert_eq!(
            database(&f)
                .query_row(
                    "SELECT count(DISTINCT host) FROM runner_bookings WHERE active=1",
                    [],
                    |row| row.get::<_, usize>(0)
                )
                .unwrap(),
            2
        );
    }
    let mut held_teardown = None;
    if late_error {
        sockets.remove("second").unwrap().write_all(b"1").unwrap();
        let (label, socket) = signal(&listener);
        assert_eq!(label, "teardown");
        held_teardown = Some(socket);
    }
    sockets.remove("first").unwrap().write_all(b"1").unwrap();
    await_value(&f, "SELECT stopped FROM batch_failfast", 1);
    assert!(waiter.try_wait().unwrap().is_none());
    let (label, mut failing_cleanup) = signal(&listener);
    assert_eq!(label, "failure-teardown");
    if restart {
        f.stop_controller();
        assert_ne!(waiter.wait().unwrap().code(), Some(1));
        f.start_controller();
        waiter = wait(&f, &id);
        assert!(waiter.try_wait().unwrap().is_none());
    }
    failing_cleanup.write_all(b"1").unwrap();
    let mut teardown = if let Some(socket) = held_teardown {
        socket
    } else {
        sockets.remove("second").unwrap().write_all(b"1").unwrap();
        let (label, socket) = signal(&listener);
        assert_eq!(label, "teardown");
        socket
    };
    assert!(waiter.try_wait().unwrap().is_none());
    teardown.write_all(b"1").unwrap();
    finished(&f, waiter);
    finished(&f, wait(&f, &id));
    assert_eq!(
        database(&f)
            .query_row("SELECT failed FROM batch_failfast", [], |row| row
                .get::<_, usize>(0))
            .unwrap(),
        if late_error { 2 } else { 1 }
    );
    let rows = status(&f, &id);
    assert_eq!(
        rows.iter()
            .map(|r| r["status"].as_str().unwrap())
            .collect::<Vec<_>>(),
        [
            "failed",
            if late_error { "failed" } else { "passed" },
            "not_run",
            "not_run"
        ]
    );
    assert_eq!(
        database(&f)
            .query_row("SELECT count(*) FROM permitted_tests", [], |r| r
                .get::<_, usize>(0))
            .unwrap(),
        2
    );
}
