use crate::{
    Fixture,
    collection::{await_value, checked, command, database},
};
use serde_json::Value;
use shardpacer::domain::{Finish, Outcome, Runtime, Start};
use std::fs;

#[test]
fn cargo_lists_targets_and_runs_only_the_selected_rust_test_over_ssh() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("ordinary-cargo");
    fs::create_dir_all(repo.join("src")).unwrap();
    fs::create_dir(repo.join("tests")).unwrap();
    fs::write(
        repo.join("Cargo.toml"),
        "[package]\nname='ordinary'\nversion='0.1.0'\nedition='2021'\n",
    )
    .unwrap();
    fs::write(
        repo.join("src/lib.rs"),
        "#[test] fn unit() {}\n#[test] #[ignore] fn manual() { panic!() }",
    )
    .unwrap();
    fs::write(repo.join("tests/first.rs"),"mod nested { #[test] fn same() {assert!(std::path::Path::new(\"Cargo.toml\").exists());} }").unwrap();
    fs::write(
        repo.join("tests/second.rs"),
        "mod nested { #[test] fn same() { panic!(\"other target\");} }",
    )
    .unwrap();
    let invoke = |action: &[&str], options: &[&str]| {
        command(&f, &repo, env!("CARGO"), action)
            .args(["--adapter", "cargo"])
            .args(options)
            .output()
            .unwrap()
    };
    let list = checked(
        command(&f, &repo, "cargo", &["test", "list"])
            .args(["--adapter", "cargo"])
            .output()
            .unwrap(),
    );
    let names: Vec<_> = list
        .lines()
        .map(|line| (line, serde_json::from_str::<Value>(line).unwrap()))
        .collect();
    assert_eq!(names.len(), 3, "{list}");
    assert!(names.iter().any(|(_, v)| v["test"] == "unit"));
    assert_eq!(
        names
            .iter()
            .filter(|(_, v)| v["test"] == "nested::same")
            .count(),
        2
    );
    let (selected, key) = names.iter().find(|(_, v)| v["target"] == "first").unwrap();
    assert!(key["package"].as_str().unwrap().contains("ordinary"));
    let batch = checked(invoke(
        &["batch", "submit"],
        &["--test", selected, "--request-id", "rust"],
    ));
    assert!(batch.trim().starts_with("b-"));
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active=0", 1);
    let db = database(&f);
    let (start,finish):(String,String)=db.query_row(
        "SELECT a.start,r.delivery FROM attempts a JOIN results r USING(attempt_id) WHERE a.batch_id=?",
        [batch.trim()],|r|Ok((r.get(0)?,r.get(1)?))
    ).unwrap();
    let start: Start = serde_json::from_str(&start).unwrap();
    let finish: Finish = serde_json::from_str(&finish).unwrap();
    assert_eq!(start.identity.adapter, "cargo/v1");
    assert_eq!(start.selector.as_deref(), Some(*selected));
    assert_eq!(start.key, finish.key);
    assert_eq!(finish.outcome, Outcome::Passed, "{finish:?}");
    assert!(matches!(finish.runtime,Runtime::Measured{nanos} if nanos>0));
    assert_eq!(finish.adapter_report.unwrap()["selector"], *selected);
    assert!(finish.artifacts.contains_key("stdout") && finish.artifacts.contains_key("stderr"));
    assert_eq!(
        db.query_row("SELECT count(*) FROM attempts", [], |r| r
            .get::<_, usize>(0))
            .unwrap(),
        1
    );
    let request = ["--test", selected, "--request-id", "rust"];
    let switched = command(&f, &repo, env!("CARGO"), &["batch", "submit"])
        .args(request)
        .output()
        .unwrap();
    assert!(!switched.status.success());
    assert!(
        String::from_utf8_lossy(&switched.stderr).contains("different original submission"),
        "{switched:?}"
    );
    assert_eq!(checked(invoke(&["batch", "submit"], &request)), batch);
    let unknown = selected.replace("nested::same", "missing");
    let empty = invoke(&["batch", "submit"], &["--test", &unknown]);
    assert!(!empty.status.success());
    assert!(
        String::from_utf8_lossy(&empty.stderr).contains("unknown test selection"),
        "{empty:?}"
    );
    assert_eq!(
        db.query_row("SELECT count(*) FROM batches", [], |r| r.get::<_, usize>(0))
            .unwrap(),
        1
    );
    assert!(!repo.join("Cargo.lock").exists());
    assert!(!repo.join("target").exists());
}
