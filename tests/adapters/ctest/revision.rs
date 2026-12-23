use super::*;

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

fn git(repo: &Path, args: &[&str]) -> String {
    checked(
        Command::new("git")
            .arg("-C")
            .arg(repo)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .args([
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=fixture@example.invalid",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .output()
            .unwrap(),
    )
    .trim()
    .to_owned()
}

fn setup(f: &Fixture, format: &str) -> PathBuf {
    let repo = project(f, PROJECT);
    fs::write(
        repo.join("check.sh"),
        r#"set -eu
test "$(git rev-parse HEAD)" = "$1"
test "$(git rev-parse --short HEAD)" = "$2"
test "$(git rev-parse --short=12 HEAD)" = "$(printf '%s' "$1" | cut -c1-12)"
test -z "$(git remote)" && test -z "$(git for-each-ref)"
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
