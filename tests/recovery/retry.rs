use crate::{
    Fixture, binary,
    collection::{await_value, checked, command, database},
    failfast::signal,
};
use rusqlite::Connection;
use shardpacer::{
    domain::Start,
    protocol::{Reply, Request},
};
use std::{
    fs,
    io::{Read, Write},
    net::TcpListener,
    path::Path,
    process::Command,
};

fn repo(f: &Fixture, contents: &str) -> std::path::PathBuf {
    let path = f.root.join("application");
    fs::create_dir(&path).unwrap();
    fs::write(path.join("test_example.py"), contents).unwrap();
    path
}
fn submit(f: &Fixture, repo: &Path, args: &[&str]) -> std::process::Output {
    let python =
        std::env::var("SHARDPACER_TEST_PYTEST").unwrap_or_else(|_| "/usr/bin/python3".into());
    command(f, repo, &python, &["batch", "submit"])
        .arg("--all")
        .args(args)
        .output()
        .unwrap()
}

// Kill only the supervisor of this fixture's exact runner state and attempt.
fn lose_supervisor(root: &Path, attempt: &str) {
    use rustix::process::{Pid, PidfdFlags, Signal, pidfd_open, pidfd_send_signal};
    use std::os::unix::ffi::OsStrExt;
    let state = root.join("runner");
    let expected = [
        b"runner-supervise",
        state.as_os_str().as_bytes(),
        b"--",
        attempt.as_bytes(),
    ];
    let executable = fs::canonicalize(binary()).unwrap();
    for entry in fs::read_dir("/proc").unwrap().flatten() {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|s| s.parse().ok())
            .and_then(Pid::from_raw)
        else {
            continue;
        };
        let args = entry.path().join("cmdline");
        let matches = || {
            fs::read_link(entry.path().join("exe")).ok().as_ref() == Some(&executable)
                && fs::read(&args).is_ok_and(|bytes| {
                    bytes
                        .strip_suffix(&[0])
                        .is_some_and(|s| s.split(|&v| v == 0).skip(1).eq(expected.iter().copied()))
                })
        };
        if matches() {
            let fd = pidfd_open(pid, PidfdFlags::empty()).unwrap();
            assert!(matches());
            pidfd_send_signal(&fd, Signal::KILL).unwrap();
            return;
        }
    }
    panic!("fixture supervisor not found");
}

#[test]
fn pytest_replaces_ended_attempts_after_ack_and_cleanup_by_default() {
    for lost_supervisor in [false, true] {
        let f = Fixture::new(1);
        f.add();
        let gate = TcpListener::bind("127.0.0.1:0").unwrap();
        gate.set_nonblocking(true).unwrap();
        let path = repo(
            &f,
            &format!(
                "import socket\ndef test_task():\n    with socket.create_connection(('127.0.0.1',{}), timeout=40) as s:\n        s.sendall(b'start\\n')\n        assert s.recv(1)==b'p'\n",
                gate.local_addr().unwrap().port()
            ),
        );
        // Exercise the journal channel as well as a plain single-test session.
        if lost_supervisor {
            fs::write(path.join("pytest.ini"), "[pytest]\naddopts=-x\n").unwrap();
        }
        let runner = Connection::open(f.root.join("runner/runner.sqlite3")).unwrap();
        runner.execute_batch("CREATE TRIGGER withhold_ack BEFORE UPDATE OF ack ON jobs BEGIN SELECT RAISE(ABORT,'withheld ACK'); END;").unwrap();
        let batch = checked(submit(&f, &path, &["--request-id", "same"]))
            .trim()
            .to_owned();
        let (_, mut first) = signal(&gate);
        let db = database(&f);
        let raw: String = db
            .query_row("SELECT start FROM attempts", [], |row| row.get(0))
            .unwrap();
        let a: Start = serde_json::from_str(&raw).unwrap();
        f.stop_controller();
        f.start_controller();
        let observation = f.call(&Request::RunnerReconcile {
            attempt_id: a.key.attempt_id.clone(),
        });
        assert!(
            matches!(observation,Reply::RunnerAttempt{response:shardpacer::runner::AgentReply::Attempt{state,result:None}} if state=="running")
        );
        assert_eq!(
            db.query_row("SELECT count(*) FROM attempts", [], |r| r.get::<_, u32>(0))
                .unwrap(),
            1
        );
        if lost_supervisor {
            lose_supervisor(&f.root, a.key.attempt_id.as_str());
        } else {
            assert!(matches!(
                f.call(&Request::RunnerAbort {
                    attempt_id: a.key.attempt_id.clone(),
                    reason: "stop one attempt".into()
                }),
                Reply::RunnerAttempt { .. }
            ));
        }
        assert_eq!(first.read(&mut [0]).unwrap(), 0);
        await_value(&f, "SELECT count(*) FROM results", 1);
        let (original, kind): (String, String) = db
            .query_row(
                "SELECT binding,json_extract(delivery,'$.outcome') FROM results",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(
            kind,
            if lost_supervisor {
                "infrastructure_error"
            } else {
                "aborted"
            }
        );
        assert_eq!(
            db.query_row("SELECT count(*) FROM pytest_retries", [], |r| r
                .get::<_, u32>(0))
                .unwrap(),
            0
        );
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM runner_bookings WHERE active",
                [],
                |r| r.get::<_, u32>(0)
            )
            .unwrap(),
            1
        );
        assert_eq!(
            db.query_row("SELECT remaining FROM batch_work", [], |r| r
                .get::<_, u32>(0))
                .unwrap(),
            1
        );
        f.stop_controller();
        runner.execute_batch("DROP TRIGGER withhold_ack").unwrap();
        f.start_controller();
        let (_, mut second) = signal(&gate);
        // An old cleanup notification cannot release the replacement or schedule another copy.
        f.until_released(&a);
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM runner_bookings WHERE active",
                [],
                |r| r.get::<_, u32>(0)
            )
            .unwrap(),
            1
        );
        second.write_all(b"f").unwrap();
        await_value(&f, "SELECT count(*) FROM batch_terminal", 1);
        await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
        let wait = Command::new(binary())
            .arg("--server")
            .arg(&f.socket)
            .args(["batch", "wait", &batch])
            .output()
            .unwrap();
        assert_eq!(wait.status.code(), Some(1));
        assert_eq!(db.query_row("SELECT count(*) FROM attempts WHERE json_extract(start,'$.purpose')='retry' AND test_id=?", [a.key.test_id.as_str()],|r|r.get::<_,u32>(0)).unwrap(),1);
        f.stop_controller();
        f.start_controller();
        f.until_released(&a);
        assert_eq!(
            db.query_row(
                "SELECT binding FROM results WHERE attempt_id=?",
                [a.key.attempt_id.as_str()],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            original
        );
        for (table, n) in [
            ("attempts", 2),
            ("results", 2),
            ("timings", 2),
            ("winners", 1),
            ("pytest_retries", 1),
        ] {
            assert_eq!(
                db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r
                    .get::<_, u32>(0))
                    .unwrap(),
                n
            );
        }
    }
}

#[test]
fn retry_exclusions_bind_to_the_submission_and_survive_restart() {
    let name = "test_example.py::test_task";
    for args in [vec!["--no-retry"], vec!["--no-retry-test", name]] {
        let f = Fixture::new(1);
        f.add();
        let path = repo(&f, "import os\ndef test_task(): os._exit(25)\n");
        assert_eq!(
            submit(&f, &path, &["--no-retry-test", "unknown"])
                .status
                .code(),
            Some(2)
        );
        let mut flags = args.clone();
        flags.extend(["--request-id", "excluded"]);
        let batch = checked(submit(&f, &path, &flags)).trim().to_owned();
        await_value(
            &f,
            "SELECT count(*) FROM prepared_units WHERE state='blocked' AND reason='pytest_retry_excluded'",
            1,
        );
        f.stop_controller();
        if args == ["--no-retry"] {
            // Previous releases kept this proved, non-repeatable failure in an open batch.
            let mut db = database(&f);
            let legacy = db.transaction().unwrap();
            legacy
                .execute(
                    "DELETE FROM batch_infrastructure_failures WHERE batch_id=?",
                    [&batch],
                )
                .unwrap();
            legacy
                .execute("DELETE FROM batch_terminal WHERE batch_id=?", [&batch])
                .unwrap();
            legacy
                .execute("UPDATE batches SET open=1 WHERE batch_id=?", [&batch])
                .unwrap();
            legacy.commit().unwrap();
        }
        f.start_controller();
        assert_eq!(checked(submit(&f, &path, &flags)).trim(), batch);
        assert_eq!(
            submit(&f, &path, &["--request-id", "excluded"])
                .status
                .code(),
            Some(2)
        );
        let out = Command::new(binary())
            .arg("--server")
            .arg(&f.socket)
            .args(["--json", "batch", "tests", &batch])
            .output()
            .unwrap();
        let tests: serde_json::Value = serde_json::from_str(&checked(out)).unwrap();
        assert_eq!(tests["tests"][0]["reason"], "pytest_retry_excluded");
        assert_eq!(tests["tests"][0]["status"], "infrastructure_error");
        assert!(matches!(
            f.call(&Request::BatchWait {
                batch_id: batch.clone().try_into().unwrap()
            }),
            Reply::BatchFinished { exit_code: 3, .. }
        ));
        let db = database(&f);
        for (table, n) in [
            ("attempts", 1),
            ("results", 1),
            ("winners", 0),
            ("pytest_retries", 0),
        ] {
            assert_eq!(
                db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r
                    .get::<_, u32>(0))
                    .unwrap(),
                n
            );
        }
    }
}

#[test]
fn required_groups_retry_in_order_and_respect_member_exclusions() {
    for excluded in [false, true] {
        let f = Fixture::new(1);
        f.add();
        let gate = TcpListener::bind("127.0.0.1:0").unwrap();
        gate.set_nonblocking(true).unwrap();
        let path = repo(
            &f,
            &format!(
                r#"import os, socket
def report(name):
    with socket.create_connection(('127.0.0.1', {}), timeout=30) as s:
        s.sendall((name + '\n').encode())
        if s.recv(1) == b'x': os._exit(25)
def test_a(): report('a')
def test_b(): report('b')
"#,
                gate.local_addr().unwrap().port()
            ),
        );
        let mut flags = vec![
            "--group",
            "test_example.py::test_a",
            "test_example.py::test_b",
        ];
        if excluded {
            flags.extend(["--no-retry-test", "test_example.py::test_b"]);
        }
        checked(submit(&f, &path, &flags));
        let (label, mut first) = signal(&gate);
        assert_eq!(label, "a");
        first.write_all(b"x").unwrap();
        if excluded {
            await_value(
                &f,
                "SELECT count(*) FROM prepared_units WHERE state='blocked' AND reason='required_group_cannot_retry_intact'",
                1,
            );
            f.stop_controller();
            f.start_controller();
            let db = database(&f);
            assert_eq!(
                db.query_row("SELECT count(*) FROM pytest_retries", [], |r| r
                    .get::<_, u32>(0))
                    .unwrap(),
                0
            );
            assert_eq!(
                db.query_row("SELECT remaining FROM batch_work", [], |r| r
                    .get::<_, u32>(0))
                    .unwrap(),
                2
            );
        } else {
            for member in ["a", "b"] {
                let (name, mut test) = signal(&gate);
                assert_eq!(name, member);
                test.write_all(b"p").unwrap();
            }
            await_value(&f, "SELECT count(*) FROM winners", 2);
            await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
            let db = database(&f);
            assert_eq!(
                db.query_row("SELECT count(*) FROM pytest_retries", [], |r| r
                    .get::<_, u32>(0))
                    .unwrap(),
                1
            );
            assert_eq!(
                db.query_row(
                    "SELECT count(DISTINCT occupancy) FROM runner_bookings",
                    [],
                    |r| r.get::<_, u32>(0)
                )
                .unwrap(),
                2
            );
        }
    }
}

#[test]
fn an_open_legacy_batch_resumes_an_already_released_attempt() {
    let f = Fixture::new(1);
    f.add();
    let gate = TcpListener::bind("127.0.0.1:0").unwrap();
    gate.set_nonblocking(true).unwrap();
    let path = repo(
        &f,
        &format!(
            r#"import os, socket
def test_task():
    with socket.create_connection(('127.0.0.1', {}), timeout=30) as s:
        s.sendall(b'start\n')
        if s.recv(1) == b'x': os._exit(25)
"#,
            gate.local_addr().unwrap().port()
        ),
    );
    let batch = checked(submit(&f, &path, &["--no-retry"]))
        .trim()
        .to_owned();
    signal(&gate).1.write_all(b"x").unwrap();
    await_value(
        &f,
        "SELECT count(*) FROM prepared_units WHERE reason='pytest_retry_excluded'",
        1,
    );
    f.stop_controller();
    // A previous controller knew only the completed physical unit and its durable
    // infrastructure outcome. Its original batch header had no retry policy.
    let mut db = database(&f);
    let legacy = db.transaction().unwrap();
    legacy
        .execute(
            "DELETE FROM batch_infrastructure_failures WHERE batch_id=?",
            [&batch],
        )
        .unwrap();
    legacy
        .execute("DELETE FROM batch_terminal WHERE batch_id=?", [&batch])
        .unwrap();
    // That schema did not have the derived per-selector retry permission either.
    legacy
        .execute_batch("ALTER TABLE batch_members DROP COLUMN retry_allowed")
        .unwrap();
    legacy.execute("UPDATE batches SET open=1,requested=json_remove(requested,'$.header.pytest_retry') WHERE batch_id=?", [&batch]).unwrap();
    legacy
        .execute(
            "UPDATE prepared_units SET state='done',reason=NULL WHERE batch_id=?",
            [&batch],
        )
        .unwrap();
    legacy.commit().unwrap();
    f.start_controller();
    let (_, mut replacement) = signal(&gate);
    f.stop_controller();
    f.start_controller();
    replacement.write_all(b"p").unwrap();
    await_value(&f, "SELECT count(*) FROM winners", 1);
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    for (table, total) in [("attempts", 2), ("results", 2), ("pytest_retries", 1)] {
        assert_eq!(
            db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r
                .get::<_, u32>(0))
                .unwrap(),
            total
        );
    }
}

#[test]
fn a_confirmed_member_is_never_replayed_to_replace_its_partner() {
    for required in [false, true] {
        let f = Fixture::new(1);
        f.add();
        let path = repo(&f, "def test_a(): assert True\ndef test_b(): assert True\n");
        fs::write(
            path.join("pytest.ini"),
            "[pytest]\naddopts=--disable-plugin-autoload\n",
        )
        .unwrap();
        // A separate measured batch makes the automatic pair eligible.
        if !required {
            checked(submit(&f, &path, &["--single-session"]));
            await_value(&f, "SELECT count(*) FROM winners", 2);
            await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
        }
        let runner = Connection::open(f.root.join("runner/runner.sqlite3")).unwrap();
        // Fail only B's first local result commit. A's result is real and durable.
        runner.execute_batch("CREATE TRIGGER lose_b BEFORE UPDATE OF result ON jobs
            WHEN json_extract(NEW.result,'$.outcome')='passed' AND json_extract(OLD.grant,'$.selector')='test_example.py::test_b'
            AND json_extract(OLD.grant,'$.purpose')='regular' BEGIN SELECT RAISE(FAIL,'result lost before commit'); END;").unwrap();
        let args: &[&str] = if required { &["--single-session"] } else { &[] };
        let batch = checked(submit(&f, &path, args)).trim().to_owned();
        if required {
            await_value(
                &f,
                "SELECT count(*) FROM prepared_units WHERE state='blocked' AND reason='required_group_cannot_retry_intact'",
                1,
            );
        } else {
            await_value(&f, "SELECT count(*) FROM winners", 4);
        }
        await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
        f.stop_controller();
        f.start_controller();
        let db = database(&f);
        assert_eq!(db.query_row("SELECT count(*) FROM attempts WHERE batch_id=? AND json_extract(start,'$.selector')='test_example.py::test_a'",[&batch],|r|r.get::<_,u32>(0)).unwrap(),1);
        let retry_count = u32::from(!required);
        let counts: (u32, u32, u32) = db
            .query_row(
                "SELECT invocations,retries,single_session FROM pytest_counts WHERE batch_id=?",
                [&batch],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(counts, (1 + retry_count, retry_count, u32::from(required)));
        let view = crate::test_window(&f, &batch, None);
        let actual = view
            .batches
            .iter()
            .find(|b| b.batch_id.as_str() == batch)
            .unwrap()
            .pytest
            .as_ref()
            .unwrap();
        assert_eq!(
            (actual.invocations, actual.retries, actual.single_session),
            (
                u64::from(counts.0),
                u64::from(counts.1),
                u64::from(counts.2)
            )
        );
        // The warm-up, when present, is a different batch.
        let page = view.tests.unwrap();
        assert_eq!((page.total, page.matches), (2, 2));
        assert_eq!(
            page.rows
                .iter()
                .filter(|r| r.selector.ends_with("::test_a"))
                .count(),
            1
        );
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM attempts WHERE json_extract(start,'$.purpose')='retry'",
                [],
                |r| r.get::<_, u32>(0)
            )
            .unwrap(),
            retry_count
        );
        assert_eq!(
            db.query_row("SELECT count(*) FROM optional_sessions", [], |r| r
                .get::<_, u32>(0))
                .unwrap(),
            retry_count
        );
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM winners WHERE batch_id=?",
                [&batch],
                |r| r.get::<_, u32>(0)
            )
            .unwrap(),
            1 + retry_count
        );
    }
}
