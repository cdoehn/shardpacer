//! Kill a real service process while it is blocked at a transaction boundary.
use crate::clock::{Interval, Stamp, covered_nanos};
use crate::domain::*;
use crate::protocol::{self, Reply, Request};
use crate::service::{request, serve};
use rusqlite::Connection;
use serde_json::json;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

pub(crate) fn checkpoint(stage: &str) {
    let selected = std::env::var("SHARDPACER_TEST_STAGE").unwrap_or_default();
    if selected == stage || (selected == "pair" && matches!(stage, "before_commit" | "reserved")) {
        let path = std::env::var_os("SHARDPACER_TEST_GATE").unwrap();
        let mut gate = UnixStream::connect(path).unwrap();
        writeln!(gate, "{stage}").unwrap();
        let mut byte = [0];
        gate.read_exact(&mut byte).unwrap();
    }
}

#[test]
fn serve_child() {
    let Some(state) = std::env::var_os("SHARDPACER_TEST_STATE") else {
        return;
    };
    let root = PathBuf::from(state);
    serve(&root, &root.join("socket"), || {
        let mut gate = UnixStream::connect(std::env::var_os("SHARDPACER_TEST_GATE").unwrap())?;
        writeln!(gate, "ready")?;
        Ok(())
    })
    .unwrap();
}
struct ChildService(Child);
impl Drop for ChildService {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn spawn(root: &Path, stage: &str) -> ChildService {
    let mut child = Command::new(std::env::current_exe().unwrap());
    // The reset test supplies a local SSH sentinel to detect even a failed
    // capacity probe. No process in another test inherits this search path.
    if root.join("ssh").is_file() {
        child.env("PATH", root);
    }
    ChildService(
        child
            .args(["--exact", "storage::crash_test::serve_child", "--nocapture"])
            .env("SHARDPACER_TEST_STATE", root)
            .env("SHARDPACER_TEST_GATE", root.join("gate"))
            .env("SHARDPACER_TEST_STAGE", stage)
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    )
}
fn signal(gate: &UnixListener, expected: &str) -> UnixStream {
    let mut poll = [rustix::event::PollFd::new(
        gate,
        rustix::event::PollFlags::IN,
    )];
    assert_eq!(
        rustix::event::poll(
            &mut poll,
            Some(&rustix::time::Timespec {
                tv_sec: 20,
                tv_nsec: 0
            })
        )
        .unwrap(),
        1,
        "expected {expected}"
    );
    let stream = gate.accept().unwrap().0;
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut line = String::new();
    BufReader::new(&stream).read_line(&mut line).unwrap();
    assert_eq!(line.trim(), expected);
    stream
}
fn phase(name: &str, a: u64, b: u64) -> Interval {
    let stamp = |nanos| Stamp {
        domain: "runner-boot-id".into(),
        nanos,
    };
    Interval {
        phase: name.into(),
        start: stamp(a),
        end: stamp(b),
    }
}
fn fixture(socket: &Path) -> (Start, Finish, Vec<u8>) {
    delivery_fixture(socket, false)
}
fn delivery_fixture(socket: &Path, pair: bool) -> (Start, Finish, Vec<u8>) {
    let identity:TestIdentity=serde_json::from_value(json!({"source":"src","manifest":{"mod.py":digest(b"fixture")},"adapter":"pytest","logical_path":"mod.py::case","parameters":{}})).unwrap();
    let mut start:Start=serde_json::from_value(json!({"batch_id":"b","test_id":identity.id().unwrap(),"attempt_id":"a","identity":identity,"snapshot_id":"s","environment":"env","host_id":"h","worker_id":"w","block_id":"q","occupancy_id":"o","purpose":"regular","required":["report"]})).unwrap();
    let node = start.identity.logical_path.clone();
    let h = crate::batch::Submission {
        git_revision: false,
        git_commit_object: false,
        adapter: Default::default(),
        source: start.identity.source.clone(),
        snapshot: "main".into(),
        environment: start.environment.clone(),
        priority: 0,
        request_id: None,
        groups: vec![],
        single_session: false,
        pytest_retry: Default::default(),
        pytest_parallel: Default::default(),
    };
    let mut nodes = vec![node.clone()];
    if pair {
        nodes.push("mod.py::other".into());
    }
    start.key.batch_id =
        crate::service::submit_collected(socket, h, &nodes, &nodes, start.snapshot_id.clone())
            .unwrap();
    let Reply::Focus(f) = request(socket, &Request::QueueFocus).unwrap() else {
        panic!("no focus")
    };
    start.generation = Some(f.generation);
    start.selector = Some(node);
    let bytes = b"\x03original output\n\xff".to_vec();
    let finish = Finish {
        key: start.key.clone(),
        outcome: Outcome::Passed,
        optional_artifacts: Default::default(),
        artifacts: [(
            "report".into(),
            Artifact {
                sha256: digest(&bytes),
                length: bytes.len() as u64,
            },
        )]
        .into(),
        runtime: Runtime::Measured { nanos: 30 },
        adapter_report: None,
        phases: vec![
            phase("setup", 20, 40),
            phase("capture", 30, 45),
            phase("teardown", 45, 50),
        ],
        reason: None,
        phase: None,
    };
    (start, finish, bytes)
}
fn setup(socket: &Path, start: &Start, finish: &Finish, bytes: &[u8]) {
    assert!(matches!(
        request(socket, &Request::RequestStart(start.clone())).unwrap(),
        Reply::Start(_)
    ));
    let mut upload = UnixStream::connect(socket).unwrap();
    protocol::write(
        &mut upload,
        &Request::ArtifactUpload(finish.artifacts["report"].clone()),
    )
    .unwrap();
    upload.write_all(bytes).unwrap();
    assert!(matches!(
        protocol::read(&mut BufReader::new(upload)).unwrap(),
        Some(Reply::ArtifactStored(_))
    ));
}
fn counts(db: &Connection) -> Vec<i64> {
    ["results", "timings", "artifact_refs", "winners"]
        .iter()
        .map(|name| {
            db.query_row(&format!("SELECT count(*) FROM {name}"), [], |r| r.get(0))
                .unwrap()
        })
        .collect()
}
// Keep the window between the durable result and its observation open until
// a late waiter has had a chance to read the terminal row.
fn wait_during_observation() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let socket = root.join("socket");
    let gate = UnixListener::bind(root.join("gate")).unwrap();
    let _child = spawn(root, "commit_before_observation");
    signal(&gate, "ready");
    let (start, finish, bytes) = fixture(&socket);
    setup(&socket, &start, &finish, &bytes);
    let mut sender = UnixStream::connect(&socket).unwrap();
    protocol::write(&mut sender, &Request::Result(finish)).unwrap();
    let mut held = signal(&gate, "commit_before_observation");
    let db = Connection::open(root.join("shardpacer.sqlite3")).unwrap();
    let observed = || {
        db.query_row(
            "SELECT count(r.durable) FROM batch_terminal t JOIN winners w USING(batch_id)
         JOIN results r USING(attempt_id) WHERE t.batch_id=? AND t.exit_code=0",
            [start.key.batch_id.as_str()],
            |r| r.get::<_, usize>(0),
        )
        .unwrap()
    };
    assert_eq!(observed(), 0);
    let mut late = UnixStream::connect(&socket).unwrap();
    protocol::write(
        &mut late,
        &Request::BatchWait {
            batch_id: start.key.batch_id.clone(),
        },
    )
    .unwrap();
    late.set_read_timeout(Some(Duration::from_millis(250)))
        .unwrap();
    assert!(
        matches!(late.read(&mut [0]), Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut)),
        "batch wait returned before the observation was persisted"
    );
    held.write_all(b"G").unwrap();
    late.set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    assert!(matches!(
        protocol::read(&mut BufReader::new(late)).unwrap(),
        Some(Reply::BatchFinished { exit_code: 0, .. })
    ));
    assert_eq!(observed(), 1);
}

#[test]
fn recovers_at_both_sides_of_commit_without_duplicate_results() {
    wait_during_observation();
    for stage in ["before_commit", "commit_before_observation", "after_commit"] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let socket = root.join("socket");
        let gate = UnixListener::bind(root.join("gate")).unwrap();
        let mut child = spawn(root, stage);
        signal(&gate, "ready");
        let (start, finish, bytes) = fixture(&socket);
        setup(&socket, &start, &finish, &bytes);
        let mut waiting = UnixStream::connect(&socket).unwrap();
        protocol::write(&mut waiting, &Request::Result(finish.clone())).unwrap();
        let _held = signal(&gate, stage);
        assert!(matches!(
            request(&socket, &Request::Status).unwrap(),
            Reply::Status { running: true }
        ));
        let db = Connection::open(root.join("shardpacer.sqlite3")).unwrap();
        let committed = i64::from(stage != "before_commit");
        assert_eq!(counts(&db), vec![committed; 4]);
        child.0.kill().unwrap();
        child.0.wait().unwrap();
        assert!(
            protocol::read::<Reply>(&mut BufReader::new(waiting))
                .unwrap()
                .is_none()
        );
        let _restarted = spawn(root, "no_hold");
        signal(&gate, "ready");
        let get = || {
            let Reply::Attempt { record } = request(
                &socket,
                &Request::AttemptShow {
                    attempt_id: start.key.attempt_id.clone(),
                },
            )
            .unwrap() else {
                panic!("attempt missing")
            };
            record
        };
        let observed = get();
        assert_eq!(observed.start, start);
        assert_eq!(observed.result.is_some(), committed == 1);
        let Reply::Ack(ack) = request(&socket, &Request::Result(finish.clone())).unwrap() else {
            panic!("unconfirmed replay")
        };
        let verified = get();
        assert_eq!(verified.ack.as_ref(), Some(&ack));
        assert_eq!(verified.result.as_ref(), Some(&finish));
        assert_eq!(covered_nanos(&finish.phases).unwrap(), 30);
        if stage == "commit_before_observation" {
            assert!(verified.result_durable.is_none());
            assert!(matches!(
                request(
                    &socket,
                    &Request::BatchWait {
                        batch_id: start.key.batch_id.clone()
                    }
                )
                .unwrap(),
                Reply::BatchFinished { exit_code: 0, .. }
            ));
            assert_eq!(
                verified.result_durable_missing_reason.as_deref(),
                Some("commit_timestamp_unobserved")
            );
        } else {
            assert!(verified.result_durable.is_some());
            assert!(verified.result_durable_missing_reason.is_none());
        }
        if committed == 1 {
            assert_eq!(observed.result_durable, verified.result_durable);
            assert_eq!(observed.ack, verified.ack);
        }
        let mut changed_file = finish.clone();
        changed_file.artifacts.get_mut("report").unwrap().sha256 = digest(b"never uploaded");
        let mut changed_outcome = finish.clone();
        changed_outcome.outcome = Outcome::Failed;
        for changed in [changed_file, changed_outcome] {
            let reply = request(&socket, &Request::Result(changed)).unwrap();
            assert!(
                matches!(&reply, Reply::Error { code: 2, message } if message == "conflict: different content for completed attempt"),
                "unexpected response to conflicting replay: {reply:?}"
            );
        }
        assert!(
            matches!(request(&socket,&Request::Result(finish.clone())).unwrap(),Reply::Ack(a) if a==ack)
        );
        assert_eq!(get().result.as_ref(), Some(&finish));
        assert_eq!(counts(&db), vec![1; 4]);
        let destination = root.join("received");
        crate::service::download(&socket, digest(&bytes), &destination).unwrap();
        assert_eq!(std::fs::read(destination).unwrap(), bytes);
        assert!(matches!(
            request(&socket, &Request::Stop).unwrap(),
            Reply::Stopped
        ));
    }
}
#[test]
fn write_failure_rolls_back_and_replay_still_works() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let socket = root.join("socket");
    let gate = UnixListener::bind(root.join("gate")).unwrap();
    let _child = spawn(root, "no_hold");
    signal(&gate, "ready");
    let (start, finish, bytes) = fixture(&socket);
    setup(&socket, &start, &finish, &bytes);
    let db = Connection::open(root.join("shardpacer.sqlite3")).unwrap();
    db.execute_batch("CREATE TRIGGER reject_timing BEFORE INSERT ON timing_values BEGIN SELECT RAISE(ABORT,'write failure'); END;").unwrap();
    assert!(matches!(
        request(&socket, &Request::Result(finish.clone())).unwrap(),
        Reply::Error { .. }
    ));
    assert_eq!(counts(&db), vec![0; 4]);
    db.execute_batch("DROP TRIGGER reject_timing").unwrap();
    assert!(matches!(
        request(&socket, &Request::Result(finish)).unwrap(),
        Reply::Ack(_)
    ));
    assert_eq!(counts(&db), vec![1; 4]);
    assert!(matches!(
        request(&socket, &Request::Stop).unwrap(),
        Reply::Stopped
    ));
}

// Inspect the cached statements after they have been returned to the single writer connection.
// SQLITE_STMTSTATUS_RUN is cumulative across resets of one prepared statement.
pub(crate) fn observed(db: &Connection, attempt: &str) {
    checkpoint("after_commit");
    if std::env::var("SHARDPACER_TEST_STAGE").as_deref() != Ok("pair") {
        return;
    }
    let counts = [
        "SELECT binding FROM results WHERE attempt_id=?",
        "INSERT INTO timing_values VALUES(?,?)",
        "INSERT INTO artifact_refs VALUES(?,?,?,?)",
        "UPDATE results SET durable=? WHERE attempt_id=?",
    ]
    .map(|sql| {
        db.prepare_cached(sql)
            .unwrap()
            .get_status(rusqlite::StatementStatus::Run)
    });
    let thread = std::thread::current();
    assert_eq!(thread.name(), Some("sqlite-writer"));
    let durable: String = db
        .query_row(
            "SELECT durable FROM results WHERE attempt_id=?",
            [attempt],
            |r| r.get(0),
        )
        .unwrap();
    let observation = json!({
        "attempt":attempt,"thread":format!("{:?}",thread.id()),
        "connection":format!("{db:p}"),"runs":counts,
        "durable":serde_json::from_str::<Stamp>(&durable).unwrap()
    });
    let path = PathBuf::from(std::env::var_os("SHARDPACER_TEST_STATE").unwrap());
    std::fs::write(path.join(attempt), observation.to_string()).unwrap();
}

#[test]
fn booked_start_crosses_held_result_transaction_and_writer_reuses_statements() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let socket = root.join("socket");
    let gate = UnixListener::bind(root.join("gate")).unwrap();
    let _child = spawn(root, "pair");
    signal(&gate, "ready");
    let (a, first, bytes) = delivery_fixture(&socket, true);
    setup(&socket, &a, &first, &bytes);

    let mut b = a.clone();
    b.identity.logical_path = "mod.py::other".into();
    b.selector = Some(b.identity.logical_path.clone());
    b.key.test_id = b.identity.id().unwrap();
    b.key.attempt_id = "second".to_string().try_into().unwrap();
    b.worker_id = "w2".to_string().try_into().unwrap();
    b.occupancy_id = "o2".to_string().try_into().unwrap();
    b.block_id = "q2".to_string().try_into().unwrap();

    let send = |r: Request| {
        let mut s = UnixStream::connect(&socket).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(8))).unwrap();
        protocol::write(&mut s, &r).unwrap();
        BufReader::new(s)
    };
    let mut independent = send(Request::RequestStart(b.clone()));
    let mut reserved = signal(&gate, "reserved");
    let db = Connection::open(root.join("shardpacer.sqlite3")).unwrap();
    assert_eq!(
        db.query_row("SELECT count(*) FROM attempts", [], |row| row
            .get::<_, usize>(0))
            .unwrap(),
        2
    );
    let mut awaiting_ack = send(Request::Result(first.clone()));
    let mut transaction = signal(&gate, "before_commit");
    assert_eq!(counts(&db), vec![0; 4]);
    reserved.write_all(&[1]).unwrap();
    let Some(Reply::Start(grant)) = protocol::read(&mut independent).unwrap() else {
        panic!("grant blocked")
    };
    assert_eq!(*grant, b);
    assert_eq!(counts(&db), vec![0; 4]);
    // The independent grant is on the wire, while result A remains uncommitted.
    awaiting_ack.get_ref().set_nonblocking(true).unwrap();
    assert_eq!(
        awaiting_ack.read(&mut [0]).unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    awaiting_ack.get_ref().set_nonblocking(false).unwrap();
    transaction.write_all(&[1]).unwrap();
    let take_ack = |input: &mut BufReader<UnixStream>, start: &Start| {
        let Some(Reply::Ack(ack)) = protocol::read(input).unwrap() else {
            panic!("missing receipt")
        };
        assert_eq!(ack.key, start.key);
        let info: serde_json::Value = serde_json::from_slice(
            &std::fs::read(root.join(start.key.attempt_id.as_str())).unwrap(),
        )
        .unwrap();
        assert_eq!(info["attempt"], start.key.attempt_id.as_str());
        eprintln!("writer {info} ack={}", ack.binding_sha256);
        info
    };
    let left = take_ack(&mut awaiting_ack, &a);
    let mut second = first;
    second.key = b.key.clone();
    let mut other = send(Request::Result(second));
    let mut held = signal(&gate, "before_commit");
    assert_eq!(counts(&db), vec![1; 4]);
    held.write_all(&[1]).unwrap();
    let right = take_ack(&mut other, &b);
    assert_eq!(counts(&db), vec![2; 4]);
    for name in ["thread", "connection"] {
        assert_eq!(left[name], right[name]);
    }
    assert_eq!(left["runs"], json!(vec![1; 4]));
    assert_eq!(right["runs"], json!(vec![2; 4]));
    assert_eq!(left["durable"]["domain"], right["durable"]["domain"]);
    assert!(
        left["durable"]["nanos"].as_u64().unwrap() < right["durable"]["nanos"].as_u64().unwrap()
    );
    assert!(matches!(
        request(&socket, &Request::Stop).unwrap(),
        Reply::Stopped
    ));
}

#[test]
fn process_loss_mid_upload_cannot_publish_or_ack_partial_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let socket = root.join("socket");
    let gate = UnixListener::bind(root.join("gate")).unwrap();
    let mut child = spawn(root, "no_hold");
    signal(&gate, "ready");
    let (a, mut finish, _) = fixture(&socket);
    let bytes = vec![0x4a; 1024 * 1024];
    let object = Artifact {
        length: bytes.len() as u64,
        sha256: digest(&bytes),
    };
    finish.artifacts.insert("report".into(), object.clone());
    assert!(matches!(
        request(&socket, &Request::RequestStart(a.clone())).unwrap(),
        Reply::Start(_)
    ));
    assert!(matches!(
        request(&socket, &Request::Result(finish.clone())).unwrap(),
        Reply::Error { .. }
    ));
    let objects = root.join("objects");
    let path = objects.join(&object.sha256);
    let mut writer = UnixStream::connect(&socket).unwrap();
    protocol::write(&mut writer, &Request::ArtifactUpload(object.clone())).unwrap();
    writer.write_all(&bytes[..bytes.len() / 2]).unwrap();
    let until = std::time::Instant::now() + Duration::from_secs(8);
    while !std::fs::read_dir(&objects).unwrap().flatten().any(|entry| {
        entry
            .metadata()
            .is_ok_and(|m| m.len() > 0 && m.len() < object.length)
    }) {
        assert!(std::time::Instant::now() < until, "upload has not started");
        std::thread::sleep(Duration::from_millis(5));
    }
    child.0.kill().unwrap();
    child.0.wait().unwrap();
    match writer.read(&mut [0]) {
        Ok(0) => {}
        Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => {}
        other => panic!("unexpected upload response: {other:?}"),
    }
    assert!(!path.exists());
    let _next = spawn(root, "no_hold");
    signal(&gate, "ready");
    let db = Connection::open(root.join("shardpacer.sqlite3")).unwrap();
    assert_eq!(counts(&db), vec![0; 4]);
    assert!(matches!(
        request(&socket, &Request::Result(finish.clone())).unwrap(),
        Reply::Error { .. }
    ));
    let mut resend = UnixStream::connect(&socket).unwrap();
    protocol::write(&mut resend, &Request::ArtifactUpload(object)).unwrap();
    resend.write_all(&bytes).unwrap();
    assert!(matches!(
        protocol::read(&mut BufReader::new(resend)).unwrap(),
        Some(Reply::ArtifactStored(_))
    ));
    assert!(matches!(
        request(&socket, &Request::Result(finish.clone())).unwrap(),
        Reply::Ack(_)
    ));
    assert!(matches!(
        request(&socket, &Request::Result(finish)).unwrap(),
        Reply::Ack(_)
    ));
    assert_eq!(counts(&db), vec![1; 4]);
    assert_eq!(std::fs::read(path).unwrap(), bytes);
    assert!(matches!(
        request(&socket, &Request::Stop).unwrap(),
        Reply::Stopped
    ));
}

#[test]
fn reset_resumes_after_host_key_removal_without_repeating_remote_cleanup() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let socket = root.join("socket");
    let gate = UnixListener::bind(root.join("gate")).unwrap();
    let id = "accepted-reset";
    drop(crate::store::Store::open(root).unwrap());
    std::fs::create_dir_all(root.join("host-keys")).unwrap();
    use std::os::unix::fs::PermissionsExt;
    let ssh = root.join("ssh");
    std::fs::write(
        &ssh,
        "#!/bin/sh\n: > \"$SHARDPACER_TEST_STATE/ssh-called\"\nexit 91\n",
    )
    .unwrap();
    std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o700)).unwrap();
    let pin = root.join("host-keys").join(digest(b"worker"));
    std::fs::write(&pin, b"private fixture").unwrap();
    // Durable state after a runner has already acknowledged the reset.
    // It is deliberately unreachable. The controller must need no new channel.
    let db = Connection::open(root.join("shardpacer.sqlite3")).unwrap();
    db.execute_batch(r#"PRAGMA foreign_keys=ON;
        INSERT INTO runner_hosts VALUES('worker','{"host":"worker","slots":1,"ssh":"ssh://127.0.0.1:1","min_free_bytes":10000000000,"known_hosts":"unused","binary":"shardpacer"}','unused','ready',NULL);
        INSERT INTO test_proofs VALUES('test','{}');
        INSERT INTO attempts VALUES('trial','old','test','{}','{}','{}',NULL);
        INSERT INTO results(attempt_id,delivery,binding) VALUES('trial','{}','proof');
        INSERT INTO winners VALUES('old','test','trial');
        INSERT INTO clean_jobs(id,request,scope,cut)
            VALUES('accepted-reset','token','{"kind":"reset","all":true}',1);
        INSERT INTO clean_sites(job,location,items,discovered,matched,state,removed)
            VALUES('accepted-reset','runner:worker','{}',1,5,'done',5);
        CREATE TRIGGER reject_second_cleanup BEFORE UPDATE OF state ON clean_sites
          WHEN old.location = 'runner:worker' BEGIN SELECT RAISE(ABORT,'runner already confirmed'); END;"#).unwrap();
    let mut items = crate::clean::Items::default();
    items.attempts.push("trial".into());
    db.execute(
        "INSERT INTO clean_sites(job,location,items,discovered,matched,state)
        VALUES(?,'controller',?,1,1,'pending')",
        (id, serde_json::to_string(&items).unwrap()),
    )
    .unwrap();
    {
        let first = spawn(root, "reset_keys_removed");
        signal(&gate, "ready");
        let _hold = signal(&gate, "reset_keys_removed");
        assert!(!pin.exists());
        drop(first);
    }
    assert_eq!(counts(&db), [1, 0, 0, 1]);
    let _next = spawn(root, "resume");
    signal(&gate, "ready");
    let until = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        if let Ok(Reply::Cleanup(report)) =
            request(&socket, &Request::CleanStatus { id: id.into() })
        {
            assert_ne!(report.state, "failed", "{report:?}");
            if report.state == "completed" {
                assert_eq!(report.id.as_deref(), Some(id));
                let site = report
                    .sites
                    .iter()
                    .find(|s| s.location == "runner:worker")
                    .unwrap();
                assert_eq!(site.removed, 5);
                assert_eq!(site.state, "done");
                break;
            }
        }
        assert!(std::time::Instant::now() < until, "reset did not resume");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        !root.join("ssh-called").exists(),
        "contacted an acknowledged runner"
    );
    assert_eq!(counts(&db), vec![0; 4]);
    assert_eq!(
        db.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| {
            r.get::<_, usize>(0)
        })
        .unwrap(),
        0
    );
}
