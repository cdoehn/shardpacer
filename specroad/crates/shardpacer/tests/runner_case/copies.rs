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
