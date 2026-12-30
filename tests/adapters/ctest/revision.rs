use super::*;
use crate::collection::repository_git as git;

const PROJECT: &str = r#"cmake_minimum_required(VERSION 3.21)
project(revision LANGUAGES NONE)
enable_testing()
if(EXISTS "/work/.git/HEAD")
  execute_process(COMMAND git rev-parse HEAD OUTPUT_VARIABLE head OUTPUT_STRIP_TRAILING_WHITESPACE COMMAND_ERROR_IS_FATAL ANY)
  execute_process(COMMAND git rev-parse --short HEAD OUTPUT_VARIABLE short OUTPUT_STRIP_TRAILING_WHITESPACE COMMAND_ERROR_IS_FATAL ANY)
  add_test(NAME "seen-${head}-${short}" COMMAND /bin/sh check.sh "${head}" "${short}" WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}")
else()
  add_test(NAME plain COMMAND /bin/sh -c "test ! -e /work/.git")
endif()
"#;

fn setup(f: &Fixture, format: &str) -> PathBuf {
    let repo = project(f, PROJECT);
    fs::write(
        repo.join("check.sh"),
        r#"set -eu
test "$(git rev-parse HEAD)" = "$1"
test "$(git rev-parse --short HEAD)" = "$2"
test "$(git rev-parse --short=12 HEAD)" = "$(printf '%s' "$1" | cut -c1-12)"
test -z "$(git remote)" && test -z "$(git for-each-ref)"
if git config --get test.secret >/dev/null; then exit 4;fi
test ! -e .git/hooks
test -z "$(find .git/objects -type f -print -quit)"
if touch .git/write 2>/dev/null; then exit 1;fi
if git config --local test.key value 2>/dev/null; then exit 2;fi
if git cat-file -e HEAD 2>/dev/null; then exit 3;fi
touch work-is-writable
"#,
    )
    .unwrap();
    git(
        &repo,
        &[
            "init",
            "-q",
            "-b",
            "main",
            &format!("--object-format={format}"),
        ],
    );
    git(&repo, &["add", "CMakeLists.txt", "check.sh"]);
    git(&repo, &["commit", "-qm", "sample"]);
    git(&repo, &["branch", "private"]);
    git(
        &repo,
        &["remote", "add", "private", "https://example.invalid/never"],
    );
    git(&repo, &["config", "test.secret", "private"]);
    fs::write(repo.join(".git/hooks/post-checkout"), "#!/bin/sh\nexit 1\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(
        repo.join(".git/hooks/post-checkout"),
        fs::Permissions::from_mode(0o700),
    )
    .unwrap();
    repo
}

fn cli(f: &Fixture, repo: &Path, snapshot: &str, options: &[&str]) -> Command {
    let mut cmd = Command::new(binary());
    cmd.arg("--server")
        .arg(&f.socket)
        .args(options)
        .arg("--repo")
        .arg(repo)
        .args([
            "--snapshot",
            snapshot,
            "--env",
            "native",
            "--adapter",
            "ctest",
        ]);
    cmd
}

fn name(repo: &Path) -> String {
    format!(
        "seen-{}-{}",
        git(repo, &["rev-parse", "HEAD"]),
        git(repo, &["rev-parse", "--short", "HEAD"])
    )
}

#[test]
fn isolated_build_sees_only_the_pinned_head_when_requested() {
    let f = Fixture::new(1);
    let repo = setup(&f, "sha1");
    let keyed = name(&repo);
    for (enabled, expected) in [(false, "plain"), (true, keyed.as_str()), (false, "plain")] {
        let mut cmd = cli(&f, &repo, "HEAD", &["batch", "submit", "--all"]);
        if enabled {
            cmd.arg("--git-revision");
        }
        let batch = checked(cmd.output().unwrap());
        let results = reports(&f, &batch, 0);
        assert_eq!(results.len(), 1);
        assert_eq!(results[expected].1.outcome, Outcome::Passed);
        assert_eq!(git(&repo, &["config", "test.secret"]), "private");
        assert!(!repo.join("work-is-writable").exists());
    }
}

#[test]
fn sha256_follows_verified_commits_and_request_keys_include_the_view() {
    let f = Fixture::new(1);
    let repo = setup(&f, "sha256");
    let list = |snapshot: &str| {
        checked(
            cli(&f, &repo, snapshot, &["test", "list", "--git-revision"])
                .output()
                .unwrap(),
        )
    };
    let first = git(&repo, &["rev-parse", "HEAD"]);
    assert_eq!(first.len(), 64);
    let before = name(&repo);
    assert_eq!(list("HEAD").trim(), before);
    fs::write(repo.join("value"), "different").unwrap();
    git(&repo, &["add", "value"]);
    git(&repo, &["commit", "-qm", "second"]);
    let after = name(&repo);
    assert_ne!(before, after);
    assert_eq!(list("HEAD").trim(), after);
    let submit = |snapshot: &str| {
        cli(
            &f,
            &repo,
            snapshot,
            &["batch", "submit", "--all", "--git-revision"],
        )
    };
    let batch = checked(submit("HEAD").output().unwrap());
    assert_eq!(reports(&f, &batch, 0)[&after].1.outcome, Outcome::Passed);
    let retry = || {
        submit(&first)
            .args(["--request-id", "pinned"])
            .output()
            .unwrap()
    };
    let pinned = checked(retry());
    let other_mode = submit(&first)
        .args(["--request-id", "pinned", "--git-commit-object"])
        .output()
        .unwrap();
    assert!(
        !other_mode.status.success()
            && String::from_utf8_lossy(&other_mode.stderr)
                .contains("different original submission"),
        "{other_mode:?}"
    );
    assert_eq!(reports(&f, &pinned, 0)[&before].1.outcome, Outcome::Passed);
    assert_eq!(checked(retry()), pinned);
    let changed = cli(
        &f,
        &repo,
        &first,
        &["batch", "submit", "--all", "--request-id", "pinned"],
    )
    .output()
    .unwrap();
    assert!(
        !changed.status.success()
            && String::from_utf8_lossy(&changed.stderr).contains("different original submission"),
        "{changed:?}"
    );
}

#[test]
fn unpinned_sources_cannot_request_a_revision() {
    let f = Fixture::new(1);
    let repo = setup(&f, "sha1");
    let plain = f.root.join("plain-source");
    fs::create_dir(&plain).unwrap();
    fs::write(plain.join("CMakeLists.txt"), PROJECT).unwrap();
    for (path, snapshot) in [(&repo, "WORKTREE"), (&plain, "HEAD")] {
        for args in [&["batch", "submit", "--all"][..], &["test", "list"]] {
            let out = cli(&f, path, snapshot, args)
                .arg("--git-revision")
                .output()
                .unwrap();
            assert!(
                !out.status.success()
                    && String::from_utf8_lossy(&out.stderr).contains("needs a pinned Git commit"),
                "{out:?}"
            );
        }
    }
    assert_eq!(
        database(&f)
            .query_row("SELECT count(*) FROM batches", [], |row| row
                .get::<_, usize>(0))
            .unwrap(),
        0
    );
}

// AK-184. The configuring process and the selected CTest case both read
// the commit. The tree and parents must remain unavailable as Git objects.
fn object_project(f: &Fixture, format: &str) -> PathBuf {
    let repo = setup(f, format);
    fs::write(repo.join("CMakeLists.txt"),r#"cmake_minimum_required(VERSION 3.21)
project(object LANGUAGES NONE)
enable_testing()
execute_process(COMMAND git rev-parse HEAD OUTPUT_VARIABLE head OUTPUT_STRIP_TRAILING_WHITESPACE COMMAND_ERROR_IS_FATAL ANY)
execute_process(COMMAND git log -1 --format=%s HEAD OUTPUT_VARIABLE subject OUTPUT_STRIP_TRAILING_WHITESPACE COMMAND_ERROR_IS_FATAL ANY)
execute_process(COMMAND git branch --show-current OUTPUT_VARIABLE branch OUTPUT_STRIP_TRAILING_WHITESPACE COMMAND_ERROR_IS_FATAL ANY)
add_test(NAME "seen-${head}-${subject}-${branch}" COMMAND /bin/sh check.sh "${head}" "${subject}" "${branch}" WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}")
"#).unwrap();
    fs::write(
        repo.join("check.sh"),
        r#"set -eu
test "$(git rev-parse HEAD)" = "$1"
test "$(git log -1 --format=%s)" = "$2"
test "$(git branch --show-current)" = "${3-}"
test "$(git cat-file -t HEAD)" = commit
test "$(git rev-list --count HEAD)" = 1
test -z "$(git remote)"
test ! -e .git/hooks
test ! -e .git/index
test ! -e .git/logs
test -z "$(git config --get test.secret || true)"
test "$(find .git/objects -type f | wc -l)" -eq 1
if git cat-file -e 'HEAD^{tree}' 2>/dev/null; then exit 17; fi
if git cat-file -e 'HEAD^' 2>/dev/null; then exit 18; fi
if touch .git/write 2>/dev/null; then exit 19; fi
if git config --local test.key value 2>/dev/null; then exit 20; fi
"#,
    )
    .unwrap();
    git(&repo, &["add", "CMakeLists.txt", "check.sh"]);
    git(&repo, &["commit", "-qm", "pinned"]);
    repo
}

const WITH_OBJECT: [&str; 2] = ["--git-revision", "--git-commit-object"];

#[test]
fn git_object_view_is_read_only_and_shared_by_discovery_and_ctest() {
    let f = Fixture::new(1);
    let repo = object_project(&f, "sha1");
    let id = git(&repo, &["rev-parse", "HEAD"]);
    let expected = format!("seen-{id}-pinned-main");
    let list = checked(
        cli(&f, &repo, &id, &["test", "list"])
            .args(WITH_OBJECT)
            .output()
            .unwrap(),
    );
    assert_eq!(list.trim(), expected);
    let batch = checked(
        cli(&f, &repo, &id, &["batch", "submit", "--all"])
            .args(WITH_OBJECT)
            .output()
            .unwrap(),
    );
    let result = reports(&f, &batch, 0);
    assert_eq!(result[&expected].1.outcome, Outcome::Passed);
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), id);
    assert_eq!(git(&repo, &["config", "--get", "test.secret"]), "private");
}

#[test]
fn git_object_view_uses_only_an_unambiguous_local_branch_for_sha256() {
    let f = Fixture::new(1);
    let repo = object_project(&f, "sha256");
    let id = git(&repo, &["rev-parse", "HEAD"]);
    assert_eq!(id.len(), 64);
    let run = |branch: &str| {
        let expected = format!("seen-{id}-pinned-{branch}");
        let batch = checked(
            cli(&f, &repo, &id, &["batch", "submit", "--all"])
                .args(WITH_OBJECT)
                .output()
                .unwrap(),
        );
        let results = reports(&f, &batch, 0);
        assert_eq!(results.len(), 1);
        assert_eq!(results[&expected].1.outcome, Outcome::Passed);
        database(&f)
            .query_row(
                "SELECT snapshot FROM batches WHERE batch_id=?",
                [batch.trim()],
                |r| r.get::<_, String>(0),
            )
            .unwrap()
    };
    git(&repo, &["update-ref", "refs/remotes/origin/alibi", &id]);
    git(&repo, &["tag", "suggested", &id]);
    let first = run("main");
    git(&repo, &["branch", "second", &id]);
    let ambiguous = run("");
    assert_ne!(first, ambiguous);
    git(&repo, &["branch", "-D", "second"]);
    assert_eq!(run("main"), first);
    git(&repo, &["branch", "-m", "topic/here"]);
    let renamed = run("topic/here");
    assert_ne!(renamed, first);
    assert_ne!(renamed, ambiguous);
    // Detach HEAD without a checkout. The fixture contains a private hook.
    git(&repo, &["update-ref", "--no-deref", "HEAD", &id]);
    git(&repo, &["branch", "-D", "topic/here"]);
    assert_eq!(run(""), ambiguous);
}

#[test]
fn git_object_view_requires_explicit_pinned_opt_in_for_both_calls() {
    let f = Fixture::new(1);
    let repo = object_project(&f, "sha1");
    let plain = f.root.join("plain-source");
    fs::create_dir(&plain).unwrap();
    fs::write(plain.join("CMakeLists.txt"), PROJECT).unwrap();
    for args in [&["batch", "submit", "--all"][..], &["test", "list"]] {
        let missing = cli(&f, &repo, "HEAD", args)
            .arg("--git-commit-object")
            .output()
            .unwrap();
        assert!(
            !missing.status.success()
                && String::from_utf8_lossy(&missing.stderr).contains("--git-revision"),
            "{missing:?}"
        );
        for (dir, rev) in [(&repo, "WORKTREE"), (&plain, "HEAD")] {
            let out = cli(&f, dir, rev, args).args(WITH_OBJECT).output().unwrap();
            assert!(
                !out.status.success()
                    && String::from_utf8_lossy(&out.stderr).contains("needs a pinned Git commit"),
                "{out:?}"
            );
        }
    }
    assert_eq!(
        database(&f)
            .query_row("SELECT count(*) FROM batches", [], |row| row
                .get::<_, usize>(0))
            .unwrap(),
        0
    );
}

// AK-186. Resolve the saved runner settings against the new commit.
// Use CTest so that both levels of the Git view are required for success.
#[test]
fn saved_profile_reuses_ctest_tools_and_git_mode_across_commits() {
    let f = Fixture::new(1);
    let repo = object_project(&f, "sha1");
    let submit = checked(
        cli(&f, &repo, "HEAD", &["batch", "submit", "--all"])
            .args(WITH_OBJECT)
            .output()
            .unwrap(),
    );
    assert_eq!(reports(&f, &submit, 0).len(), 1);
    let client = |args: &[&str]| {
        let mut c = Command::new(binary());
        c.arg("--server").arg(&f.socket).args(args);
        c
    };
    let saved = checked(
        client(&[
            "--json",
            "batch",
            "save-profile",
            submit.trim(),
            "native-tools",
        ])
        .output()
        .unwrap(),
    );
    let saved: serde_json::Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(saved["profile"]["adapter"], "ctest");
    assert_eq!(saved["profile"]["environment"], "native");
    assert_eq!(saved["profile"]["git_revision"], true);
    assert_eq!(saved["profile"]["git_commit_object"], true);
    git(&repo, &["commit", "--allow-empty", "-qm", "next"]);
    let expected = format!("seen-{}-next-main", git(&repo, &["rev-parse", "HEAD"]));
    let via_profile = |args: &[&str], revision: &str| {
        client(args)
            .arg("--repo")
            .arg(&repo)
            .args(["--snapshot", revision, "--profile", "native-tools"])
            .output()
            .unwrap()
    };
    let list = via_profile(&["test", "list"], "HEAD");
    assert!(String::from_utf8_lossy(&list.stderr).contains("native-tools"));
    assert_eq!(checked(list).trim(), expected);
    let batch = checked(via_profile(
        &["batch", "submit", "--test", &expected],
        "HEAD",
    ));
    assert_eq!(reports(&f, &batch, 0)[&expected].1.outcome, Outcome::Passed);
    let rejected = via_profile(&["test", "list"], "WORKTREE");
    assert!(
        !rejected.status.success()
            && String::from_utf8_lossy(&rejected.stderr).contains("pinned Git commit"),
        "{rejected:?}"
    );
    assert!(git(&repo, &["status", "--porcelain"]).is_empty());
}

// AK-197. A diagnostic must never turn an opt-in into a saved permission.
#[test]
fn git_build_input_advice_does_not_change_the_next_discovery() {
    let f = Fixture::new(1);
    let repo = object_project(&f, "sha1");
    let id = git(&repo, &["rev-parse", "HEAD"]);
    let list = |opts: &[&str]| {
        cli(&f, &repo, &id, &["test", "list"])
            .args(opts)
            .output()
            .unwrap()
    };
    let failed = |opts: &[&str], needs_object: bool| {
        let out = list(opts);
        assert_eq!(out.status.code(), Some(2), "{out:?}");
        let msg = String::from_utf8_lossy(&out.stderr);
        assert!(msg.contains("--git-revision"), "{msg}");
        assert_eq!(msg.contains("--git-commit-object"), needs_object, "{msg}");
        assert!(!msg.contains("example.invalid"), "{msg}");
    };
    failed(&[], false);
    failed(&["--git-revision"], true);
    assert_eq!(
        checked(list(&WITH_OBJECT)).trim(),
        format!("seen-{id}-pinned-main")
    );
    failed(&[], false);
    assert_eq!(git(&repo, &["config", "test.secret"]), "private");
    assert!(git(&repo, &["status", "--porcelain"]).is_empty());
}
