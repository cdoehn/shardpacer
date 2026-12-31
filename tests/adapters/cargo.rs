use crate::{
    Fixture, binary,
    collection::{await_value, checked, command, database},
};
use serde_json::Value;
use shardpacer::domain::{Finish, Outcome, Runtime, Start};
use std::{fs, process::Command};

#[test]
fn cargo_build_script_and_test_see_the_same_pinned_git_revision() {
    use crate::collection::repository_git as git;
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("cargo-version");
    fs::create_dir_all(repo.join("src")).unwrap();
    fs::write(
        repo.join("Cargo.toml"),
        "[package]\nname='version_sample'\nversion='0.1.0'\nedition='2021'\n",
    )
    .unwrap();
    fs::write(
        repo.join("build.rs"),
        r#"fn main() {
        let git = std::process::Command::new("git").args(["rev-parse","HEAD"]).output().unwrap();
        assert!(git.status.success());
        println!("cargo:rustc-env=BUILT_AT={}",String::from_utf8(git.stdout).unwrap().trim());
        println!("cargo:rustc-check-cfg=cfg(has_commit)");
        let subject=std::process::Command::new("git").args(["log","-1","--format=%s"]).output().unwrap();
        if subject.status.success() {
            assert_eq!(String::from_utf8(subject.stdout).unwrap().trim(),"fixture");
            println!("cargo:rustc-cfg=has_commit");
        }
    }"#,
    )
    .unwrap();
    fs::write(repo.join("src/lib.rs"),r#"fn verify(object: bool) {
        let git=std::process::Command::new("git").args(["rev-parse","--short=12","HEAD"]).output().unwrap();
        assert!(git.status.success());
        assert_eq!(String::from_utf8(git.stdout).unwrap().trim(),&env!("BUILT_AT")[..12]);
        let commit=std::process::Command::new("git").args(["cat-file","-t","HEAD"]).output().unwrap();
        assert_eq!(commit.status.success(),object);
    }
    #[cfg(has_commit)] #[test] fn object_view() { verify(true); }
    #[cfg(not(has_commit))] #[test] fn id_view() { verify(false); }
    "#).unwrap();
    git(&repo, &["init", "-q", "--object-format=sha1"]);
    git(&repo, &["add", "Cargo.toml", "build.rs", "src/lib.rs"]);
    git(&repo, &["commit", "-qm", "fixture"]);
    let revision = git(&repo, &["rev-parse", "HEAD"]);
    fs::write(
        repo.join("build.rs"),
        "compile_error!(\"uncommitted source\");",
    )
    .unwrap();
    // A previous build of the same commit must never change this mode.
    for (object, expected) in [
        (false, "id_view"),
        (true, "object_view"),
        (false, "id_view"),
    ] {
        let mut submit = Command::new(binary());
        submit
            .arg("--server")
            .arg(&f.socket)
            .args([
                "batch",
                "submit",
                "--all",
                "--adapter",
                "cargo",
                "--git-revision",
                "--snapshot",
                &revision,
                "--env",
                "cargo",
                "--repo",
            ])
            .arg(&repo);
        if object {
            submit.arg("--git-commit-object");
        }
        let batch = checked(submit.output().unwrap());
        let start = confirmed(&f, &batch, Outcome::Passed);
        assert_eq!(start.identity.adapter, "cargo/v1");
        assert!(
            start.selector.as_deref().unwrap().contains(expected),
            "{start:?}"
        );
    }
}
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
    fs::write(repo.join("tests/first.rs"), PASS).unwrap();
    fs::write(repo.join("tests/second.rs"), FAIL).unwrap();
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
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active=0", 1);
    let start = confirmed(&f, &batch, Outcome::Passed);
    assert_eq!(start.identity.adapter, "cargo/v1");
    assert_eq!(start.selector.as_deref(), Some(*selected));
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
    assert_eq!(confirmed(&f, &batch, Outcome::Passed), start);
    let db = database(&f);
    let session = invoke(&["batch", "submit"], &["--all", "--single-session"]);
    assert_eq!(session.status.code(), Some(2), "{session:?}");
    let message = String::from_utf8_lossy(&session.stderr);
    for expected in ["--single-session", "pytest", "Android JVM"] {
        assert!(message.contains(expected), "{session:?}");
    }
    let grouped = invoke(
        &["batch", "submit"],
        &["--all", "--group", names[0].0, names[1].0],
    );
    assert_eq!(grouped.status.code(), Some(2), "{grouped:?}");
    let message = String::from_utf8_lossy(&grouped.stderr);
    assert!(
        message.contains("Groups") && message.contains("pytest"),
        "{grouped:?}"
    );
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

/// The reference build must never add a lockfile, bytecode or target tree to the submission.
fn projects(f: &Fixture, files: &[(&str, &str)]) {
    for name in ["repo", "reference"] {
        for (file, contents) in files {
            let path = f.root.join(name).join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, contents).unwrap();
        }
    }
}

fn cargo_list(f: &Fixture) -> Vec<String> {
    let output = command(f, &f.root.join("repo"), env!("CARGO"), &["test", "list"])
        .args(["--adapter", "cargo"])
        .output()
        .unwrap();
    checked(output).lines().map(str::to_owned).collect()
}

fn direct(f: &Fixture, package: &str, target: &[&str], test: &str) -> Outcome {
    let run = |args: &[&str]| {
        Command::new(env!("CARGO"))
            .current_dir(f.root.join("reference"))
            .env("CARGO_TARGET_DIR", f.root.join("reference-target"))
            .env_remove("RUSTFLAGS")
            .env_remove("CARGO_ENCODED_RUSTFLAGS")
            .args(["test", "--offline", "-p", package])
            .args(target)
            .arg("--")
            .args(args)
            .output()
            .unwrap()
    };
    let listed = checked(run(&["--list", "--format", "terse"]));
    assert_eq!(
        listed.lines().collect::<Vec<_>>(),
        [format!("{test}: test")]
    );
    let run = run(&["--exact", test]);
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(stdout.contains(&format!("test {test} ... ")), "{run:?}");
    match run.status.code() {
        Some(0) if stdout.contains("1 passed; 0 failed;") => Outcome::Passed,
        Some(101) if stdout.contains("0 passed; 1 failed;") => Outcome::Failed,
        _ => panic!("unexpected direct Cargo result: {run:?}"),
    }
}

fn wait_for_receipt(f: &Fixture, batch: &str, exit_code: i32) {
    assert!(
        batch.starts_with("b-")
            && batch
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    );
    await_value(
        f,
        &format!("SELECT count(*) FROM batch_terminal WHERE batch_id='{batch}'"),
        1,
    );
    // The terminal row and the observed commit time are written in separate
    // transactions. A late batch wait also waits for the second transaction.
    let output = Command::new(binary())
        .arg("--server")
        .arg(&f.socket)
        .args(["--json", "batch", "wait", batch])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(exit_code), "{output:?}");
    let reply: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(reply["type"], "batch_finished", "{reply}");
    assert_eq!(reply["batch_id"], batch);
    assert_eq!(reply["exit_code"], exit_code);
}

fn confirmed(f: &Fixture, batch: &str, expected: Outcome) -> Start {
    let batch = batch.trim();
    wait_for_receipt(f, batch, i32::from(expected == Outcome::Failed));
    let db = database(f);
    let starts: usize = db
        .query_row(
            "SELECT count(*) FROM attempts WHERE batch_id=?",
            [batch],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(starts, 1, "unexpected attempts for {batch}");
    let (start, finish): (String, String) = db
        .query_row(
            "SELECT a.start,r.delivery FROM attempts a JOIN results r USING(attempt_id)
         JOIN winners w USING(batch_id,test_id,attempt_id)
         WHERE a.batch_id=? AND r.durable IS NOT NULL AND a.grant_sent IS NOT NULL",
            [batch],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap_or_else(|e| panic!("missing grant, winner or durable result for {batch}: {e}"));
    let start: Start = serde_json::from_str(&start).unwrap();
    let finish: Finish = serde_json::from_str(&finish).unwrap();
    assert_eq!(start.key.batch_id.as_str(), batch);
    assert_eq!(start.key, finish.key);
    assert_eq!(finish.outcome, expected, "{finish:?}");
    assert!(matches!(finish.runtime,Runtime::Measured{nanos} if nanos>0));
    assert!(finish.artifacts.contains_key("stdout") && finish.artifacts.contains_key("stderr"));
    if start.identity.adapter == "cargo/v1" {
        assert_eq!(
            finish.adapter_report.unwrap()["selector"],
            start.selector.as_deref().unwrap()
        );
    }
    start
}

fn compare(
    f: &Fixture,
    list: &[String],
    package: &str,
    target: &[&str],
    test: &str,
    expected: Outcome,
) -> Start {
    let (kind, name) = match target {
        ["--lib"] => ("lib", package),
        ["--test", name] => ("test", *name),
        _ => panic!("unexpected fixture target"),
    };
    let matches: Vec<_> = list
        .iter()
        .filter(|line| {
            let v: Value = serde_json::from_str(line).unwrap();
            v["kind"] == serde_json::json!([kind])
                && v["target"] == name
                && v["test"] == test
                && v["package"].as_str().unwrap().contains(package)
        })
        .collect();
    assert_eq!(matches.len(), 1, "{list:?}");
    let selected = matches[0].as_str();
    assert_eq!(direct(f, package, target, test), expected);
    let batch = checked(
        command(f, &f.root.join("repo"), env!("CARGO"), &["batch", "submit"])
            .args(["--adapter", "cargo", "--test", selected])
            .output()
            .unwrap(),
    );
    let start = confirmed(f, &batch, expected);
    assert_eq!(start.identity.adapter, "cargo/v1");
    assert_eq!(start.selector.as_deref(), Some(selected));
    start
}

const PASS: &str =
    "mod nested { #[test] fn same() { assert!(std::path::Path::new(\"Cargo.toml\").is_file()); } }";
const FAIL: &str = "mod nested { #[test] fn same() { panic!(\"expected failure\"); } }";
const MANIFEST: &str = "[package]\nname='mixed'\nversion='0.1.0'\nedition='2021'\n";

#[test]
fn mixed_repository_matches_cargo_and_default_pytest_and_rebinds_changed_sources() {
    let f = Fixture::new(1);
    f.add();
    projects(
        &f,
        &[
            // The dev and test profiles disagree deliberately. The direct Cargo reference
            // and the runner must both use this repository's test profile.
            (
                "Cargo.toml",
                &format!(
                    "{MANIFEST}[profile.dev]\ndebug-assertions=true\n[profile.test]\ndebug-assertions=false\n"
                ),
            ),
            (
                "src/lib.rs",
                "#[test] fn unit() { assert!(!cfg!(debug_assertions)); }",
            ),
            ("tests/first.rs", PASS),
            ("tests/second.rs", FAIL),
            ("test_mix.py", "def test_python():\n    assert True\n"),
        ],
    );
    let list = cargo_list(&f);
    assert_eq!(list.len(), 3);
    let unit = compare(&f, &list, "mixed", &["--lib"], "unit", Outcome::Passed);
    let first = compare(
        &f,
        &list,
        "mixed",
        &["--test", "first"],
        "nested::same",
        Outcome::Passed,
    );
    let second = compare(
        &f,
        &list,
        "mixed",
        &["--test", "second"],
        "nested::same",
        Outcome::Failed,
    );
    assert_ne!(first.key.test_id, second.key.test_id);
    assert_eq!(first.snapshot_id, unit.snapshot_id);
    let repo = f.root.join("repo");
    let python = "/usr/bin/python3";
    let pytest = |args: &[&str]| {
        checked(
            Command::new(python)
                .current_dir(f.root.join("reference"))
                .args(["-m", "pytest", "-q"])
                .args(args)
                .output()
                .unwrap(),
        )
    };
    let listed = checked(
        command(&f, &repo, python, &["test", "list"])
            .output()
            .unwrap(),
    );
    assert_eq!(listed.trim(), "test_mix.py::test_python");
    assert_eq!(
        pytest(&["--collect-only"]).lines().next(),
        Some(listed.trim())
    );
    assert!(pytest(&[]).contains("1 passed"));
    let batch = checked(
        command(&f, &repo, python, &["batch", "submit"])
            .arg("--all")
            .output()
            .unwrap(),
    );
    let py = confirmed(&f, &batch, Outcome::Passed);
    assert_eq!(py.identity.adapter, "pytest/v1");
    assert_eq!(py.snapshot_id, unit.snapshot_id);
    assert_eq!(py.selector.as_deref(), Some(listed.trim()));
    projects(
        &f,
        &[("src/lib.rs", "#[test] fn unit() { panic!(\"changed\"); }")],
    );
    let changed = compare(&f, &list, "mixed", &["--lib"], "unit", Outcome::Failed);
    assert_ne!(changed.snapshot_id, unit.snapshot_id);
    assert_ne!(changed.key.test_id, unit.key.test_id);
    for name in ["target", "Cargo.lock", ".pytest_cache", "__pycache__"] {
        assert!(!repo.join(name).exists());
    }
}

#[test]
fn workspace_separates_packages_with_the_same_target_and_harness_name() {
    let f = Fixture::new(1);
    f.add();
    projects(
        &f,
        &[
            (
                "Cargo.toml",
                "[workspace]\nmembers=['one','two']\nresolver='2'\n",
            ),
            ("one/Cargo.toml", &MANIFEST.replace("mixed", "alpha")),
            ("one/tests/shared.rs", PASS),
            ("two/Cargo.toml", &MANIFEST.replace("mixed", "bravo")),
            ("two/tests/shared.rs", FAIL),
        ],
    );
    let list = cargo_list(&f);
    assert_eq!(list.len(), 2);
    let select = |package, outcome| {
        compare(
            &f,
            &list,
            package,
            &["--test", "shared"],
            "nested::same",
            outcome,
        )
    };
    let a = select("alpha", Outcome::Passed);
    let b = select("bravo", Outcome::Failed);
    assert_ne!(a.key.test_id, b.key.test_id);
}

#[test]
fn broken_build_reports_the_snapshot_before_admission() {
    assert_build_failure("src/lib.rs");
}

#[test]
fn broken_example_fails_during_collection() {
    assert_build_failure("examples/broken.rs");
}

fn assert_build_failure(source: &str) {
    let f = Fixture::new(1);
    f.add();
    projects(
        &f,
        &[
            ("Cargo.toml", MANIFEST),
            ("src/lib.rs", PASS),
            (source, "compile_error!(\"deliberately broken\");"),
        ],
    );
    let output = command(
        &f,
        &f.root.join("repo"),
        env!("CARGO"),
        &["batch", "submit"],
    )
    .args(["--adapter", "cargo", "--all", "--json"])
    .output()
    .unwrap();
    assert!(!output.status.success());
    let error: Value =
        serde_json::from_slice(&output.stdout).unwrap_or_else(|_| panic!("{output:?}"));
    assert_eq!(error["type"], "collection_failed");
    assert_eq!(error["origin"], "cargo");
    let calls = &error["timing"]["native"]["calls"];
    assert_eq!(calls["build"]["measured"], 1, "{error}");
    assert_eq!(calls["discovery"]["measured"], 0);
    assert_eq!(calls["execution"]["measured"], 0);
    assert!(!error["snapshot"].as_str().unwrap().is_empty());
    assert!(
        error["diagnosis"]
            .as_str()
            .unwrap()
            .contains("deliberately broken"),
        "{error}"
    );
    let db = database(&f);
    for table in ["batches", "attempts", "results"] {
        assert_eq!(
            db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r
                .get::<_, usize>(0))
                .unwrap(),
            0
        );
    }
}

#[test]
fn exit_zero_without_a_harness_result_stops_the_batch_without_a_winner() {
    let f = Fixture::new(1);
    f.add();
    projects(
        &f,
        &[
            ("Cargo.toml", MANIFEST),
            (
                "src/lib.rs",
                "#[test] fn unfinished() { std::process::exit(0); }",
            ),
        ],
    );
    let batch = checked(
        command(
            &f,
            &f.root.join("repo"),
            env!("CARGO"),
            &["batch", "submit"],
        )
        .args(["--adapter", "cargo", "--all"])
        .output()
        .unwrap(),
    );
    wait_for_receipt(&f, batch.trim(), 3);
    let db = database(&f);
    let record: (i32, String, String, usize, usize) = db
        .query_row(
            "SELECT t.exit_code,f.retry_block,json_extract(r.delivery,'$.outcome'),
                (SELECT count(*) FROM attempts), (SELECT count(*) FROM winners)
         FROM batch_terminal t JOIN batch_infrastructure_failures f USING(batch_id)
         JOIN results r USING(attempt_id) WHERE t.batch_id=? AND r.durable IS NOT NULL",
            [batch.trim()],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .unwrap();
    assert_eq!(
        record,
        (
            3,
            "cargo_infrastructure_error".into(),
            "infrastructure_error".into(),
            1,
            0
        )
    );
}

#[test]
fn cargo_builds_examples_and_exposes_the_selected_toolchains_formatters() {
    let f = Fixture::new(1);
    f.add();
    projects(
        &f,
        &[
            ("Cargo.toml", MANIFEST),
            ("src/lib.rs", ""),
            (
                "examples/ordinary.rs",
                r#"fn main() { println!("built"); }"#,
            ),
            (
                "tests/consumer.rs",
                include_str!("../fixtures/cargo/consumer.rs"),
            ),
        ],
    );
    // The subsequent exact --test call consumes the normal test build.
    checked(
        Command::new(env!("CARGO"))
            .current_dir(f.root.join("reference"))
            .env("CARGO_TARGET_DIR", f.root.join("reference-target"))
            .args(["test", "--workspace", "--offline", "--no-run"])
            .output()
            .unwrap(),
    );
    let list = cargo_list(&f);
    assert_eq!(list.len(), 1);
    compare(
        &f,
        &list,
        "mixed",
        &["--test", "consumer"],
        "uses_example",
        Outcome::Passed,
    );
    assert!(!f.root.join("repo/target").exists());
    assert!(!f.root.join("repo/Cargo.lock").exists());
}

#[test]
fn a_minimal_toolchain_lists_only_normal_tests_even_with_an_example_harness() {
    use std::path::Path;
    let f = Fixture::new(1);
    f.add();
    projects(
        &f,
        &[
            (
                "Cargo.toml",
                &format!("{MANIFEST}[[example]]\nname='opted'\ntest=true\n"),
            ),
            ("src/lib.rs", PASS),
            (
                "examples/opted.rs",
                "#[test] fn example_only() { panic!() }",
            ),
        ],
    );
    // Supply a minimal toolchain using the same compiler and libraries.
    let cargo = Path::new(env!("CARGO")).canonicalize().unwrap();
    let bin = cargo.parent().unwrap();
    let tools = f.root.join("minimal");
    fs::create_dir_all(tools.join("bin")).unwrap();
    for program in ["rustc", "cargo"] {
        fs::copy(bin.join(program), tools.join("bin").join(program)).unwrap();
    }
    std::os::unix::fs::symlink(bin.parent().unwrap().join("lib"), tools.join("lib")).unwrap();
    let runner_cargo = tools.join("bin/cargo");
    let submit = |action: &[&str]| {
        let mut cmd = command(
            &f,
            &f.root.join("repo"),
            runner_cargo.to_str().unwrap(),
            action,
        );
        cmd.args(["--adapter", "cargo"]);
        cmd
    };
    let list = checked(submit(&["test", "list"]).output().unwrap());
    let selector: Value = serde_json::from_str(&list).unwrap();
    assert_eq!(selector["kind"], serde_json::json!(["lib"]));
    assert_eq!(selector["test"], "nested::same");
    let batch = checked(submit(&["batch", "submit"]).arg("--all").output().unwrap());
    confirmed(&f, &batch, Outcome::Passed);
    for (script, expected) in [
        ("cargo fmt --version", Some("cargo-fmt")),
        ("/toolchain/bin/rustfmt --version", Some("rustfmt")),
        ("otherformatter --version", None),
    ] {
        let test = format!(
            r#"#[test] fn requires_tool() {{
            assert!(std::process::Command::new("sh").args(["-c", "{script}"]).status().unwrap().success());
        }}"#
        );
        fs::write(f.root.join("repo/src/lib.rs"), test).unwrap();
        let batch = checked(submit(&["batch", "submit"]).arg("--all").output().unwrap());
        confirmed(&f, &batch, Outcome::Failed);
        let ledger = checked(
            Command::new(binary())
                .arg("--server")
                .arg(&f.socket)
                .args(["--json", "batch", "attempts", batch.trim()])
                .output()
                .unwrap(),
        );
        let reply: Value = serde_json::from_str(&ledger).unwrap();
        let attempts = reply["attempts"].as_array().unwrap();
        assert_eq!(attempts.len(), 1);
        let text = attempts[0]["diagnosis"].as_str().unwrap();
        if let Some(program) = expected {
            assert!(
                text.starts_with("Test failed · ")
                    && text.contains(&format!("Missing {program}"))
                    && text.contains("selected Rust toolchain"),
                "{text}"
            );
        } else {
            assert_eq!(text, "Test failed");
        }
        assert!(!tools.join("bin/rustfmt").exists() && !tools.join("bin/cargo-fmt").exists());
    }
}

#[test]
fn cargo_formatter_error_in_a_real_build_script_reports_the_selected_toolchain() {
    let f = Fixture::new(1);
    f.add();
    projects(
        &f,
        &[
            ("Cargo.toml", MANIFEST),
            ("src/lib.rs", PASS),
            (
                "build.rs",
                r#"fn main() {
            eprintln!("error: no such command: `fmt`");
            std::process::exit(1);
        }"#,
            ),
        ],
    );
    let output = command(&f, &f.root.join("repo"), env!("CARGO"), &["test", "list"])
        .args(["--adapter", "cargo", "--json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let reply: Value = serde_json::from_slice(&output.stdout).unwrap();
    let diagnosis = reply["diagnosis"].as_str().unwrap();
    assert!(
        diagnosis.contains("Missing cargo-fmt")
            && diagnosis.contains("rustfmt component in the selected Rust toolchain"),
        "{reply}"
    );
}

fn cargo_batch_timing(f: &Fixture, id: &str) -> Value {
    let v: Value = serde_json::from_str(&crate::planning::cli(
        f,
        &["--json", "batch", "show", id.trim()],
    ))
    .unwrap();
    v["timing"].clone()
}

#[test]
fn cargo_native_calls_keep_workspace_compilation_out_of_measured_test_time() {
    let f = Fixture::new(1);
    f.add();
    projects(
        &f,
        &[
            ("Cargo.toml", MANIFEST),
            (
                "src/lib.rs",
                r#"
#[test] fn alpha(){assert_eq!(3+4,7);}
#[test] fn beta(){assert!(std::path::Path::new("Cargo.toml").exists());}
#[test] #[ignore] fn ignored(){panic!("not selected");}
"#,
            ),
        ],
    );
    let id = checked(
        command(
            &f,
            &f.root.join("repo"),
            env!("CARGO"),
            &["batch", "submit"],
        )
        .args(["--adapter", "cargo", "--all"])
        .output()
        .unwrap(),
    );
    wait_for_receipt(&f, id.trim(), 0);
    let timing = cargo_batch_timing(&f, &id);
    let discovery = &timing["discovery"]["native"];
    assert_eq!(discovery["runner"], "fixture", "{timing}");
    assert_eq!(discovery["calls"]["build"]["measured"], 1);
    assert_eq!(discovery["calls"]["discovery"]["measured"], 2);
    let runner = &timing["native_runners"]["fixture"];
    assert_eq!(runner["confirmed"], 2);
    assert_eq!(runner["missing_reports"], 0);
    assert_eq!(runner["calls"]["configure"]["measured"], 0);
    // One workspace build, full list and ignored list per invocation.
    for (phase, count) in [("build", 3), ("discovery", 6), ("execution", 2)] {
        let total = &runner["calls"][phase];
        assert_eq!(total["measured"], count, "{timing}");
        assert_eq!(total["unknown"], 0);
        assert!(total["total_ns"].as_u64().unwrap() > 0);
    }
    assert!(runner["last_result_ns"].as_u64().unwrap() > 0);
    assert_eq!(runner["calls"]["execution"], timing["execution"]);
    let matched:u64=database(&f).query_row(
       "SELECT count(*) FROM learning_latest s JOIN learning_context c ON c.rowid=s.grant_seq
        JOIN results r ON r.attempt_id=c.attempt JOIN timing_values t USING(attempt_id)
        WHERE s.duration_ns=t.value AND t.value=json_extract(r.delivery,'$.adapter_report.nanos')
          AND t.value=json_extract(r.delivery,'$.adapter_report.invocation_timing.native.calls.execution.total_ns')",
       [],|r|r.get(0)).unwrap();
    assert_eq!(matched, 2, "{timing}");
    eprintln!("CARGO calls={runner}");
}

#[test]
fn parallel_cargo_builds_keep_private_inputs_that_a_reused_executable_would_lose() {
    use std::{io::Write, net::TcpListener, process::Stdio};
    let barrier = TcpListener::bind("127.0.0.1:0").unwrap();
    barrier.set_nonblocking(true).unwrap();
    let f = Fixture::new(1);
    let other = Fixture::new(1);
    f.add();
    crate::learning::attach(&f, &other, "second");

    // The test consumes an input produced by build.rs outside the target tree.
    // The workspace, compiler, profile and exact selector alone cannot prove
    // that a previously built executable still has all its inputs.
    let source = r#"
#[cfg(test)]
fn consume(){
 use std::io::{Read,Write};
 let mut s=std::net::TcpStream::connect("ADDRESS").unwrap();
 s.set_read_timeout(Some(std::time::Duration::from_secs(45))).unwrap();
 s.write_all(b"X").unwrap();
 s.read_exact(&mut [0]).unwrap();
 std::fs::remove_file(std::env::temp_dir().join("prepared-input")).expect("missing build input");
}
#[test] fn alpha(){consume();}
#[test] fn beta(){consume();}
"#
    .replace("ADDRESS", &barrier.local_addr().unwrap().to_string());
    projects(
        &f,
        &[
            ("Cargo.toml", MANIFEST),
            (
                "build.rs",
                r#"fn main(){std::fs::write(std::env::temp_dir().join("prepared-input"),"ready").unwrap();}"#,
            ),
            ("src/lib.rs", &source),
        ],
    );
    let id = checked(
        command(
            &f,
            &f.root.join("repo"),
            env!("CARGO"),
            &["batch", "submit"],
        )
        .args(["--adapter", "cargo", "--all"])
        .output()
        .unwrap(),
    );
    // Both harnesses reach the same boundary before either consumes its file.
    let mut first = crate::planning::step(&barrier, b'X');
    let mut second = crate::planning::step(&barrier, b'X');
    for caller in [&mut first, &mut second] {
        caller.write_all(b"G").unwrap();
    }
    wait_for_receipt(&f, id.trim(), 0);
    let measured = cargo_batch_timing(&f, &id);
    let discovery = measured["discovery"]["native"]["runner"].as_str().unwrap();
    assert!(matches!(discovery, "fixture" | "second"));
    for name in ["fixture", "second"] {
        let r = &measured["native_runners"][name];
        assert_eq!(r["confirmed"], 1, "{measured}");
        assert_eq!(
            r["calls"]["build"]["measured"],
            1 + u64::from(name == discovery)
        );
        assert_eq!(r["calls"]["execution"]["measured"], 1);
        assert!(r["last_result_ns"].as_u64().unwrap() > 0);
        assert_eq!(r["missing_reports"], 0);
    }
    assert_eq!(measured["learning"]["new_pairs"], 2);
    f.stop_controller();
    f.start_controller();
    assert_eq!(cargo_batch_timing(&f, &id), measured);
    eprintln!("CARGO_PARALLEL calls={}", measured["native_runners"]);

    let reference = f.root.join("reference");
    let private = f.root.join("reference-tmp");
    fs::create_dir(&private).unwrap();
    let output = checked(
        Command::new(env!("CARGO"))
            .current_dir(&reference)
            .env("TMPDIR", &private)
            .env("CARGO_TARGET_DIR", f.root.join("reference-target"))
            .env_remove("RUSTFLAGS")
            .env_remove("CARGO_ENCODED_RUSTFLAGS")
            .args([
                "test",
                "--workspace",
                "--no-run",
                "--offline",
                "--profile",
                "test",
                "--message-format=json",
            ])
            .output()
            .unwrap(),
    );
    let binaries = output
        .lines()
        .filter_map(|line| {
            let message = serde_json::from_str::<Value>(line).ok()?;
            message["executable"].as_str().map(str::to_owned)
        })
        .collect::<Vec<_>>();
    assert_eq!(binaries.len(), 1);
    let run = |case: &str| {
        let process = Command::new(&binaries[0])
            .current_dir(&reference)
            .env("TMPDIR", &private)
            .args(["--exact", case])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        crate::planning::step(&barrier, b'X')
            .write_all(b"G")
            .unwrap();
        let output = process.wait_with_output().unwrap();
        let report = String::from_utf8(output.stdout).unwrap();
        assert!(
            report.contains("running 1 test") && report.contains(&format!("test {case} ... ")),
            "{report}"
        );
        (output.status.code(), report)
    };
    assert_eq!(run("alpha").0, Some(0));
    let (exit, report) = run("beta");
    assert_eq!(exit, Some(101), "{report}");
    assert!(report.contains("missing build input"), "{report}");
}
