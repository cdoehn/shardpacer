use super::collection::{await_value, checked, command, database};
use super::learning::{attach, run_batch};
use super::planning::{cli, python, step};
use super::{Fixture, binary};
use std::io::Write;
use std::net::TcpListener;
use std::path::Path;
use std::process::Command;

fn run(f: &Fixture, repo: &Path, selection: &Path, workers: &str) -> std::process::Output {
    command(f, repo, &python(), &["calibration", "run", "fixture"])
        .arg("--tests-from")
        .arg(selection)
        .args(["--workers", workers])
        .output()
        .unwrap()
}
fn show(f: &Fixture, id: &str) -> serde_json::Value {
    serde_json::from_str::<serde_json::Value>(&cli(f, &["--json", "calibration", "show", id]))
        .unwrap()["run"]
        .clone()
}
fn gate(listener: &TcpListener, tag: char) -> String {
    format!(
        "import socket\ndef gate():\n    with socket.create_connection(('127.0.0.1',{}),timeout=60) as client:\n        client.sendall(b'{tag}')\n        assert client.recv(1)==b'G'\n",
        listener.local_addr().unwrap().port()
    )
}
#[test]
fn calibration_measures_the_same_snapshot_at_four_six_and_eight_workers_on_one_host() {
    let f = Fixture::new(4);
    let second = Fixture::new(1);
    f.add();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let ordinary = f.root.join("occupied");
    std::fs::create_dir(&ordinary).unwrap();
    std::fs::write(
        ordinary.join("test_hold.py"),
        gate(&listener, 'H') + "def test_hold(): gate()\n",
    )
    .unwrap();
    let held = checked(
        command(&f, &ordinary, &python(), &["batch", "submit"])
            .arg("--all")
            .output()
            .unwrap(),
    );
    let mut existing = step(&listener, b'H');
    attach(&f, &second, "second");
    let repo = f.root.join("fixed");
    std::fs::create_dir(&repo).unwrap();
    let module = repo.join("test_parallel.py");
    std::fs::write(&module,gate(&listener,'C')+"import pytest\n@pytest.mark.parametrize('i',range(8))\ndef test_parallel(i): gate()\n").unwrap();
    let tests = f.root.join("selection.txt");
    let names: Vec<_> = (0..8)
        .map(|i| format!("test_parallel.py::test_parallel[{i}]"))
        .collect();
    std::fs::write(&tests, names.join("\n")).unwrap();
    let id = checked(run(&f, &repo, &tests, "4,6,8")).trim().to_owned();
    assert!(id.starts_with("cal-"));
    std::fs::write(&module, "def test_different(): assert False\n").unwrap();
    // A competing calibration or manual edit reports the current owner.
    for rejected in [
        run(&f, &repo, &tests, "2"),
        Command::new(binary())
            .arg("--server")
            .arg(&f.socket)
            .args(["runner", "set-slots", "fixture", "2"])
            .output()
            .unwrap(),
    ] {
        assert_eq!(rejected.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&rejected.stderr).contains(&id));
    }
    let normal = f.root.join("other-work");
    std::fs::create_dir(&normal).unwrap();
    std::fs::write(normal.join("test_other.py"), "def test_other(): pass\n").unwrap();
    let other = run_batch(&f, &normal, &python());
    let db = database(&f);
    assert_eq!(db.query_row("SELECT k.host FROM runner_parts p JOIN runner_bookings k ON k.attempt=p.leader WHERE p.batch_id=?",[other],|r|r.get::<_,String>(0)).unwrap(),"second");
    assert!(
        show(&f, &id)["candidates"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["batch_id"].is_null())
    );
    existing.write_all(b"G").unwrap();
    cli(&f, &["batch", "wait", held.trim()]);
    for workers in [4usize, 6, 8] {
        let mut completed = 0;
        while completed < 8 {
            let wave = workers.min(8 - completed);
            let mut active: Vec<_> = (0..wave).map(|_| step(&listener, b'C')).collect();
            let status: serde_json::Value =
                serde_json::from_str(&cli(&f, &["--json", "runner", "show", "fixture"])).unwrap();
            assert_eq!(status["calibration"]["candidate_slots"], workers);
            assert_eq!(status["calibration"]["permanent_slots"], 4);
            assert_eq!(status["calibration"]["calibration_id"], id);
            assert_eq!(status["free_slots"], 0);
            for socket in &mut active {
                socket.write_all(b"G").unwrap();
            }
            completed += wave;
        }
    }
    await_value(&f, "SELECT count(*) FROM calibrations WHERE active=0", 1);
    let report = show(&f, &id);
    assert_eq!(report["inputs"]["tests"], serde_json::json!(names));
    let mut baseline = Vec::new();
    for candidate in report["candidates"].as_array().unwrap() {
        assert_eq!(candidate["state"], "measured", "{candidate}");
        let batch = candidate["batch_id"].as_str().unwrap();
        let proofs=db.prepare("SELECT a.test_id,k.host,json_extract(r.durable,'$.nanos'),(SELECT count(*) FROM artifact_refs WHERE attempt_id=a.attempt_id)
          FROM attempts a JOIN results r USING(attempt_id) JOIN runner_bookings k ON k.attempt=a.attempt_id WHERE a.batch_id=? ORDER BY a.test_id").unwrap()
            .query_map([batch],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,u64>(2)?,r.get::<_,u32>(3)?))).unwrap().collect::<rusqlite::Result<Vec<_>>>().unwrap();
        assert_eq!(proofs.len(), 8);
        assert!(proofs.iter().all(|row| row.1 == "fixture" && row.3 >= 2));
        let ids = proofs.iter().map(|r| r.0.clone()).collect::<Vec<_>>();
        if baseline.is_empty() {
            baseline = ids;
        } else {
            assert_eq!(baseline, ids);
        }
        let last = proofs.iter().map(|r| r.2).max().unwrap();
        assert_eq!(
            candidate["duration_ns"],
            last - candidate["started"]["nanos"].as_u64().unwrap()
        );
    }
    let mut reported: Vec<String> = serde_json::from_value(report["test_ids"].clone()).unwrap();
    reported.sort();
    assert_eq!(reported, baseline);
    let listed: serde_json::Value =
        serde_json::from_str(&cli(&f, &["--json", "calibration", "list"])).unwrap();
    assert_eq!(listed["runs"][0], report);
}
