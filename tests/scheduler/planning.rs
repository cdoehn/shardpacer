use crate::collection::{await_value, checked, command, database};
use crate::learning::{attach, run_batch};
use crate::{Fixture, binary};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

pub(crate) fn python() -> String {
    std::env::var("SHARDPACER_TEST_PYTEST").unwrap_or_else(|_| "/usr/bin/python3".into())
}
pub(crate) fn cli(f: &Fixture, args: &[&str]) -> String {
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
    let inserted=db.execute("INSERT OR REPLACE INTO learning_latest(test,host,profile,environment,duration_ns,samples)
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

pub(crate) fn step(listener: &TcpListener, byte: u8) -> TcpStream {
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

/// The fixture withholds the first reply across a controller restart. It
/// captures exactly the bytes sent by the server, including the block.
fn lost_start(accepted: bool) {
    use std::fs::{self, File};
    use std::os::unix::fs::PermissionsExt;
    let mut f = Fixture::new(1);
    let peer = Fixture::new(1);
    let control = File::create(f.root.join("gate")).unwrap();
    control.lock().unwrap();
    let wrapper = f.root.join("hold-one-session");
    let script = r#"#!/bin/sh
set -eu
IFS= read -r message || exit 0
case "$message" in
    *'"type":"block_session"'*)
        if mkdir 'RUN/first' 2>/dev/null; then
            printf '%s\n' '{"version":1,"type":"send_blocks"}'
            IFS= read -r block
            printf '%s\n' "$message" "$block" > 'RUN/frames'
            if [ "ACCEPT" = yes ]; then 'BINARY' "$@" < 'RUN/frames' > 'RUN/accepted'; fi
            touch 'RUN/held'
            flock -s -w 60 'RUN/gate' true
            exit 0
        fi ;;
esac
{ printf '%s\n' "$message"; cat; } | 'BINARY' "$@"
"#;
    let quote = |s: &str| s.replace('\'', "'\\''");
    fs::write(
        &wrapper,
        script
            .replace("BINARY", &quote(binary()))
            .replace("RUN", &quote(f.root.to_str().unwrap()))
            .replace("ACCEPT", if accepted { "yes" } else { "no" }),
    )
    .unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o700)).unwrap();
    f.registration.binary = wrapper.to_str().unwrap().into();
    f.add();
    // The test body records its process entry outside the SSH transport.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let repo = f.root.join("original");
    fs::create_dir(&repo).unwrap();
    fs::write(repo.join("test_bound.py"),format!("import socket\ndef test_bound():\n    with socket.create_connection(('127.0.0.1',{}),timeout=60) as c:\n        c.sendall(b'T')\n        assert c.recv(1)==b'G'\n",listener.local_addr().unwrap().port())).unwrap();
    let batch = checked(
        command(&f, &repo, &python(), &["batch", "submit"])
            .args(["--all", "--priority", "8", "--no-retry"])
            .output()
            .unwrap(),
    )
    .trim()
    .to_owned();
    let timeout = Instant::now() + Duration::from_secs(30);
    while !f.root.join("held").is_file() {
        assert!(
            Instant::now() < timeout,
            "start frame did not reach SSH endpoint"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let mut body = accepted.then(|| step(&listener, b'T'));
    attach(&f, &peer, "second");
    let low = f.root.join("spare");
    fs::create_dir(&low).unwrap();
    fs::write(low.join("test_spare.py"), "def test_spare(): pass\n").unwrap();
    let spare = submit(&f, &low, "1");
    let db = database(&f);
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM attempts WHERE batch_id=?",
            [&spare],
            |r| r.get::<_, usize>(0)
        )
        .unwrap(),
        0
    );
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM attempts WHERE batch_id=? AND grant_sent IS NULL",
            [&batch],
            |r| r.get::<_, usize>(0)
        )
        .unwrap(),
        1
    );
    f.stop_controller();
    // Only the registered SSH agent uses the stream wrapper.
    f.registration.binary = binary().into();
    f.start_controller();
    control.unlock().unwrap();
    if body.is_none() {
        body = Some(step(&listener, b'T'));
    }
    if accepted {
        await_value(
            &f,
            &format!("SELECT count(*) FROM winners WHERE batch_id='{spare}'"),
            1,
        );
    }
    body.unwrap().write_all(b"G").unwrap();
    cli(&f, &["batch", "wait", &batch]);
    cli(&f, &["batch", "wait", &spare]);
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    let host:String=db.query_row("SELECT json_extract(a.start,'$.host_id') FROM winners w JOIN attempts a USING(attempt_id) WHERE w.batch_id=?", [&batch],|r|r.get(0)).unwrap();
    assert_eq!(host, if accepted { "fixture" } else { "second" });
    // A fresh agent sees the same durable acceptance or revocation on replay.
    for _ in 0..2 {
        let reply = Command::new(binary())
            .args(["runner-agent", "--state"])
            .arg(f.root.join("runner"))
            .stdin(File::open(f.root.join("frames")).unwrap())
            .output()
            .unwrap();
        let reply = String::from_utf8(reply.stdout).unwrap();
        assert!(
            reply.contains(if accepted {
                r#""type":"attempt""#
            } else {
                "grant_revoked"
            }),
            "{reply}"
        );
    }
    assert!(matches!(listener.accept(),Err(e) if e.kind()==std::io::ErrorKind::WouldBlock));
    let remote = rusqlite::Connection::open(f.root.join("runner/runner.sqlite3")).unwrap();
    assert_eq!(
        remote
            .query_row("SELECT count(*) FROM revoked", [], |r| r.get::<_, usize>(0))
            .unwrap(),
        usize::from(!accepted)
    );
}
#[test]
fn revoked_undelivered_start_allows_one_process_on_the_other_host() {
    lost_start(false);
}
#[test]
fn accepted_start_survives_lost_reply_and_replay_without_a_second_process() {
    lost_start(true);
}

#[test]
fn a_free_runner_finishes_the_slowed_batch_earlier_than_the_fixed_assignment() {
    // All three selections, measured priors and test bodies are identical in
    // both runs. The reference runner drains after accepting its only fixed job.
    let f = Fixture::new(1);
    let peer = Fixture::new(1);
    f.add();
    attach(&f, &peer, "second");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let repo = f.root.join("controlled");
    std::fs::create_dir(&repo).unwrap();
    for tag in ['A', 'B', 'C'] {
        std::fs::write(repo.join(format!("test_{tag}.py")),format!("import socket,time\ndef test_case():\n    with socket.create_connection(('127.0.0.1',{}),timeout=30) as c:\n        c.sendall(b'{tag}')\n        assert c.recv(1)==b'G'\n    if '{tag}'=='C': time.sleep(1)\n",listener.local_addr().unwrap().port())).unwrap();
    }
    let receive = || receive_tag(&listener);
    let warmup = submit(&f, &repo, "0");
    for _ in 0..3 {
        receive().1.write_all(b"G").unwrap();
    }
    cli(&f, &["batch", "wait", &warmup]);
    let db = database(&f);
    let mut measurements = Vec::new();
    for fixed in [false, true] {
        await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
        seed_runtimes(&db, &warmup);
        let batch = submit(&f, &repo, "0");
        let mut started = std::collections::BTreeMap::new();
        for _ in 0..2 {
            let (tag, body) = receive();
            assert!(started.insert(tag, body).is_none());
        }
        let mut slower = started.remove(&b'A').unwrap();
        let mut other = started.remove(&b'B').unwrap();
        if fixed {
            assert!(matches!(
                f.call(&shardpacer::protocol::Request::RunnerRemove {
                    host: "second".to_owned().try_into().unwrap()
                }),
                shardpacer::protocol::Reply::Runner(_)
            ));
        }
        let origin = shardpacer::clock::Clock::linux().unwrap().now();
        let until = Instant::now() + Duration::from_secs(2);
        other.write_all(b"G").unwrap();
        if !fixed {
            let (tag, mut body) = receive();
            assert_eq!(tag, b'C');
            body.write_all(b"G").unwrap();
        }
        std::thread::sleep(until.saturating_duration_since(Instant::now()));
        slower.write_all(b"G").unwrap();
        if fixed {
            let (tag, mut body) = receive();
            assert_eq!(tag, b'C');
            body.write_all(b"G").unwrap();
        }
        cli(&f, &["batch", "wait", &batch]);
        let (total,final_stamp,count,actual_host):(u64,u64,u64,String)=db.query_row("SELECT max(json_extract(r.durable,'$.nanos'))-json_extract(b.received,'$.nanos'),
            max(json_extract(r.durable,'$.nanos')),count(*),max(CASE WHEN json_extract(a.start,'$.selector') LIKE 'test_C.%' THEN json_extract(a.start,'$.host_id') END)
            FROM attempts a JOIN results r USING(attempt_id) JOIN batches b USING(batch_id) WHERE a.batch_id=? AND json_extract(a.start,'$.purpose')='regular'",
            [&batch],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).unwrap();
        assert_eq!(count, 3);
        assert_eq!(actual_host, if fixed { "fixture" } else { "second" });
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM attempts WHERE batch_id=?",
                [&batch],
                |r| r.get::<_, usize>(0)
            )
            .unwrap(),
            3
        );
        let after_brake = final_stamp - origin.nanos;
        println!(
            "slow_host fixed={fixed} processes={count} last_host={actual_host} batch_ns={total} brake_to_durable_ns={after_brake}"
        );
        measurements.push(after_brake);
    }
    assert!(measurements[0] < measurements[1], "{measurements:?}");
}

fn receive_tag(listener: &TcpListener) -> (u8, TcpStream) {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        match listener.accept() {
            Ok((mut stream, _)) => {
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut tag = [0];
                stream.read_exact(&mut tag).unwrap();
                break (tag[0], stream);
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(5))
            }
            Err(e) => panic!("missing process entry: {e}"),
        }
    }
}

fn seed_runtimes(db: &rusqlite::Connection, warmup: &str) {
    let count=db.execute("INSERT OR REPLACE INTO learning_latest(test,host,profile,environment,duration_ns,samples)
            SELECT c.test,h.host,h.hardware||'/',c.environment,10000000000.0 * CASE
            WHEN json_extract(a.start,'$.selector') LIKE 'test_A.%' THEN CASE h.host WHEN 'fixture' THEN 9 ELSE 90 END
            WHEN json_extract(a.start,'$.selector') LIKE 'test_B.%' THEN CASE h.host WHEN 'fixture' THEN 80 ELSE 8 END
            ELSE CASE h.host WHEN 'fixture' THEN 2 ELSE 6 END END,1
            FROM attempts a JOIN learning_context c ON c.attempt=a.attempt_id CROSS JOIN learning_hosts h WHERE a.batch_id=?",[warmup]).unwrap();
    assert_eq!(count, 6);
}

#[test]
fn monitor_reforecasts_a_batch_when_work_moves_between_two_ssh_runners() {
    use shardpacer::monitor::{BatchView, Status};
    let f = Fixture::new(1);
    let peer = Fixture::new(1);
    f.add();
    attach(&f, &peer, "second");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let repo = f.root.join("monitor-eta");
    std::fs::create_dir(&repo).unwrap();
    for tag in ['A', 'B', 'C'] {
        std::fs::write(repo.join(format!("test_{tag}.py")),format!("import socket\ndef test_case():\n    with socket.create_connection(('127.0.0.1',{}),timeout=30) as c:\n        c.sendall(b'{tag}')\n        assert c.recv(1)==b'G'\n",listener.local_addr().unwrap().port())).unwrap();
    }
    let warm = submit(&f, &repo, "0");
    for _ in 0..3 {
        receive_tag(&listener).1.write_all(b"G").unwrap();
    }
    cli(&f, &["batch", "wait", &warm]);
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    seed_runtimes(&database(&f), &warm);
    let id = submit(&f, &repo, "7");
    let mut started = std::collections::BTreeMap::new();
    for _ in 0..2 {
        let (tag, body) = receive_tag(&listener);
        started.insert(tag, body);
    }
    let mut slow = started.remove(&b'A').unwrap();
    let mut early = started.remove(&b'B').unwrap();
    let sample = |remaining: u64| -> BatchView {
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let v: Status = serde_json::from_str(&cli(&f, &["--json", "status"])).unwrap();
            if let Some(b) = v.batches.iter().find(|b| {
                b.batch_id.as_str() == id
                    && b.remaining_tests == remaining
                    && b.running_attempts == 2
                    && b.remaining_ms.is_some()
            }) {
                assert_eq!(b.occupied_slots, 2);
                assert_eq!(v.focus.batch_id.as_ref().unwrap(), &b.batch_id);
                assert_eq!(
                    v.observed_unix_ms + b.remaining_ms.unwrap(),
                    b.estimated_finish_unix_ms.unwrap()
                );
                let public: serde_json::Value =
                    serde_json::from_str(&cli(&f, &["--json", "batch", "show", &id])).unwrap();
                let completion = &public["completion"];
                assert_eq!(completion["remaining_tests"], remaining);
                let finish = completion["estimated_finish_unix_ms"].as_u64().unwrap();
                // Both readers see the same work until the controlled fixture receives its release.
                assert!(
                    finish.abs_diff(b.estimated_finish_unix_ms.unwrap()) < 1200,
                    "{b:?} vs {completion}"
                );
                assert!(completion["remaining_ms"].is_u64() && completion["wait_reason"].is_null());
                return b.clone();
            }
            assert!(
                Instant::now() < deadline,
                "status never reached {remaining}: {v:?}"
            );
            std::thread::sleep(Duration::from_millis(40));
        }
    };
    let before = sample(3);
    early.write_all(b"G").unwrap();
    let mut stolen = step(&listener, b'C');
    let after = sample(2);
    // With A still running, C's completion on the other host removes ~20 s
    // of predicted work from A's lane. A ticking wall clock cannot explain it.
    assert!(
        after.estimated_finish_unix_ms.unwrap() + 10_000 < before.estimated_finish_unix_ms.unwrap(),
        "{before:?} {after:?}"
    );
    assert!(after.remaining_ms.unwrap() + 10_000 < before.remaining_ms.unwrap());
    assert_eq!(database(&f).query_row("SELECT k.host FROM runner_bookings k JOIN attempts a ON a.attempt_id=k.attempt WHERE a.batch_id=? AND json_extract(a.start,'$.selector') LIKE 'test_C.%'",[&id],|r|r.get::<_,String>(0)).unwrap(),"second");
    stolen.write_all(b"G").unwrap();
    slow.write_all(b"G").unwrap();
    cli(&f, &["batch", "wait", &id]);
}

#[test]
fn one_known_long_test_is_dispatched_before_the_cold_queue_across_four_hosts() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("partial");
    std::fs::create_dir(&repo).unwrap();
    std::fs::write(repo.join("test_z.py"), "def test_long(): pass\n").unwrap();
    let first = run_batch(&f, &repo, &python());
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    let db = database(&f);
    assert_eq!(
        db.execute(
            "UPDATE learning_latest SET duration_ns=60000000000 WHERE host='fixture'",
            []
        )
        .unwrap(),
        1
    );
    let other = [Fixture::new(1), Fixture::new(1), Fixture::new(1)];
    for (runner, name) in other.iter().zip(["b", "c", "d"]) {
        attach(&f, runner, name);
    }
    // Real requests and processes. Only the single historical 60 s cost is seeded.
    std::fs::write(
        repo.join("test_z.py"),
        "import time\ndef test_long(): time.sleep(2)\n",
    )
    .unwrap();
    for i in 0..12 {
        std::fs::write(
            repo.join(format!("test_{i:02}.py")),
            format!("def test_unknown_{i}(): pass\n"),
        )
        .unwrap();
    }
    let started = Instant::now();
    let next = run_batch(&f, &repo, &python());
    let wall = started.elapsed();
    let (grant,confirmed,complete,domains):(u64,Option<u64>,u64,bool)= db.query_row("SELECT
        min(CASE WHEN json_extract(a.start,'$.selector')='test_z.py::test_long' THEN json_extract(a.ready,'$.nanos') END) - json_extract(b.received,'$.nanos'),
        min(CASE WHEN json_extract(a.start,'$.selector')='test_z.py::test_long' THEN json_extract(c.started,'$.nanos') END) - json_extract(b.received,'$.nanos'),
        max(json_extract(r.durable,'$.nanos')) - json_extract(b.received,'$.nanos'),
        min(json_extract(b.received,'$.domain')=json_extract(r.durable,'$.domain')
            AND json_extract(b.received,'$.domain')=json_extract(a.ready,'$.domain')
            AND (c.started IS NULL OR json_extract(b.received,'$.domain')=json_extract(c.started,'$.domain')))
        FROM attempts a JOIN results r USING(attempt_id) JOIN batches b ON a.batch_id=b.batch_id
        JOIN learning_context c ON c.attempt=a.attempt_id WHERE a.batch_id=? GROUP BY b.batch_id", [&next],
        |r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).unwrap();
    assert!(domains);
    assert_ne!(first, next);
    let (position,host,purpose):(usize,String,String)=db.query_row(
        "WITH issued AS (SELECT row_number() OVER (ORDER BY rowid) AS pos,start FROM attempts WHERE batch_id=?)
         SELECT pos,json_extract(start,'$.host_id'),json_extract(start,'$.purpose') FROM issued
         WHERE json_extract(start,'$.selector')='test_z.py::test_long'",[&next],
         |r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap();
    eprintln!(
        "one known test: grant {position}/13, host {host}, purpose {purpose}, long grant {grant} ns, confirmed {confirmed:?} ns, last durable {complete} ns, wall {wall:?}"
    );
    assert!(position <= 4, "known test deferred until grant {position}");
    assert_ne!(host, "fixture");
    assert_eq!(purpose, "learning");
    assert!(confirmed.is_some_and(|start| start >= grant && start <= complete));
    let counts: (usize, usize) = db
        .query_row(
            "SELECT count(*),count(DISTINCT test_id) FROM attempts WHERE batch_id=?",
            [&next],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(counts, (13, 13));
    assert_eq!(db.query_row("SELECT count(*) FROM learning_latest WHERE test=(SELECT test FROM learning_context JOIN attempts ON attempt_id=attempt WHERE batch_id=?)",[&first],|r|r.get::<_,usize>(0)).unwrap(),2);
}
