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
fn result(start: &Start, artifact: Artifact) -> Finish {
    Finish {
        key: start.key.clone(),
        outcome: Outcome::Passed,
        artifacts: [("stdout".into(), artifact)].into(),
        runtime: Runtime::Measured { nanos: 750 },
        phases: vec![],
        phase: None,
        reason: None,
    }
}
#[test]
fn cli_recovers_attempt_result_and_original_artifact() {
    let c = Controller::new();
    let grant = start();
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
