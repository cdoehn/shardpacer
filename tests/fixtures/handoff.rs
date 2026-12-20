//! Interrupt a real runner session at its durable admission boundary.
//! The private writer commits the original request, then the fixture closes
//! the connection without launching a supervisor. No product fault hooks.
use crate::{Fixture, binary};
use serde_json::{Value, json};
use std::fs::{self, File};
use std::io::Write;
use std::os::{fd::AsRawFd, unix::net::UnixStream};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub(crate) fn hold_first_start(f: &mut Fixture, accepted: bool) -> File {
    use std::os::unix::fs::PermissionsExt;
    let control = File::create(f.root.join("gate")).unwrap();
    control.lock().unwrap();
    let wrapper = f.root.join("hold-one-session");
    let script = r#"#!/bin/sh
set -eu
IFS= read -r message || exit 0
case "$message" in
    *'"type":"block_session"'*)
        if mkdir 'RUN/first' 2>/dev/null; then
            printf '%s\n' '{"version":1,"type":"send_blocks"}'
            IFS= read -r block
            printf '%s\n' "$message" "$block" > 'RUN/frames'
            if [ "ACCEPT" = yes ]; then 'BINARY' "$@" < 'RUN/frames' > 'RUN/accepted'; fi
            touch 'RUN/held'
            flock -s -w 60 'RUN/gate' true
            exit 0
        fi ;;
esac
{ printf '%s\n' "$message"; cat; } | 'BINARY' "$@"
"#;
    let quote = |s: &str| s.replace('\'', "'\\''");
    fs::write(
        &wrapper,
        script
            .replace("BINARY", &quote(binary()))
            .replace("RUN", &quote(f.root.to_str().unwrap()))
            .replace("ACCEPT", if accepted { "yes" } else { "no" }),
    )
    .unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o700)).unwrap();
    f.registration.binary = wrapper.to_str().unwrap().into();
    control
}
pub(crate) fn wait_for_start(f: &Fixture) {
    let timeout = Instant::now() + Duration::from_secs(30);
    while !f.root.join("held").is_file() {
        assert!(
            Instant::now() < timeout,
            "start frame did not reach SSH endpoint"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub(crate) fn agent(f: &Fixture, mut request: Value) -> Value {
    request["version"] = json!(1);
    let mut child = Command::new(binary())
        .args(["runner-agent", "--state"])
        .arg(f.root.join("runner"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(child.stdin.take().unwrap(), "{request}").unwrap();
    let reply = child.wait_with_output().unwrap();
    assert!(reply.status.success());
    serde_json::from_slice(&reply.stdout).unwrap()
}

pub(crate) fn writer(f: &Fixture, change: Value) -> Value {
    let dir = File::open(f.root.join("runner")).unwrap();
    let mut stream =
        UnixStream::connect(format!("/proc/self/fd/{}/writer-v1.sock", dir.as_raw_fd())).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    serde_json::to_writer(&stream, &change).unwrap();
    stream.shutdown(std::net::Shutdown::Write).unwrap();
    serde_json::from_reader(&mut stream).unwrap()
}

pub(crate) fn admit_captured(f: &Fixture) -> Value {
    let frames = fs::read_to_string(f.root.join("frames")).unwrap();
    let frame: Value = serde_json::from_str(frames.lines().next().unwrap()).unwrap();
    assert_eq!(frame["count"], 1);
    let grant = &frame["template"];
    // Ensure the runner writer is available, even after an idle timeout.
    agent(
        f,
        json!({"type":"inspect","key":{"batch_id":grant["batch_id"],"test_id":grant["test_id"],"attempt_id":grant["attempt_id"]},"wait":false}),
    );
    let ack = writer(
        f,
        json!({"Admit":{"grants":[grant],"job":frame["job"],"slots":frame["slots"],"reserve":frame["reserve"],"environment":frame["expected"],"policy":frame["profile"]}}),
    );
    assert_eq!(ack, json!({"Ok":null}));
    let db = rusqlite::Connection::open(f.root.join("runner/runner.sqlite3")).unwrap();
    assert_eq!(
        db.query_row(
            "SELECT phase FROM jobs WHERE attempt=?",
            [grant["attempt_id"].as_str().unwrap()],
            |r| r.get::<_, String>(0)
        )
        .unwrap(),
        "accepted"
    );
    frame
}

pub(crate) fn hold_lease(f: &Fixture, slot: &str) -> File {
    let locks = f.root.join("runner/slot-locks");
    fs::create_dir_all(&locks).unwrap();
    let name = shardpacer::domain::digest(slot.as_bytes());
    let file = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(locks.join(format!("start-{name}")))
        .unwrap();
    file.lock_shared().unwrap();
    file
}
