use super::public_cli::{client, query};
use crate::{
    Fixture,
    collection::{checked, command, database, repository_git as git},
    planning::python,
};
use std::fs;
use std::path::{Path, PathBuf};

fn example(f: &Fixture) -> PathBuf {
    f.add();
    let repo = f.root.join("plain");
    fs::create_dir(&repo).unwrap();
    fs::write(repo.join("test_example.py"), "def test_first(): pass\n").unwrap();
    git(&repo, &["init", "-q"]);
    git(&repo, &["add", "test_example.py"]);
    git(&repo, &["commit", "-qm", "first"]);
    repo
}

fn successful(f: &Fixture, repo: &Path) -> String {
    let output = command(
        f,
        repo,
        &python(),
        &[
            "batch",
            "submit",
            "--all",
            "--single-session",
            "--no-retry",
            "--priority",
            "42",
            "--request-id",
            "sensitive-request-value",
        ],
    )
    .output()
    .unwrap();
    let batch = checked(output).trim().to_owned();
    checked(client(f, &["batch", "wait", &batch]));
    batch
}

#[test]
fn saved_profile_applies_current_inputs_after_controller_restart() {
    let f = Fixture::new(1);
    let repo = example(&f);
    let id = successful(&f, &repo);
    let saved = query(&f, &["batch", "save-profile", &id, "green"]);
    assert_eq!(saved["profile"]["environment"], python());
    assert_eq!(saved["profile"]["single_session"], true);
    assert_eq!(saved["profile"]["no_retry"], true);
    let raw: String = database(&f)
        .query_row(
            "SELECT settings FROM saved_batch_profiles WHERE name='green'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    for exclude in [
        &id[..],
        "sensitive-request-value",
        "test_first",
        "priority",
        "results",
        "snapshot",
        "source",
    ] {
        assert!(!raw.contains(exclude), "{raw}");
    }
    f.stop_controller();
    f.start_controller();
    assert_eq!(query(&f, &["batch", "profile", "green"]), saved);
    fs::write(repo.join("test_more.py"), "def test_added(): pass\n").unwrap();
    git(&repo, &["add", "test_more.py"]);
    git(&repo, &["commit", "-qm", "more"]);
    let path = repo.to_str().unwrap();
    let args = [
        "test",
        "list",
        "--repo",
        path,
        "--snapshot",
        "HEAD",
        "--profile",
        "green",
    ];
    let listed = query(&f, &args);
    assert_eq!(listed["profile"], saved["profile"]);
    assert_eq!(
        listed["selectors"],
        serde_json::json!(["test_example.py::test_first", "test_more.py::test_added"])
    );
    let out = client(
        &f,
        &[
            "batch",
            "submit",
            "--repo",
            path,
            "--snapshot",
            "HEAD",
            "--profile",
            "green",
            "--all",
        ],
    );
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("Using batch profile green"),
        "{out:?}"
    );
    let other = checked(out).trim().to_owned();
    assert_ne!(other, id);
    checked(client(&f, &["batch", "wait", &other]));
    let batch = query(&f, &["batch", "show", &other]);
    assert_eq!(batch["selection"], listed["selectors"]);
    assert_eq!(batch["batch_priority"], 0);
    assert!(batch["submission"]["request_id"].is_null());
    assert_eq!(batch["submission"]["environment"], python());
    assert_eq!(batch["submission"]["single_session"], true);
    assert_eq!(batch["submission"]["pytest_retry"]["disabled"], true);
    assert_eq!(git(&repo, &["status", "--porcelain"]), "");
}
