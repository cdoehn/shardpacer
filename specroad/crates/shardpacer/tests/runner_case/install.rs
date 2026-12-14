//! Exercise the installed layout with only system tools and an ordinary repository in view.
use super::{Fixture, binary, collection::checked};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const PREFIX: &str = "SHARDPACER_TEST_INSTALL_PREFIX";
const CASE: &str =
    "runner_case::install::installed_shardpacer_tests_an_unmodified_repo_without_specroad";

#[test]
fn installed_shardpacer_tests_an_unmodified_repo_without_specroad() {
    if let Some(prefix) = std::env::var_os(PREFIX) {
        exercise_installation(&PathBuf::from(prefix).join("bin/shardpacer"));
        return;
    }
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap()).join(".local/state"));
    fs::create_dir_all(&state).unwrap();
    let scratch = tempfile::tempdir_in(state).unwrap();
    let prefix = scratch.path().join("install");
    for dir in ["bin", "lib/shardpacer"] {
        fs::create_dir_all(prefix.join(dir)).unwrap();
    }
    fs::copy(binary(), prefix.join("bin/shardpacer")).unwrap();
    let hook = if std::env::var_os("SHARDPACER_TEST_BINARY").is_some() {
        Path::new(binary())
            .parent()
            .unwrap()
            .join("../lib/shardpacer/_shardpacer_pytest.so")
    } else {
        shardpacer::pytest::plugin_path().unwrap()
    };
    fs::copy(hook, prefix.join("lib/shardpacer/_shardpacer_pytest.so")).unwrap();

    // Trace the installed controller, its SSH runner and the real pytest invocation.
    let probe = scratch.path().join("probe");
    // Keep using this running test binary even if Cargo replaces its pathname.
    fs::copy("/proc/self/exe", &probe).unwrap();
    let trace = scratch.path().join("files.trace");
    let mut guest = Command::new("/usr/bin/strace");
    guest
        .args(["-f", "-qq", "-yy", "-s", "4096", "-e", "trace=%file", "-o"])
        .arg(&trace);
    let tools = scratch.path().join("tools");
    fs::create_dir(&tools).unwrap();
    for tool in [
        "bwrap",
        "git",
        "id",
        "sh",
        "ssh",
        "ssh-add",
        "ssh-agent",
        "ssh-keygen",
    ] {
        std::os::unix::fs::symlink(Path::new("/usr/bin").join(tool), tools.join(tool)).unwrap();
    }
    let output = checked(
        guest
            .arg("--")
            .arg(probe)
            .args(["--exact", CASE, "--nocapture"])
            .env_clear()
            .env("PATH", tools)
            .env("HOME", scratch.path())
            .env("XDG_STATE_HOME", scratch.path())
            .env("LANG", "C.UTF-8")
            .env(PREFIX, &prefix)
            .current_dir(scratch.path())
            .output()
            .unwrap(),
    );
    assert!(
        output.contains("test result: ok. 1 passed; 0 failed;"),
        "{output}"
    );
    let paths = fs::read_to_string(trace).unwrap();
    let checkout = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .unwrap();
    for forbidden in [checkout, Path::new(binary()).parent().unwrap()] {
        assert!(
            !paths.contains(forbidden.to_str().unwrap()),
            "accessed build tree {forbidden:?}"
        );
    }
    assert!(paths.contains(prefix.join("bin/shardpacer").to_str().unwrap()));
    assert!(paths.contains("/lib/shardpacer/_shardpacer_pytest.so"));
    assert!(
        !paths.lines().any(|line| line.contains("execve(")
            && line.contains("/specroad\",")
            && line.trim_end().ends_with("= 0")),
        "SpecRoad was invoked during the installed run"
    );
}

fn exercise_installation(program: &Path) {
    assert!(Command::new("specroad").arg("--version").output().is_err());
    let f = Fixture::with_binary(1, program.to_str().unwrap());
    f.add();
    let repo = f.root.join("foreign-project");
    fs::create_dir(&repo).unwrap();
    let source = b"def test_answer():\n    assert 6 * 7 == 42\n";
    fs::write(repo.join("test_example.py"), source).unwrap();
    let git = |args: &[&str]| {
        checked(
            Command::new("git")
                .current_dir(&repo)
                .args(args)
                .output()
                .unwrap(),
        )
    };
    git(&["init", "--quiet"]);
    git(&["add", "test_example.py"]);
    git(&[
        "-c",
        "user.name=test",
        "-c",
        "user.email=test@example.invalid",
        "-c",
        "commit.gpgsign=false",
        "commit",
        "--quiet",
        "-m",
        "fixture",
    ]);
    let revision = git(&["rev-parse", "HEAD"]);
    let cli = |args: &[&str]| {
        Command::new(program)
            .arg("--server")
            .arg(&f.socket)
            .args(args)
            .current_dir(&f.root)
            .output()
            .unwrap()
    };
    let id = checked(cli(&[
        "batch",
        "submit",
        "--repo",
        repo.to_str().unwrap(),
        "--snapshot",
        revision.trim(),
        "--env",
        "/usr/bin/python3",
        "--all",
    ]))
    .trim()
    .to_owned();
    super::collection::await_value(&f, "SELECT count(*) FROM batch_terminal", 1);
    checked(cli(&["batch", "wait", &id]));
    let tests: serde_json::Value =
        serde_json::from_str(&checked(cli(&["--json", "batch", "tests", &id]))).unwrap();
    let rows = tests["tests"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["selector"], "test_example.py::test_answer");
    assert_eq!(rows[0]["status"], "passed");
    assert!(
        git(&[
            "status",
            "--porcelain",
            "--ignored",
            "--untracked-files=all"
        ])
        .is_empty()
    );
    assert_eq!(fs::read_dir(&repo).unwrap().count(), 2);
    assert_eq!(fs::read(repo.join("test_example.py")).unwrap(), source);
}
