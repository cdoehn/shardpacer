use crate::{
    Fixture, binary,
    collection::{await_value, checked, command, database},
    common::pytest_python,
};
use serde_json::Value;
use std::fs;
use std::process::Command;

fn cli(f: &Fixture, args: &[&str]) -> std::process::Output {
    Command::new(binary())
        .arg("--server")
        .arg(&f.socket)
        .args(args)
        .output()
        .unwrap()
}
#[test]
fn second_client_recovers_durable_binary_artifact_and_detects_same_length_corruption() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    fs::write(repo.join("pytest.ini"), "[pytest]\naddopts=-s -q\n").unwrap();
    fs::write(repo.join("test_binary.py"),"import sys\ndef test_binary():\n    sys.stderr.buffer.write(bytes(range(256))*257)\n    sys.stderr.flush()\n").unwrap();
    let batch = checked(
        command(&f, &repo, &pytest_python(), &["batch", "submit"])
            .arg("--all")
            .output()
            .unwrap(),
    )
    .trim()
    .to_owned();
    checked(cli(&f, &["batch", "wait", &batch]));
    let tests: Value =
        serde_json::from_slice(&cli(&f, &["--json", "batch", "tests", &batch]).stdout).unwrap();
    let attempt = tests["tests"][0]["attempt_id"].as_str().unwrap();
    let expected = (0..257).flat_map(|_| 0..=255u8).collect::<Vec<_>>();
    let hash = shardpacer::domain::digest(&expected);
    for restart in [false, true] {
        if restart {
            f.stop_controller();
            f.start_controller();
        }
        let reply: Value = serde_json::from_str(&checked(cli(
            &f,
            &["--json", "attempt", "artifacts", attempt],
        )))
        .unwrap();
        assert_eq!(reply["key"]["batch_id"], batch);
        assert_eq!(reply["key"]["attempt_id"], attempt);
        assert_eq!(reply["artifacts"]["stderr"]["sha256"], hash);
        let target = f.root.join(format!("received-{restart}"));
        checked(cli(
            &f,
            &[
                "artifact",
                "get",
                &hash,
                "--output",
                target.to_str().unwrap(),
            ],
        ));
        assert_eq!(fs::read(target).unwrap(), expected);
    }
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active=0", 1);
    let central = f.root.join("controller/objects").join(&hash);
    fs::write(&central, vec![42u8; expected.len()]).unwrap();
    let target = f.root.join("rejected");
    assert!(
        !cli(
            &f,
            &[
                "artifact",
                "get",
                &hash,
                "--output",
                target.to_str().unwrap()
            ]
        )
        .status
        .success()
    );
    assert!(!target.exists());
    assert_eq!(
        database(&f)
            .query_row("SELECT count(*) FROM results", [], |row| row
                .get::<_, usize>(0))
            .unwrap(),
        1
    );
}

#[test]
fn restarted_server_checks_the_original_binding_before_requesting_runner_files() {
    use shardpacer::domain::{Finish, Outcome, digest};
    use shardpacer::protocol::{Reply, Request};
    let f = Fixture::new(1);
    f.add();
    let (a, job) = f.grant("def test_case(): pass", "replay", "slot");
    let root = f.root.join("runner");
    let runner = rusqlite::Connection::open(root.join("runner.sqlite3")).unwrap();
    runner.execute_batch("CREATE TRIGGER withhold_ack BEFORE UPDATE OF ack ON jobs BEGIN SELECT RAISE(ABORT,'withheld ACK'); END;").unwrap();
    f.start_attempt(&a, &job);
    let request = Request::RunnerReconcile {
        attempt_id: a.key.attempt_id.clone(),
    };
    let end = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        match f.call(&request) {
            Reply::Error { message, .. } if message.contains("withheld ACK") => break,
            Reply::RunnerAttempt {
                response: shardpacer::runner::AgentReply::Attempt { result: None, .. },
            } => (),
            other => panic!("unexpected initial delivery {other:?}"),
        }
        assert!(std::time::Instant::now() < end);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let db = database(&f);
    let delivery = || {
        db.query_row("SELECT delivery,binding FROM results", [], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .unwrap()
    };
    let before = delivery();
    let original: Finish = serde_json::from_str(&before.0).unwrap();
    let area = root.join(format!(
        "attempt-{}",
        digest(a.key.attempt_id.as_str().as_bytes())
    ));
    let file = area.join("stdout");
    let pending = area.join("held-stdout");
    let expected = fs::read(&file).unwrap();
    assert!(!expected.is_empty());
    fs::rename(&file, &pending).unwrap();
    f.stop_controller();
    f.start_controller();
    let runner_result = |result: &Finish| {
        runner
            .execute(
                "UPDATE jobs SET result=? WHERE attempt='replay'",
                [serde_json::to_string(result).unwrap()],
            )
            .unwrap();
    };
    let mut changed_file = original.clone();
    changed_file.artifacts.get_mut("stdout").unwrap().sha256 = digest(b"different");
    let mut changed_outcome = original.clone();
    changed_outcome.outcome = Outcome::Failed;
    for changed in [changed_file, changed_outcome] {
        runner_result(&changed);
        let reply = f.call(&request);
        assert!(
            matches!(&reply,Reply::Error { code: 2, message } if message == "conflict: different content for completed attempt"),
            "{reply:?}"
        );
        assert_eq!(delivery(), before);
    }
    runner_result(&original);
    runner.execute_batch("DROP TRIGGER withhold_ack").unwrap();
    let central = f
        .root
        .join("controller/objects")
        .join(&original.artifacts["stdout"].sha256);
    fs::write(&central, vec![0; expected.len()]).unwrap();
    assert!(matches!(f.call(&request), Reply::Error { .. }));
    assert!(
        runner
            .query_row(
                "SELECT ack IS NULL FROM jobs WHERE attempt='replay'",
                [],
                |row| row.get::<_, bool>(0)
            )
            .unwrap()
    );
    fs::rename(pending, file).unwrap();
    f.until_released(&a);
    f.until_released(&a);
    let ack: String = runner
        .query_row(
            "SELECT ack FROM jobs WHERE attempt='replay' AND phase='released'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(ack, before.1);
    assert_eq!(delivery(), before);
    assert_eq!(fs::read(central).unwrap(), expected);
    assert!(!area.exists());
    assert_eq!(
        db.query_row("SELECT count(*) FROM winners", [], |row| row
            .get::<_, u64>(0))
            .unwrap(),
        1
    );
}

#[test]
fn explicit_pytest_exit_preserves_results_and_stops_the_whole_batch() {
    let python = pytest_python();
    for (grouped, original) in [(true, 0), (false, 0), (true, 7)] {
        let f = Fixture::new(1);
        f.add();
        let repo = f.root.join("application");
        fs::create_dir(&repo).unwrap();
        fs::write(repo.join("test_exit.py"), format!(
            "import pytest, sys\ndef test_first(): pass\ndef test_stop():\n    print('before stdout')\n    print('before stderr', file=sys.stderr)\n    pytest.exit('requested stop', returncode={original})\ndef test_unstarted(): assert False\n"
        )).unwrap();
        let direct = Command::new(&python)
            .current_dir(&repo)
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .args(["-m", "pytest", "-q", "-p", "no:cacheprovider"])
            .output()
            .unwrap();
        assert_eq!(direct.status.code(), Some(original));
        let mut submit = command(&f, &repo, &python, &["batch", "submit"]);
        submit.arg("--all");
        if grouped {
            submit.arg("--single-session");
        }
        let id = checked(submit.output().unwrap()).trim().to_owned();
        await_value(&f, "SELECT count(*) FROM batch_terminal", 1);
        assert_eq!(cli(&f, &["batch", "wait", &id]).status.code(), Some(4));
        await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active=1", 0);
        for restart in [false, true] {
            if restart {
                f.stop_controller();
                f.start_controller();
            }
            assert_eq!(cli(&f, &["batch", "wait", &id]).status.code(), Some(4));
            let show: Value =
                serde_json::from_str(&checked(cli(&f, &["--json", "batch", "show", &id]))).unwrap();
            assert_eq!(
                show["pytest_exit"],
                serde_json::json!({"code":original,"reason":"requested stop"})
            );
            let tests: Value =
                serde_json::from_str(&checked(cli(&f, &["--json", "batch", "tests", &id])))
                    .unwrap();
            let rows = tests["tests"].as_array().unwrap();
            assert_eq!(rows.len(), 3);
            assert_eq!(rows[0]["status"], "passed");
            assert_eq!(rows[1]["status"], "aborted");
            assert_eq!(rows[2]["status"], "not_run");
            assert_eq!(rows[2]["reason"], "pytest_exit");
            assert!(rows[2].get("attempt_id").is_none());
            let attempt = rows[1]["attempt_id"].as_str().unwrap();
            let db = database(&f);
            let record: String = db
                .query_row(
                    "SELECT delivery FROM results WHERE attempt_id=?",
                    [attempt],
                    |r| r.get(0),
                )
                .unwrap();
            let result: Value = serde_json::from_str(&record).unwrap();
            assert_eq!(result["runtime"]["quality"], "incomplete/censored");
            assert_eq!(
                result["adapter_report"]["session_exit"],
                show["pytest_exit"]
            );
            assert_eq!(result["phase"], "execution");
            assert_eq!(
                db.query_row("SELECT count(*) FROM winners", [], |row| row
                    .get::<_, usize>(0))
                    .unwrap(),
                1
            );
            assert_eq!(
                db.query_row("SELECT count(*) FROM timings", [], |row| row
                    .get::<_, usize>(0))
                    .unwrap(),
                2
            );
            let files: Value = serde_json::from_str(&checked(cli(
                &f,
                &["--json", "attempt", "artifacts", attempt],
            )))
            .unwrap();
            for name in ["stdout", "stderr"] {
                let file = &files["artifacts"][name];
                let out = f.root.join(format!("received-{restart}-{name}"));
                checked(cli(
                    &f,
                    &[
                        "artifact",
                        "get",
                        file["sha256"].as_str().unwrap(),
                        "--output",
                        out.to_str().unwrap(),
                    ],
                ));
                let bytes = fs::read(out).unwrap();
                assert_eq!(shardpacer::domain::digest(&bytes), file["sha256"]);
                assert!(
                    String::from_utf8_lossy(&bytes).contains(&format!("before {name}")),
                    "missing {name} from interrupted test in grouped={grouped}"
                );
            }
        }
    }
}

#[test]
fn explicit_pytest_exit_at_a_test_boundary_only_aborts_outstanding_work() {
    let python = pytest_python();
    for (before_first, selected, batch_code, results) in
        [(true, 2, 4, 0), (false, 2, 4, 1), (false, 1, 0, 1)]
    {
        let f = Fixture::new(1);
        f.add();
        let repo = f.root.join("application");
        fs::create_dir(&repo).unwrap();
        let hook = if before_first {
            "def pytest_runtestloop(session):\n    if not session.config.option.collectonly: pytest.exit('before start')\n"
        } else {
            "def pytest_runtest_logfinish(nodeid, location): pytest.exit('after result',returncode=0)\n"
        };
        fs::write(repo.join("conftest.py"), format!("import pytest\n{hook}")).unwrap();
        fs::write(
            repo.join("test_x.py"),
            if selected == 2 {
                "def test_a(): pass\ndef test_b(): pass\n"
            } else {
                "def test_a(): pass\n"
            },
        )
        .unwrap();
        let mut submit = command(&f, &repo, &python, &["batch", "submit"]);
        submit.arg("--all");
        if before_first {
            submit.arg("--single-session");
        }
        let id = checked(submit.output().unwrap()).trim().to_owned();
        await_value(&f, "SELECT count(*) FROM batch_terminal", 1);
        assert_eq!(
            cli(&f, &["batch", "wait", &id]).status.code(),
            Some(batch_code)
        );
        await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active=1", 0);
        assert!(
            !f.root.join("runner").read_dir().unwrap().any(|e| e
                .unwrap()
                .path()
                .join("artifact-paths.json")
                .exists())
        );
        let tests: Value =
            serde_json::from_str(&checked(cli(&f, &["--json", "batch", "tests", &id]))).unwrap();
        let rows = tests["tests"].as_array().unwrap();
        assert_eq!(rows.len(), selected);
        for (index, row) in rows.iter().enumerate() {
            if index < results {
                assert_eq!(row["status"], "passed");
            } else {
                assert_eq!(row["status"], "not_run");
                assert!(row.get("attempt_id").is_none());
            }
        }
        let show: Value =
            serde_json::from_str(&checked(cli(&f, &["--json", "batch", "show", &id]))).unwrap();
        if before_first {
            assert_eq!(
                show["pytest_exit"],
                serde_json::json!({"code":2,"reason":"before start"})
            );
        } else if batch_code == 4 {
            assert_eq!(show["pytest_exit"]["reason"], "after result");
        } else {
            assert!(show.get("pytest_exit").is_none());
        }
        await_value(&f, "SELECT count(*) FROM timings", results as i64);
    }
}

#[test]
fn explicit_pytest_exit_survives_lost_ack_and_accepts_a_late_parallel_result() {
    use std::{io::Write, net::TcpListener};
    let f = Fixture::new(2);
    f.add();
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    let gate = TcpListener::bind("127.0.0.1:0").unwrap();
    gate.set_nonblocking(true).unwrap();
    let port = gate.local_addr().unwrap().port();
    fs::write(
        repo.join("test_events.py"),
        format!(
            r#"import pytest, socket
def wait(label):
    with socket.create_connection(('127.0.0.1',{port}),timeout=45) as sock:
        sock.sendall((label+'\n').encode()); assert sock.recv(1)==b'1'
def test_a():
    wait('exit')
    pytest.exit('operator hook',returncode=0)
def test_b(): wait('running')
def test_c(): assert False, 'should remain unstarted'
"#
        ),
    )
    .unwrap();
    let runner = rusqlite::Connection::open(f.root.join("runner/runner.sqlite3")).unwrap();
    runner.execute_batch("CREATE TRIGGER withhold_ack BEFORE UPDATE OF ack ON jobs WHEN json_extract(NEW.result,'$.outcome')='aborted' BEGIN SELECT RAISE(ABORT,'withheld ACK'); END;").unwrap();
    let python = pytest_python();
    let id = checked(
        command(&f, &repo, &python, &["batch", "submit"])
            .arg("--all")
            .output()
            .unwrap(),
    )
    .trim()
    .to_owned();
    let mut peers = std::collections::BTreeMap::from([
        crate::failfast::signal(&gate),
        crate::failfast::signal(&gate),
    ]);
    peers.remove("exit").unwrap().write_all(b"1").unwrap();
    await_value(
        &f,
        "SELECT count(*) FROM batch_terminal WHERE exit_code=4",
        1,
    );
    await_value(&f, "SELECT count(*) FROM results", 1);
    assert_eq!(cli(&f, &["batch", "wait", &id]).status.code(), Some(4));
    let before: String = database(&f)
        .query_row("SELECT binding FROM results", [], |row| row.get(0))
        .unwrap();
    assert_eq!(
        runner
            .query_row(
                "SELECT count(*) FROM jobs WHERE result IS NOT NULL AND ack IS NULL",
                [],
                |row| row.get::<_, usize>(0)
            )
            .unwrap(),
        1
    );
    f.stop_controller();
    runner.execute_batch("DROP TRIGGER withhold_ack").unwrap();
    f.start_controller();
    assert_eq!(cli(&f, &["batch", "wait", &id]).status.code(), Some(4));
    peers.remove("running").unwrap().write_all(b"1").unwrap();
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active=1", 0);
    await_value(&f, "SELECT count(*) FROM results", 2);
    let after: String = database(&f)
        .query_row(
            "SELECT binding FROM results WHERE json_extract(delivery,'$.outcome')='aborted'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(before, after);
    let tests: Value =
        serde_json::from_str(&checked(cli(&f, &["--json", "batch", "tests", &id]))).unwrap();
    let rows = tests["tests"].as_array().unwrap();
    assert_eq!(
        rows.iter()
            .map(|r| r["status"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["aborted", "passed", "not_run"]
    );
    assert!(rows[2].get("attempt_id").is_none());
    assert_eq!(
        runner
            .query_row(
                "SELECT count(*) FROM jobs WHERE ack IS NOT NULL AND phase='released'",
                [],
                |row| row.get::<_, usize>(0)
            )
            .unwrap(),
        2
    );
}

#[test]
fn explicit_pytest_exit_reaches_wait_while_an_earlier_result_is_blocked() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    fs::write(repo.join("test_block.py"),"import pytest\ndef test_a(): pass\ndef test_b(): pytest.exit('stop before upload',returncode=0)\ndef test_c(): assert False\n").unwrap();
    let db = database(&f);
    db.execute_batch("CREATE TRIGGER withhold_result BEFORE INSERT ON results WHEN json_extract(NEW.delivery,'$.outcome')='passed' BEGIN SELECT RAISE(ABORT,'transfer blocked'); END;").unwrap();
    let python = pytest_python();
    let id = checked(
        command(&f, &repo, &python, &["batch", "submit"])
            .args(["--all", "--single-session"])
            .output()
            .unwrap(),
    )
    .trim()
    .to_owned();
    await_value(
        &f,
        "SELECT count(*) FROM batch_terminal WHERE exit_code=4",
        1,
    );
    assert_eq!(cli(&f, &["batch", "wait", &id]).status.code(), Some(4));
    assert_eq!(
        db.query_row("SELECT count(*) FROM results", [], |row| row
            .get::<_, usize>(0))
            .unwrap(),
        0
    );
    f.stop_controller();
    db.execute_batch("DROP TRIGGER withhold_result").unwrap();
    f.start_controller();
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active=1", 0);
    await_value(&f, "SELECT count(*) FROM results", 2);
    assert_eq!(cli(&f, &["batch", "wait", &id]).status.code(), Some(4));
}

#[test]
fn blocked_confirmation_does_not_hold_another_slot_on_the_same_runner() {
    use shardpacer::domain::digest;
    use std::{fs::OpenOptions, sync::mpsc, time::Duration};
    let f = Fixture::new(2);
    f.add();
    let (a, ja) = f.grant("def test_case(): pass", "first", "slot-a");
    f.start_attempt(&a, &ja);
    let lock_file = f.root.join("runner/slot-locks").join(digest(b"slot-a"));
    let guard = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(lock_file)
        .unwrap();
    guard.lock().unwrap();
    std::thread::scope(|scope| {
        scope.spawn(|| f.until_released(&a));
        await_value(&f, "SELECT count(*) FROM results", 1);
        let (done, ready) = mpsc::channel();
        let f = &f;
        scope.spawn(move || {
            let (b, jb) = f.grant("def test_case(): pass", "second", "slot-b");
            f.start_attempt(&b, &jb);
            f.until_released(&b);
            f.verify_pass(&b);
            done.send(()).ok();
        });
        let independent = ready.recv_timeout(Duration::from_secs(8));
        let active: u32 = database(f)
            .query_row(
                "SELECT count(*) FROM runner_bookings WHERE active=1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        drop(guard);
        assert!(
            independent.is_ok(),
            "the second slot waited for the first ACK"
        );
        assert_eq!(active, 1);
    });
    f.verify_pass(&a);
}

#[test]
fn complete_block_member_is_acknowledged_while_its_leader_waits_for_required_bytes() {
    use shardpacer::domain::{Artifact, digest};
    use shardpacer::protocol::{self, Reply, Request};
    use std::{io::BufReader, os::unix::net::UnixStream};
    let f = Fixture::new(1);
    f.add();
    checked(cli(
        &f,
        &["config", "set", "transfer_concurrency_limit", "1"],
    ));
    let upload = |bytes: &[u8]| {
        let mut stream = UnixStream::connect(&f.socket).unwrap();
        protocol::write(
            &mut stream,
            &Request::ArtifactUpload(Artifact {
                sha256: digest(bytes),
                length: bytes.len() as u64,
            }),
        )
        .unwrap();
        stream
    };
    assert!(matches!(
        protocol::read::<Reply>(&mut BufReader::new(upload(b""))).unwrap(),
        Some(Reply::ArtifactStored(_))
    ));
    // Only the session leader's stdout requires new bytes. Occupy the single data lane.
    let held = upload(b"hold the only transfer");
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    fs::write(
        repo.join("test_block.py"),
        r#"import os
from pathlib import Path
def test_a(): print('leader-only output',flush=True)
def test_b():
    target=Path(os.environ['SHARDPACER_ARTIFACTS'])/'optional'
    target.mkdir()
    (target/'details').write_bytes(b'optional member B')
"#,
    )
    .unwrap();
    let python = pytest_python();
    let id = checked(
        command(&f, &repo, &python, &["batch", "submit"])
            .args(["--all", "--single-session"])
            .output()
            .unwrap(),
    )
    .trim()
    .to_owned();
    await_value(&f, "SELECT count(*) FROM pending_deliveries", 1);
    await_value(&f, "SELECT count(*) FROM winners", 1);
    let runner = rusqlite::Connection::open(f.root.join("runner/runner.sqlite3")).unwrap();
    let limit = std::time::Instant::now() + std::time::Duration::from_secs(8);
    let receipt = loop {
        if let Some(binding) = runner
            .query_row("SELECT ack FROM jobs WHERE ordinal=1", [], |row| {
                row.get::<_, Option<String>>(0)
            })
            .unwrap()
        {
            break binding;
        }
        assert!(
            std::time::Instant::now() < limit,
            "the complete member waited for its leader's transfer permit"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    let db = database(&f);
    assert_eq!(
        db.query_row("SELECT binding FROM results", [], |r| r.get::<_, String>(0))
            .unwrap(),
        receipt
    );
    let when: String = db
        .query_row("SELECT durable FROM results", [], |r| r.get(0))
        .unwrap();
    let show: Value =
        serde_json::from_str(&checked(cli(&f, &["--json", "batch", "show", &id]))).unwrap();
    assert_eq!(show["completion"]["server_transfers"]["active"], 1);
    assert!(
        show["completion"]["server_transfers"]["waiting"]
            .as_u64()
            .unwrap()
            >= 1
    );
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM runner_bookings WHERE active",
            [],
            |r| r.get::<_, usize>(0)
        )
        .unwrap(),
        1
    );
    f.stop_controller();
    drop(held);
    f.start_controller();
    checked(cli(&f, &["batch", "wait", &id]));
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    assert_eq!(
        db.query_row(
            "SELECT durable FROM results WHERE binding=?",
            [&receipt],
            |r| r.get::<_, String>(0)
        )
        .unwrap(),
        when
    );
    assert_eq!(
        db.query_row("SELECT count(*) FROM timings", [], |r| r.get::<_, usize>(0))
            .unwrap(),
        2
    );
    assert_eq!(
        runner
            .query_row(
                "SELECT count(*) FROM jobs WHERE phase='released' AND ack IS NOT NULL",
                [],
                |r| r.get::<_, usize>(0)
            )
            .unwrap(),
        2
    );
    await_value(
        &f,
        "SELECT count(*) FROM optional_deliveries WHERE remote_done",
        1,
    );
    let member: String = db
        .query_row(
            "SELECT attempt_id FROM results WHERE binding=?",
            [&receipt],
            |row| row.get(0),
        )
        .unwrap();
    let inventory: Value = serde_json::from_str(&checked(cli(
        &f,
        &["--json", "attempt", "artifacts", &member],
    )))
    .unwrap();
    let optional = inventory["artifacts"]["optional/details"]["sha256"]
        .as_str()
        .unwrap();
    let dest = f.root.join("optional-member-b");
    checked(cli(
        &f,
        &[
            "artifact",
            "get",
            optional,
            "--output",
            dest.to_str().unwrap(),
        ],
    ));
    assert_eq!(fs::read(dest).unwrap(), b"optional member B");
    let raw: String = db
        .query_row(
            include_str!("../../tools/measurements/sqlite-paarlauf.sql"),
            [&id],
            |r| r.get(0),
        )
        .unwrap();
    let sample: Value = serde_json::from_str(&raw).unwrap();
    assert!(sample["batch_ns"].as_u64().unwrap() > 0);
    assert_eq!(sample["starts"].as_array().unwrap().len(), 2);
    assert_eq!(sample["valid_starts"], 2);
    assert!(sample["p99_start_ns"].as_u64().is_some());
    let hash:String=db.query_row("SELECT sha256 FROM artifact_refs JOIN attempts USING(attempt_id) WHERE json_extract(start,'$.selector') LIKE '%::test_a' AND name='stdout'",[],|r|r.get(0)).unwrap();
    let bytes = fs::read(f.root.join("controller/objects").join(&hash)).unwrap();
    assert_eq!(digest(&bytes), hash);
    assert!(String::from_utf8_lossy(&bytes).contains("leader-only output"));
}

#[test]
fn group_preserves_each_members_uncaptured_binary_output_including_pytest_exit() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    fs::write(repo.join("pytest.ini"), "[pytest]\naddopts=-s -q\n").unwrap();
    fs::write(
        repo.join("test_raw.py"),
        r#"import os, pytest
def test_alpha():
    os.write(1,b'alpha-out\xff')
    os.write(2,b'alpha-err\xfe')
def test_beta():
    os.write(1,b'beta-out\xfc')
    os.write(2,b'beta-err\xfb')
    pytest.exit('intentional exit')
def test_unused(): assert False
"#,
    )
    .unwrap();
    let python = pytest_python();
    let id = checked(
        command(&f, &repo, &python, &["batch", "submit"])
            .args(["--all", "--single-session"])
            .output()
            .unwrap(),
    )
    .trim()
    .to_owned();
    assert_eq!(cli(&f, &["batch", "wait", &id]).status.code(), Some(4));
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    let db = database(&f);
    for (selector, stream, expected, foreign) in [
        (
            "test_alpha",
            "stdout",
            &b"alpha-out\xff"[..],
            &b"beta-out\xfc"[..],
        ),
        (
            "test_beta",
            "stdout",
            &b"beta-out\xfc"[..],
            &b"alpha-out\xff"[..],
        ),
        (
            "test_alpha",
            "stderr",
            &b"alpha-err\xfe"[..],
            &b"beta-err\xfb"[..],
        ),
        (
            "test_beta",
            "stderr",
            &b"beta-err\xfb"[..],
            &b"alpha-err\xfe"[..],
        ),
    ] {
        let hash:String=db.query_row("SELECT sha256 FROM artifact_refs JOIN attempts USING(attempt_id) WHERE json_extract(start,'$.selector')=? AND name=?",rusqlite::params![format!("test_raw.py::{selector}"),stream],|r|r.get(0)).unwrap();
        let data = fs::read(f.root.join("controller/objects").join(&hash)).unwrap();
        assert_eq!(shardpacer::domain::digest(&data), hash);
        assert!(
            data.windows(expected.len()).any(|x| x == expected),
            "{selector} {stream}: {data:?}"
        );
        assert!(
            !data.windows(foreign.len()).any(|x| x == foreign),
            "{selector} {stream}: {data:?}"
        );
    }
}

#[test]
fn first_durable_batch_outcome_survives_a_real_pytest_infrastructure_failure() {
    use shardpacer::domain::{Finish, digest};
    use shardpacer::protocol::{Reply, Request};
    use std::{io::Write, net::TcpListener};

    for infrastructure_first in [true, false] {
        let f = Fixture::new(2);
        f.add();
        let gate = TcpListener::bind("127.0.0.1:0").unwrap();
        gate.set_nonblocking(true).unwrap();
        let port = gate.local_addr().unwrap().port();
        let repo = f.root.join("application");
        fs::create_dir(&repo).unwrap();
        fs::write(repo.join("pytest.ini"), "[pytest]\naddopts=-x -s\n").unwrap();
        fs::write(repo.join("conftest.py"), format!(r#"import os, socket
def wait_for(label):
    with socket.create_connection(('127.0.0.1',{port}),timeout=60) as peer:
        peer.sendall((label+'\n').encode())
        assert peer.recv(1)==b'1'
def pytest_collection_finish(session):
    if not session.config.option.collectonly and [i.name for i in session.items]==['test_transport']:
        wait_for('transport')
        os._exit(25)
"#)).unwrap();
        fs::write(
            repo.join("test_race.py"),
            r#"from conftest import wait_for
import sys
def test_final():
    wait_for('regular')
    sys.stderr.buffer.write(b'original-result-bytes\x00\xff')
    sys.stderr.flush()
    assert False, 'regular test failure'
def test_transport(): assert False, 'the pytest process must have exited during setup'
def test_never_started(): assert False, 'no grant after batch termination'
"#,
        )
        .unwrap();
        let python = pytest_python();
        let id = checked(
            command(&f, &repo, &python, &["batch", "submit"])
                .args(["--all", "--no-retry-test", "test_race.py::test_transport"])
                .output()
                .unwrap(),
        )
        .trim()
        .to_owned();
        let mut peers = std::collections::BTreeMap::from([
            crate::failfast::signal(&gate),
            crate::failfast::signal(&gate),
        ]);
        let (first, last, expected) = if infrastructure_first {
            ("transport", "regular", 3)
        } else {
            ("regular", "transport", 1)
        };
        let runner = rusqlite::Connection::open(f.root.join("runner/runner.sqlite3")).unwrap();
        if infrastructure_first {
            runner
                .execute_batch(
                    "CREATE TRIGGER withhold_infra_ack BEFORE UPDATE OF ack ON jobs
                WHEN json_extract(NEW.result,'$.outcome')='infrastructure_error'
                BEGIN SELECT RAISE(ABORT,'withheld ACK'); END;",
                )
                .unwrap();
        }
        let mut waiter = Command::new(binary())
            .arg("--server")
            .arg(&f.socket)
            .args(["batch", "wait", &id])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        peers.remove(first).unwrap().write_all(b"1").unwrap();
        await_value(&f, "SELECT count(*) FROM batch_terminal", 1);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
        let exit = loop {
            if let Some(exit) = waiter.try_wait().unwrap() {
                break exit;
            }
            if std::time::Instant::now() >= deadline {
                waiter.kill().unwrap();
                waiter.wait().unwrap();
                panic!("batch wait slept past the durable terminal transition");
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        assert_eq!(exit.code(), Some(expected));
        // AK-177. A terminal outcome and the last released slot are separate events.
        let show = || -> Value {
            serde_json::from_str(&checked(cli(&f, &["--json", "batch", "show", &id]))).unwrap()
        };
        let observe = |pending: u64| {
            let mut reader = shardpacer::monitor::Reader::connect(&f.socket).unwrap();
            let timeout = std::time::Duration::from_secs(8);
            reader.set_read_timeout(Some(timeout)).unwrap();
            let end = std::time::Instant::now() + timeout;
            loop {
                let frame = reader.receive().unwrap();
                if let Some(b) = frame.batches.iter().find(|b| b.batch_id.as_str() == id)
                    && !b.open
                    && b.running_attempts == pending
                    && (b.cleanup_slots > 0) == (pending > 0)
                {
                    assert_eq!(b.exit_code, Some(expected));
                    assert_eq!(b.occupied_slots, b.cleanup_slots);
                    break;
                }
                assert!(std::time::Instant::now() < end, "{:?}", frame.batches);
            }
        };
        let report_wait = cli(&f, &["--json", "batch", "wait", &id]);
        assert_eq!(report_wait.status.code(), Some(expected));
        let waiting: Value = serde_json::from_slice(&report_wait.stdout).unwrap();
        assert!(
            waiting["diagnosis"]
                .as_str()
                .unwrap()
                .contains("Pending results: 1")
        );
        observe(1);
        let early = show();
        assert_eq!(early["completion"]["exit_code"], expected);
        assert_eq!(early["completion"]["outstanding_after_completion"], 1);
        assert!(
            early["completion"]["cleanup_note"]
                .as_str()
                .unwrap()
                .contains("Pending results: 1")
        );
        assert!(
            early["completion"]["occupied_after_completion"]
                .as_u64()
                .unwrap()
                >= 1
        );
        let db = database(&f);
        let counts = || {
            db.query_row(
                "SELECT (SELECT count(*) FROM attempts),(SELECT count(*) FROM permitted_tests)",
                [],
                |r| Ok((r.get::<_, usize>(0)?, r.get::<_, usize>(1)?)),
            )
            .unwrap()
        };
        assert_eq!(counts(), (2, 1));
        f.stop_controller();
        f.start_controller();
        assert_eq!(
            cli(&f, &["batch", "wait", &id]).status.code(),
            Some(expected)
        );
        if infrastructure_first {
            assert_eq!(
                runner
                    .query_row(
                        "SELECT count(*) FROM jobs WHERE ack IS NOT NULL",
                        [],
                        |row| row.get::<_, usize>(0)
                    )
                    .unwrap(),
                0
            );
            runner
                .execute_batch("DROP TRIGGER withhold_infra_ack")
                .unwrap();
        }
        observe(1);
        peers.remove(last).unwrap().write_all(b"1").unwrap();
        await_value(&f, "SELECT count(*) FROM results", 2);
        await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);

        let mut stmt = db
            .prepare("SELECT delivery,binding,durable FROM results ORDER BY rowid")
            .unwrap();
        let rows: Vec<(Finish, String, String)> = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .map(|r| {
                let (raw, binding, stamp) = r.unwrap();
                (serde_json::from_str(&raw).unwrap(), binding, stamp)
            })
            .collect();
        assert_eq!(
            rows[0].0.outcome == shardpacer::domain::Outcome::InfrastructureError,
            infrastructure_first
        );
        let regular = &rows[usize::from(infrastructure_first)].0;
        let failure = &rows[usize::from(!infrastructure_first)].0;
        assert_eq!(regular.outcome, shardpacer::domain::Outcome::Failed);
        assert_eq!(
            failure.outcome,
            shardpacer::domain::Outcome::InfrastructureError
        );
        let bytes = b"original-result-bytes\x00\xff";
        let ledger = || -> Value {
            serde_json::from_str(&checked(cli(&f, &["--json", "batch", "attempts", &id]))).unwrap()
        };
        let report = ledger();
        assert_eq!(report["infrastructure_failures"][0]["count"], 1);
        assert_eq!(
            report["infrastructure_failures"][0]["runners"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        for finish in [regular, failure] {
            let item = report["attempts"]
                .as_array()
                .unwrap()
                .iter()
                .find(|item| item["attempt_id"] == finish.key.attempt_id.as_str())
                .unwrap();
            for name in ["stdout", "stderr"] {
                assert_eq!(item["logs"][name]["sha256"], finish.artifacts[name].sha256);
            }
        }
        let hash = &regular.artifacts["stderr"].sha256;
        assert_eq!(hash, &digest(bytes));
        let path = f.root.join("download");
        checked(cli(
            &f,
            &["artifact", "get", hash, "--output", path.to_str().unwrap()],
        ));
        assert_eq!(fs::read(path).unwrap(), bytes);
        f.stop_controller();
        f.start_controller();
        for (finish, binding, stamp) in rows.iter() {
            let Reply::Ack(ack) = f.call(&Request::Result(finish.clone())) else {
                panic!("missing replay acknowledgement")
            };
            assert_eq!(ack.key, finish.key);
            assert_eq!(&ack.binding_sha256, binding);
            let recorded: String = db
                .query_row(
                    "SELECT durable FROM results WHERE attempt_id=?",
                    [finish.key.attempt_id.as_str()],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(&recorded, stamp);
            assert_eq!(
                runner
                    .query_row(
                        "SELECT ack FROM jobs WHERE attempt=? AND phase='released'",
                        [finish.key.attempt_id.as_str()],
                        |r| r.get::<_, String>(0)
                    )
                    .unwrap(),
                *binding
            );
        }
        observe(0);
        let show = show();
        assert_eq!(show["completion"]["exit_code"], expected);
        assert_eq!(show["completion"]["outstanding_after_completion"], 0);
        assert!(show["completion"].get("cleanup_note").is_none());
        assert_eq!(show["completion"]["occupied_after_completion"], 0);
        assert_eq!(
            ledger()["infrastructure_failures"],
            report["infrastructure_failures"]
        );
        if infrastructure_first {
            let diagnostic = &show["infrastructure_failure"];
            assert_eq!(diagnostic["attempt_id"], failure.key.attempt_id.as_str());
            assert_eq!(diagnostic["reason"], failure.reason.as_deref().unwrap());
            assert_eq!(diagnostic["phase"], failure.phase.as_deref().unwrap());
            assert_eq!(diagnostic["retry_block"], "pytest_retry_excluded");
            assert!(show["completion"]["last_required_result"].is_null());
        } else {
            assert!(show.get("infrastructure_failure").is_none());
            assert!(!show["completion"]["last_required_result"].is_null());
        }
        let tests: Value =
            serde_json::from_str(&checked(cli(&f, &["--json", "batch", "tests", &id]))).unwrap();
        assert_eq!(tests["tests"][2]["status"], "not_run");
        assert_eq!(
            tests["tests"][2]["reason"],
            if infrastructure_first {
                "infrastructure_error"
            } else {
                "pytest_maxfail"
            }
        );
        assert_eq!(
            db.query_row("SELECT count(*) FROM winners", [], |row| row
                .get::<_, usize>(0))
                .unwrap(),
            1
        );
        assert!(tests["tests"][2].get("attempt_id").is_none());
        assert_eq!(counts(), (2, 1));
        assert_eq!(
            cli(&f, &["batch", "wait", &id]).status.code(),
            Some(expected)
        );
    }
}

// AK-182. Exercise real runner invocations and the durable, user-visible views.
#[test]
fn pytest_session_advice_compares_confirmed_setup_failures_without_restarting_tests() {
    let python = pytest_python();
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    fs::write(
        repo.join("test_state.py"),
        r#"import pytest
@pytest.fixture(autouse=True)
def unavailable():
    raise RuntimeError("shared precondition missing")
def test_one(): pass
def test_two(): pass
"#,
    )
    .unwrap();
    for options in [
        &[][..],
        &["--single-session"],
        &[
            "--group",
            "test_state.py::test_one",
            "test_state.py::test_two",
        ],
    ] {
        let together = !options.is_empty();
        let mut submit = command(&f, &repo, &python, &["batch", "submit"]);
        submit.arg("--all").args(options);
        let id = checked(submit.output().unwrap()).trim().to_owned();
        let wait = cli(&f, &["--json", "batch", "wait", &id]);
        assert_eq!(wait.status.code(), Some(1), "{wait:?}");
        let result: Value = serde_json::from_slice(&wait.stdout).unwrap();
        let show: Value =
            serde_json::from_str(&checked(cli(&f, &["--json", "batch", "show", &id]))).unwrap();
        let tests: Value =
            serde_json::from_str(&checked(cli(&f, &["--json", "batch", "tests", &id]))).unwrap();
        let rows = tests["tests"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        for row in rows {
            assert_eq!(row["status"], "failed", "{tests}");
            assert!(
                row["reason"]
                    .as_str()
                    .unwrap()
                    .contains("shared precondition missing"),
                "{tests}"
            );
        }
        let counts: (usize, usize) = database(&f)
            .query_row(
                "SELECT count(*), count(DISTINCT leader) FROM runner_parts WHERE batch_id=?",
                [&id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(counts, (2, if together { 1 } else { 2 }));
        if !together {
            f.stop_controller();
            f.start_controller();
            let repeated = cli(&f, &["batch", "wait", &id]);
            assert_eq!(repeated.status.code(), Some(1));
            assert!(String::from_utf8_lossy(&repeated.stdout).contains("--single-session"));
            let count: usize = database(&f)
                .query_row(
                    "SELECT count(*) FROM attempts WHERE batch_id=?",
                    [&id],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(count, 2, "querying the diagnosis must not start more tests");
        }
        for reply in [&result, &show] {
            let text = reply["diagnosis"].as_str().unwrap_or_default();
            assert_eq!(text.contains("--single-session"), !together, "{reply}");
            assert_eq!(text.contains("may contribute"), !together);
            assert!(!text.contains("shared precondition missing"));
        }
    }
}

// AK-210. This is a message from a test, not a change to the host sandbox.
#[test]
fn diagnostics_keep_environment_hints_ahead_of_session_advice_in_the_cli() {
    let python = pytest_python();
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    fs::write(
        repo.join("test_example.py"),
        r#"def test_one(): raise RuntimeError("shared precondition missing")
def test_two(): raise RuntimeError("shared precondition missing")
def test_three(): raise RuntimeError("program or its sandbox reported an error")
def test_four(): raise RuntimeError("program or its sandbox reported an error")
"#,
    )
    .unwrap();
    let mut submit = command(&f, &repo, &python, &["batch", "submit"]);
    let id = checked(submit.arg("--all").output().unwrap())
        .trim()
        .to_owned();
    let wait = cli(&f, &["--json", "batch", "wait", &id]);
    assert_eq!(wait.status.code(), Some(1), "{wait:?}");
    let result: Value = serde_json::from_slice(&wait.stdout).unwrap();
    let hint = result["diagnosis"].as_str().unwrap();
    assert!(hint.contains("Possible sandbox restriction"), "{hint}");
    let show = checked(cli(&f, &["batch", "show", &id]));
    assert!(
        show.contains("Possible sandbox restriction") && !show.contains("--single-session"),
        "{show}"
    );
    let data: Value =
        serde_json::from_str(&checked(cli(&f, &["--json", "batch", "attempts", &id]))).unwrap();
    let attempts = data["attempts"].as_array().unwrap();
    assert_eq!(attempts.len(), 4);
    assert!(attempts.iter().all(|a| a["outcome"] == "failed"));
    assert_eq!(
        attempts
            .iter()
            .filter(|a| a["diagnosis"]
                .as_str()
                .unwrap()
                .contains("Possible sandbox"))
            .count(),
        2
    );
}

#[test]
fn batch_diagnosis_is_a_read_only_cli_query_in_both_formats() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    fs::write(repo.join("test_example.py"),"def test_a(): raise PermissionError('Permission denied')\n\ndef test_b(): raise PermissionError('Permission denied')\n").unwrap();
    let python = pytest_python();
    let mut submit = command(&f, &repo, &python, &["batch", "submit"]);
    let id = checked(submit.arg("--all").output().unwrap())
        .trim()
        .to_owned();
    assert_eq!(cli(&f, &["batch", "wait", &id]).status.code(), Some(1));
    let text = checked(cli(&f, &["batch", "diagnose", &id]));
    assert!(
        text.contains("Access denied") && text.contains("2 tests"),
        "{text}"
    );
    let json: Value =
        serde_json::from_str(&checked(cli(&f, &["--json", "batch", "diagnose", &id]))).unwrap();
    let documented: Value =
        serde_json::from_str(&checked(cli(&f, &["batch", "diagnose", "--json", &id]))).unwrap();
    assert_eq!(documented, json);
    let snapshot = &json["report"];
    assert_eq!(snapshot["exit_code"], 1);
    assert_eq!(snapshot["groups"][0]["tests"], 2);
    assert_eq!(snapshot["groups"][0]["runners"][0]["tests"], 2);
    assert_eq!(
        snapshot["groups"][0]["attempts"].as_array().unwrap().len(),
        2
    );
    assert!(!cli(&f, &["batch", "diagnose", "no-batch"]).status.success());
}

#[test]
fn rerun_failed_previews_then_submits_only_confirmed_failed_tests() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    fs::write(
        repo.join("test_sample.py"),
        r#"import pytest
def test_pass(): pass
def test_bad(): assert False
def test_skip(): pytest.skip("skipped")
"#,
    )
    .unwrap();
    let id = checked(
        command(&f, &repo, &pytest_python(), &["batch", "submit"])
            .args(["--all", "--priority", "3"])
            .output()
            .unwrap(),
    )
    .trim()
    .to_owned();
    assert_eq!(cli(&f, &["batch", "wait", &id]).status.code(), Some(1));
    let before = checked(cli(&f, &["--json", "batch", "results", &id]));
    let request = |extra: &[&str]| {
        let mut args = vec![
            "--json",
            "batch",
            "rerun-failed",
            &id,
            "--repo",
            repo.to_str().unwrap(),
        ];
        args.extend_from_slice(extra);
        let text = checked(cli(&f, &args));
        serde_json::from_str::<Value>(&text).unwrap()
    };
    let preview = request(&[]);
    let failed = serde_json::json!(["test_sample.py::test_bad"]);
    assert_eq!(preview["preview"]["selection"], failed, "{preview}");
    assert!(preview["preview"]["blocked"].is_null());
    let count = || {
        database(&f)
            .query_row("SELECT count(*) FROM batches", [], |row| {
                row.get::<_, usize>(0)
            })
            .unwrap()
    };
    assert_eq!(count(), 1);
    let args = ["--submit", "--request-id", "retest-1"];
    let result = request(&args);
    let next = result["batch_id"].as_str().unwrap();
    assert_ne!(id, next);
    assert_eq!(request(&args)["batch_id"], next);
    assert_eq!(count(), 2);
    assert_eq!(cli(&f, &["batch", "wait", next]).status.code(), Some(1));
    let show: Value =
        serde_json::from_str(&checked(cli(&f, &["--json", "batch", "show", next]))).unwrap();
    assert_eq!(show["selection"], failed);
    assert_eq!(show["batch_priority"], 3);
    assert_eq!(show["resolved_snapshot"], preview["preview"]["snapshot"]);
    assert_eq!(
        checked(cli(&f, &["--json", "batch", "results", &id])),
        before
    );
}

#[test]
fn rerun_failed_keeps_whole_groups_and_rejects_split_cleaned_and_changed_sources() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    let file = repo.join("test_cases.py");
    let source = "def test_ok(): pass\ndef test_a(): assert False\ndef test_b(): assert False\n";
    fs::write(&file, source).unwrap();
    let submit = |args: &[&str]| {
        let id = checked(
            command(&f, &repo, &pytest_python(), &["batch", "submit"])
                .args(args)
                .output()
                .unwrap(),
        )
        .trim()
        .to_owned();
        assert_eq!(cli(&f, &["batch", "wait", &id]).status.code(), Some(1));
        id
    };
    let run = |id: &str, extra: &[&str]| {
        let mut args = vec![
            "--json",
            "batch",
            "rerun-failed",
            id,
            "--repo",
            repo.to_str().unwrap(),
        ];
        args.extend_from_slice(extra);
        cli(&f, &args)
    };
    let count = || {
        database(&f)
            .query_row("SELECT count(*) FROM batches", [], |row| {
                row.get::<_, usize>(0)
            })
            .unwrap()
    };
    let blocked = |id: &str, reason: &str| {
        let before = count();
        let out = run(id, &[]);
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert!(
            v["preview"]["blocked"].as_str().unwrap().contains(reason),
            "{v}"
        );
        assert!(
            !run(id, &["--submit", "--request-id", "not-admitted"])
                .status
                .success()
        );
        assert_eq!(count(), before);
    };
    let (a, b, ok) = (
        "test_cases.py::test_a",
        "test_cases.py::test_b",
        "test_cases.py::test_ok",
    );
    let partial = submit(&["--all", "--group", a, ok]);
    blocked(&partial, "split a required");
    let single = submit(&["--all", "--single-session"]);
    blocked(&single, "split the original single session");
    let whole = submit(&[
        "--all",
        "--group",
        a,
        b,
        "--no-retry-test",
        a,
        "--no-retry-test",
        ok,
        "--allow-copy-test",
        ok,
    ]);
    let v: Value = serde_json::from_str(&checked(run(&whole, &[]))).unwrap();
    assert_eq!(v["preview"]["groups"], serde_json::json!([[a, b]]));
    fs::write(&file, format!("{source}# changed\n")).unwrap();
    blocked(&whole, "snapshot has changed");
    fs::write(&file, source).unwrap();
    let submit_args = ["--submit", "--request-id", "group-retry"];
    let result: Value = serde_json::from_str(&checked(run(&whole, &submit_args))).unwrap();
    let new = result["batch_id"].as_str().unwrap();
    assert_eq!(cli(&f, &["batch", "wait", new]).status.code(), Some(1));
    let show: Value =
        serde_json::from_str(&checked(cli(&f, &["--json", "batch", "show", new]))).unwrap();
    assert_eq!(show["submission"]["groups"], serde_json::json!([[a, b]]));
    assert_eq!(
        show["submission"]["pytest_retry"]["excluded"],
        serde_json::json!([a])
    );
    assert!(show["submission"].get("pytest_parallel").is_none());
    f.stop_controller();
    f.start_controller();
    let replay: Value = serde_json::from_str(&checked(run(&whole, &submit_args))).unwrap();
    assert_eq!(replay, result);
    assert!(!run(new, &submit_args).status.success());
    assert_eq!(count(), 4);
    checked(cli(
        &f,
        &[
            "clean",
            "tests",
            "--batch",
            &whole,
            "--apply",
            "--request-id",
            "clean-original",
        ],
    ));
    await_value(&f, "SELECT count(*) FROM cleaned_attempts", 3);
    blocked(&whole, "cleaned");
}

#[test]
fn rerun_failed_refuses_empty_active_and_unconfirmed_requests() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    fs::write(repo.join("test_ok.py"), "def test_ok(): pass\n").unwrap();
    let passed = checked(
        command(&f, &repo, &pytest_python(), &["batch", "submit"])
            .arg("--all")
            .output()
            .unwrap(),
    )
    .trim()
    .to_owned();
    assert!(cli(&f, &["batch", "wait", &passed]).status.success());
    let (active, _) = f.grant("def test_case(): pass\n", "pending", "1");
    let run = |id: &str, extra: &[&str]| {
        let mut args = vec![
            "batch",
            "rerun-failed",
            id,
            "--repo",
            repo.to_str().unwrap(),
        ];
        args.extend_from_slice(extra);
        cli(&f, &args)
    };
    for (id, why) in [
        (passed.as_str(), "No confirmed failed tests."),
        (active.key.batch_id.as_str(), "still running"),
    ] {
        let out = run(id, &[]);
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        let preview = String::from_utf8(out.stdout).unwrap();
        assert!(
            preview.contains("Blocked") && preview.contains(why),
            "{preview}"
        );
        assert!(
            !run(id, &["--submit", "--request-id", "empty"])
                .status
                .success()
        );
    }
    for args in [&["--submit"][..], &["--request-id", "missing-submit"][..]] {
        assert_eq!(run(&passed, args).status.code(), Some(2));
    }
    assert_eq!(
        database(&f)
            .query_row("SELECT count(*) FROM batches", [], |row| row
                .get::<_, usize>(0))
            .unwrap(),
        2
    );
}

#[test]
fn diagnostic_python_components_empty_logs_and_group_examples() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    fs::write(
        repo.join("test_example.py"),
        r#"import subprocess, ctypes, pytest

def test_program():
    subprocess.run(["sp-missing-tool-151"], check=True)

def test_file():
    open("sp-missing-tool-151")

def test_library():
    ctypes.CDLL("libspmissing151.so.9")

@pytest.mark.parametrize('param', ['value151'])
def test_sandbox(param):
    raise RuntimeError("program or its sandbox reported an error")
"#,
    )
    .unwrap();
    let python = pytest_python();
    let mut submit = command(&f, &repo, &python, &["batch", "submit"]);
    let id = checked(submit.args(["--all", "--single-session"]).output().unwrap())
        .trim()
        .to_owned();
    assert_eq!(cli(&f, &["batch", "wait", &id]).status.code(), Some(1));
    let text = checked(cli(&f, &["batch", "diagnose", &id]));
    assert_eq!(
        text.matches("Missing executable sp-missing-tool-151")
            .count(),
        1,
        "{text}"
    );
    assert!(
        text.contains("Missing shared library libspmissing151.so.9")
            && text.contains("runner check")
            && text.contains("--isolation"),
        "{text}"
    );
    for name in ["test_program", "test_library", "test_file", "test_sandbox"] {
        assert!(
            text.contains(&format!("Example · test_example.py::{name}")),
            "{text}"
        );
    }
    assert!(!text.contains("value151"));
    let data: Value =
        serde_json::from_slice(&cli(&f, &["--json", "batch", "attempts", &id]).stdout).unwrap();
    let rows = data["attempts"].as_array().unwrap();
    assert_eq!(rows.len(), 4);
    let mut empty = 0;
    for row in rows {
        let attempt = row["attempt_id"].as_str().unwrap();
        let name = row["selector"].as_str().unwrap();
        let hint = row["diagnosis"].as_str().unwrap();
        assert_eq!(
            name.ends_with("::test_program"),
            hint.contains("Missing executable"),
            "{hint}"
        );
        assert_eq!(
            name.ends_with("::test_library"),
            hint.contains("Missing shared library"),
            "{hint}"
        );
        if row["logs"]["stdout"]["length"] == 0 && row["logs"]["stderr"]["length"] == 0 {
            empty += 1;
            let output = cli(&f, &["attempt", "logs", attempt]);
            assert!(output.status.success() && output.stdout.is_empty());
            assert!(
                String::from_utf8_lossy(&output.stderr)
                    .contains(&format!("shardpacer --json attempt show {attempt}"))
            );
            let logs = cli(&f, &["--json", "attempt", "logs", attempt]);
            assert!(logs.status.success() && logs.stderr.is_empty());
            assert_eq!(
                serde_json::from_slice::<Value>(&logs.stdout).unwrap()["logs"],
                row["logs"]
            );
            let show: Value =
                serde_json::from_slice(&cli(&f, &["--json", "attempt", "show", attempt]).stdout)
                    .unwrap();
            assert!(show["record"]["result"]["reason"].is_string());
        }
    }
    assert!(empty > 0);
}
