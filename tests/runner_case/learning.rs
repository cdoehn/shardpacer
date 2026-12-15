use super::{
    Fixture, binary,
    collection::{await_value, checked, command, database},
};
use shardpacer::protocol::{Reply, Request};
use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

pub(super) fn attach(control: &Fixture, other: &Fixture, name: &str) {
    checked(
        Command::new("ssh-add")
            .env("SSH_AUTH_SOCK", control._runtime.path().join("agent"))
            .arg(other.root.join("client"))
            .output()
            .unwrap(),
    );
    let mut reg = other.registration.clone();
    reg.host = name.to_owned().try_into().unwrap();
    assert!(matches!(
        control.call(&Request::RunnerAdd(reg)),
        Reply::Runner(_)
    ));
}

pub(super) fn run_batch(f: &Fixture, repo: &Path, env: &str) -> String {
    let batch = checked(
        command(f, repo, env, &["batch", "submit"])
            .arg("--all")
            .output()
            .unwrap(),
    )
    .trim()
    .to_owned();
    checked(
        Command::new(binary())
            .arg("--server")
            .arg(&f.socket)
            .args(["batch", "wait", &batch])
            .output()
            .unwrap(),
    );
    batch
}

#[test]
fn recurring_unchanged_tests_fill_three_ssh_runner_series_without_extra_attempts() {
    let f = Fixture::new(1);
    let b = Fixture::new(1);
    let c = Fixture::new(1);
    f.add();
    attach(&f, &b, "second");
    attach(&f, &c, "third");
    let repo = f.root.join("repeated");
    std::fs::create_dir(&repo).unwrap();
    std::fs::write(
        repo.join("test_series.py"),
        "def test_identity(): assert True\n",
    )
    .unwrap();
    let python =
        std::env::var("SHARDPACER_TEST_PYTEST").unwrap_or_else(|_| "/usr/bin/python3".into());
    let db = database(&f);
    let mut hosts = BTreeSet::new();
    let mut batches = BTreeSet::new();
    let mut test_ids = BTreeSet::new();
    for i in 0..4 {
        await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
        let batch = run_batch(&f, &repo, &python);
        assert!(batches.insert(batch.clone()));
        let mut query=db.prepare("SELECT c.host,a.test_id,json_extract(a.start,'$.purpose'),c.started,
            json_extract(t.runtime,'$.quality'),w.attempt_id FROM attempts a JOIN learning_context c ON c.attempt=a.attempt_id
            JOIN timings t USING(attempt_id) JOIN winners w USING(attempt_id) WHERE a.batch_id=?").unwrap();
        let rows = query
            .query_map([&batch], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                ))
            })
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        assert_eq!(rows.len(), 1);
        let (host, id, purpose, started, quality, _) = &rows[0];
        let starts: usize = db
            .query_row(
                "SELECT count(*) FROM attempts WHERE batch_id=?",
                [&batch],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(starts, 1);
        assert_eq!(quality, "measured");
        if i < 3 {
            assert!(
                hosts.insert(host.clone()),
                "reused {host} before completing coverage"
            );
            assert_eq!(purpose, "learning");
            assert!(started.is_some());
        } else {
            assert!(hosts.contains(host));
            assert_eq!(purpose, "regular");
        }
        test_ids.insert(id.clone());
        eprintln!("learned batch={batch} runner={host} purpose={purpose} starts={starts}");
    }
    assert_eq!(test_ids.len(), 1);
    let stats: (usize, usize) = db
        .query_row(
            "SELECT count(*),sum(samples) FROM learning_means",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(stats, (3, 4));
    let deviation:f64=db.query_row("WITH raw AS (
        SELECT c.test,c.host,c.profile,c.environment,avg(json_extract(t.runtime,'$.nanos')) AS mean
        FROM learning_context c JOIN timings t ON t.attempt_id=c.attempt GROUP BY c.test,c.host,c.profile,c.environment)
        SELECT max(abs(s.mean_ns-raw.mean)) FROM learning_means s JOIN raw USING(test,host,profile,environment)",[],|r|r.get(0)).unwrap();
    assert!(
        deviation <= 1.0,
        "running means disagree with measured durations by {deviation} ns"
    );

    let class = Command::new(binary())
        .arg("--server")
        .arg(&f.socket)
        .args([
            "runner",
            "set-performance",
            "third",
            "--worker",
            "worker-1",
            "--profile",
            "isolated-core",
        ])
        .output()
        .unwrap();
    checked(class);
    let test = test_ids.iter().next().unwrap();
    let timing = |args: &[&str]| {
        checked(
            Command::new(binary())
                .arg("--server")
                .arg(&f.socket)
                .arg("--json")
                .arg("timing")
                .args(args)
                .arg("--repo")
                .arg(&repo)
                .output()
                .unwrap(),
        )
    };
    for _ in 0..2 {
        let mark: serde_json::Value = serde_json::from_str(&timing(&[
            "remeasure",
            "--test-id",
            test,
            "--runner",
            "third",
            "--env",
            &python,
        ]))
        .unwrap();
        assert!(
            mark["performance"]
                .as_str()
                .unwrap()
                .ends_with("/isolated-core")
        );
        assert_eq!(mark["runner"], "third");
    }
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    f.stop_controller();
    f.start_controller();
    assert_eq!(
        db.query_row("SELECT count(*) FROM attempts", [], |r| r
            .get::<_, usize>(0))
            .unwrap(),
        4
    );
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM learning_marks WHERE requested=1",
            [],
            |r| r.get::<_, usize>(0)
        )
        .unwrap(),
        1
    );
    let fifth = run_batch(&f, &repo, &python);
    let report: serde_json::Value =
        serde_json::from_str(&timing(&["list", "--test", test, "--runner", "third"])).unwrap();
    let entries = report["entries"].as_array().unwrap();
    let last = entries.iter().find(|r| r["batch"] == fifth).unwrap();
    assert_eq!(last["purpose"], "learning");
    assert_eq!(last["runtime"]["quality"], "measured");
    assert_eq!(last["measured_series_sample"], true);
    assert!(last["observed_at_unix_ms"].as_u64().unwrap() > 0);
    assert!(last["age_ms"].as_u64().is_some());
    assert_eq!(
        db.query_row("SELECT count(*) FROM learning_marks", [], |r| r
            .get::<_, usize>(0))
            .unwrap(),
        0
    );
    assert_eq!(
        db.query_row("SELECT count(*) FROM attempts", [], |r| r
            .get::<_, usize>(0))
            .unwrap(),
        5
    );
}

#[test]
fn overlapping_required_runs_reserve_different_missing_hosts_and_keep_separate_results() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::time::{Duration, Instant};
    let f = Fixture::new(2);
    let other = Fixture::new(1);
    f.add();
    attach(&f, &other, "second");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let repo = f.root.join("concurrent");
    std::fs::create_dir(&repo).unwrap();
    std::fs::write(repo.join("test_once.py"),format!("import socket\ndef test_once():\n    with socket.create_connection(('127.0.0.1',{}),timeout=45) as c:\n        c.sendall(b'S')\n        assert c.recv(1)==b'G'\n",listener.local_addr().unwrap().port())).unwrap();
    let python =
        std::env::var("SHARDPACER_TEST_PYTEST").unwrap_or_else(|_| "/usr/bin/python3".into());
    let submit = |priority: &str| {
        checked(
            command(&f, &repo, &python, &["batch", "submit"])
                .args(["--all", "--priority", priority])
                .output()
                .unwrap(),
        )
        .trim()
        .to_owned()
    };
    let gate = || {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    stream
                        .set_read_timeout(Some(Duration::from_secs(10)))
                        .unwrap();
                    let mut b = [0];
                    stream.read_exact(&mut b).unwrap();
                    assert_eq!(&b, b"S");
                    return stream;
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(e) => panic!("{e}"),
            }
            assert!(Instant::now() < deadline, "no test at its start gate");
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    let a = submit("1");
    let mut first = gate();
    let b = submit("10");
    let mut second = gate();
    let db = database(&f);
    let counts: (usize, usize, usize) = db
        .query_row(
            "SELECT count(*),count(DISTINCT host),count(DISTINCT test) FROM learning_context",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(counts, (2, 2, 1));
    first.write_all(b"G").unwrap();
    checked(
        Command::new(binary())
            .arg("--server")
            .arg(&f.socket)
            .args(["batch", "wait", &a])
            .output()
            .unwrap(),
    );
    assert_eq!(
        db.query_row("SELECT count(*) FROM winners WHERE batch_id=?", [&b], |r| r
            .get::<_, usize>(0))
            .unwrap(),
        0
    );
    second.write_all(b"G").unwrap();
    checked(
        Command::new(binary())
            .arg("--server")
            .arg(&f.socket)
            .args(["batch", "wait", &b])
            .output()
            .unwrap(),
    );
    assert_eq!(
        db.query_row("SELECT count(*) FROM attempts", [], |r| r
            .get::<_, usize>(0))
            .unwrap(),
        2
    );
    assert_eq!(
        db.query_row("SELECT count(*) FROM winners", [], |r| r.get::<_, usize>(0))
            .unwrap(),
        2
    );
}
