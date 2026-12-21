use crate::collection::{await_value, checked, command, database};
use crate::learning::{attach, run_batch};
use crate::planning::{cli, python, step};
use crate::{Fixture, binary};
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
    let mut calibration_seed = None;
    for candidate in report["candidates"].as_array().unwrap() {
        assert_eq!(candidate["state"], "measured", "{candidate}");
        let batch = candidate["batch_id"].as_str().unwrap();
        let seed: u32 = db.query_row("SELECT json_extract(program,'$.fingerprint.hash_seed') FROM prepared_batches WHERE batch_id=?", [batch], |r|r.get(0)).unwrap();
        assert_ne!(seed, 0);
        assert_eq!(*calibration_seed.get_or_insert(seed), seed);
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
    let cold = std::thread::scope(|scope| {
        let waiting = scope.spawn(|| submit_five(&f, &repo, &listener, "test_unseen"));
        let queued = "SELECT count(*) FROM collection_queue WHERE priority=37";
        await_value(&f, queued, 1);
        let mut draining = eight.into_iter();
        for mut socket in draining.by_ref().take(6) {
            socket.write_all(b"G").unwrap();
        }
        // Even below the permanent limit, unfinished calibration owns the host.
        await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 2);
        assert_eq!(show(&f, &id)["state"], "cancelling");
        assert_eq!(
            database(&f)
                .query_row(queued, [], |r| r.get::<_, usize>(0))
                .unwrap(),
            1
        );
        for mut socket in draining {
            socket.write_all(b"G").unwrap();
        }
        waiting.join().unwrap()
    });
    await_value(
        &f,
        "SELECT count(*) FROM calibrations WHERE state='cancelled' AND active=0",
        1,
    );
    check_restored_slots(&f, &listener, cold.trim(), false);
    // The calibrated names still have timings after the source edit. Several
    // attempts may therefore share one sequential Pytest invocation.
    let known = submit_five(&f, &repo, &listener, "test_slots");
    check_restored_slots(&f, &listener, known.trim(), true);
    let status: serde_json::Value =
        serde_json::from_str(&cli(&f, &["--json", "runner", "show", "fixture"])).unwrap();
    assert_eq!(status["slots"], 4);
    assert_eq!(status["free_slots"], 4);
    cli(&f, &["runner", "set-slots", "fixture", "5"]);
    assert_eq!(show(&f, &id)["state"], "cancelled");
}

fn submit_five(f: &Fixture, repo: &Path, listener: &TcpListener, name: &str) -> String {
    std::fs::write(
        repo.join("test_slots.py"),
        gate(listener, 'O')
            + &format!(
                "import pytest\n@pytest.mark.parametrize('i',range(5))\ndef {name}(i): gate()\n"
            ),
    )
    .unwrap();
    checked(
        command(f, repo, &python(), &["batch", "submit"])
            .args(["--all", "--priority", "37"])
            .output()
            .unwrap(),
    )
}

fn check_restored_slots(f: &Fixture, listener: &TcpListener, batch: &str, known: bool) {
    let mut group: Vec<_> = (0..4).map(|_| step(listener, b'O')).collect();
    let db = database(f);
    let status: serde_json::Value =
        serde_json::from_str(&cli(f, &["--json", "runner", "show", "fixture"])).unwrap();
    assert_eq!(status["slots"], 4);
    assert_eq!(status["occupied"], 4);
    assert_eq!(status["free_slots"], 0);
    let slots: usize = db
        .query_row(
            "SELECT count(DISTINCT b.slot) FROM runner_bookings b
         JOIN attempts a ON a.attempt_id=b.attempt
         WHERE b.active AND b.host='fixture' AND a.batch_id=?",
            [batch],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(slots, 4);
    assert!(matches!(listener.accept(), Err(e) if e.kind() == std::io::ErrorKind::WouldBlock));
    if known {
        // Only the invocation holding a queued fifth member can start it.
        for mut socket in group.drain(..) {
            socket.write_all(b"G").unwrap();
        }
    } else {
        // Unknown tests start separately. One free slot must suffice.
        let attempts: usize = db
            .query_row(
                "SELECT count(*) FROM attempts WHERE batch_id=?",
                [batch],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(attempts, 4);
        group.pop().unwrap().write_all(b"G").unwrap();
    }
    group.push(step(listener, b'O'));
    for mut socket in group {
        socket.write_all(b"G").unwrap();
    }
    cli(f, &["batch", "wait", batch]);
    let results: usize = db.query_row(
        "SELECT count(DISTINCT a.test_id) FROM attempts a JOIN results r USING(attempt_id)
         WHERE a.batch_id=? AND r.durable IS NOT NULL AND json_extract(r.delivery,'$.outcome')='passed'",
        [batch], |r| r.get(0)
    ).unwrap();
    assert_eq!(results, 5);
    await_value(f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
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

#[test]
fn second_client_traces_the_persisted_slot_limit_to_its_calibration_after_restart() {
    let f = Fixture::new(4);
    f.add();
    let repo = f.root.join("history");
    std::fs::create_dir(&repo).unwrap();
    let module = repo.join("test_x.py");
    std::fs::write(&module, "def test_x(): pass\n").unwrap();
    let tests = f.root.join("selected");
    std::fs::write(&tests, "test_x.py::test_x\n").unwrap();
    let id = checked(run(&f, &repo, &tests, "2,4")).trim().to_owned();
    await_value(
        &f,
        "SELECT count(*) FROM calibrations WHERE state='completed'",
        1,
    );
    let initial = show(&f, &id);
    f.stop_controller();
    f.start_controller();
    let report = show(&f, &id);
    assert_eq!(report, initial);
    let host = || {
        serde_json::from_str::<serde_json::Value>(&cli(
            &f,
            &["--json", "runner", "show", "fixture"],
        ))
        .unwrap()
    };
    assert_eq!(host()["selected_calibration"], id);
    assert_eq!(report["winner"], host()["slots"]);
    assert_eq!(report["selected_calibration"], id);
    let human = cli(&f, &["calibration", "show", &id]);
    assert!(human.contains(&id) && human.contains("test_x.py::test_x"));
    let times: serde_json::Value = serde_json::from_str(&cli(
        &f,
        &[
            "--json",
            "timing",
            "list",
            "--repo",
            repo.to_str().unwrap(),
            "--runner",
            "fixture",
        ],
    ))
    .unwrap();
    for candidate in report["candidates"].as_array().unwrap() {
        let batch = candidate["batch_id"].as_str().unwrap();
        let attempts: serde_json::Value =
            serde_json::from_str(&cli(&f, &["--json", "batch", "attempts", batch])).unwrap();
        let last = &candidate["last_result"];
        assert_eq!(last, &attempts["attempts"][0]);
        assert!(human.contains(batch));
        let sample = times["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["attempt"] == last["attempt_id"])
            .unwrap();
        assert_eq!(sample["runtime"], last["runtime"]);
        assert_eq!(
            last["result_durable"]["nanos"].as_u64().unwrap()
                - candidate["started"]["nanos"].as_u64().unwrap(),
            candidate["duration_ns"].as_u64().unwrap()
        );
    }
    run_batch(&f, &repo, &python());
    assert_eq!(host()["selected_calibration"], id);
    std::fs::write(&module, "def test_x(): assert False\n").unwrap();
    let failed = checked(run(&f, &repo, &tests, "3")).trim().to_owned();
    await_value(&f, "SELECT count(*) FROM calibrations WHERE active=0", 2);
    assert_eq!(show(&f, &failed)["state"], "invalid");
    assert_eq!(host()["selected_calibration"], id);
    let slots = host()["slots"].as_u64().unwrap().to_string();
    cli(&f, &["runner", "set-slots", "fixture", &slots]);
    assert!(host().get("selected_calibration").is_none());
    assert!(show(&f, &id)["selected_calibration"].is_null());
    assert_eq!(show(&f, &id)["winner"], report["winner"]);
}

#[test]
fn same_pytest_node_name_with_changed_parameters_cannot_win_a_calibration() {
    let f = Fixture::new(4);
    f.add();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let repo = f.root.join("different-input");
    std::fs::create_dir(&repo).unwrap();
    std::fs::write(repo.join("conftest.py"),format!("import socket\ndef pytest_generate_tests(metafunc):\n    value=1\n    if metafunc.config.option.collectonly:\n        with socket.create_connection(('127.0.0.1',{}),timeout=30) as c:\n            c.sendall(b'P')\n            value=int(c.recv(1))\n    metafunc.parametrize('payload',[value],ids=['stable'])\n",listener.local_addr().unwrap().port())).unwrap();
    std::fs::write(
        repo.join("test_values.py"),
        "def test_value(payload): assert payload == 1\n",
    )
    .unwrap();
    let tests = f.root.join("selected");
    std::fs::write(&tests, "test_values.py::test_value[stable]\n").unwrap();
    let id = checked(run(&f, &repo, &tests, "4,8")).trim().to_owned();
    step(&listener, b'P').write_all(b"1").unwrap();
    step(&listener, b'P').write_all(b"2").unwrap();
    await_value(&f, "SELECT count(*) FROM calibrations WHERE active=0", 1);
    let result = show(&f, &id);
    assert_eq!(result["winner"], 4);
    assert_eq!(result["candidates"][1]["state"], "invalid");
    assert!(
        result["candidates"][1]["reason"]
            .as_str()
            .unwrap()
            .contains("conditions changed")
    );
    assert!(result["candidates"][1]["batch_id"].is_null());
}

#[test]
fn abandoned_calibration_grant_keeps_host_exclusive_until_four_slots_are_restored() {
    use crate::fixtures::handoff::{admit_captured, hold_first_start, hold_lease, wait_for_start};
    let mut f = Fixture::new(4);
    let control = hold_first_start(&mut f, false);
    f.add();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let repo = f.root.join("calibrate");
    std::fs::create_dir(&repo).unwrap();
    std::fs::write(
        repo.join("test_slots.py"),
        gate(&listener, 'C') + "def test_calibrate(): gate()\n",
    )
    .unwrap();
    let tests = f.root.join("selection.txt");
    std::fs::write(&tests, "test_slots.py::test_calibrate\n").unwrap();
    let id = checked(run(&f, &repo, &tests, "8")).trim().to_owned();
    wait_for_start(&f);
    let frame = admit_captured(&f);
    assert_eq!(frame["slots"], 8);
    assert_eq!(frame["template"]["purpose"], "calibration");
    let lease = hold_lease(&f, frame["template"]["worker_id"].as_str().unwrap());
    cli(&f, &["calibration", "cancel", &id]);
    f.stop_controller();
    f.registration.binary = binary().into();
    f.start_controller();
    control.unlock().unwrap();
    let pending = show(&f, &id);
    assert_eq!(pending["state"], "cancelling");
    assert_eq!(pending["permanent_slots"], 4);
    assert!(pending["winner"].is_null());
    let batch = std::thread::scope(|scope| {
        let waiting = scope.spawn(|| submit_five(&f, &repo, &listener, "test_unseen"));
        await_value(
            &f,
            "SELECT count(*) FROM collection_queue WHERE priority=37",
            1,
        );
        await_value(
            &f,
            "SELECT count(*) FROM runner_waits WHERE reason='start_uncertain'",
            1,
        );
        assert!(show(&f, &id)["active"].as_bool().unwrap());
        assert!(matches!(listener.accept(),Err(e) if e.kind()==std::io::ErrorKind::WouldBlock));
        drop(lease);
        waiting.join().unwrap()
    });
    let finished = show(&f, &id);
    assert_eq!(finished["state"], "cancelled");
    assert!(finished["winner"].is_null());
    let remote = rusqlite::Connection::open(f.root.join("runner/runner.sqlite3")).unwrap();
    assert_eq!(
        remote
            .query_row(
                "SELECT count(*) FROM revoked WHERE attempt=?",
                [frame["template"]["attempt_id"].as_str().unwrap()],
                |r| r.get::<_, usize>(0)
            )
            .unwrap(),
        1
    );
    check_restored_slots(&f, &listener, batch.trim(), false);
}
