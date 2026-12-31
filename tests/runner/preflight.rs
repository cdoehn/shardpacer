use crate::{Fixture, Reply, Request, binary};
use std::process::Command;

#[test]
fn preflight_distinguishes_optional_namespaces_without_changing_slots() {
    let f = Fixture::new(1);
    f.add();
    let run = |json: bool| {
        let mut cmd = Command::new(binary());
        cmd.arg("--server")
            .arg(&f.socket)
            .args(["runner", "check", "fixture", "--isolation"]);
        if json {
            cmd.arg("--json");
        }
        let out = cmd.output().unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let text = run(false);
    assert!(text.contains("Standard isolation · available"), "{text}");
    assert!(
        text.contains("Nested user namespace · unavailable (optional)"),
        "{text}"
    );
    let json: serde_json::Value = serde_json::from_str(&run(true)).unwrap();
    assert_eq!(json["host"], "fixture");
    assert_eq!(json["report"]["isolation"], "available");
    assert_eq!(json["report"]["nested_user_namespace"], "unavailable");
    let Reply::Runner(host) = f.call(&Request::RunnerShow {
        host: f.registration.host.clone(),
    }) else {
        panic!()
    };
    assert_eq!(host.status, "ready");
    assert_eq!((host.occupied, host.free_slots), (0, 1));
}

fn inspect(f: &Fixture, args: &[&str]) -> std::process::Output {
    Command::new(binary())
        .arg("--server")
        .arg(&f.socket)
        .args(["runner", "check", "fixture", "--json"])
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn preflight_reports_each_dependency_without_creating_tests_or_running_programs() {
    let f = Fixture::new(1);
    f.add();
    let out = inspect(
        &f,
        &[
            "--program",
            "true",
            "--program",
            "shardpacer-absent-215",
            "--library",
            "libc.so.6",
            "--library",
            "libsp-absent-215.so",
            "--python",
            "absent-python",
        ],
    );
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let r = &v["report"];
    assert_eq!(r["programs"][0]["status"], "available", "{v}");
    assert_eq!(r["programs"][1]["status"], "unavailable");
    assert_eq!(r["libraries"][0]["status"], "available", "{v}");
    assert_eq!(r["libraries"][1]["status"], "unavailable");
    assert_eq!(r["python"], "unavailable");
    assert!(r["nested_user_namespace"].is_null());
    let ok = inspect(
        &f,
        &[
            "--program",
            "true",
            "--library",
            "libc.so.6",
            "--python",
            "/usr/bin/python3",
            "--isolation",
        ],
    );
    assert!(ok.status.success(), "{ok:?}");
    let v: serde_json::Value = serde_json::from_slice(&ok.stdout).unwrap();
    assert_eq!(v["report"]["python"], "available");
    // Neither the selected launcher nor any requested program can run here.
    let venv = f.root.join("runner/environments/dev");
    let bin = venv.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(venv.join("pyvenv.cfg"), "home = /usr/bin\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    for name in ["python", "example"] {
        let path = bin.join(name);
        std::fs::write(&path, "#!/bin/sh\nrm /work/probe\nexit 33\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let out = inspect(&f, &["--python", "dev", "--program", "example"]);
    assert!(out.status.success(), "{out:?}");
    assert!(!String::from_utf8_lossy(&out.stdout).contains(venv.to_str().unwrap()));
    assert!(
        matches!(f.call(&Request::BatchList{source:None}), Reply::BatchList{batches} if batches.is_empty())
    );
    let db = rusqlite::Connection::open(f.root.join("runner/runner.sqlite3")).unwrap();
    assert_eq!(
        db.query_row("SELECT COUNT(*) FROM jobs", [], |row| row.get::<_, u32>(0))
            .unwrap(),
        0
    );
}
