use super::{
    Fixture, binary,
    collection::{await_value, checked, command},
    planning::python,
};
use serde_json::Value;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

fn client(f: &Fixture, args: &[&str]) -> Output {
    Command::new(binary())
        .env("SHARDPACER_SERVER", &f.socket)
        .stdin(Stdio::null())
        .args(args)
        .output()
        .unwrap()
}
fn query(f: &Fixture, args: &[&str]) -> Value {
    let output = Command::new(binary())
        .arg("--server")
        .arg(&f.socket)
        .arg("--json")
        .args(args)
        .output()
        .unwrap();
    serde_json::from_str(&checked(output)).unwrap()
}
fn register(f: &Fixture) {
    let r = &f.registration;
    checked(client(
        f,
        &[
            "runner",
            "add",
            "fixture",
            "--ssh",
            &r.ssh,
            "--known-hosts",
            r.known_hosts.to_str().unwrap(),
            "--slots",
            "1",
            "--binary",
            &r.binary,
            "--state-dir",
            r.state.as_ref().unwrap().to_str().unwrap(),
        ],
    ));
    assert_eq!(query(f, &["runner", "check", "fixture"])["host"], "fixture");
}
fn order(f: &Fixture, cmd: &[&str]) -> Value {
    let receipt = query(f, cmd);
    let id = receipt["id"].as_str().unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let r = query(f, &["clean", "status", id]);
        if r["state"] == "completed" {
            return r;
        }
        assert!(r["state"] != "failed" && Instant::now() < deadline, "{r}");
        std::thread::sleep(Duration::from_millis(15));
    }
}

#[test]
fn two_cli_clients_discover_wait_and_download_the_same_binary_after_restart() {
    let f = Fixture::new(1);
    register(&f);
    let repo = f.root.join("plain");
    std::fs::create_dir(&repo).unwrap();
    std::fs::write(repo.join("pytest.ini"), "[pytest]\naddopts = -s\n").unwrap();
    std::fs::write(
        repo.join("test_bytes.py"),
        r#"import os, pytest
@pytest.mark.parametrize("s", [pytest.param("x", id="a space")])
def test_bytes(s):
    os.write(2,bytes([0,47,255,10]))
    assert s == "x"
"#,
    )
    .unwrap();
    let env = python();
    let nodes = checked(
        command(&f, &repo, &env, &["test", "list"])
            .output()
            .unwrap(),
    );
    assert_eq!(nodes.trim(), "test_bytes.py::test_bytes[a space]");
    let submit = || {
        let mut cmd = command(&f, &repo, &env, &["batch", "submit"]);
        cmd.args([
            "--test",
            nodes.trim(),
            "--priority",
            "17",
            "--request-id",
            "two-cli",
        ]);
        cmd
    };
    let id = checked(submit().output().unwrap());
    let batch = id.trim();
    assert!(batch.starts_with("b-") && id.lines().count() == 1);
    let repeated: Value =
        serde_json::from_str(&checked(submit().arg("--json").output().unwrap())).unwrap();
    assert_eq!(repeated["batch_id"], batch);
    let list = query(&f, &["batch", "list", "--repo", repo.to_str().unwrap()]);
    assert_eq!(list["batches"][0]["batch_id"], batch);
    assert_eq!(list["batches"][0]["batch_priority"], 17);
    checked(client(&f, &["batch", "wait", batch]));
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active=0", 1);
    for pass in 0..2 {
        let winners = query(&f, &["batch", "results", batch, "--test", nodes.trim()]);
        let winner = &winners["results"][0];
        assert_eq!(winner["outcome"], "passed");
        let attempt = winner["attempt_id"].as_str().unwrap();
        assert_eq!(
            query(&f, &["batch", "tests", batch])["tests"][0]["test_id"],
            winner["test_id"]
        );
        assert_eq!(
            query(&f, &["attempt", "logs", attempt])["key"]["attempt_id"],
            attempt
        );
        let receipt = &winner["artifacts"]["stderr"];
        assert_eq!(receipt["length"], 4);
        let file = f.root.join("download");
        checked(client(
            &f,
            &[
                "artifact",
                "get",
                receipt["sha256"].as_str().unwrap(),
                "--output",
                file.to_str().unwrap(),
            ],
        ));
        assert_eq!(std::fs::read(file).unwrap(), [0, 47, 255, 10]);
        if pass == 0 {
            f.stop_controller();
            f.start_controller();
        }
    }
    let slots = query(&f, &["config", "set", "slots", "2", "--runner", "fixture"]);
    assert_eq!(slots["values"]["slots"], 2);
    assert_eq!(
        query(&f, &["config", "get", "slots", "--runner", "fixture"])["values"]["slots"],
        2
    );
    let from_invalid = client(&f, &["config", "set", "slots", "0", "--runner", "fixture"]);
    assert_eq!(from_invalid.status.code(), Some(2));
    assert_eq!(query(&f, &["runner", "show", "fixture"])["slots"], 2);
    let first = order(
        &f,
        &[
            "clean",
            "timings",
            "--batch",
            batch,
            "--apply",
            "--request-id",
            "forget-time",
        ],
    );
    assert_eq!(first["sites"][0]["removed"], 1);
    assert_eq!(
        query(
            &f,
            &[
                "clean",
                "timings",
                "--batch",
                batch,
                "--apply",
                "--request-id",
                "forget-time"
            ]
        )["id"],
        first["id"]
    );
    assert_eq!(
        query(&f, &["timing", "list", "--repo", repo.to_str().unwrap()])["entries"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    let winner = &query(&f, &["batch", "results", batch])["results"][0];
    let attempt = winner["attempt_id"].as_str().unwrap();
    assert!(!query(&f, &["batch", "attempts", batch])["attempts"][0]["runtime"].is_null());
    let shield = f.root.join("unmanaged");
    std::fs::write(&shield, b"keep").unwrap();
    let preview = query(&f, &["clean", "tests", "--batch", batch]);
    assert_eq!(preview["state"], "preview");
    assert_eq!(preview["sites"].as_array().unwrap().len(), 2);
    let receipt = order(&f, &["clean", "tests", "--batch", batch, "--apply"]);
    assert!(
        receipt["sites"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| s["removed"] == 1)
    );
    assert!(
        query(&f, &["attempt", "show", attempt])["record"]["cleaned"]
            .as_bool()
            .unwrap()
    );
    assert_eq!(
        query(&f, &["batch", "tests", batch])["tests"][0]["status"],
        "cleaned"
    );
    assert!(
        query(&f, &["batch", "results", batch])["results"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    checked(client(&f, &["batch", "wait", batch]));
    let purge = order(&f, &["clean", "cache", "--runner", "fixture", "--apply"]);
    assert!(
        purge["sites"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["location"] == "runner:fixture" && s["removed"].as_u64().unwrap() >= 1)
    );
    assert_eq!(std::fs::read(shield).unwrap(), b"keep");
    assert!(repo.join("test_bytes.py").exists());
}

#[test]
fn reset_clears_the_registered_runner_and_keeps_its_personal_files() {
    let f = Fixture::new(1);
    register(&f);
    let runner = f.registration.state.as_ref().unwrap();
    let marker = runner.join("personal-file");
    std::fs::write(&marker, b"keep").unwrap();
    let snapshot = query(&f, &["clean", "reset", "--all"]);
    assert_eq!(snapshot["state"], "preview");
    assert_eq!(snapshot["sites"].as_array().unwrap().len(), 2);
    let args = [
        "clean",
        "reset",
        "--all",
        "--apply",
        "--request-id",
        "reset-from-fixture",
    ];
    let receipt = query(&f, &args);
    let id = receipt["id"].as_str().unwrap();
    let deadline = Instant::now() + Duration::from_secs(12);
    loop {
        let out = client(&f, &["--json", "clean", "status", id]);
        if out.status.success() {
            let status: Value = serde_json::from_slice(&out.stdout).unwrap();
            assert_ne!(status["state"], "failed", "{status}");
            if status["state"] == "completed"
                && client(&f, &["config", "get", "prefetch_enabled"])
                    .status
                    .success()
            {
                break;
            }
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(12));
    }
    assert!(
        query(&f, &["runner", "list"])["hosts"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(query(&f, &args)["id"], id);
    assert_eq!(std::fs::read(marker).unwrap(), b"keep");
    assert!(f.registration.known_hosts.exists());
    register(&f);
}
