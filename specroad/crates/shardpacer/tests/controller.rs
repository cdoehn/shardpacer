use serde_json::{Value, json};
use shardpacer::domain::*;
use shardpacer::protocol::{self, Reply, Request};
use shardpacer::service;
use std::io::{BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Command, Output};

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
        Command::new(env!("CARGO_BIN_EXE_shardpacer"))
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
    let mut g = start();
    let node = g.identity.logical_path.clone();
    let header = shardpacer::batch::Submission {
        source: g.identity.source.clone(),
        snapshot: "main".into(),
        environment: g.environment.clone(),
        priority,
        request_id: None,
        groups: vec![],
        single_session: false,
        pytest_retry: Default::default(),
    };
    g.key.batch_id = service::submit_collected(
        &c.socket,
        header,
        std::slice::from_ref(&node),
        std::slice::from_ref(&node),
        g.snapshot_id.clone(),
    )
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
    let first = start();
    let mut second = first.clone();
    second.key.batch_id = "another".to_owned().try_into().unwrap();
    assert_eq!(first.identity.id().unwrap(), second.identity.id().unwrap());
    second
        .identity
        .manifest
        .insert("lib.py".into(), digest(b"new implementation"));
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
    let end = Instant::now() + Duration::from_secs(8);
    while std::fs::read_dir(c.dir.path().join("objects"))
        .unwrap()
        .next()
        .is_none()
    {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(5));
    }
    let waiting = |socket: &UnixStream| {
        let mut fds = [rustix::event::PollFd::new(
            socket,
            rustix::event::PollFlags::IN,
        )];
        assert_eq!(
            rustix::event::poll(
                &mut fds,
                Some(&rustix::time::Timespec {
                    tv_sec: 0,
                    tv_nsec: 150_000_000
                })
            )
            .unwrap(),
            0
        );
    };
    let stored = |socket| {
        matches!(
            protocol::read(&mut BufReader::new(socket)).unwrap(),
            Some(Reply::ArtifactStored(_))
        )
    };
    let second = start(b"two", 3);
    waiting(&second);
    let view: Value =
        serde_json::from_slice(&c.cli(&["batch", "show", complete.key.batch_id.as_str()])).unwrap();
    assert_eq!(
        view["completion"]["server_transfers"],
        json!({"limit":1,"active":1,"waiting":1})
    );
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
    waiting(&third);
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
        let mut child = Command::new(env!("CARGO_BIN_EXE_shardpacer"))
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
            nanos: 15,
            reference_host: "h1".to_string().try_into().unwrap(),
            reference_nanos: 10,
            host_factor: 1.5,
            sample_size: 4,
            lower_bound_nanos: 9,
        },
        Runtime::Incomplete {
            lower_bound_nanos: 8,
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
    c.cli(&["server", "start"]);
    for f in expected {
        let Reply::Attempt { record } = c.call(Request::AttemptShow {
            attempt_id: f.key.attempt_id.clone(),
        }) else {
            panic!("missing")
        };
        assert_eq!(record.result, Some(f));
    }
}

mod batches;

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
    drop(stream);
    // Detached streams cannot supply a rate after the controller restarts.
    c.cli(&["server", "stop"]);
    c.cli(&["server", "start"]);
    assert_eq!(read()["wait_reason"], "required_artifacts");
    assert!(read()["remaining_ms"].is_null());
    c.upload(&object, &data);
    assert!(matches!(c.call(Request::Result(finish)), Reply::Ack(_)));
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
            params![format!("a-{n}"), stamp(30), stamp(30 + n)],
        )
        .unwrap();
    }
    db.execute("INSERT INTO attempts VALUES('paired','unsent',?,NULL),('paired','reboot',?,?),('paired','reversed',?,?)",params![stamp(30),stamp(30),r#"{"domain":"boot-b","nanos":90}"#,stamp(40),stamp(20)]).unwrap();
    db.execute_batch("PRAGMA query_only=ON;").unwrap();
    let sample = || {
        let data: String = db
            .query_row(
                include_str!("../../../messungen/sqlite-paarlauf.sql"),
                ["paired"],
                |r| r.get(0),
            )
            .unwrap();
        serde_json::from_str::<serde_json::Value>(&data).unwrap()
    };
    let observed = sample();
    assert_eq!(observed["batch_ns"], 340);
    assert_eq!(observed["valid_starts"], 100);
    assert_eq!(observed["median_start_ns"], 50.5);
    assert_eq!(observed["p95_start_ns"], 95);
    assert_eq!(observed["p99_start_ns"], 99);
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
    db.execute_batch(
        "PRAGMA query_only=OFF; UPDATE batch_terminal SET exit_code=4; PRAGMA query_only=ON;",
    )
    .unwrap();
    assert!(sample()["batch_ns"].is_null());
    assert_eq!(sample()["batch_reason"], "nonregular_batch");
}
