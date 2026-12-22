//! Real SSH runner, real supervisor and independent SQLite lock owner.
use crate::common::{Fixture, binary};
use rusqlite::Connection;
use shardpacer::{
    domain::digest,
    protocol::{self, Reply, Request},
    runner::{AgentReply, Operation},
};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

fn blocked(seconds: u64, crash: bool) {
    let f = Fixture::new(1);
    let root = f.root.join("runner");
    shardpacer::service::create_state(&root).unwrap();
    let mut writer = Command::new(binary())
        .arg("runner-writer")
        .arg(&root)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut ready = String::new();
    BufReader::new(writer.stdout.take().unwrap())
        .read_line(&mut ready)
        .unwrap();
    assert_eq!(ready.trim(), "READY");
    f.add();
    let gate = TcpListener::bind("127.0.0.1:0").unwrap();
    gate.set_nonblocking(true).unwrap();
    let (a,job)=f.grant(&format!("import socket\ndef test_case():\n    with socket.create_connection(('127.0.0.1',{}),timeout=30) as c:\n        c.sendall(b'x')\n        assert c.recv(1)==b'y'\n",gate.local_addr().unwrap().port()),"locked","one");
    let r = f.call(&Request::RunnerStart {
        grant: Box::new(a.clone()),
        job,
    });
    assert!(matches!(r, Reply::RunnerAttempt { .. }), "{r:?}");
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut peer = loop {
        if let Ok((stream, _)) = gate.accept() {
            break stream;
        }
        assert!(Instant::now() < deadline, "no test start");
        std::thread::sleep(Duration::from_millis(10));
    };
    peer.read_exact(&mut [0]).unwrap();
    let lock = Connection::open(root.join("runner.sqlite3")).unwrap();
    lock.execute_batch("BEGIN IMMEDIATE").unwrap();
    peer.write_all(b"y").unwrap();
    let pending = root
        .join(format!("attempt-{}", digest(b"locked")))
        .join("sealed-result.json");
    while !pending.exists() {
        assert!(Instant::now() < deadline, "missing durable pending result");
        std::thread::sleep(Duration::from_millis(10));
    }
    let report = || {
        let mut p = Command::new(binary())
            .args(["runner-agent", "--state"])
            .arg(&root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        protocol::write(&mut p.stdin.take().unwrap(), &Operation::Resources).unwrap();
        let reply = p.wait_with_output().unwrap();
        match protocol::read::<AgentReply>(&mut reply.stdout.as_slice()).unwrap() {
            Some(AgentReply::Resources(v)) => v.database,
            other => panic!("resource reply {other:?}"),
        }
    };
    // The marker is visible before directory fsync and SQLite's first busy callback.
    // Use the writer's own wait time for both the pause threshold and longer probes.
    let target_ms = seconds.max(1) * 1000;
    let deadline = Instant::now() + Duration::from_secs(seconds + 30);
    let state = loop {
        let state = report();
        assert!(
            Instant::now() < deadline,
            "writer did not observe the lock: {state:?}"
        );
        assert_eq!(state.paused, state.waiting_ms >= 1000, "{state:?}");
        if state.waiting_ms >= target_ms {
            break state;
        }
        let delay_ms = match state.waiting_ms {
            0 => 10,
            ms @ 1..=999 => 1000 - ms,
            ms => target_ms - ms,
        };
        std::thread::sleep(Duration::from_millis(delay_ms));
    };
    assert!(
        state.connected && state.paused && state.retries > 1 && state.contentions > 0,
        "{state:?}"
    );
    assert_eq!(
        lock.query_row(
            "SELECT count(*) FROM jobs WHERE ack IS NOT NULL OR result IS NOT NULL",
            [],
            |row| row.get::<_, usize>(0)
        )
        .unwrap(),
        0
    );
    if crash {
        writer.kill().unwrap();
        writer.wait().unwrap();
        f.stop_controller();
    }
    lock.execute_batch("ROLLBACK").unwrap();
    if crash {
        f.start_controller();
    }
    f.until_released(&a);
    f.verify_pass(&a);
    assert!(!report().paused);
    assert!(!pending.exists());
    assert!(gate.accept().is_err(), "restarted a completed test");
    assert_eq!(lock.query_row("SELECT count(*) FROM jobs WHERE phase='released' AND ack IS NOT NULL AND result IS NULL",[],|r|r.get::<_,usize>(0)).unwrap(),1);
    if !crash {
        let _ = writer.kill();
    }
    writer.wait().unwrap();
    eprintln!(
        "database lock {seconds}s, restart {crash}, retries {}, one execution",
        state.retries
    );
}
#[test]
fn sealed_result_survives_writer_and_controller_loss() {
    blocked(1, true);
}
#[test]
fn external_database_lock_defers_only_the_commit() {
    let seconds = std::env::var("SHARDPACER_LOCK_TEST_SECONDS").unwrap_or_else(|_| "1".into());
    for value in seconds.split(',') {
        blocked(value.parse().unwrap(), false);
    }
}
