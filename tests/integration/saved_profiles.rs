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

fn rejects(f: &Fixture, args: &[&str], reason: &str) {
    let output = client(f, args);
    assert_eq!(output.status.code(), Some(2), "{args:?} {output:?}");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains(reason),
        "{args:?} {output:?}"
    );
}

#[test]
fn saved_profile_rejects_bad_names_collisions_and_conflicting_options() {
    let f = Fixture::new(1);
    let repo = example(&f);
    let id = successful(&f, &repo);
    let path = repo.to_str().unwrap();
    for name in [
        "",
        "../other",
        ".hidden",
        "a/b",
        "a b",
        "a\nX",
        &"a".repeat(65),
    ] {
        rejects(&f, &["batch", "save-profile", &id, name], "profile name");
    }
    rejects(&f, &["batch", "profile", "unknown"], "batch profile");
    let save = ["batch", "save-profile", &id, "Example_1.2-rc"];
    let stored = query(&f, &save);
    rejects(&f, &save, "already exists");
    let lookup = ["batch", "profile", save[3]];
    assert_eq!(stored, query(&f, &lookup));
    for action in [&["test", "list"][..], &["batch", "submit", "--all"]] {
        for conflict in [
            &["--adapter", "pytest"][..],
            &["--adapter", "cargo"],
            &["--env", "any"],
            &["--git-revision"],
            &["--git-commit-object"],
        ] {
            let args = [
                action,
                &["--repo", path, "--snapshot", "HEAD", "--profile", save[3]],
                conflict,
            ]
            .concat();
            rejects(&f, &args, "--profile");
        }
    }
    let base = [
        "batch",
        "submit",
        "--all",
        "--repo",
        path,
        "--snapshot",
        "HEAD",
        "--profile",
        save[3],
    ];
    for opt in ["--group", "--no-retry-test"] {
        rejects(
            &f,
            &[base.as_slice(), &[opt, "test_example.py::test_first"]].concat(),
            "conflict",
        );
    }
    assert_eq!(
        database(&f)
            .query_row("SELECT count(*) FROM batches", [], |row| row
                .get::<_, usize>(0))
            .unwrap(),
        1
    );
}

#[test]
fn saved_profile_rechecks_a_missing_or_replaced_environment_and_stops_before_admission() {
    let f = Fixture::new(1);
    let repo = example(&f);
    let dir = f.root.join("runner/environments");
    fs::create_dir_all(&dir).unwrap();
    let tool = dir.join("named-python");
    std::os::unix::fs::symlink(python(), &tool).unwrap();
    let id = checked(
        command(&f, &repo, "named-python", &["batch", "submit", "--all"])
            .output()
            .unwrap(),
    );
    checked(client(&f, &["batch", "wait", id.trim()]));
    let saved = query(&f, &["batch", "save-profile", id.trim(), "repro"]);
    assert_eq!(saved["profile"]["environment"], "named-python");
    fs::remove_file(&tool).unwrap();
    for action in [&["test", "list"][..], &["batch", "submit", "--all"]] {
        let args = [
            action,
            &[
                "--repo",
                repo.to_str().unwrap(),
                "--snapshot",
                "HEAD",
                "--profile",
                "repro",
            ],
        ]
        .concat();
        let reply = client(&f, &args);
        assert!(
            !reply.status.success() && reply.stdout.is_empty(),
            "{reply:?}"
        );
    }
    assert_eq!(
        database(&f)
            .query_row("SELECT count(*) FROM batches", [], |row| row
                .get::<_, usize>(0))
            .unwrap(),
        1
    );
    std::os::unix::fs::symlink(python(), &tool).unwrap();
    let out = client(
        &f,
        &[
            "test",
            "list",
            "--repo",
            repo.to_str().unwrap(),
            "--snapshot",
            "HEAD",
            "--profile",
            "repro",
        ],
    );
    assert_eq!(checked(out).trim(), "test_example.py::test_first");
}

#[test]
fn saved_profile_cannot_export_failed_batches_or_old_copy_grants() {
    let f = Fixture::new(1);
    let repo = example(&f);
    fs::write(repo.join("test_example.py"),"import pytest\n@pytest.mark.parametrize('param',[1],ids=['private-parameter'])\ndef test_first(param): pass\n").unwrap();
    let id = checked(
        command(
            &f,
            &repo,
            &python(),
            &[
                "batch",
                "submit",
                "--test",
                "test_example.py::test_first[private-parameter]",
                "--allow-copies",
                "--request-id",
                "sensitive-input",
            ],
        )
        .output()
        .unwrap(),
    );
    checked(client(&f, &["batch", "wait", id.trim()]));
    let saved = query(&f, &["batch", "save-profile", id.trim(), "fresh"]);
    let text = saved.to_string();
    for field in [
        "sensitive-input",
        "private-parameter",
        id.trim(),
        "pytest_parallel",
        "test_example.py",
    ] {
        assert!(!text.contains(field), "{text}");
    }
    fs::write(
        repo.join("test_example.py"),
        "def test_new(): assert False\n",
    )
    .unwrap();
    let next = query(
        &f,
        &[
            "batch",
            "submit",
            "--profile",
            "fresh",
            "--all",
            "--repo",
            repo.to_str().unwrap(),
            "--snapshot",
            "WORKTREE",
        ],
    );
    assert_eq!(next["profile"], saved["profile"]);
    let next = next["batch_id"].as_str().unwrap();
    assert_eq!(client(&f, &["batch", "wait", next]).status.code(), Some(1));
    let detail = query(&f, &["batch", "show", next]);
    assert!(
        detail["submission"]["pytest_parallel"].is_null(),
        "{detail}"
    );
    rejects(
        &f,
        &["batch", "save-profile", next, "broken"],
        "successfully finished",
    );
    rejects(&f, &["batch", "profile", "broken"], "batch profile");
    assert_eq!(query(&f, &["batch", "profile", "fresh"]), saved);
}
