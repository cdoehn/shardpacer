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
        assert_eq!(inspect(&f, &id)["timing"], *timing);
    }
}
