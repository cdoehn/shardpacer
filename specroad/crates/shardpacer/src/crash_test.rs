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
    if std::env::var("SHARDPACER_TEST_STAGE").as_deref() == Ok(stage) {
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
    ChildService(
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "crash_test::serve_child", "--nocapture"])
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
    let identity:TestIdentity=serde_json::from_value(json!({"source":"src","manifest":{"mod.py":digest(b"fixture")},"adapter":"pytest","logical_path":"mod.py::case","parameters":{}})).unwrap();
    let mut start:Start=serde_json::from_value(json!({"batch_id":"b","test_id":identity.id().unwrap(),"attempt_id":"a","identity":identity,"snapshot_id":"s","environment":"env","host_id":"h","worker_id":"w","block_id":"q","occupancy_id":"o","purpose":"regular","required":["report"]})).unwrap();
    let node = start.identity.logical_path.clone();
    let h = crate::batch::Submission {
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
    start.key.batch_id = crate::service::submit_collected(
        socket,
        h,
        std::slice::from_ref(&node),
        std::slice::from_ref(&node),
        start.snapshot_id.clone(),
    )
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
#[test]
fn recovers_at_both_sides_of_commit_without_duplicate_results() {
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
    db.execute_batch("CREATE TRIGGER reject_timing BEFORE INSERT ON timings BEGIN SELECT RAISE(ABORT,'write failure'); END;").unwrap();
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
