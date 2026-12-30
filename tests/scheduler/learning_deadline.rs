use crate::collection::{await_value, checked, command, database};
use crate::common::{Fixture, binary};
use crate::learning::attach;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

fn next_test(listener: &TcpListener) -> TcpStream {
    let end = Instant::now() + Duration::from_secs(30);
    loop {
        match listener.accept() {
            Ok((mut stream, _)) => {
                stream
                    .set_read_timeout(Some(Duration::from_secs(15)))
                    .unwrap();
                let mut byte = [0];
                stream.read_exact(&mut byte).unwrap();
                assert_eq!(&byte, b"B");
                return stream;
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < end => {
                std::thread::sleep(Duration::from_millis(10))
            }
            Err(e) => panic!("waiting for the next pytest process: {e}"),
        }
    }
}

fn batch(f: &Fixture, repo: &Path, env: &str, options: &[&str]) -> String {
    checked(
        command(f, repo, env, &["batch", "submit"])
            .arg("--all")
            .args(options)
            .output()
            .unwrap(),
    )
    .trim()
    .to_owned()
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

fn gated_repo(f: &Fixture, name: &str) -> (TcpListener, std::path::PathBuf) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let repo = f.root.join(name);
    std::fs::create_dir(&repo).unwrap();
    let port = listener.local_addr().unwrap().port();
    std::fs::write(repo.join("test_deadline.py"),format!("import socket\ndef test_gate():\n    with socket.create_connection(('127.0.0.1',{port}),timeout=45) as c:\n        c.sendall(b'B')\n        assert c.recv(1)==b'G'\n")).unwrap();
    (listener, repo)
}

fn measured_reference(
    f: &Fixture,
    repo: &Path,
    env: &str,
    listener: &TcpListener,
) -> (String, u64) {
    let reference = batch(f, repo, env, &[]);
    let mut first = next_test(listener);
    // Establish a measurable window for the real monotonic deadline.
    std::thread::sleep(Duration::from_millis(250));
    first.write_all(b"G").unwrap();
    cli(f, &["batch", "wait", &reference]);
    await_value(f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    let (test, nanos): (String, f64) = database(f)
        .query_row(
            "SELECT a.test_id,m.duration_ns FROM learning_latest m JOIN runtime_aliases a ON a.runtime_key=m.test WHERE m.host='fixture'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    (test, nanos.ceil() as u64)
}

fn python() -> String {
    std::env::var("SHARDPACER_TEST_PYTEST").unwrap_or_else(|_| "/usr/bin/python3".into())
}

#[test]
fn the_deadline_requires_a_safe_current_replacement_and_survives_controller_restart() {
    let f = Fixture::new(1);
    f.add();
    let peer = Fixture::new(1);
    let (listener, repo) = gated_repo(&f, "deadline");
    let python = python();
    let db = database(&f);
    let (test, reference_ns) = measured_reference(&f, &repo, &python, &listener);
    attach(&f, &peer, "second");
    let protected = batch(&f, &repo, &python, &["--no-retry"]);
    let mut must_finish = next_test(&listener);
    cli(&f, &["config", "set", "learning_excess_timeout", "0"]);
    // The local test already reached its body, so this is strictly beyond its cutoff.
    std::thread::sleep(Duration::from_nanos(reference_ns) + Duration::from_millis(60));
    assert_eq!(
        db.query_row("SELECT count(*) FROM learning_stops", [], |r| r
            .get::<_, usize>(0))
            .unwrap(),
        0
    );
    must_finish.write_all(b"G").unwrap();
    cli(&f, &["batch", "wait", &protected]);
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    cli(
        &f,
        &[
            "timing",
            "remeasure",
            "--repo",
            repo.to_str().unwrap(),
            "--test-id",
            &test,
            "--runner",
            "second",
            "--env",
            &python,
        ],
    );
    cli(&f, &["config", "set", "learning_excess_timeout", "30"]);
    let regular = batch(&f, &repo, &python, &[]);
    let mut slow = next_test(&listener);
    // Restart while the original test owns the only result path for its batch.
    f.stop_controller();
    f.start_controller();
    cli(&f, &["config", "set", "learning_excess_timeout", "0"]);
    let mut replacement = next_test(&listener);
    let mut eof = [0];
    assert_eq!(slow.read(&mut eof).unwrap(), 0);
    let (host,outcome,confirmed,active,reason,target,quality):(String,String,bool,bool,String,String,String)=
        db.query_row("SELECT c.host,json_extract(r.delivery,'$.outcome'),s.confirmed,k.active,s.reason,route.host,json_extract(t.runtime,'$.quality')
            FROM learning_stops s JOIN learning_stop_routes route USING(attempt) JOIN learning_context c USING(attempt)
            JOIN results r ON r.attempt_id=s.attempt JOIN timings t ON t.attempt_id=r.attempt_id JOIN runner_bookings k USING(attempt)
            JOIN attempts a ON a.attempt_id=s.attempt WHERE a.batch_id=?",[&regular],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?))).unwrap();
    assert_eq!(
        (host.as_str(), outcome.as_str(), confirmed, active),
        ("second", "aborted", true, false)
    );
    assert_eq!(
        (reason.as_str(), target.as_str(), quality.as_str()),
        (
            "reserved_sequential_replacement",
            "fixture",
            "incomplete/censored"
        )
    );
    let chosen: (String, String) = db
        .query_row(
            "SELECT json_extract(start,'$.purpose'),json_extract(start,'$.host_id') FROM attempts
        WHERE batch_id=? ORDER BY rowid DESC LIMIT 1",
            [&regular],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(chosen, ("retry".into(), "fixture".into()));
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM winners WHERE batch_id=?",
            [&regular],
            |r| r.get::<_, usize>(0)
        )
        .unwrap(),
        0
    );
    replacement.write_all(b"G").unwrap();
    cli(&f, &["batch", "wait", &regular]);
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM attempts WHERE batch_id=?",
            [&regular],
            |r| r.get::<_, usize>(0)
        )
        .unwrap(),
        2
    );
    assert_eq!(
        db.query_row("SELECT count(*) FROM learning_replacements", [], |r| r
            .get::<_, usize>(0))
            .unwrap(),
        0
    );
    let raw: String = db
        .query_row(
            "SELECT r.delivery FROM learning_stops s JOIN results r ON r.attempt_id=s.attempt",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let observed: u64 = db.query_row(
        "SELECT r.observed_at_ms FROM learning_stops s JOIN results r ON r.attempt_id=s.attempt",
        [], |row| row.get(0),
    ).unwrap();
    f.stop_controller();
    f.start_controller();
    for _ in 0..2 {
        let reply = f.call(&shardpacer::protocol::Request::Result(
            serde_json::from_str(&raw).unwrap(),
        ));
        assert!(
            matches!(reply, shardpacer::protocol::Reply::Ack(_)),
            "{reply:?}"
        );
    }
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM winners WHERE batch_id=?",
            [&regular],
            |r| r.get::<_, usize>(0)
        )
        .unwrap(),
        1
    );
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM learning_marks WHERE requested=0",
            [],
            |r| r.get::<_, usize>(0)
        )
        .unwrap(),
        1
    );
    let history: serde_json::Value = serde_json::from_str(&cli(
        &f,
        &[
            "--json",
            "timing",
            "list",
            "--repo",
            repo.to_str().unwrap(),
            "--runner",
            "second",
        ],
    ))
    .unwrap();
    let attempt = history["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["batch"] == regular)
        .unwrap();
    assert_eq!(attempt["learning_cutoff"]["replacement_runner"], "fixture");
    assert_eq!(attempt["sample_reason"], "incomplete");
    assert_eq!(attempt["junit_reported_zero"], false);
    let text = cli(
        &f,
        &[
            "timing",
            "list",
            "--repo",
            repo.to_str().unwrap(),
            "--runner",
            "second",
        ],
    );
    assert!(text.contains("Excluded · Incomplete measurement"), "{text}");
    assert!(text.contains(r#""Measured duration": "Unknown""#), "{text}");
    let show: serde_json::Value =
        serde_json::from_str(&cli(&f, &["batch", "show", "--json", &regular])).unwrap();
    let l = &show["timing"]["learning"];
    assert_eq!(l["marked_attempts"], 1, "{l}");
    assert_eq!(l["incomplete"], 1);
    assert_eq!(l["new_pairs"], 0);
    assert_eq!(attempt["measured_series_sample"], false);
    assert_eq!(attempt["observed_at_unix_ms"].as_u64(), Some(observed));
    assert!(attempt["age_ms"].as_u64().is_some());
    assert_eq!(
        attempt["learning_cutoff"]["reference_nanos"].as_u64(),
        Some(reference_ns)
    );
}

#[test]
fn an_idle_deadline_or_a_newly_freed_reference_slot_wakes_the_scheduler() {
    for busy_reference in [false, true] {
        let f = Fixture::new(1);
        f.add();
        let other = Fixture::new(1);
        let (listener, repo) = gated_repo(&f, "bounded");
        let python = python();
        let db = database(&f);
        let (_, ns) = measured_reference(&f, &repo, &python, &listener);
        let holder = busy_reference.then(|| {
            let (gate, path) = gated_repo(&f, "other-work");
            (batch(&f, &path, &python, &[]), next_test(&gate))
        });
        attach(&f, &other, "second");
        cli(&f, &["config", "set", "learning_excess_timeout", "0"]);
        let tested = batch(&f, &repo, &python, &["--priority", "10"]);
        let mut original = next_test(&listener);
        if let Some((other, mut occupied)) = holder {
            std::thread::sleep(Duration::from_nanos(ns) + Duration::from_millis(60));
            assert_eq!(
                db.query_row("SELECT count(*) FROM learning_stops", [], |r| r
                    .get::<_, usize>(0))
                    .unwrap(),
                0
            );
            occupied.write_all(b"G").unwrap();
            cli(&f, &["batch", "wait", &other]);
        }
        let mut replacement = next_test(&listener);
        let mut byte = [0];
        assert_eq!(original.read(&mut byte).unwrap(), 0);
        let (elapsed, reference): (u64, u64) = db
            .query_row(
                "SELECT elapsed_ns,reference_ns FROM learning_stops WHERE confirmed=1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(reference, ns);
        assert!(elapsed >= ns);
        replacement.write_all(b"G").unwrap();
        cli(&f, &["batch", "wait", &tested]);
        await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM attempts WHERE batch_id=?",
                [&tested],
                |r| r.get::<_, usize>(0)
            )
            .unwrap(),
            2
        );
    }
}

#[test]
fn a_changed_reference_environment_protects_the_original_and_allows_another_measured_runner() {
    const ENV: &str = "learning-env";
    let interpreter = python();
    let alias = |f: &Fixture| {
        let directory = f.registration.state.as_ref().unwrap().join("environments");
        std::fs::create_dir_all(&directory).unwrap();
        let entry = directory.join(ENV);
        std::os::unix::fs::symlink(&interpreter, &entry).unwrap();
        entry
    };
    for with_alternate in [false, true] {
        let f = Fixture::new(1);
        let reference_alias = alias(&f);
        f.add();
        let (listener, repo) = gated_repo(&f, "changed-env");
        let (_, nanos) = measured_reference(&f, &repo, ENV, &listener);
        let second_reference = with_alternate.then(|| {
            let other = Fixture::new(1);
            alias(&other);
            attach(&f, &other, "alternate");
            let calibration = batch(&f, &repo, ENV, &[]);
            let mut work = next_test(&listener);
            // Give the alternate a real, distinct and slightly slower reference.
            std::thread::sleep(Duration::from_nanos(nanos) + Duration::from_millis(180));
            work.write_all(b"G").unwrap();
            cli(&f, &["batch", "wait", &calibration]);
            await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
            other
        });
        let slow = Fixture::new(1);
        alias(&slow);
        attach(&f, &slow, "unmeasured");
        let current = batch(&f, &repo, ENV, &[]);
        let mut original = next_test(&listener);
        std::fs::remove_file(&reference_alias).unwrap();
        if let Some(changed) = ["SHARDPACER_TEST_PYTEST_MIN", "SHARDPACER_TEST_PYTEST_REF"]
            .iter()
            .filter_map(std::env::var_os)
            .find(|p| Path::new(p) != Path::new(&interpreter))
        {
            std::os::unix::fs::symlink(changed, &reference_alias).unwrap();
        }
        cli(&f, &["config", "set", "learning_excess_timeout", "0"]);
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            let log = std::fs::read_to_string(f.root.join("controller/service.log")).unwrap();
            if log.contains("replacement check on fixture") {
                break;
            }
            assert!(Instant::now() < end, "no failed reference check: {log}");
            std::thread::sleep(Duration::from_millis(10));
        }
        let count = |sql: &str| {
            database(&f)
                .query_row(sql, [], |r| r.get::<_, usize>(0))
                .unwrap()
        };
        if second_reference.is_some() {
            let mut replacement = next_test(&listener);
            let mut eof = [0];
            assert_eq!(original.read(&mut eof).unwrap(), 0);
            let proof:(String,String,String)=database(&f).query_row(
                "SELECT s.reference_host,route.host,json_extract(a.start,'$.host_id')
                 FROM learning_stops s JOIN learning_stop_routes route ON route.attempt=s.attempt
                 JOIN attempts a ON a.batch_id=? AND json_extract(a.start,'$.purpose')='retry' WHERE s.confirmed",
                [&current],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap();
            assert_eq!(
                proof,
                ("alternate".into(), "alternate".into(), "alternate".into())
            );
            replacement.write_all(b"G").unwrap();
        } else {
            assert_eq!(count("SELECT count(*) FROM learning_issued"), 0);
            assert_eq!(count("SELECT count(*) FROM learning_marks"), 0);
            original.write_all(b"G").unwrap();
        }
        cli(&f, &["batch", "wait", &current]);
        await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
        let attempts: usize = database(&f)
            .query_row(
                "SELECT count(*) FROM attempts WHERE batch_id=?",
                [&current],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(attempts, if with_alternate { 2 } else { 1 });
        assert_eq!(
            count("SELECT count(*) FROM learning_stops"),
            usize::from(with_alternate)
        );
        assert_eq!(count("SELECT count(*) FROM learning_replacements"), 0);
    }
}

#[test]
fn urgent_discovery_waits_for_the_actual_slot_when_a_replacement_check_loses_priority() {
    let f = Fixture::new(1);
    f.add();
    let peer = Fixture::new(1);
    let (bodies, repo) = gated_repo(&f, "low-priority");
    let (high_bodies, high_repo) = gated_repo(&f, "urgent");
    let collections = TcpListener::bind("127.0.0.1:0").unwrap();
    collections.set_nonblocking(true).unwrap();
    let port = collections.local_addr().unwrap().port();
    std::fs::write(repo.join("conftest.py"),format!("import socket\ndef pytest_collection_finish(session):\n    if session.config.option.collectonly:\n        with socket.create_connection(('127.0.0.1',{port}),timeout=45) as c:\n            c.sendall(b'B')\n            assert c.recv(1)==b'G'\n")).unwrap();
    let env = python();
    let submit_low = || {
        std::thread::scope(|scope| {
            let submission = scope.spawn(|| batch(&f, &repo, &env, &["--priority", "1"]));
            next_test(&collections).write_all(b"G").unwrap();
            submission.join().unwrap()
        })
    };
    let baseline = submit_low();
    let mut regular = next_test(&bodies);
    std::thread::sleep(Duration::from_millis(150));
    regular.write_all(b"G").unwrap();
    cli(&f, &["batch", "wait", &baseline]);
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    attach(&f, &peer, "slow");
    let low = submit_low();
    let mut original = next_test(&bodies);
    cli(&f, &["config", "set", "learning_excess_timeout", "0"]);
    let mut check = next_test(&collections);
    await_value(&f, "SELECT count(*) FROM learning_replacements", 1);
    std::thread::scope(|scope| {
        let high = scope.spawn(|| batch(&f, &high_repo, &env, &["--priority", "100"]));
        // The promise can be withdrawn, although the SSH process is still collecting.
        await_value(&f, "SELECT count(*) FROM learning_replacements", 0);
        await_value(
            &f,
            "SELECT count(*) FROM collection_queue WHERE priority=100",
            1,
        );
        let status: serde_json::Value =
            serde_json::from_str(&cli(&f, &["--json", "runner", "show", "fixture"])).unwrap();
        assert_eq!(status["occupied"], 1);
        assert_eq!(status["free_slots"], 0);
        check.write_all(b"G").unwrap();
        let high = high.join().unwrap();
        let mut urgent = next_test(&high_bodies);
        await_value(&f, "SELECT count(*) FROM learning_issued", 0);
        original.write_all(b"G").unwrap();
        cli(&f, &["batch", "wait", &low]);
        urgent.write_all(b"G").unwrap();
        cli(&f, &["batch", "wait", &high]);
    });
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    await_value(&f, "SELECT count(*) FROM winners", 3);
    await_value(&f, "SELECT count(*) FROM attempts", 3);
    await_value(&f, "SELECT count(*) FROM learning_stops", 0);
}
