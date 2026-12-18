use crate::{
    Fixture,
    collection::{await_value, checked, command, database},
    failfast::signal,
};
use shardpacer::domain::digest;
use std::fs;
use std::io::Write;
use std::net::TcpListener;
use std::time::{Duration, Instant};

#[test]
fn explicit_group_keeps_workspace_but_cleans_the_first_members_private_files_after_ack() {
    let f = Fixture::new(1);
    f.add();
    let gate = TcpListener::bind("127.0.0.1:0").unwrap();
    gate.set_nonblocking(true).unwrap();
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    fs::write(
        repo.join("test_group.py"),
        format!(
            r#"import os, socket, pytest
from pathlib import Path
@pytest.fixture(scope='module')
def location():
    return Path('uebergabe.txt')
def test_first(location):
    location.write_text('geteilt')
    Path('/artifacts/uebergabe').write_text('gemeinsam')
    (Path(os.environ['SHARDPACER_ARTIFACTS']) / 'privat').write_text('A')
    print('Ausgabe von A')
def test_second(location):
    with socket.create_connection(('127.0.0.1',{}), timeout=80) as s:
        s.sendall(b'zweiter\n')
        if s.recv(1) == b'p':
            assert location.read_text() == 'geteilt'
            assert Path('/artifacts/uebergabe').read_text() == 'gemeinsam'
            assert not (Path(os.environ['SHARDPACER_ARTIFACTS']) / 'privat').exists()
        else:
            pytest.fail('Freigabe fehlt')
    print('Ausgabe von B')
"#,
            gate.local_addr().unwrap().port()
        ),
    )
    .unwrap();
    let python =
        std::env::var("SHARDPACER_TEST_PYTEST").unwrap_or_else(|_| "/usr/bin/python3".into());
    checked(
        command(&f, &repo, &python, &["batch", "submit"])
            .args([
                "--all",
                "--group",
                "test_group.py::test_first",
                "test_group.py::test_second",
            ])
            .output()
            .unwrap(),
    );
    let (label, mut second) = signal(&gate);
    assert_eq!(label, "zweiter");
    await_value(&f, "SELECT count(*) FROM winners", 1);
    let runner = f.root.join("runner");
    let jobs = rusqlite::Connection::open(runner.join("runner.sqlite3")).unwrap();
    let first: String = jobs
        .query_row(
            "SELECT attempt FROM jobs WHERE json_extract(grant,'$.selector') LIKE '%::test_first'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let area = runner.join(format!("attempt-{}", digest(first.as_bytes())));
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let ack: bool = jobs
            .query_row(
                "SELECT ack IS NOT NULL FROM jobs WHERE attempt=?",
                [&first],
                |r| r.get(0),
            )
            .unwrap();
        if ack
            && ["stdout", "stderr", "artifacts"]
                .iter()
                .all(|n| !area.join(n).exists())
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "private Daten bei ACK={ack} in {area:?}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        fs::read_to_string(area.join("upper/uebergabe.txt")).unwrap(),
        "geteilt"
    );
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 1);
    assert_eq!(
        fs::read_to_string(area.join("session-artifacts/uebergabe")).unwrap(),
        "gemeinsam"
    );
    let mapping = area.join("artifact-paths.json");
    let paths: serde_json::Value = serde_json::from_slice(&fs::read(&mapping).unwrap()).unwrap();
    assert_eq!(
        paths["test_group.py::test_first"],
        "/run/shardpacer/member-0"
    );
    assert_eq!(
        paths["test_group.py::test_second"],
        "/run/shardpacer/member-1"
    );
    f.stop_controller();
    f.start_controller();
    second.write_all(b"p").unwrap();
    await_value(&f, "SELECT count(*) FROM winners", 2);
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    let db = database(&f);
    let outcomes: Vec<(String, String)> = db.prepare("SELECT json_extract(r.delivery,'$.outcome'), json_extract(r.delivery,'$.artifacts.stdout.sha256') FROM results r JOIN attempts a USING(attempt_id) ORDER BY json_extract(a.start,'$.selector')").unwrap().query_map([], |r|Ok((r.get(0)?,r.get(1)?))).unwrap().collect::<rusqlite::Result<_>>().unwrap();
    assert_eq!(
        outcomes,
        vec![
            ("passed".into(), digest(b"Ausgabe von A\n")),
            ("passed".into(), digest(b"Ausgabe von B\n"))
        ],
        "{}",
        db.query_row("SELECT group_concat(delivery) FROM results", [], |r| r
            .get::<_, String>(
            0
        ))
        .unwrap()
    );
    assert!(!mapping.exists());
    assert!(!area.exists());
    assert!(!runner.read_dir().unwrap().any(|e| {
        e.unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("attempt-")
    }));
}

#[test]
fn ungrouped_tests_that_write_files_receive_separate_workspaces() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("ordinary");
    fs::create_dir(&repo).unwrap();
    fs::write(repo.join("test_files.py"), "from pathlib import Path\ndef test_a(): Path('shared').write_text('A')\ndef test_b(): assert not Path('shared').exists()\n").unwrap();
    let python =
        std::env::var("SHARDPACER_TEST_PYTEST").unwrap_or_else(|_| "/usr/bin/python3".into());
    checked(
        command(&f, &repo, &python, &["batch", "submit"])
            .arg("--all")
            .output()
            .unwrap(),
    );
    await_value(&f, "SELECT count(*) FROM winners", 2);
    await_value(
        &f,
        "SELECT count(*) FROM results WHERE json_extract(delivery,'$.outcome')='passed'",
        2,
    );
    await_value(
        &f,
        "SELECT count(DISTINCT json_extract(start,'$.occupancy_id')) FROM attempts",
        2,
    );
}

#[test]
fn shared_fixture_and_required_bytes_match_the_direct_pytest_reference() {
    use std::process::Command;

    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("reference");
    fs::create_dir(&repo).unwrap();
    fs::write(repo.join("pytest.ini"), "[pytest]\naddopts=-s -q\n").unwrap();
    fs::write(
        repo.join("test_pair.py"),
        r#"import os, pytest

@pytest.fixture(scope="module")
def sequence():
    values = []
    yield values
    assert values == ["first", "second"]

def test_first(sequence):
    assert not sequence
    sequence.append("first")
    os.write(2, b"first\x00\xfe")

def test_second(sequence):
    assert sequence == ["first"]
    sequence.append("second")
    os.write(2, b"second\x00\xff")
"#,
    )
    .unwrap();
    let python = crate::planning::python();
    let direct = Command::new(&python)
        .current_dir(&repo)
        .args([
            "-B",
            "-m",
            "pytest",
            "-p",
            "no:cacheprovider",
            "test_pair.py",
        ])
        .output()
        .unwrap();
    assert!(direct.status.success(), "{direct:?}");
    let expected: [&[u8]; 2] = [b"first\x00\xfe", b"second\x00\xff"];
    assert_eq!(direct.stderr, expected.concat());
    assert_eq!(fs::read_dir(&repo).unwrap().count(), 2);
    let id = checked(
        command(&f, &repo, &python, &["batch", "submit"])
            .args([
                "--all",
                "--group",
                "test_pair.py::test_first",
                "test_pair.py::test_second",
            ])
            .output()
            .unwrap(),
    );
    let id = id.trim();
    checked(
        Command::new(crate::binary())
            .arg("--server")
            .arg(&f.socket)
            .args(["batch", "wait", id])
            .output()
            .unwrap(),
    );
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    let db = database(&f);
    let mut trace = Vec::new();
    for (selector, raw) in ["test_pair.py::test_first", "test_pair.py::test_second"]
        .into_iter()
        .zip(expected)
    {
        let (attempt, hash, result): (String, String, String) = db
            .query_row(
                "SELECT a.attempt_id,x.sha256,json_extract(r.delivery,'$.outcome')
             FROM attempts a JOIN artifact_refs x USING(attempt_id) JOIN results r USING(attempt_id)
             JOIN winners w USING(attempt_id)
             WHERE a.batch_id=? AND json_extract(a.start,'$.selector')=? AND x.name='stderr'",
                [id, selector],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(hash, digest(raw));
        assert_eq!(
            fs::read(f.root.join("controller/objects").join(&hash)).unwrap(),
            raw
        );
        assert_eq!(result, "passed");
        trace.push(
            serde_json::json!({"selector":selector,"attempt":attempt,"outcome":result,
              "stderr_sha256":hash,"stderr_bytes":raw.len()}),
        );
    }
    println!(
        "fixture_check {}",
        serde_json::json!({"batch":id,
        "direct_stderr_sha256":digest(&direct.stderr),"shared_sequence":["first","second"],"tests":trace})
    );
}
