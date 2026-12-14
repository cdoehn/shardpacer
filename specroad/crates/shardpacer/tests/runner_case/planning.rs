use super::collection::{await_value, checked, command, database};
use super::learning::{attach, run_batch};
use super::{Fixture, binary};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

fn python() -> String {
    std::env::var("SHARDPACER_TEST_PYTEST").unwrap_or_else(|_| "/usr/bin/python3".into())
}
fn cli(f: &Fixture, args: &[&str]) -> String {
    checked(
        Command::new(binary())
            .arg("--server")
            .arg(&f.socket)
            .args(args)
            .output()
            .unwrap(),
    )
}
fn submit(f: &Fixture, repo: &Path, priority: &str) -> String {
    checked(
        command(f, repo, &python(), &["batch", "submit"])
            .args(["--all", "--priority", priority])
            .output()
            .unwrap(),
    )
    .trim()
    .to_owned()
}

#[test]
fn cli_dispatches_reference_assignment_using_comparable_runner_series() {
    let f = Fixture::new(1);
    let second = Fixture::new(1);
    f.add();
    attach(&f, &second, "second");
    let repo = f.root.join("weighted");
    std::fs::create_dir(&repo).unwrap();
    // Distinct modules leave three independent scheduling units.
    for name in ["a", "b", "c"] {
        std::fs::write(
            repo.join(format!("test_{name}.py")),
            format!("def test_{name}(): assert True\n"),
        )
        .unwrap();
    }
    let warmup = run_batch(&f, &repo, &python());
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    let db = database(&f);
    // Seed only predictions from the plan example; all placements, reservations,
    // processes and results below use the ordinary CLI, SSH and Pytest paths.
    let inserted=db.execute("INSERT OR REPLACE INTO learning_means(test,host,profile,environment,mean_ns,samples)
        SELECT c.test,h.host,h.hardware||'/',c.environment,60000000000.0 * CASE
        WHEN json_extract(a.start,'$.selector')='test_a.py::test_a' THEN CASE h.host WHEN 'fixture' THEN 8 ELSE 9 END
        ELSE CASE h.host WHEN 'fixture' THEN 7 ELSE 100 END END,1
        FROM attempts a JOIN learning_context c ON c.attempt=a.attempt_id CROSS JOIN learning_hosts h WHERE a.batch_id=?",[warmup]).unwrap();
    assert_eq!(inserted, 6);
    assert!(cli(&f, &["config", "get", "optimizer_time_budget"]).contains("10"));
    assert!(cli(&f, &["config", "set", "optimizer_time_budget", "100"]).contains("100"));
    cli(&f, &["config", "set", "optimizer_time_budget", "0"]);
    let batch = run_batch(&f, &repo, &python());
    let mut query=db.prepare("SELECT json_extract(a.start,'$.selector'),json_extract(a.start,'$.host_id'),json_extract(a.start,'$.purpose') FROM attempts a JOIN winners w USING(attempt_id) WHERE a.batch_id=? ORDER BY 1").unwrap();
    let actual = query
        .query_map([batch], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })
        .unwrap()
        .collect::<rusqlite::Result<Vec<_>>>()
        .unwrap();
    assert_eq!(
        actual,
        [
            ("test_a.py::test_a", "second", "regular"),
            ("test_b.py::test_b", "fixture", "regular"),
            ("test_c.py::test_c", "fixture", "regular")
        ]
        .map(|(a, b, c)| (a.into(), b.into(), c.into()))
    );
}

fn step(listener: &TcpListener, byte: u8) -> TcpStream {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        match listener.accept() {
            Ok((mut client, _)) => {
                client
                    .set_read_timeout(Some(Duration::from_secs(10)))
                    .unwrap();
                let mut b = [0];
                client.read_exact(&mut b).unwrap();
                assert_eq!(b, [byte]);
                return client;
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10))
            }
            Err(e) => panic!("missing pytest event {}: {e}", char::from(byte)),
        }
    }
}

#[test]
fn lower_batch_waits_for_real_pytest_entry_and_starts_before_the_last_result() {
    let f = Fixture::new(2);
    f.add();
    let high = f.root.join("priority");
    let low = f.root.join("other");
    std::fs::create_dir(&high).unwrap();
    std::fs::create_dir(&low).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let gate = format!(
        "import socket\ndef gate(event):\n    with socket.create_connection(('127.0.0.1',{}),timeout=45) as client:\n        client.sendall(event)\n        assert client.recv(1)==b'G'\n",
        listener.local_addr().unwrap().port()
    );
    std::fs::write(high.join("conftest.py"),format!("{gate}\ndef pytest_collection_finish(session):\n    if not session.config.option.collectonly: gate(b'C')\n")).unwrap();
    std::fs::write(
        high.join("test_high.py"),
        format!("{gate}\ndef test_high(): gate(b'H')\n"),
    )
    .unwrap();
    std::fs::write(low.join("test_low.py"), "def test_low(): assert True\n").unwrap();
    let high = submit(&f, &high, "7");
    let mut collected = step(&listener, b'C');
    let low = submit(&f, &low, "1");
    let db = database(&f);
    let generation: u64 = db
        .query_row("SELECT generation FROM queue_focus", [], |r| r.get(0))
        .unwrap();
    let query = || {
        f.call(&shardpacer::protocol::Request::Eligibility {
            batch_id: low.clone().try_into().unwrap(),
            generation,
        })
    };
    assert!(
        matches!(query(),shardpacer::protocol::Reply::Eligibility(e) if e.wait_reason.as_deref()==Some("not_in_focus"))
    );
    collected.write_all(b"G").unwrap();
    let mut running = step(&listener, b'H');
    await_value(
        &f,
        &format!("SELECT count(*) FROM winners WHERE batch_id='{low}'"),
        1,
    );
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM winners WHERE batch_id=?",
            [&high],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        0
    );
    running.write_all(b"G").unwrap();
    cli(&f, &["batch", "wait", &high]);
    cli(&f, &["batch", "wait", &low]);
    assert_eq!(
        db.query_row("SELECT count(*) FROM attempts", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        2
    );
}

#[test]
fn an_unacknowledged_start_does_not_hold_an_independent_ssh_slot() {
    use std::os::unix::fs::PermissionsExt;
    let mut f = Fixture::new(1);
    let second = Fixture::new(1);
    // The pinned SSH peer runs the unmodified agent. Delay only the reply
    // following the first transmitted BlockSession, after the agent accepted it.
    let wrapper = f.root.join("delay-first-start");
    let latch = f.root.join("resume-start");
    assert!(
        Command::new("mkfifo")
            .arg(&latch)
            .status()
            .unwrap()
            .success()
    );
    let shim = r#"#!/bin/sh
set -e
IFS= read -r first || exit 0
case "$first" in
  *'"type":"block_session"'*)
    { printf '%s\n' "$first"; cat; } | 'BINARY' "$@" | {
        IFS= read -r blocks
        printf '%s\n' "$blocks"
        IFS= read -r receipt
        printf '%s\n' "$receipt" > 'RUN/held-start'
        timeout 40 cat 'RUN/resume-start' >/dev/null
        printf '%s\n' "$receipt"
        cat
    } ;;
  *) { printf '%s\n' "$first"; cat; } | 'BINARY' "$@" ;;
esac
"#;
    let shell_path = |s: &str| s.replace('\'', "'\\''");
    std::fs::write(
        &wrapper,
        shim.replace("BINARY", &shell_path(binary()))
            .replace("RUN", &shell_path(f.root.to_str().unwrap())),
    )
    .unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o700)).unwrap();
    f.registration.binary = wrapper.to_str().unwrap().to_owned();
    f.add();
    attach(&f, &second, "second");
    let repo = f.root.join("two-independent");
    std::fs::create_dir(&repo).unwrap();
    for test in ["a", "b"] {
        std::fs::write(
            repo.join(format!("test_{test}.py")),
            format!("def test_{test}(): assert True\n"),
        )
        .unwrap();
    }
    let batch = submit(&f, &repo, "0");
    let db = database(&f);
    await_value(
        &f,
        "SELECT count(*) FROM winners w JOIN attempts a USING(attempt_id) WHERE json_extract(a.start,'$.host_id')='second'",
        1,
    );
    let deadline = Instant::now() + Duration::from_secs(30);
    while !f.root.join("held-start").exists() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    let receipt: serde_json::Value =
        serde_json::from_slice(&std::fs::read(f.root.join("held-start")).unwrap()).unwrap();
    assert_eq!(receipt["type"], "attempt");
    assert_eq!(db.query_row("SELECT count(*) FROM attempts WHERE batch_id=? AND grant_sent IS NULL AND json_extract(start,'$.host_id')='fixture'",[&batch],|r|r.get::<_,usize>(0)).unwrap(),1);
    std::fs::write(latch, b"G").unwrap();
    cli(&f, &["batch", "wait", &batch]);
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM attempts WHERE batch_id=?",
            [batch],
            |r| r.get::<_, usize>(0)
        )
        .unwrap(),
        2
    );
}

#[test]
fn first_entered_member_of_a_required_group_opens_spare_capacity() {
    let f = Fixture::new(2);
    f.add();
    let repo = f.root.join("grouped");
    let after = f.root.join("successor");
    std::fs::create_dir(&repo).unwrap();
    std::fs::create_dir(&after).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    std::fs::write(repo.join("test_group.py"),format!("import socket\nfrom pathlib import Path\ndef test_first():\n    Path('shared').write_text('first')\n    with socket.create_connection(('127.0.0.1',{}),timeout=45) as c:\n        c.sendall(b'F')\n        assert c.recv(1)==b'G'\ndef test_next(): assert Path('shared').read_text()=='first'\n",listener.local_addr().unwrap().port())).unwrap();
    std::fs::write(after.join("test_spare.py"), "def test_spare(): pass\n").unwrap();
    let first = checked(
        command(&f, &repo, &python(), &["batch", "submit"])
            .args([
                "--all",
                "--priority",
                "5",
                "--group",
                "test_group.py::test_first",
                "test_group.py::test_next",
            ])
            .output()
            .unwrap(),
    )
    .trim()
    .to_owned();
    let mut group = step(&listener, b'F');
    let next = submit(&f, &after, "0");
    await_value(
        &f,
        &format!("SELECT count(*) FROM winners WHERE batch_id='{next}'"),
        1,
    );
    let db = database(&f);
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM winners WHERE batch_id=?",
            [&first],
            |r| r.get::<_, usize>(0)
        )
        .unwrap(),
        0
    );
    group.write_all(b"G").unwrap();
    cli(&f, &["batch", "wait", &first]);
    assert_eq!(
        db.query_row(
            "SELECT count(DISTINCT leader) FROM runner_parts WHERE batch_id=?",
            [first],
            |r| r.get::<_, usize>(0)
        )
        .unwrap(),
        1
    );
}
