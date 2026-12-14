use super::collection::{await_value, checked, command, database};
use super::learning::attach;
use super::planning::{cli, python, step};
use super::{Fixture, binary};
use std::fs::{self, File};
use std::io::Write;
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;
use std::time::{Duration, Instant};

/// Stop only a copy's first start frame, before the runner has received it.
fn intercept_copy(peer: &mut Fixture) -> File {
    let gate = File::create(peer.root.join("copy-gate")).unwrap();
    gate.lock().unwrap();
    let script = r#"#!/bin/sh
set -eu
IFS= read -r message || exit 0
case "$message" in
    *'"type":"block_session"'*'"purpose":"copy"'*)
        printf '%s\n' '{"version":1,"type":"send_blocks"}'
        IFS= read -r block
        printf '%s\n' "$message" "$block" > 'RUN/copy-frames.tmp'
        mv 'RUN/copy-frames.tmp' 'RUN/copy-frames'
        if test -f 'RUN/lose-reply'; then
            'BINARY' "$@" < 'RUN/copy-frames' > 'RUN/accepted-response.tmp'
            mv 'RUN/accepted-response.tmp' 'RUN/accepted-response'
            flock -s -w 60 'RUN/copy-gate' true
            exit 0
        fi
        flock -s -w 60 'RUN/copy-gate' true
        'BINARY' "$@" < 'RUN/copy-frames' | sed '1d'
        exit 0 ;;
esac
{ printf '%s\n' "$message"; cat; } | 'BINARY' "$@"
"#;
    let quote = |s: &str| s.replace('\'', "'\"'\"'");
    let path = peer.root.join("captured-agent");
    fs::write(
        &path,
        script
            .replace("BINARY", &quote(binary()))
            .replace("RUN", &quote(peer.root.to_str().unwrap())),
    )
    .unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    peer.registration.binary = path.to_str().unwrap().into();
    gate
}

#[test]
fn two_four_slot_targets_book_one_copy_each_before_ssh_and_keep_the_first_result() {
    let f = Fixture::new(1);
    let mut second = Fixture::new(4);
    let mut third = Fixture::new(4);
    let gate_b = intercept_copy(&mut second);
    let gate_c = intercept_copy(&mut third);
    f.add();
    attach(&f, &second, "second");
    attach(&f, &third, "third");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let repo = f.root.join("copies");
    fs::create_dir(&repo).unwrap();
    fs::write(repo.join("test_tail.py"),format!("import socket\ndef test_tail():\n    with socket.create_connection(('127.0.0.1',{}),timeout=60) as c:\n        c.sendall(b'T')\n        assert c.recv(1)==b'G'\n",listener.local_addr().unwrap().port())).unwrap();
    let submit = |args: &[&str]| {
        checked(
            command(&f, &repo, &python(), &["batch", "submit"])
                .arg("--all")
                .args(args)
                .output()
                .unwrap(),
        )
        .trim()
        .to_owned()
    };
    for _ in 0..3 {
        let warm = submit(&[]);
        step(&listener, b'T').write_all(b"G").unwrap();
        cli(&f, &["batch", "wait", &warm]);
        await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    }
    let db = database(&f);
    assert_eq!(db.execute("UPDATE learning_means SET mean_ns=CASE host WHEN 'fixture' THEN 120000000000 ELSE 1000000000 END",[]).unwrap(),3);
    for name in ["second", "third"] {
        cli(&f, &["runner", "remove", name]);
    }
    let batch = submit(&["--allow-copy-test", "test_tail.py::test_tail", "--no-retry"]);
    let mut original = step(&listener, b'T');
    attach(&f, &second, "second");
    attach(&f, &third, "third");
    let deadline = Instant::now() + Duration::from_secs(30);
    while ![&second, &third]
        .iter()
        .all(|peer| peer.root.join("copy-frames").is_file())
    {
        assert!(
            Instant::now() < deadline,
            "missing copy frames, service: {}",
            fs::read_to_string(f.root.join("controller/service.log")).unwrap()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    let reservations:usize=db.query_row("SELECT count(DISTINCT c.host) FROM end_copy_orders c JOIN attempts a ON a.attempt_id=c.attempt
        JOIN runner_bookings k ON k.attempt=c.attempt AND k.host=c.host AND k.active JOIN attempts o ON o.attempt_id=c.origin
        WHERE c.batch_id=? AND c.test_id=a.test_id AND c.test_id=o.test_id AND a.batch_id=c.batch_id AND
        c.original_remaining_ns>c.copy_ns AND NOT c.revoked AND a.grant_sent IS NULL AND json_extract(a.start,'$.occupancy_id')=k.occupancy",
        [&batch],|r|r.get(0)).unwrap();
    assert_eq!(reservations, 2);
    drop((gate_b, gate_c));
    let mut first = step(&listener, b'T');
    let mut late = step(&listener, b'T');
    first.write_all(b"G").unwrap();
    cli(&f, &["batch", "wait", &batch]);
    let winner: String = db
        .query_row(
            "SELECT attempt_id FROM winners WHERE batch_id=?",
            [&batch],
            |r| r.get(0),
        )
        .unwrap();
    let shown = cli(&f, &["batch", "tests", &batch]);
    assert!(
        shown.contains(&winner) && shown.contains("passed"),
        "{shown}"
    );
    late.write_all(b"F").unwrap();
    original.write_all(b"G").unwrap();
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    let totals:(usize,usize,usize)=db.query_row("SELECT count(*),sum(json_extract(r.delivery,'$.outcome')='failed'),count(DISTINCT json_extract(a.start,'$.host_id')) FROM results r JOIN attempts a USING(attempt_id) WHERE a.batch_id=?", [&batch],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap();
    assert_eq!(totals, (3, 1, 3));
    assert_eq!(
        db.query_row(
            "SELECT attempt_id FROM winners WHERE batch_id=?",
            [&batch],
            |r| r.get::<_, String>(0)
        )
        .unwrap(),
        winner
    );
    for peer in [&second, &third] {
        let reply = Command::new(binary())
            .args(["runner-agent", "--state"])
            .arg(peer.root.join("runner"))
            .stdin(File::open(peer.root.join("copy-frames")).unwrap())
            .output()
            .unwrap();
        let reply = String::from_utf8(reply.stdout).unwrap();
        assert!(reply.contains(r#""type":"attempt""#), "{reply}");
    }
    assert!(matches!(listener.accept(),Err(e) if e.kind()==std::io::ErrorKind::WouldBlock));
}

#[test]
fn parallel_permission_is_bound_to_the_submission_and_respects_required_groups() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("permissions");
    fs::create_dir(&repo).unwrap();
    fs::write(
        repo.join("test_group.py"),
        "def test_a(): pass\ndef test_b(): pass\ndef test_c(): pass\n",
    )
    .unwrap();
    let a = "test_group.py::test_a";
    let b = "test_group.py::test_b";
    let c = "test_group.py::test_c";
    let db = database(&f);
    let submit = |args: &[&str]| {
        command(&f, &repo, &python(), &["batch", "submit"])
            .arg("--all")
            .args(args)
            .output()
            .unwrap()
    };
    for (flags, expected) in [
        (vec![], vec![]),
        (vec!["--allow-copies", "--group", a, b], vec![c]),
        (vec!["--allow-copies", "--single-session"], vec![]),
        (
            vec![
                "--allow-copy-test",
                b,
                "--allow-copy-test",
                c,
                "--request-id",
                "copy-options",
            ],
            vec![b, c],
        ),
    ] {
        let batch = checked(submit(&flags)).trim().to_owned();
        cli(&f, &["batch", "wait", &batch]);
        let found = db
            .prepare("SELECT selector FROM end_copy_members WHERE batch_id=? ORDER BY selector")
            .unwrap()
            .query_map([&batch], |r| r.get::<_, String>(0))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        assert_eq!(found, expected);
        if flags.contains(&"--request-id") {
            assert_eq!(checked(submit(&flags)).trim(), batch);
            assert!(
                !submit(&["--request-id", "copy-options", "--allow-copies"])
                    .status
                    .success()
            );
        }
    }
    assert!(
        !submit(&["--allow-copy-test", "other.py::missing"])
            .status
            .success()
    );
    assert!(
        !submit(&["--allow-copies", "--allow-copy-test", a])
            .status
            .success()
    );
}

const BODY: &str = "test_tail.py::test_tail";
fn gated_repo(
    f: &Fixture,
    listener: &TcpListener,
    name: &str,
    tests: &[(&str, u8)],
) -> std::path::PathBuf {
    let path = f.root.join(name);
    fs::create_dir(&path).unwrap();
    for (name, event) in tests {
        fs::write(path.join(format!("test_{name}.py")),format!("import socket\ndef test_{name}():\n    with socket.create_connection(('127.0.0.1',{}),timeout=65) as c:\n        c.sendall(bytes([{}]))\n        assert c.recv(1)==b'G'\n",listener.local_addr().unwrap().port(),event)).unwrap();
    }
    path
}
fn submit_all(f: &Fixture, repo: &std::path::Path, priority: &str, options: &[&str]) -> String {
    checked(
        command(f, repo, &python(), &["batch", "submit"])
            .args(["--all", "--priority", priority])
            .args(options)
            .output()
            .unwrap(),
    )
    .trim()
    .to_owned()
}
fn measured_pair(f: &Fixture, peer: &Fixture, repo: &std::path::Path, listener: &TcpListener) {
    attach(f, peer, "second");
    for _ in 0..2 {
        let b = submit_all(f, repo, "3", &[]);
        step(listener, b'T').write_all(b"G").unwrap();
        cli(f, &["batch", "wait", &b]);
        await_value(f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    }
    assert_eq!(database(f).execute("UPDATE learning_means SET mean_ns=CASE host WHEN 'fixture' THEN 120000000000 ELSE 1000000000 END",[]).unwrap(),2);
    cli(f, &["runner", "remove", "second"]);
}

#[test]
fn old_copy_grant_cannot_enter_after_focus_returns_and_accepted_copy_survives_restart() {
    let f = Fixture::new(1);
    f.add();
    let mut peer = Fixture::new(4);
    let hold = intercept_copy(&mut peer);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let repo = gated_repo(&f, &listener, "tail", &[("tail", b'T')]);
    measured_pair(&f, &peer, &repo, &listener);
    let batch = submit_all(&f, &repo, "8", &["--allow-copies"]);
    let mut original = step(&listener, b'T');
    attach(&f, &peer, "second");
    let deadline = Instant::now() + Duration::from_secs(30);
    let captured = peer.root.join("copy-frames");
    while !captured.is_file() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    let db = database(&f);
    let stale: String = db
        .query_row(
            "SELECT attempt FROM end_copy_orders WHERE batch_id=?",
            [&batch],
            |r| r.get(0),
        )
        .unwrap();
    let low = gated_repo(&f, &listener, "urgent", &[("urgent", b'U')]);
    let other = submit_all(&f, &low, "20", &[]);
    let mut urgent = step(&listener, b'U');
    cli(&f, &["batch", "set-priority", &batch, "30"]);
    drop(hold);
    // A real, current second grant can now use the same host. Only this one enters.
    let mut fresh = step(&listener, b'T');
    let fresh_id:String=db.query_row("SELECT c.attempt FROM end_copy_orders c JOIN permitted_tests p ON p.attempt=c.attempt WHERE c.batch_id=?", [&batch],|r|r.get(0)).unwrap();
    assert_ne!(fresh_id, stale);
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM end_copy_omissions WHERE attempt=?",
            [&stale],
            |r| r.get::<_, usize>(0)
        )
        .unwrap(),
        1
    );
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM permitted_tests WHERE attempt=?",
            [&stale],
            |r| r.get::<_, usize>(0)
        )
        .unwrap(),
        0
    );
    f.stop_controller();
    f.start_controller();
    // Recover both occupied slots and replay the already accepted frame on a second connection.
    let replay = Command::new(binary())
        .args(["runner-agent", "--state"])
        .arg(peer.root.join("runner"))
        .stdin(File::open(&captured).unwrap())
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&replay.stdout).contains(r#""type":"attempt""#));
    fresh.write_all(b"F").unwrap();
    let wait_failed = Command::new(binary())
        .arg("--server")
        .arg(&f.socket)
        .args(["batch", "wait", &batch])
        .output()
        .unwrap();
    assert_eq!(wait_failed.status.code(), Some(1));
    original.write_all(b"G").unwrap();
    urgent.write_all(b"G").unwrap();
    cli(&f, &["batch", "wait", &other]);
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    let winner: String = db
        .query_row(
            "SELECT attempt_id FROM winners WHERE batch_id=?",
            [&batch],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(winner, fresh_id);
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM end_copy_orders WHERE batch_id=? AND revoked=0",
            [&batch],
            |r| r.get::<_, usize>(0)
        )
        .unwrap(),
        1
    );
    assert!(matches!(listener.accept(),Err(e) if e.kind()==std::io::ErrorKind::WouldBlock));
}

#[test]
fn a_free_slot_prefers_a_faster_tail_copy_then_admits_the_next_batch_after_its_right_is_used() {
    let f = Fixture::new(2);
    f.add();
    let peer = Fixture::new(1);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let repo = gated_repo(&f, &listener, "original", &[("tail", b'T')]);
    measured_pair(&f, &peer, &repo, &listener);
    let low = gated_repo(&f, &listener, "waiting", &[("a", b'L'), ("b", b'L')]);
    let high = submit_all(&f, &repo, "8", &["--allow-copy-test", BODY]);
    let mut original = step(&listener, b'T');
    let next = submit_all(&f, &low, "1", &[]);
    let mut low_first = step(&listener, b'L');
    cli(&f, &["runner", "set-slots", "fixture", "1"]);
    attach(&f, &peer, "second");
    let mut copy = step(&listener, b'T');
    // Simulate a verified infrastructure abort at the runner before a useful result.
    let db = database(&f);
    let id: String = db
        .query_row(
            "SELECT attempt FROM end_copy_orders WHERE batch_id=?",
            [&high],
            |r| r.get(0),
        )
        .unwrap();
    assert!(matches!(
        f.call(&shardpacer::protocol::Request::RunnerAbort {
            attempt_id: id.clone().try_into().unwrap(),
            reason: "stop the redundant process".into()
        }),
        shardpacer::protocol::Reply::RunnerAttempt { .. }
    ));
    let mut low_second = step(&listener, b'L');
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM winners WHERE batch_id=?",
            [&high],
            |r| r.get::<_, usize>(0)
        )
        .unwrap(),
        0
    );
    assert_eq!(
        db.query_row(
            "SELECT revoked FROM end_copy_orders WHERE attempt=?",
            [&id],
            |r| r.get::<_, usize>(0)
        )
        .unwrap(),
        0
    );
    let _ = copy.write_all(b"G");
    low_first.write_all(b"G").unwrap();
    low_second.write_all(b"G").unwrap();
    cli(&f, &["batch", "wait", &next]);
    original.write_all(b"G").unwrap();
    cli(&f, &["batch", "wait", &high]);
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM end_copy_orders WHERE batch_id=? AND attempt IS NOT NULL",
            [&high],
            |r| r.get::<_, usize>(0)
        )
        .unwrap(),
        1
    );
}

#[test]
fn the_next_batch_uses_slots_when_estimates_are_missing_or_slower_or_two_originals_are_running() {
    let f = Fixture::new(2);
    f.add();
    let peer = Fixture::new(1);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let tail = gated_repo(&f, &listener, "tail", &[("tail", b'T')]);
    measured_pair(&f, &peer, &tail, &listener);
    let double = gated_repo(&f, &listener, "pair", &[("a", b'D'), ("b", b'D')]);
    let low = gated_repo(&f, &listener, "low", &[("low", b'L')]);
    let db = database(&f);
    for counterexample in ["slower", "missing", "two originals"] {
        let two = counterexample == "two originals";
        let target = if two { &double } else { &tail };
        if counterexample == "slower" {
            assert_eq!(
                db.execute(
                    "UPDATE learning_means SET mean_ns=180000000000 WHERE host='second'",
                    []
                )
                .unwrap(),
                1
            );
        } else if counterexample == "missing" {
            assert_eq!(db.execute("DELETE FROM learning_means WHERE host='second' AND test IN (SELECT test FROM learning_context WHERE host='fixture' AND test IN (SELECT test FROM learning_context WHERE host='second'))",[]).unwrap(),1);
        }
        let high = submit_all(&f, target, "9", &["--allow-copies"]);
        let byte = if two { b'D' } else { b'T' };
        let mut held = vec![step(&listener, byte)];
        if two {
            held.push(step(&listener, byte));
        }
        cli(&f, &["runner", "set-slots", "fixture", "1"]);
        let later = std::thread::scope(|scope| {
            let submit = scope.spawn(|| submit_all(&f, &low, "1", &[]));
            // Collection itself competes for freed capacity. This establishes that the
            // higher-ranked batch is still open while our lower-ranked request is waiting.
            await_value(
                &f,
                "SELECT count(*) FROM collection_queue WHERE priority=1",
                1,
            );
            attach(&f, &peer, "second");
            submit.join().unwrap()
        });
        step(&listener, b'L').write_all(b"G").unwrap();
        cli(&f, &["batch", "wait", &later]);
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM end_copy_orders WHERE batch_id=?",
                [&high],
                |r| r.get::<_, usize>(0)
            )
            .unwrap(),
            0,
            "{counterexample}"
        );
        for member in &mut held {
            member.write_all(b"G").unwrap();
        }
        cli(&f, &["batch", "wait", &high]);
        await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
        cli(&f, &["runner", "remove", "second"]);
        cli(&f, &["runner", "set-slots", "fixture", "2"]);
    }
}

#[test]
fn a_finished_test_with_an_outstanding_mandatory_upload_never_starts_a_copy() {
    use shardpacer::{
        domain::{Artifact, digest},
        protocol::{self, Request},
    };
    use std::os::unix::net::UnixStream;
    let f = Fixture::new(1);
    f.add();
    let peer = Fixture::new(1);
    let gate = TcpListener::bind("127.0.0.1:0").unwrap();
    gate.set_nonblocking(true).unwrap();
    let tail = gated_repo(&f, &gate, "upload", &[("tail", b'T')]);
    // Successful single-item runs normally let Pytest capture their stdout. Use real,
    // distinct mandatory output on every run so a cache hit cannot satisfy this delivery.
    fs::write(tail.join("pytest.ini"), "[pytest]\naddopts = -s\n").unwrap();
    let test = tail.join("test_tail.py");
    let mut contents = fs::read_to_string(&test).unwrap();
    contents.push_str("    import uuid\n    print(uuid.uuid4(),flush=True)\n");
    fs::write(test, contents).unwrap();
    measured_pair(&f, &peer, &tail, &gate);
    let lower = gated_repo(&f, &gate, "next", &[("normal", b'L')]);
    cli(&f, &["config", "set", "transfer_concurrency_limit", "1"]);
    let batch = submit_all(&f, &tail, "8", &["--allow-copies"]);
    let mut original = step(&gate, b'T');
    let mut lane = UnixStream::connect(&f.socket).unwrap();
    let bytes = b"hold result transfer";
    protocol::write(
        &mut lane,
        &Request::ArtifactUpload(Artifact {
            sha256: digest(bytes),
            length: bytes.len() as u64,
        }),
    )
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let show: serde_json::Value =
            serde_json::from_str(&cli(&f, &["--json", "batch", "show", &batch])).unwrap();
        if show["completion"]["server_transfers"]["active"] == 1 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "upload has not acquired its transfer slot: {show}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    original.write_all(b"G").unwrap();
    await_value(&f, "SELECT count(*) FROM pending_deliveries", 1);
    attach(&f, &peer, "second");
    let low = submit_all(&f, &lower, "1", &[]);
    let mut spare = step(&gate, b'L');
    let db = database(&f);
    assert_eq!(
        db.query_row(
            "SELECT remaining FROM batch_work WHERE batch_id=?",
            [&batch],
            |r| r.get::<_, usize>(0)
        )
        .unwrap(),
        1
    );
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM end_copy_orders WHERE batch_id=?",
            [&batch],
            |r| r.get::<_, usize>(0)
        )
        .unwrap(),
        0
    );
    lane.write_all(bytes).unwrap();
    cli(&f, &["batch", "wait", &batch]);
    spare.write_all(b"G").unwrap();
    cli(&f, &["batch", "wait", &low]);
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
}

#[test]
fn an_accepted_tail_copy_with_a_lost_start_reply_survives_restart_without_a_second_process() {
    let f = Fixture::new(1);
    f.add();
    let mut peer = Fixture::new(4);
    let hold = intercept_copy(&mut peer);
    fs::write(peer.root.join("lose-reply"), b"").unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let tail = gated_repo(&f, &listener, "lost", &[("tail", b'T')]);
    measured_pair(&f, &peer, &tail, &listener);
    let batch = submit_all(&f, &tail, "8", &["--allow-copies"]);
    let mut original = step(&listener, b'T');
    attach(&f, &peer, "second");
    let deadline = Instant::now() + Duration::from_secs(30);
    let response = peer.root.join("accepted-response");
    while !response.exists() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        fs::read_to_string(response)
            .unwrap()
            .contains(r#""type":"attempt""#)
    );
    let db = database(&f);
    let copy_id:String=db.query_row("SELECT c.attempt FROM end_copy_orders c JOIN attempts a ON a.attempt_id=c.attempt WHERE c.batch_id=? AND a.grant_sent IS NULL AND NOT c.revoked",[&batch],|r|r.get(0)).unwrap();
    f.stop_controller();
    drop(hold);
    f.start_controller();
    let mut copy = step(&listener, b'T');
    copy.write_all(b"G").unwrap();
    cli(&f, &["batch", "wait", &batch]);
    original.write_all(b"G").unwrap();
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    assert_eq!(
        db.query_row(
            "SELECT attempt_id FROM winners WHERE batch_id=?",
            [&batch],
            |r| r.get::<_, String>(0)
        )
        .unwrap(),
        copy_id
    );
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM end_copy_orders WHERE batch_id=?",
            [&batch],
            |r| r.get::<_, usize>(0)
        )
        .unwrap(),
        1
    );
    let replay = Command::new(binary())
        .args(["runner-agent", "--state"])
        .arg(peer.root.join("runner"))
        .stdin(File::open(peer.root.join("copy-frames")).unwrap())
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&replay.stdout).contains(r#""type":"attempt""#));
    assert!(matches!(listener.accept(),Err(e) if e.kind()==std::io::ErrorKind::WouldBlock));
}
