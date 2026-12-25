use serde_json::{Value, json};
use shardpacer::domain::*;
use shardpacer::protocol::{self, Reply, Request};
use shardpacer::service;
use std::io::{BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Command, Output};

fn test_binary() -> String {
    std::env::var("SHARDPACER_TEST_BINARY")
        .unwrap_or_else(|_| env!("CARGO_BIN_EXE_shardpacer").to_owned())
}
struct Controller {
    dir: tempfile::TempDir,
    socket: PathBuf,
}
impl Controller {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("controller.sock");
        let s = Self { dir, socket };
        s.cli(&["server", "start"]);
        s
    }
    fn cmd(&self, args: &[&str]) -> Output {
        Command::new(test_binary())
            .env("SHARDPACER_STATE_DIR", self.dir.path())
            .arg("--json")
            .args(args)
            .output()
            .unwrap()
    }
    fn cli(&self, args: &[&str]) -> Vec<u8> {
        let out = self.cmd(args);
        assert!(
            out.status.success(),
            "{args:?} {}",
            String::from_utf8_lossy(&out.stderr)
        );
        out.stdout
    }
    fn call(&self, r: Request) -> Reply {
        service::request(&self.socket, &r).unwrap()
    }
    fn upload(&self, meta: &Artifact, bytes: &[u8]) -> Reply {
        let mut socket = UnixStream::connect(&self.socket).unwrap();
        protocol::write(&mut socket, &Request::ArtifactUpload(meta.clone())).unwrap();
        socket.write_all(bytes).unwrap();
        socket.shutdown(std::net::Shutdown::Write).unwrap();
        protocol::read(&mut BufReader::new(socket))
            .unwrap()
            .unwrap()
    }
}
impl Drop for Controller {
    fn drop(&mut self) {
        let _ = service::request(&self.socket, &Request::Stop);
    }
}
fn start() -> Start {
    let identity: TestIdentity = serde_json::from_value(json!({
        "source":"work/core","manifest":{"tests/case.py":digest(b"assert 2+2==4")},
        "adapter":"pytest/v1","logical_path":"tests/case.py::test_sum","parameters":{}
    }))
    .unwrap();
    serde_json::from_value(
        json!({"batch_id":"batch-one","test_id":identity.id().unwrap(),"attempt_id":"attempt-one",
      "snapshot_id":"snap-1","identity":identity,"environment":"linux-python3","host_id":"runner-1",
      "worker_id":"slot-2","block_id":"block-1","occupancy_id":"booking-1","purpose":"regular",
      "required":["stdout"]}),
    )
    .unwrap()
}
fn register(c: &Controller, priority: i64) -> Start {
    register_members(c, priority, &[start().identity.logical_path])
}
fn register_members(c: &Controller, priority: i64, members: &[String]) -> Start {
    let mut g = start();
    let node = g.identity.logical_path.clone();
    let header = shardpacer::batch::Submission {
        git_revision: false,
        git_commit_object: false,
        adapter: Default::default(),
        source: g.identity.source.clone(),
        snapshot: "main".into(),
        environment: g.environment.clone(),
        priority,
        request_id: None,
        groups: vec![],
        single_session: false,
        pytest_retry: Default::default(),
        pytest_parallel: Default::default(),
    };
    g.key.batch_id =
        service::submit_collected(&c.socket, header, members, members, g.snapshot_id.clone())
            .unwrap();
    let Reply::Focus(f) = c.call(Request::QueueFocus) else {
        panic!("no focus")
    };
    g.generation = Some(f.generation);
    g.selector = Some(node);
    g
}
fn result(start: &Start, artifact: Artifact) -> Finish {
    Finish {
        key: start.key.clone(),
        outcome: Outcome::Passed,
        optional_artifacts: Default::default(),
        artifacts: [("stdout".into(), artifact)].into(),
        runtime: Runtime::Measured { nanos: 750 },
        adapter_report: None,
        phases: vec![],
        phase: None,
        reason: None,
    }
}
#[test]
fn cli_recovers_attempt_result_and_original_artifact() {
    let c = Controller::new();
    let grant = register(&c, 0);
    assert!(matches!(c.call(Request::RequestStart(grant.clone())),Reply::Start(s) if *s==grant));
    let bytes = b"test output\0\xff\n";
    let meta = Artifact {
        sha256: digest(bytes),
        length: bytes.len() as u64,
    };
    let delivery = result(&grant, meta.clone());
    assert!(matches!(
        c.call(Request::Result(delivery.clone())),
        Reply::Error { .. }
    ));
    let no_result = || {
        let Reply::Attempt { record } = c.call(Request::AttemptShow {
            attempt_id: grant.key.attempt_id.clone(),
        }) else {
            panic!("missing attempt")
        };
        assert!(record.ack.is_none() && record.result.is_none());
    };
    let mut unknown = delivery.clone();
    unknown.key.attempt_id = "unknown".to_owned().try_into().unwrap();
    assert!(matches!(
        c.call(Request::Result(unknown)),
        Reply::Error { .. }
    ));
    no_result();
    let mut invalid = serde_json::to_value(Request::Result(delivery.clone())).unwrap();
    invalid["outcome"] = json!("not_a_status");
    let mut client = UnixStream::connect(&c.socket).unwrap();
    protocol::write(&mut client, &invalid).unwrap();
    client.shutdown(std::net::Shutdown::Write).unwrap();
    assert!(matches!(
        protocol::read(&mut BufReader::new(client)).unwrap(),
        None | Some(Reply::Error { .. })
    ));
    no_result();
    let mut wrong = bytes.to_vec();
    wrong[0] ^= 1;
    assert!(matches!(c.upload(&meta, &wrong), Reply::Error { .. }));
    no_result();
    assert!(matches!(c.upload(&meta, b"wrong"), Reply::Error { .. }));
    for restart in [false, true] {
        if restart {
            c.cli(&["server", "stop"]);
            c.cli(&["server", "start"]);
        }
        let pending: Value =
            serde_json::from_slice(&c.cli(&["attempt", "show", "attempt-one"])).unwrap();
        assert_eq!(
            pending["record"]["pending_delivery"],
            serde_json::to_value(&delivery).unwrap()
        );
        assert!(pending["record"]["result"].is_null());
        assert!(pending["record"]["ack"].is_null());
    }
    assert!(matches!(c.upload(&meta,bytes),Reply::ArtifactStored(a) if a==meta));
    let Reply::Ack(ack) = c.call(Request::Result(delivery.clone())) else {
        panic!("missing ack")
    };
    assert_eq!(ack.key, grant.key);
    assert!(matches!(c.upload(&meta, &wrong), Reply::Error { .. }));
    c.cli(&["server", "stop"]);
    c.cli(&["server", "start"]);
    let record: Value =
        serde_json::from_slice(&c.cli(&["attempt", "show", "attempt-one"])).unwrap();
    assert_eq!(
        record["record"]["start"],
        serde_json::to_value(grant).unwrap()
    );
    assert_eq!(
        record["record"]["result"],
        serde_json::to_value(delivery).unwrap()
    );
    assert_eq!(record["record"]["ack"], serde_json::to_value(ack).unwrap());
    assert!(record["record"].get("pending_delivery").is_none());
    for name in ["received", "ready", "grant_sent", "result_durable"] {
        assert!(record["record"][name]["nanos"].as_u64().unwrap() > 0);
    }
    let file = c.dir.path().join("out");
    c.cli(&[
        "artifact",
        "get",
        &meta.sha256,
        "--output",
        file.to_str().unwrap(),
    ]);
    assert_eq!(std::fs::read(file).unwrap(), bytes);
}
#[test]
fn identity_follows_code_and_typed_parameters_across_submissions() {
    let mut legacy = start().identity;
    legacy.source = "a/\"répo".into();
    legacy.logical_path = "arbre/straße\nclé".into();
    legacy.parameters.insert(
        "été".into(),
        Parameter {
            kind: "str".into(),
            value: json!({"é":[4,"ß"]}),
        },
    );
    assert_eq!(
        legacy.id().unwrap().as_str(),
        format!("t1-{}", digest(&serde_json::to_vec(&(1, &legacy)).unwrap()))
    );

    let first = start();
    let mut second = first.clone();
    second.key.batch_id = "another".to_owned().try_into().unwrap();
    assert_eq!(first.identity.id().unwrap(), second.identity.id().unwrap());
    assert!(
        first
            .identity
            .manifest
            .shares_files_with(&second.identity.manifest)
    );
    let mut files = (*second.identity.manifest).clone();
    files.insert("lib.py".into(), digest(b"new implementation"));
    second.identity.manifest = files.into();
    assert_ne!(first.identity.id().unwrap(), second.identity.id().unwrap());
    let mut string = first.identity.clone();
    string.parameters.insert(
        "p".into(),
        Parameter {
            kind: "str".into(),
            value: json!("1"),
        },
    );
    let mut integer = first.identity.clone();
    integer.parameters.insert(
        "p".into(),
        Parameter {
            kind: "int".into(),
            value: json!(1),
        },
    );
    assert_ne!(string.id().unwrap(), integer.id().unwrap());
    let c = Controller::new();
    assert!(matches!(
        c.call(Request::RequestStart(second)),
        Reply::Error { .. }
    ));
}

#[test]
fn fragmented_coalesced_unknown_and_unterminated_frames() {
    let c = Controller::new();
    let mut grant = register(&c, 0);
    grant.required.push("Prüfbericht".into());
    let mut full = vec![];
    protocol::write(&mut full, &Request::RequestStart(grant.clone())).unwrap();
    let split = full
        .windows(2)
        .position(|bytes| bytes == "ü".as_bytes())
        .unwrap()
        + 1;
    let absent = || {
        matches!(
            c.call(Request::AttemptShow {
                attempt_id: grant.key.attempt_id.clone()
            }),
            Reply::Error { .. }
        )
    };
    for end in [split, full.len() - 1] {
        let mut incomplete = UnixStream::connect(&c.socket).unwrap();
        incomplete.write_all(&full[..end]).unwrap();
        assert!(absent());
        incomplete.shutdown(std::net::Shutdown::Write).unwrap();
        assert!(
            protocol::read::<Reply>(&mut BufReader::new(incomplete))
                .unwrap()
                .is_none()
        );
        assert!(absent());
    }
    let mut socket = UnixStream::connect(&c.socket).unwrap();
    let mut r = BufReader::new(socket.try_clone().unwrap());
    let mut bad: Value = serde_json::from_slice(&full).unwrap();
    bad["version"] = json!(2);
    writeln!(socket, "{bad}").unwrap();
    assert!(matches!(
        protocol::read(&mut r).unwrap(),
        Some(Reply::Error { code: 2, message }) if message.contains("unsupported protocol version")
    ));
    assert!(absent());
    socket.write_all(&full[..split]).unwrap();
    assert!(absent());
    let mut packet = full[split..].to_vec();
    protocol::write(&mut packet, &Request::Status).unwrap();
    socket.write_all(&packet).unwrap();
    assert!(matches!(protocol::read(&mut r).unwrap(),Some(Reply::Start(a)) if *a==grant));
    assert!(matches!(
        protocol::read(&mut r).unwrap(),
        Some(Reply::Status { running: true })
    ));
    let reply = c.call(Request::RequestStart(grant.clone()));
    assert!(matches!(reply, Reply::Start(actual) if *actual == grant));
    let db = rusqlite::Connection::open(c.dir.path().join("shardpacer.sqlite3")).unwrap();
    assert_eq!(
        db.query_row("SELECT count(*) FROM attempts", [], |row| row
            .get::<_, u64>(0))
            .unwrap(),
        1
    );
}

#[test]
fn live_transfer_limit_backpressures_uploads_and_survives_restart() {
    use std::time::{Duration, Instant};
    let c = Controller::new();
    let key = "transfer_concurrency_limit";
    let limit = |args: &[&str]| {
        serde_json::from_slice::<Value>(&c.cli(args)).unwrap()["values"][key]
            .as_u64()
            .unwrap()
    };
    assert_eq!(limit(&["config", "list"]), 4);
    assert_eq!(limit(&["config", "set", key, "1"]), 1);
    for args in [
        ["config", "set", key, "0"],
        ["config", "set", key, "-3"],
        ["config", "set", "unrecognized", "2"],
    ] {
        assert_eq!(c.cmd(&args).status.code(), Some(2));
    }
    let start = |bytes: &[u8], send: usize| {
        let mut socket = UnixStream::connect(&c.socket).unwrap();
        let object = Artifact {
            sha256: digest(bytes),
            length: bytes.len() as u64,
        };
        protocol::write(&mut socket, &Request::ArtifactUpload(object)).unwrap();
        socket.write_all(&bytes[..send]).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(8)))
            .unwrap();
        socket
    };
    let complete = register(&c, 0);
    assert!(matches!(
        c.call(Request::RequestStart(complete.clone())),
        Reply::Start(_)
    ));
    let known = Artifact {
        sha256: digest(b"ready"),
        length: 5,
    };
    assert!(matches!(
        c.upload(&known, b"ready"),
        Reply::ArtifactStored(_)
    ));
    let first = start(b"unfinished", 1);
    let wait_for_transfers = |waiting: usize| {
        let end = Instant::now() + Duration::from_secs(8);
        let expected = json!({"limit":1,"active":1,"waiting":waiting});
        loop {
            let view: Value =
                serde_json::from_slice(&c.cli(&["batch", "show", complete.key.batch_id.as_str()]))
                    .unwrap();
            let transfers = &view["completion"]["server_transfers"];
            if transfers == &expected {
                break;
            }
            assert!(
                Instant::now() < end,
                "expected {expected}, observed {transfers}"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    wait_for_transfers(0);
    let stored = |socket| {
        matches!(
            protocol::read(&mut BufReader::new(socket)).unwrap(),
            Some(Reply::ArtifactStored(_))
        )
    };
    let second = start(b"two", 3);
    wait_for_transfers(1);
    let mut independent = UnixStream::connect(&c.socket).unwrap();
    independent
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    protocol::write(&mut independent, &Request::Result(result(&complete, known))).unwrap();
    assert!(matches!(
        protocol::read::<Reply>(&mut BufReader::new(independent)).unwrap(),
        Some(Reply::Ack(_))
    ));
    assert_eq!(limit(&["config", "set", key, "2"]), 2);
    assert!(stored(second));
    assert_eq!(limit(&["config", "set", key, "1"]), 1);
    let third = start(b"three", 5);
    wait_for_transfers(1);
    first.shutdown(std::net::Shutdown::Write).unwrap();
    assert!(matches!(
        protocol::read(&mut BufReader::new(first)).unwrap(),
        Some(Reply::Error { .. })
    ));
    assert!(stored(third));
    c.cli(&["server", "stop"]);
    c.cli(&["server", "start"]);
    assert_eq!(limit(&["config", "get", key]), 1);
}

#[test]
fn runner_reports_an_unknown_version_before_changing_state() {
    use shardpacer::runner::{AgentReply, Operation};
    use std::process::Stdio;
    let state = tempfile::tempdir().unwrap();
    let exchange = |bytes: &[u8]| {
        let mut child = Command::new(test_binary())
            .arg("runner-agent")
            .arg("--state")
            .arg(state.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(bytes).unwrap();
        let output = child.wait_with_output().unwrap();
        protocol::read::<AgentReply>(&mut output.stdout.as_slice()).unwrap()
    };
    let mut frame = vec![];
    protocol::write(&mut frame, &Operation::Drain).unwrap();
    let mut unknown: Value = serde_json::from_slice(&frame).unwrap();
    unknown["version"] = json!(2);
    let response = exchange(format!("{unknown}\n").as_bytes());
    assert!(
        matches!(response, Some(AgentReply::Failure { message }) if message.contains("unsupported protocol version"))
    );
    assert!(exchange(&frame[..frame.len() - 1]).is_none());
    assert!(!state.path().join("runner.sqlite3").exists());
    assert!(exchange(&frame).is_some());
    let db = rusqlite::Connection::open(state.path().join("runner.sqlite3")).unwrap();
    assert!(
        db.query_row("SELECT draining FROM settings", [], |row| row
            .get::<_, bool>(0))
            .unwrap()
    );
}
#[test]
fn clock_domains_and_measurement_qualities_survive_reopen() {
    use shardpacer::clock::{Interval, Stamp, covered_nanos};
    let c = Controller::new();
    let qualities = [
        Runtime::Measured { nanos: 12 },
        Runtime::Estimated {
            nanos: 12,
            reference_host: "h1".to_string().try_into().unwrap(),
            reference_nanos: 8,
            host_factor: 1.25,
            sample_size: 2,
            lower_bound_nanos: 12,
        },
        Runtime::Incomplete {
            lower_bound_nanos: 12,
        },
    ];
    let span = |a, b, domain: &str| Interval {
        phase: "call".into(),
        start: Stamp {
            nanos: a,
            domain: domain.into(),
        },
        end: Stamp {
            nanos: b,
            domain: domain.into(),
        },
    };
    assert_eq!(
        covered_nanos(&[span(20, 25, "x"), span(5, 15, "x"), span(10, 18, "x")]).unwrap(),
        18
    );
    assert!(covered_nanos(&[span(2, 5, "x"), span(4, 6, "y")]).is_err());
    let mut expected = vec![];
    for (i, q) in qualities.into_iter().enumerate() {
        let mut grant = register(&c, i as i64);
        grant.key.attempt_id = format!("attempt-{i}").try_into().unwrap();
        grant.required.clear();
        assert!(matches!(
            c.call(Request::RequestStart(grant.clone())),
            Reply::Start(_)
        ));
        let f = Finish {
            key: grant.key.clone(),
            outcome: if i == 0 {
                Outcome::Passed
            } else {
                Outcome::Aborted
            },
            reason: Some("cancelled".into()),
            phase: Some("call".into()),
            optional_artifacts: Default::default(),
            artifacts: Default::default(),
            runtime: q,
            adapter_report: None,
            phases: vec![span(5, 17, "runner/boot-x")],
        };
        assert!(matches!(c.call(Request::Result(f.clone())), Reply::Ack(_)));
        expected.push(f);
    }
    c.cli(&["server", "stop"]);
    // A pre-selector grant retains the same node ID through its durable reservation.
    rusqlite::Connection::open(c.dir.path().join("shardpacer.sqlite3")).unwrap()
        .execute("UPDATE attempts SET start=json_remove(start,'$.selector') WHERE attempt_id='attempt-0'",[]).unwrap();
    c.cli(&["server", "start"]);
    for f in expected {
        let Reply::Attempt { record } = c.call(Request::AttemptShow {
            attempt_id: f.key.attempt_id.clone(),
        }) else {
            panic!("missing")
        };
        let args = ["status", "--batch", f.key.batch_id.as_str()];
        let page: shardpacer::monitor::Status = serde_json::from_slice(&c.cli(&args)).unwrap();
        let test = page.detail.unwrap().tests.pop().unwrap();
        assert_eq!(test.selector, start().identity.logical_path);
        assert_eq!(test.attempts[0].runtime.as_ref(), Some(&f.runtime));
        let stored: String = rusqlite::Connection::open(c.dir.path().join("shardpacer.sqlite3"))
            .unwrap()
            .query_row(
                "SELECT runtime FROM timings WHERE attempt_id=?",
                [f.key.attempt_id.as_str()],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(serde_json::from_str::<Runtime>(&stored).unwrap(), f.runtime);
        assert_eq!(record.result, Some(f));
    }
}

#[path = "controller/batches.rs"]
mod batches;

fn observed_batch(
    socket: &std::path::Path,
    batch: &BatchId,
    accept: impl Fn(&shardpacer::monitor::BatchView) -> bool,
) -> shardpacer::monitor::Status {
    use std::time::{Duration, Instant};
    let mut reader = shardpacer::monitor::Reader::connect(socket).unwrap();
    reader
        .set_read_timeout(Some(Duration::from_secs(8)))
        .unwrap();
    let until = Instant::now() + Duration::from_secs(8);
    loop {
        let status = reader.receive().unwrap();
        if status
            .batches
            .iter()
            .any(|b| b.batch_id == *batch && accept(b))
        {
            return status;
        }
        assert!(
            Instant::now() < until,
            "batch projection did not converge: {:?}",
            status.batches
        );
    }
}

#[test]
fn batch_show_tracks_the_last_required_stream_and_forgets_a_lost_connection() {
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
    let c = Controller::new();
    // Get real reference costs for durable file publication and the SQLite commit.
    let mut warm = register(&c, 0);
    warm.key.attempt_id = "warm-receipt".to_string().try_into().unwrap();
    assert!(matches!(
        c.call(Request::RequestStart(warm.clone())),
        Reply::Start(_)
    ));
    let warm_file = Artifact {
        sha256: digest(b"warm"),
        length: 4,
    };
    assert!(matches!(
        c.upload(&warm_file, b"warm"),
        Reply::ArtifactStored(_)
    ));
    assert!(matches!(
        c.call(Request::Result(result(&warm, warm_file))),
        Reply::Ack(_)
    ));
    let grant = register(&c, 0);
    assert!(matches!(
        c.call(Request::RequestStart(grant.clone())),
        Reply::Start(_)
    ));
    let data = vec![43u8; 2 * 1024 * 1024];
    let object = Artifact {
        sha256: digest(&data),
        length: data.len() as u64,
    };
    let finish = result(&grant, object.clone());
    assert!(matches!(
        c.call(Request::Result(finish.clone())),
        Reply::Error { .. }
    ));
    let read = || -> Value {
        let raw = c.cli(&["batch", "show", grant.key.batch_id.as_str()]);
        serde_json::from_slice::<Value>(&raw).unwrap()["completion"].clone()
    };
    let at_unknown = read();
    assert_eq!(at_unknown["wait_reason"], "required_artifacts");
    assert!(
        at_unknown["estimated_finish_unix_ms"].is_null() && at_unknown["remaining_ms"].is_null()
    );
    let id = &grant.key.batch_id;
    let unknown = |b: &shardpacer::monitor::BatchView| {
        b.wait_reason.as_deref() == Some("required_artifacts")
            && b.estimated_finish_unix_ms.is_none()
            && b.remaining_ms.is_none()
    };
    observed_batch(&c.socket, id, unknown);
    let partial = || {
        let mut stream = UnixStream::connect(&c.socket).unwrap();
        protocol::write(&mut stream, &Request::ArtifactUpload(object.clone())).unwrap();
        stream.write_all(&data[..64 * 1024]).unwrap();
        stream
    };
    let stream = partial();
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        let before = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        let progress = read();
        if let Some(ms) = progress["remaining_ms"].as_u64() {
            assert!(ms > 0);
            let end = progress["estimated_finish_unix_ms"].as_u64().unwrap();
            let after = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_millis() as u64;
            assert!((before + ms..=after + ms).contains(&end));
            assert_eq!(progress["server_transfers"]["active"], 1);
            break;
        }
        assert!(Instant::now() < deadline, "{progress}");
    }
    let status = observed_batch(&c.socket, id, |b| {
        b.remaining_ms.is_some_and(|n| n > 0) && b.wait_reason.is_none()
    });
    let row = status.batches.iter().find(|b| &b.batch_id == id).unwrap();
    assert_eq!(
        row.estimated_finish_unix_ms,
        Some(status.observed_unix_ms + row.remaining_ms.unwrap())
    );
    drop(stream);
    observed_batch(&c.socket, id, unknown);
    // Detached streams cannot supply a rate after the controller restarts.
    c.cli(&["server", "stop"]);
    c.cli(&["server", "start"]);
    assert_eq!(read()["wait_reason"], "required_artifacts");
    assert!(read()["remaining_ms"].is_null());
    c.upload(&object, &data);
    assert!(matches!(c.call(Request::Result(finish)), Reply::Ack(_)));
    observed_batch(&c.socket, id, |b| {
        !b.open && b.remaining_ms == Some(0) && b.estimated_finish_unix_ms.is_some()
    });
    let final_state = read();
    assert_eq!(final_state["remaining_ms"], 0);
    assert!(
        final_state["last_required_result"]["nanos"]
            .as_u64()
            .is_some()
    );
    c.cli(&["server", "stop"]);
    c.cli(&["server", "start"]);
    assert_eq!(
        read()["last_required_result"],
        final_state["last_required_result"]
    );
}

#[test]
fn paired_sqlite_measurement_uses_original_winners_and_counts_invalid_clock_samples() {
    use rusqlite::{Connection, params};
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch(
        "CREATE TABLE batches(batch_id,received);
      CREATE TABLE batch_terminal(batch_id,exit_code);
      CREATE TABLE winners(batch_id,attempt_id);
      CREATE TABLE results(attempt_id,durable);
      CREATE TABLE attempts(batch_id,attempt_id,ready,grant_sent);",
    )
    .unwrap();
    let stamp = |tick: i64| serde_json::json!({"nanos":tick,"domain":"boot-a"}).to_string();
    db.execute("INSERT INTO batches VALUES('paired',?)", [stamp(10)])
        .unwrap();
    db.execute("INSERT INTO batch_terminal VALUES('paired',1)", [])
        .unwrap();
    db.execute(
        "INSERT INTO results VALUES('winner',?),('late copy',?)",
        [stamp(350), stamp(600)],
    )
    .unwrap();
    db.execute("INSERT INTO winners VALUES('paired','winner')", [])
        .unwrap();
    for n in 1..=100 {
        db.execute(
            "INSERT INTO attempts VALUES('paired',?,?,?)",
            params![format!("a-{n}"), stamp(30), stamp(30 + n * 1000)],
        )
        .unwrap();
    }
    db.execute("INSERT INTO attempts VALUES('paired','unsent',?,NULL),('paired','reboot',?,?),('paired','reversed',?,?)",params![stamp(30),stamp(30),r#"{"domain":"boot-b","nanos":90}"#,stamp(40),stamp(20)]).unwrap();
    db.execute_batch("PRAGMA query_only=ON;").unwrap();
    let sample = || {
        let data: String = db
            .query_row(
                include_str!("../tools/measurements/sqlite-paarlauf.sql"),
                ["paired"],
                |r| r.get(0),
            )
            .unwrap();
        serde_json::from_str::<serde_json::Value>(&data).unwrap()
    };
    let observed = sample();
    assert_eq!(observed["batch_ns"], 340);
    assert_eq!(observed["valid_starts"], 100);
    assert_eq!(observed["median_start_ns"], 50500.0);
    assert_eq!(observed["p95_start_ns"], 95_000);
    assert_eq!(observed["p99_start_ns"], 99_000);
    for (attempt, reason) in [
        ("unsent", "missing_endpoint"),
        ("reboot", "clock_domain_changed"),
        ("reversed", "clock_reversed"),
    ] {
        let row = observed["starts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["attempt_id"] == attempt)
            .unwrap();
        assert_eq!(row["reason"], reason);
        assert!(row["latency_ns"].is_null());
    }
    let change = |sql: &str| {
        db.execute_batch(&format!(
            "PRAGMA query_only=OFF; {sql}; PRAGMA query_only=ON;"
        ))
        .unwrap();
        sample()
    };
    for (code, reason) in [(4, "cancelled"), (3, "infrastructure")] {
        let row = change(&format!("UPDATE batch_terminal SET exit_code={code}"));
        assert_eq!(row["batch_exit_code"], code);
        assert!(row["batch_ns"].is_null());
        assert_eq!(row["batch_reason"], "nonregular_batch");
        eprintln!("excluded batch {reason} exit={code}");
    }
    for (sql, reason) in [
        (
            "UPDATE batch_terminal SET exit_code=0; UPDATE results SET durable=json_set(durable,'$.domain','boot-b')",
            "clock_domain_changed",
        ),
        ("UPDATE results SET durable=NULL", "missing_endpoint"),
    ] {
        let row = change(sql);
        assert_eq!(row["batch_reason"], reason);
        assert!(row["batch_ns"].is_null());
        eprintln!("excluded batch {reason}");
    }
}

#[test]
fn cli_preserves_foreign_selectors_through_the_bound_adapter_and_each_receipt() {
    use shardpacer::adapter::{ExecutionUnit, SelectedTest, TestAdapter};
    use shardpacer::runner::blocks::Manifest;
    use std::os::unix::net::UnixListener;
    struct Double<'a> {
        controller: &'a Controller,
        grants: Vec<Start>,
        artifact: Artifact,
    }
    impl TestAdapter for Double<'_> {
        fn resolve(&self, _: &[String]) -> shardpacer::Result<Vec<ExecutionUnit>> {
            Ok(vec![ExecutionUnit {
                tests: self
                    .grants
                    .iter()
                    .map(|g| SelectedTest {
                        selector: g.selector.clone().unwrap(),
                        identity: g.identity.clone(),
                    })
                    .collect(),
                eligible_hosts: vec![self.grants[0].host_id.clone()],
                repeat_safe: false,
                parallel_safe: false,
            }])
        }
        fn execute(
            &self,
            unit: &ExecutionUnit,
            report: &mut dyn FnMut(Finish) -> shardpacer::Result<()>,
        ) -> shardpacer::Result<()> {
            assert_eq!(unit.tests.len(), 2);
            let block = serde_json::to_value(Manifest::from_grants(&self.grants, "fixture")?)?;
            assert_eq!(block["adapter"], "double/v1");
            for (member, g) in block["members"]
                .as_array()
                .unwrap()
                .iter()
                .zip(&self.grants)
            {
                assert_eq!(member["selector"].as_str(), g.selector.as_deref());
                assert!(
                    matches!(self.controller.call(Request::RequestStart(g.clone())), Reply::Start(s) if *s==*g)
                );
                report(result(g, self.artifact.clone()))?;
            }
            Ok(())
        }
    }
    let c = Controller::new();
    let socket = c.dir.path().join("adapter.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    // In the fixture only collection comes from the test double. The CLI,
    // message parser, durable controller, dispatch guard, manifests and ACKs are production code.
    let names = ["fall+7".to_owned(), "satz@2".to_owned()];
    let batch = std::thread::scope(|scope| {
        let request = scope.spawn(|| {
            let (mut client, _) = listener.accept().unwrap();
            let Some(Request::Inquire(q)) = protocol::read(&mut BufReader::new(&client)).unwrap()
            else {
                panic!("missing CLI selection")
            };
            assert_eq!(q.selection.as_deref(), Some(names.as_slice()));
            let h = shardpacer::batch::Submission {
                git_revision: false,
                git_commit_object: false,
                adapter: Default::default(),
                source: q.repo.to_string_lossy().into(),
                snapshot: q.revision,
                environment: q.environment,
                priority: q.priority.unwrap(),
                request_id: q.request_id,
                groups: q.groups,
                single_session: q.single_session,
                pytest_retry: q.pytest_retry,
                pytest_parallel: q.pytest_parallel,
            };
            let id = service::submit_collected(
                &c.socket,
                h,
                &names,
                &names,
                "snap-1".to_owned().try_into().unwrap(),
            )
            .unwrap();
            protocol::write(
                &mut client,
                &Reply::Accepted {
                    batch_id: id.clone(),
                },
            )
            .unwrap();
            id
        });
        let result = Command::new(test_binary())
            .arg("--server")
            .arg(&socket)
            .args(["batch", "submit", "--repo"])
            .arg(c.dir.path())
            .args([
                "--snapshot",
                "WORKTREE",
                "--env",
                "linux",
                "--test",
                &names[0],
                "--test",
                &names[1],
            ])
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        request.join().unwrap()
    });
    let Reply::Focus(focus) = c.call(Request::QueueFocus) else {
        panic!()
    };
    let artifact = Artifact {
        sha256: digest(b"ok"),
        length: 2,
    };
    let _ = c.upload(&artifact, b"ok");
    let grants = names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let mut g = start();
            g.key.batch_id = batch.clone();
            g.identity.source = c.dir.path().to_str().unwrap().into();
            g.identity.logical_path = name.clone();
            let pytest = g.identity.id().unwrap();
            g.identity.adapter = "double/v1".into();
            g.key.test_id = g.identity.id().unwrap();
            assert_ne!(g.key.test_id, pytest);
            g.key.attempt_id = format!("double-{i}").try_into().unwrap();
            g.selector = Some(name.clone());
            g.generation = Some(focus.generation);
            g.environment = "linux".into();
            g
        })
        .collect();
    let adapter = Double {
        controller: &c,
        grants,
        artifact,
    };
    let mut receipts = Vec::new();
    let mut accept = |finish: Finish| {
        let key = finish.key.clone();
        assert!(matches!(c.call(Request::Result(finish)),Reply::Ack(a) if a.key==key));
        receipts.push(key.test_id);
        Ok(())
    };
    assert!(
        adapter
            .execute_on(
                &"fast-excluded".to_owned().try_into().unwrap(),
                &names,
                &mut accept
            )
            .is_err()
    );
    adapter
        .execute_on(&adapter.grants[0].host_id, &names, &mut accept)
        .unwrap();
    assert_eq!(
        receipts,
        adapter
            .grants
            .iter()
            .map(|g| g.key.test_id.clone())
            .collect::<Vec<_>>()
    );
    assert!(matches!(
        c.call(Request::BatchWait { batch_id: batch }),
        Reply::BatchFinished { exit_code: 0, .. }
    ));
}

#[test]
fn immediate_controller_restart_waits_for_the_last_sqlite_writer() {
    use rusqlite::{Connection, TransactionBehavior};
    use std::{
        sync::mpsc,
        time::{Duration, Instant},
    };
    let controller = Controller::new();
    controller.cli(&["server", "stop"]);
    let mut db = Connection::open(controller.dir.path().join("shardpacer.sqlite3")).unwrap();
    let pending = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .unwrap();
    pending
        .execute_batch(
            "CREATE TABLE restart_marker(value TEXT); INSERT INTO restart_marker VALUES('final');",
        )
        .unwrap();
    let state_lock = controller.dir.path().join("service.lock");
    std::fs::remove_file(&state_lock).unwrap();
    let service = &controller;
    std::thread::scope(|scope| {
        let (send, recv) = mpsc::channel();
        scope.spawn(move || {
            send.send(service.cmd(&["server", "start"])).unwrap();
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        // A fresh lock file proves the successor has reached the state directory.
        while !state_lock.exists() {
            if let Ok(early) = recv.try_recv() {
                panic!(
                    "successor exited before taking over: {} {}",
                    early.status,
                    std::fs::read_to_string(controller.dir.path().join("service.log")).unwrap()
                );
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }
        let early = recv.recv_timeout(Duration::from_millis(120));
        pending.commit().unwrap();
        let reply = match early {
            Err(mpsc::RecvTimeoutError::Timeout) => {
                recv.recv_timeout(Duration::from_secs(8)).unwrap()
            }
            other => panic!(
                "successor did not wait for the pending commit: {other:?}; {}",
                std::fs::read_to_string(controller.dir.path().join("service.log")).unwrap()
            ),
        };
        assert!(
            reply.status.success(),
            "{}; {}",
            String::from_utf8_lossy(&reply.stderr),
            std::fs::read_to_string(controller.dir.path().join("service.log")).unwrap()
        );
    });
    controller.cli(&["server", "status"]);
    assert_eq!(
        db.query_row("SELECT value FROM restart_marker", [], |r| r
            .get::<_, String>(0))
            .unwrap(),
        "final"
    );
}

#[test]
fn status_shows_durable_focus_history_and_monitor_changes_selected_batch_over_a_pty() {
    use shardpacer::monitor::{self, Status};
    use std::os::unix::fs::PermissionsExt;
    let c = Controller::new();
    let mut members = vec![
        start().identity.logical_path,
        "aaaa_FIRST".into(),
        "bbbb_SECOND".into(),
    ];
    members.extend((0..29_997).map(|i| format!("unit_{i:05}")));
    let first = register_members(&c, 7, &members).key.batch_id;
    let second = register(&c, 2).key.batch_id;
    let mut reader = monitor::Reader::connect(&c.socket).unwrap();
    reader
        .set_read_timeout(Some(std::time::Duration::from_secs(8)))
        .unwrap();
    let mut view = reader.receive().unwrap();
    while view.batches.len() != 2 {
        view = reader.receive().unwrap();
    }
    assert_eq!(view.focus.batch_id.as_ref(), Some(&first));
    assert!(
        view.batches
            .iter()
            .all(|b| b.estimated_finish_unix_ms.is_none()
                && b.remaining_ms.is_none()
                && b.wait_reason.is_some())
    );
    assert_eq!(
        std::fs::metadata(monitor::socket_path(&c.socket))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    let wait = |status: &Status| {
        status
            .batches
            .iter()
            .find(|b| b.batch_id == second)
            .unwrap()
            .waiting_without_focus_ms
            .unwrap()
    };
    let before = wait(&view);
    let next = reader.receive().unwrap();
    assert!(
        wait(&next) > before,
        "off-focus time must advance while the control socket is idle"
    );
    let run = r#"
import fcntl, json, os, pty, select, signal, socket, struct, sys, termios, time
binary, ctl, first, second = sys.argv[1:]
pid, master = pty.fork()
if pid == 0:
    os.environ['TERM'] = 'xterm-256color'
    os.execl(binary, binary, '--server', ctl, 'monitor')
# Ratatui emits cursor moves and only the cells that changed. Reconstruct
# this fixed-size test screen, including bytes split across PTY reads.
import re
stream = b''
def screen():
    rows = [[' ']*140 for _ in range(32)]
    y = x = 0
    for m in re.finditer(r'\x1b\[([0-?]*)([ -/]*)([@-~])|([^\x1b]+)', stream.decode('utf-8','ignore')):
        params,_,op,text=m.groups()
        if op in ('H','f'):
            pos=(params+';').split(';')
            y,x=[max(0,int(n or 1)-1) for n in pos[:2]]
        elif op=='J' and params=='2':
            rows=[[' ']*140 for _ in range(32)]
        elif text:
            for c in text:
                if c=='\r': x=0
                elif c=='\n': y+=1
                elif c>=' ':
                    if y<32 and x<140: rows[y][x]=c
                    x+=1
    return '\n'.join(''.join(row) for row in rows)
def until(needle):
    global stream
    end = time.monotonic() + 8
    while needle.decode() not in screen():
        if not select.select([master], [], [], max(0, end-time.monotonic()))[0]:
            raise RuntimeError((needle,screen()))
        stream += os.read(master,65536)
try:
    fcntl.ioctl(master, termios.TIOCSWINSZ, struct.pack('HHHH',32,140,0,0))
    until(second.encode())
    os.write(master,b't')
    until(b'aaaa_FIRST')
    tap=socket.socket(socket.AF_UNIX)
    tap.settimeout(8)
    tap.connect(ctl+'.status')
    frames=tap.makefile('rb')
    frames.readline()
    def next_frame():
        tap.sendall(b'\x01')
        return json.loads(frames.readline())
    tick=next_frame()
    begin=time.time_ns()//1_000_000
    os.write(master,b'\x1b[B')
    until(b'Tests \xc2\xb7 2 /')
    visible=time.time_ns()//1_000_000
    following=next_frame()
    assert visible<following['observed_unix_ms'],(tick['version'],begin,visible,following)
    print('PTY Serverbild / Eingabe / sichtbar / nächstes Serverbild in ms',tick['observed_unix_ms'],begin,visible,following['observed_unix_ms'],flush=True)
    frames.close()
    tap.close()
    os.write(master,b'x')
    until(b'"selector": "bbbb_SECOND"')
    os.write(master,b'x')
    until(b'Measured on')
    os.write(master,b'r')
    until(b'Runner resources')
    os.write(master,b'b')
    until(second.encode())
    os.write(master,b'\x1b[Bp')
    until(b'Priority for ')
    os.write(master,b'12\r')
    until(b'confirmed')
    os.write(master,b'\t\t\t')
    until(b'Focus history')
    os.write(master,b'q')
    end=time.monotonic()+5
    while True:
        child,status=os.waitpid(pid,os.WNOHANG)
        if child:
            assert os.waitstatus_to_exitcode(status)==0
            pid=0
            break
        if time.monotonic()>end: raise RuntimeError('monitor did not exit')
        time.sleep(0.01)
finally:
    if pid:
        try: os.kill(pid,signal.SIGKILL)
        except ProcessLookupError: pass
        os.waitpid(pid,0)
    os.close(master)
"#;
    let out = Command::new("python3")
        .args(["-c", run, &test_binary()])
        .arg(&c.socket)
        .args([first.as_str(), second.as_str()])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    while view.focus.batch_id.as_ref() != Some(&second) {
        view = reader.receive().unwrap();
    }
    let top = &view.batches[0];
    assert_eq!((&top.batch_id, top.priority), (&second, 12));
    assert!(top.waiting_without_focus_ms.is_some_and(|n| n > 0));
    assert!(
        view.events
            .iter()
            .any(|e| e.previous.as_deref() == Some(first.as_str())
                && e.batch_id.as_deref() == Some(second.as_str())
                && e.cause == "priority_changed")
    );
    let same: Status = serde_json::from_slice(&c.cli(&["status"])).unwrap();
    assert_eq!(
        (view.server_pid, &view.instance),
        (same.server_pid, &same.instance)
    );
    assert_eq!(view.focus, same.focus);
    assert_eq!(
        view.batches
            .iter()
            .find(|b| b.batch_id == first)
            .unwrap()
            .total_tests,
        30_000
    );
    eprintln!("{}", String::from_utf8_lossy(&out.stdout));
    c.cli(&["server", "stop"]);
    c.cli(&["server", "start"]);
    let recovered: Status = serde_json::from_slice(&c.cli(&["status"])).unwrap();
    assert_ne!(same.instance, recovered.instance);
    assert_eq!(same.focus, recovered.focus);
    assert_eq!(same.events[0].generation, recovered.events[0].generation);
}

#[test]
fn stalled_monitor_keeps_one_page_while_start_and_durable_ack_proceed() {
    use shardpacer::monitor::{self, PageRequest, Reader, Status};
    use std::{
        io::BufRead,
        time::{Duration, Instant},
    };
    let c = Controller::new();
    {
        // Even without a connected client a cached frame must not pin the WAL.
        let writer = rusqlite::Connection::open(c.dir.path().join("shardpacer.sqlite3")).unwrap();
        writer.busy_timeout(Duration::from_secs(2)).unwrap();
        writer
            .execute_batch("CREATE TABLE idle_wal_probe(n INTEGER)")
            .unwrap();
        let busy: u32 = writer
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0))
            .unwrap();
        assert_eq!(busy, 0, "idle publisher pinned the WAL");
    }
    let mut names: Vec<_> = (0..64)
        .map(|i| format!("long_{i:03}_{}", "x".repeat(9000)))
        .collect();
    names.push(start().identity.logical_path);
    let grant = register_members(&c, 7, &names);
    let other = register(&c, 2).key.batch_id;
    let batch = &grant.key.batch_id;
    let mut normal = Reader::connect(&c.socket).unwrap();
    normal
        .set_read_timeout(Some(Duration::from_secs(8)))
        .unwrap();
    let mut current = normal.receive().unwrap();
    while current.focus.batch_id.as_ref() != Some(batch) || current.batches.len() != 2 {
        current = normal.receive().unwrap();
    }
    let mut stalled = BufReader::new(UnixStream::connect(monitor::socket_path(&c.socket)).unwrap());
    stalled
        .get_ref()
        .set_read_timeout(Some(Duration::from_secs(8)))
        .unwrap();
    fn read(r: &mut BufReader<UnixStream>) -> (Status, usize) {
        let mut bytes = Vec::new();
        r.read_until(b'\n', &mut bytes).unwrap();
        (serde_json::from_slice(&bytes).unwrap(), bytes.len())
    }
    let initial = read(&mut stalled).0;
    let rss = || {
        let text = std::fs::read_to_string(format!("/proc/{}/status", initial.server_pid)).unwrap();
        text.lines()
            .find(|line| line.starts_with("VmRSS:"))
            .unwrap()
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse::<usize>()
            .unwrap()
    };
    let before = rss();
    stalled.get_mut().write_all(&[2]).unwrap();
    serde_json::to_writer(
        stalled.get_mut(),
        &Some(PageRequest {
            batch: batch.clone(),
            offset: 0,
            limit: 64,
        }),
    )
    .unwrap();
    stalled.get_mut().write_all(b"\n").unwrap();
    let until = Instant::now() + Duration::from_secs(8);
    let mut ticks = Vec::new();
    while current.version < initial.version + 3 {
        let next = normal.receive().unwrap();
        assert!(next.version > current.version);
        ticks.push(next.observed_unix_ms);
        current = next;
        assert!(Instant::now() < until);
    }
    assert!(matches!(
        c.call(Request::RequestStart(grant.clone())),
        Reply::Start(_)
    ));
    let meta = Artifact {
        sha256: digest(b"durable"),
        length: 7,
    };
    assert!(matches!(
        c.upload(&meta, b"durable"),
        Reply::ArtifactStored(_)
    ));
    assert!(
        matches!(c.call(Request::Result(result(&grant,meta))),Reply::Ack(ack) if ack.key==grant.key)
    );
    let db = rusqlite::Connection::open(c.dir.path().join("shardpacer.sqlite3")).unwrap();
    assert_eq!(db.query_row("SELECT count(*) FROM winners JOIN results USING(attempt_id) WHERE winners.attempt_id=?", [grant.key.attempt_id.as_str()],|r|r.get::<_,usize>(0)).unwrap(),1);
    // A cached overview and a blocked page must not keep an SQLite reader
    // open between updates. Leave an explicit interval for a concurrent tick.
    db.busy_timeout(Duration::from_secs(2)).unwrap();
    let checkpoint: (u32, i64, i64) = db
        .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })
        .unwrap();
    assert_eq!(checkpoint, (0, 0, 0), "status reader pinned the WAL");
    let cmd = c.cli(&["batch", "set-priority", other.as_str(), "12"]);
    assert!(!cmd.is_empty());
    while current.focus.batch_id.as_ref() != Some(&other) {
        current = normal.receive().unwrap();
    }
    let increase = rss().saturating_sub(before);
    assert!(increase < 32 * 1024, "server RSS grew by {increase} KiB");
    let (page, bytes) = read(&mut stalled);
    assert!(bytes > 512 * 1024 && page.version < current.version);
    assert_eq!(page.detail.unwrap().tests.len(), 64);
    stalled.get_mut().write_all(&[1]).unwrap();
    let (caught, _) = read(&mut stalled);
    assert!(caught.version >= current.version);
    assert_eq!(
        (&caught.instance, &caught.focus),
        (&current.instance, &current.focus)
    );
    let denied = Request::BatchSetPriority {
        batch_id: other.clone(),
        priority: -99,
    };
    stalled.get_mut().write_all(&[2]).unwrap();
    serde_json::to_writer(stalled.get_mut(), &denied).unwrap();
    stalled.get_mut().write_all(b"\n").unwrap();
    let mut eof = Vec::new();
    assert_eq!(stalled.read_until(b'\n', &mut eof).unwrap(), 0);
    let fresh: Status = serde_json::from_slice(&c.cli(&["status"])).unwrap();
    assert_eq!(fresh.instance, current.instance);
    assert_eq!(
        fresh
            .batches
            .iter()
            .find(|b| b.batch_id == other)
            .unwrap()
            .priority,
        12
    );
    eprintln!(
        "Leserkredit: {bytes} B blockiert; normale Serverbilder {ticks:?}; RSS-Anstieg {increase} KiB; ACK vor Aufholen bestätigt"
    );
}

#[path = "controller/maintenance.rs"]
mod maintenance;
