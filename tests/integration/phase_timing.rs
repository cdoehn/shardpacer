use crate::{
    Fixture,
    collection::{await_value, checked, command, database},
    planning::{cli, python},
};
use serde_json::Value;
use std::fs;

fn inspect(f: &Fixture, id: &str) -> Value {
    serde_json::from_str(&cli(f, &["--json", "batch", "show", id])).unwrap()
}

fn run(f: &Fixture, source: &str, session: bool) -> String {
    f.add();
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    fs::write(repo.join("test_example.py"), source).unwrap();
    let mut submit = command(f, &repo, &python(), &["batch", "submit"]);
    submit.arg("--all");
    if session {
        submit.arg("--single-session");
    }
    let id = checked(submit.output().unwrap()).trim().to_owned();
    cli(f, &["batch", "wait", &id]);
    await_value(f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    id
}

#[test]
fn one_process_charges_preparation_and_selection_once_and_retains_each_test_time() {
    for size in [1, 3] {
        let f = Fixture::new(1);
        let id = run(
            &f,
            &format!(
                "import pytest\n@pytest.mark.parametrize('i',range({size}))\ndef test_job(i): assert i >= 0\n"
            ),
            size > 1,
        );
        let batch = inspect(&f, &id);
        let timing = &batch["timing"];
        for key in ["preparation", "selection"] {
            let discovery = timing["discovery"][format!("{key}_ns")].as_u64();
            assert!(discovery.is_some_and(|n| n > 0), "{timing}");
            assert_eq!(timing[key]["measured"], 1, "{timing}");
            assert_eq!(timing[key]["unknown"], 0);
            assert!(timing[key]["total_ns"].as_u64().unwrap() > 0);
        }
        let db = database(&f);
        let (times, count): (u64, u64) = db
            .query_row(
                "SELECT sum(duration_ns),count(*) FROM learning_latest",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(count, size);
        assert_eq!(timing["execution"]["measured"], size);
        assert_eq!(timing["execution"]["total_ns"], times);
        let shared:u64=db.query_row("SELECT count(*) FROM results WHERE json_type(delivery,'$.adapter_report.invocation_timing')='object'",[],|r|r.get(0)).unwrap();
        assert_eq!(shared, 1);
        let display = cli(&f, &["batch", "show", &id]);
        assert!(
            display.contains("Cumulative worker time") && display.contains("Test selection"),
            "{display}"
        );
        if size > 1 {
            let sessions = timing["single_sessions"].as_array().unwrap();
            assert_eq!(sessions.len(), 1);
            let session = &sessions[0];
            assert_eq!(session["runner"], "fixture");
            assert_eq!(session["members"], size);
            assert_eq!(session["confirmed"], size);
            assert_eq!(session["execution"], timing["execution"]);
            let wait = session["wait_ns"].as_u64().unwrap();
            let elapsed = session["elapsed_ns"].as_u64().unwrap();
            assert_eq!(
                wait + elapsed,
                batch["completion"]["last_required_result"]["nanos"]
                    .as_u64()
                    .unwrap()
                    - batch["received"]["nanos"].as_u64().unwrap()
            );
            assert!(
                display.contains("Grant to last required result")
                    && display.contains("Wait before grant")
                    && display.contains("Individual test times")
            );
        } else {
            assert!(timing.get("single_sessions").is_none());
            assert!(!display.contains("Single sessions"));
        }
        // The command reference places global options after the command path.
        // Both that spelling and the global prefix must expose the same raw data.
        let documented: Value =
            serde_json::from_str(&cli(&f, &["batch", "show", "--json", &id])).unwrap();
        assert_eq!(documented["batch_id"], id);
        assert_eq!(documented["timing"], *timing);
        assert_eq!(inspect(&f, &id)["timing"], *timing);
    }
}

#[test]
fn discovery_interrupted_before_collection_finishes_keeps_only_proven_phases() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    fs::write(repo.join("test_example.py"), "def test_example(): pass\n").unwrap();
    let list = || {
        command(&f, &repo, &python(), &["--json", "test", "list"])
            .output()
            .unwrap()
    };
    let first: Value = serde_json::from_str(&checked(list())).unwrap();
    assert!(first["timing"]["selection_ns"].as_u64().unwrap() > 0);
    // Exit between the actual collection markers. There must be no synthetic
    // duration inferred from socket teardown or the child exit status.
    fs::write(
        repo.join("conftest.py"),
        "import os\ndef pytest_collection_modifyitems(items): os._exit(47)\n",
    )
    .unwrap();
    let out = list();
    assert_eq!(out.status.code(), Some(2));
    let failure: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(failure["type"], "collection_failed");
    assert!(failure["timing"]["preparation_ns"].as_u64().unwrap() > 0);
    assert_eq!(failure["timing"].get("selection_ns"), Some(&Value::Null));
    let human = command(&f, &repo, &python(), &["test", "list"])
        .output()
        .unwrap();
    assert_eq!(human.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&human.stderr).contains("Selection Unknown"));
    await_value(&f, "SELECT count(*) FROM batches", 0);
}

#[test]
fn overlapping_workers_sum_only_worker_time_even_with_tracing_enabled() {
    use std::{io::Write, net::TcpListener};
    let f = Fixture::new(2);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let source = format!(
        "import socket, pytest\n@pytest.mark.parametrize('i',[0,1])\ndef test_job(i):\n    with socket.create_connection(('127.0.0.1',{port}),timeout=60) as s:\n        s.sendall(b'T')\n        assert s.recv(1)==b'G'\n"
    );
    cli(&f, &["config", "set", "profiling_enabled", "true"]);
    let id = std::thread::scope(|scope| {
        let next = scope.spawn(|| run(&f, &source, false));
        let mut a = crate::planning::step(&listener, b'T');
        let mut b = crate::planning::step(&listener, b'T');
        a.write_all(b"G").unwrap();
        b.write_all(b"G").unwrap();
        next.join().unwrap()
    });
    let current = inspect(&f, &id);
    let timing = &current["timing"];
    let db = database(&f);
    for key in ["preparation", "selection", "execution"] {
        assert_eq!(timing[key]["measured"], 2, "{timing}");
        assert_eq!(timing[key]["unknown"], 0);
        let path = match key {
            "execution" => "$.runtime.nanos",
            "selection" => "$.adapter_report.invocation_timing.selection_ns",
            _ => "$.adapter_report.invocation_timing.preparation_ns",
        };
        let sum: u64 = db
            .query_row(
                "SELECT sum(json_extract(delivery,?)) FROM results",
                [path],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(timing[key]["total_ns"], sum);
    }
    assert!(timing.get("elapsed_ns").is_none());
    f.stop_controller();
    f.start_controller();
    assert_eq!(inspect(&f, &id)["timing"], *timing);
}

#[test]
fn series_sample_distinguishes_opaque_skip_and_expected_failure_in_both_views() {
    let f = Fixture::new(1);
    let id = run(
        &f,
        r#"
import pytest
def test_ok(): pass
@pytest.mark.parametrize("item",[object()])
def test_opaque(item): pass
def test_skip(): pytest.skip()
def test_expected(): pytest.xfail()
"#,
        true,
    );
    let learning = &inspect(&f, &id)["timing"]["learning"];
    for field in [
        "new_pairs",
        "opaque_parameters",
        "skipped",
        "expected_failures",
    ] {
        assert_eq!(learning[field], 1, "{learning}");
    }
    assert_eq!(learning["confirmed_attempts"], 4);
    let repo = f.root.join("application");
    let list = ["timing", "list", "--repo", repo.to_str().unwrap()];
    let text = cli(&f, &list);
    for phrase in [
        "Eligible",
        "Excluded · Opaque parameters",
        "Excluded · Skipped",
        "Excluded · Expected failure",
    ] {
        assert!(text.contains(phrase), "{text}");
    }
    let raw: Value =
        serde_json::from_str(&cli(&f, &[list.as_slice(), &["--json"]].concat())).unwrap();
    for reason in ["first", "opaque_parameters", "skipped", "expected_failure"] {
        let matching: Vec<_> = raw["entries"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| row["sample_reason"] == reason)
            .collect();
        assert_eq!(matching.len(), 1, "{raw}");
        assert_eq!(matching[0]["measured_series_sample"], reason == "first");
        assert!(matching[0].get("Series sample").is_none());
    }
}
