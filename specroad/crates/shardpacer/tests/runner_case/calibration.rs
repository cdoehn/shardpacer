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
    let best = report["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .min_by_key(|c| {
            (
                c["duration_ns"].as_u64().unwrap(),
                c["workers"].as_u64().unwrap(),
            )
        })
        .unwrap();
    assert_eq!(report["winner"], best["workers"]);
    assert_eq!(report["effective_slots"], report["winner"]);
    assert_eq!(report["state"], "completed");
    let mut reported: Vec<String> = serde_json::from_value(report["test_ids"].clone()).unwrap();
    reported.sort();
    assert_eq!(reported, baseline);
    let listed: serde_json::Value =
        serde_json::from_str(&cli(&f, &["--json", "calibration", "list"])).unwrap();
    assert_eq!(listed["runs"][0], report);
}

#[test]
fn cancel_and_restart_drain_the_eight_worker_candidate_before_releasing_four_slots() {
    let f = Fixture::new(4);
    f.add();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let repo = f.root.join("cancel-work");
    std::fs::create_dir(&repo).unwrap();
    std::fs::write(
        repo.join("test_slots.py"),
        gate(&listener, 'C')
            + "import pytest\n@pytest.mark.parametrize('i',range(8))\ndef test_slots(i): gate()\n",
    )
    .unwrap();
    let tests = f.root.join("selected");
    std::fs::write(
        &tests,
        (0..8)
            .map(|i| format!("test_slots.py::test_slots[{i}]"))
            .collect::<Vec<_>>()
            .join("\n"),
    )
    .unwrap();
    let id = checked(run(&f, &repo, &tests, "4,8")).trim().to_owned();
    for _ in 0..2 {
        let group: Vec<_> = (0..4).map(|_| step(&listener, b'C')).collect();
        for mut slot in group {
            slot.write_all(b"G").unwrap();
        }
    }
    let eight: Vec<_> = (0..8).map(|_| step(&listener, b'C')).collect();
    cli(&f, &["calibration", "cancel", &id]);
    f.stop_controller();
    f.start_controller();
    let pending = show(&f, &id);
    assert_eq!(pending["state"], "cancelling");
    assert_eq!(pending["permanent_slots"], 4);
    assert_eq!(pending["candidates"][0]["state"], "measured");
    assert!(pending["active"].as_bool().unwrap());
    assert!(pending["winner"].is_null());
    let refused = Command::new(binary())
        .arg("--server")
        .arg(&f.socket)
        .args(["runner", "set-slots", "fixture", "9"])
        .output()
        .unwrap();
    assert_eq!(refused.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&refused.stderr).contains(&id));
    for mut socket in eight {
        socket.write_all(b"G").unwrap();
    }
    await_value(
        &f,
        "SELECT count(*) FROM calibrations WHERE state='cancelled' AND active=0",
        1,
    );
    let status: serde_json::Value =
        serde_json::from_str(&cli(&f, &["--json", "runner", "show", "fixture"])).unwrap();
    assert_eq!(status["slots"], 4);
    assert_eq!(status["free_slots"], 4);
    std::fs::write(
        repo.join("test_slots.py"),
        gate(&listener, 'O')
            + "import pytest\n@pytest.mark.parametrize('i',range(5))\ndef test_slots(i): gate()\n",
    )
    .unwrap();
    let ordinary = checked(
        command(&f, &repo, &python(), &["batch", "submit"])
            .arg("--all")
            .output()
            .unwrap(),
    );
    let mut group: Vec<_> = (0..4).map(|_| step(&listener, b'O')).collect();
    assert_eq!(
        database(&f)
            .query_row(
                "SELECT count(*) FROM attempts WHERE batch_id=?",
                [ordinary.trim()],
                |r| r.get::<_, usize>(0)
            )
            .unwrap(),
        4
    );
    group.pop().unwrap().write_all(b"G").unwrap();
    group.push(step(&listener, b'O'));
    for mut socket in group {
        socket.write_all(b"G").unwrap();
    }
    cli(&f, &["batch", "wait", ordinary.trim()]);
    cli(&f, &["runner", "set-slots", "fixture", "5"]);
    assert_eq!(show(&f, &id)["state"], "cancelled");
}

#[test]
fn calibration_with_only_failed_or_unverifiable_candidates_preserves_the_permanent_limit() {
    let f = Fixture::new(3);
    f.add();
    let repo = f.root.join("failed-work");
    std::fs::create_dir(&repo).unwrap();
    let module = repo.join("test_fail.py");
    let tests = f.root.join("selected");
    std::fs::write(&tests, "test_fail.py::test_example\n").unwrap();
    for (n, test) in [
        "def test_example(): assert False\n",
        "def test_other(): pass\n",
    ]
    .into_iter()
    .enumerate()
    {
        std::fs::write(&module, test).unwrap();
        let id = checked(run(&f, &repo, &tests, "2,4")).trim().to_owned();
        await_value(
            &f,
            "SELECT count(*) FROM calibrations WHERE active=0",
            n as i64 + 1,
        );
        let report = show(&f, &id);
        assert!(report["winner"].is_null());
        assert_eq!(report["state"], "invalid");
        assert!(report["candidates"].as_array().unwrap().iter().all(
            |c| c["state"] == "invalid" && c["reason"].as_str().is_some_and(|s| !s.is_empty())
        ));
        let host: serde_json::Value =
            serde_json::from_str(&cli(&f, &["--json", "runner", "show", "fixture"])).unwrap();
        assert_eq!(host["slots"], 3);
    }
}

#[test]
fn removal_and_restart_fence_an_unfinished_collection_before_releasing_its_host() {
    let f = Fixture::new(4);
    f.add();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let repo = f.root.join("collection-on-restart");
    std::fs::create_dir(&repo).unwrap();
    std::fs::write(repo.join("conftest.py"),gate(&listener,'Q')+"def pytest_collection_finish(session):\n    if session.config.option.collectonly: gate()\n").unwrap();
    std::fs::write(repo.join("test_x.py"), "def test_x(): pass\n").unwrap();
    let tests = f.root.join("selection.txt");
    std::fs::write(&tests, "test_x.py::test_x\n").unwrap();
    let id = checked(run(&f, &repo, &tests, "8")).trim().to_owned();
    let mut collecting = step(&listener, b'Q');
    cli(&f, &["runner", "remove", "fixture"]);
    assert_eq!(show(&f, &id)["state"], "cancelling");
    f.stop_controller();
    f.start_controller();
    let agent = rusqlite::Connection::open(f.root.join("runner/runner.sqlite3")).unwrap();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while agent
        .query_row(
            "SELECT count(*) FROM fenced_collections WHERE id=?",
            [format!("{id}-0")],
            |r| r.get::<_, usize>(0),
        )
        .unwrap()
        == 0
    {
        assert!(std::time::Instant::now() < until, "missing recovery fence");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    // A disconnected SSH channel may already have torn down the old interpreter.
    let _ = collecting.write_all(b"G");
    await_value(
        &f,
        "SELECT count(*) FROM calibrations WHERE state='cancelled' AND active=0",
        1,
    );
    let status: serde_json::Value =
        serde_json::from_str(&cli(&f, &["--json", "runner", "show", "fixture"])).unwrap();
    assert_eq!(status["status"], "removed");
    assert_eq!(status["slots"], 4);
    let report = show(&f, &id);
    assert!(report["winner"].is_null());
    assert!(report["candidates"][0]["batch_id"].is_null());
}
