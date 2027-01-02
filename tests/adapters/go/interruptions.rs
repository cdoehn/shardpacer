//! Fault injection at the native process boundary. Real tools are used by
//! the normal, vendor and compiler-error reference runs.
use super::*;
use crate::{collection::await_value, planning::cli};
use std::os::unix::fs::PermissionsExt;

fn script(f: &Fixture, body: &str) {
    let sdk = f.root.join("fault-sdk");
    for folder in [
        "src/runtime",
        "bin",
        "lib",
        "pkg/include",
        "pkg/tool/linux_amd64",
    ] {
        fs::create_dir_all(sdk.join(folder)).unwrap();
    }
    for path in ["VERSION", "go.env", "pkg/tool/linux_amd64/compile"] {
        fs::write(sdk.join(path), "").unwrap();
    }
    let file = sdk.join("bin/go");
    let prefix = r#"#!/bin/bash
set -eu
case "$1" in
  env)
    version=go1.26.8
    if [[ -f simulate-change ]] && grep -q '"Run"' /run/go-request.json; then version=go1.26.7; fi
    printf '{"GOOS":"linux","GOARCH":"amd64","CGO_ENABLED":"1","GOVERSION":"%s"}\n' "$version"
    exit 0 ;;
  list)
    printf '{"Dir":"/work/alpha/same","ImportPath":"example.invalid/pacer/alpha/same","TestGoFiles":["local_test.go"]}\n'
    exit 0 ;;
  test)
    test "$2" = "-json"
    test "$3" = "-count=1"
    test "$5" = "./alpha/same"
    echo '{"Action":"start","Package":"example.invalid/pacer/alpha/same"}' ;;
  *) exit 2 ;;
esac
"#;
    fs::write(&file, format!("{prefix}\n{body}\n")).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(
        f.root.join("runner/environments/toolkit/go.json"),
        json!({"version":1,"go":file}).to_string(),
    )
    .unwrap();
}

#[test]
fn truncated_and_signalled_go_processes_cannot_confirm_or_teach_a_duration() {
    let f = Fixture::new(1);
    let dir = project(&f);
    for body in [
        "exit 0",
        "kill -TERM $$",
        r#"echo '{"Action":"pass","Package":"wrong/package","Elapsed":0}'"#,
    ] {
        script(&f, body);
        let batch = invoke(&f, &dir, &["batch", "submit"], &["--all"]);
        let results = reports(&f, &batch, 3);
        let (finish, log) = &results[FIRST];
        assert_eq!(finish.outcome, Outcome::InfrastructureError);
        assert!(log.contains("\"start\""), "{log}");
        assert!(matches!(finish.runtime, Runtime::Incomplete { .. }));
        let diagnosis = cli(&f, &["batch", "diagnose", batch.trim()]);
        assert!(diagnosis.contains("Go"), "{diagnosis}");
    }
    await_value(&f, "SELECT count(*) FROM learning_latest", 0);
}

#[test]
fn go_rejects_an_incompatible_toolchain_before_start() {
    let f = Fixture::new(1);
    let dir = project(&f);
    script(&f, "exit 0");
    // Change the SDK after discovery and after the cached preflight check.
    fs::write(dir.join("simulate-change"), "").unwrap();
    let batch = invoke(&f, &dir, &["batch", "submit"], &["--all"]);
    let results = reports(&f, &batch, 3);
    let (finish, log) = &results[FIRST];
    assert!(matches!(finish.runtime, Runtime::Incomplete { .. }));
    // A grant can exist. The fake Go binary prints the start event
    // unconditionally on "go test", so empty stdout proves it did not run.
    assert!(log.is_empty(), "{log}");
    let reason = fs::read_to_string(
        f.root
            .join("controller/objects")
            .join(&finish.artifacts["stderr"].sha256),
    )
    .unwrap();
    assert!(
        reason.contains("toolchain differs from discovery"),
        "{reason}"
    );
    await_value(&f, "SELECT count(*) FROM learning_latest", 0);
}

#[test]
fn cancelling_a_running_go_package_preserves_the_terminal_decision() {
    use std::io::{Read, Write};
    let barrier = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    barrier.set_nonblocking(true).unwrap();
    let f = Fixture::new(1);
    let dir = project(&f);
    script(
        &f,
        &format!(
            "exec 3<>/dev/tcp/127.0.0.1/{}\nprintf G >&3\nread -r -t 45 reply <&3\necho '{{\"Action\":\"pass\",\"Package\":\"example.invalid/pacer/alpha/same\",\"Elapsed\":0}}'",
            barrier.local_addr().unwrap().port()
        ),
    );
    let batch = invoke(&f, &dir, &["batch", "submit"], &["--all"]);
    let mut process = crate::planning::step(&barrier, b'G');
    for action in ["cancel", "wait"] {
        let out = Command::new(binary())
            .arg("--server")
            .arg(&f.socket)
            .args(["batch", action, batch.trim()])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(4), "{out:?}");
    }
    process.write_all(b"finish\n").unwrap();
    assert_eq!(process.read(&mut [0]).unwrap(), 0);
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    await_value(
        &f,
        "SELECT count(*) FROM results WHERE durable IS NOT NULL",
        1,
    );
    await_value(
        &f,
        "SELECT count(*) FROM batch_terminal WHERE exit_code=4",
        1,
    );
    let late = Command::new(binary())
        .arg("--server")
        .arg(&f.socket)
        .args(["batch", "wait", batch.trim()])
        .output()
        .unwrap();
    assert_eq!(late.status.code(), Some(4), "{late:?}");
}
