use crate::{
    Fixture, binary,
    collection::{checked, command, database},
};
use shardpacer::domain::digest;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn submit(f: &Fixture, repo: &Path, python: &str, selector: &str) -> String {
    let id = checked(
        command(f, repo, python, &["batch", "submit"])
            .args(["--test", selector])
            .output()
            .unwrap(),
    )
    .trim()
    .to_owned();
    let wait = Command::new(binary())
        .arg("--server")
        .arg(&f.socket)
        .args(["batch", "wait", &id])
        .output()
        .unwrap();
    assert!(
        matches!(wait.status.code(), Some(0 | 1)),
        "{}",
        String::from_utf8_lossy(&wait.stderr)
    );
    database(f)
        .query_row(
            "SELECT r.delivery FROM attempts a JOIN results r USING(attempt_id) WHERE a.batch_id=?",
            [&id],
            |row| row.get(0),
        )
        .unwrap()
}

fn inventory(f: &Fixture) -> BTreeMap<PathBuf, Vec<u8>> {
    let dir = f
        .registration
        .state
        .as_ref()
        .unwrap()
        .join("code-cache/snapshots");
    let mut files = BTreeMap::new();
    for snapshot in fs::read_dir(dir).unwrap() {
        let cache = snapshot.unwrap().path().join("bytecode");
        if !cache.is_dir() {
            continue;
        }
        for e in fs::read_dir(cache).unwrap() {
            let profile = e.unwrap().path();
            if !profile.is_dir() {
                continue;
            }
            for member in fs::read_dir(profile).unwrap() {
                let p = member.unwrap().path();
                if p.extension().is_some_and(|x| x == "pyc") {
                    files.insert(p.clone(), fs::read(p).unwrap());
                }
            }
        }
    }
    files
}

#[test]
fn write_policy_damage_and_same_timestamp_revision_apply_to_real_imports() {
    let f = Fixture::new(1);
    f.add();
    let python =
        std::env::var("SHARDPACER_TEST_PYTEST").unwrap_or_else(|_| "/usr/bin/python3".into());
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    let regular = repo.join("regular.py");
    fs::write(&regular, "value = 'first'\n").unwrap();
    let mtime = fs::metadata(&regular).unwrap().modified().unwrap();
    fs::write(repo.join("absent.py"), "value = 'other'\n").unwrap();
    fs::write(repo.join("test_policy.py"), r#"import sys
def probe(module):
    events = []
    def trace(event, args):
        if event == 'compile' and str(args[1]).endswith('/' + module + '.py'): events.append('source')
        if event == 'marshal.loads' and any(v in args[0] for v in (b'first', b'later', b'other')): events.append('bytecode')
    sys.addaudithook(trace)
    loaded = __import__(module)
    print('result_' + loaded.value + '_' + '_'.join(events))
def test_writable():
    probe('regular')
def test_readonly():
    sys.dont_write_bytecode = True
    probe('regular')
    probe('absent')
"#).unwrap();
    let run = |id: &str| submit(&f, &repo, &python, &format!("test_policy.py::{id}"));
    assert!(run("test_writable").contains("result_first_source"));
    let cached = inventory(&f);
    let name = format!("{}.pyc", digest(b"regular.py"));
    let (path, valid) = cached
        .iter()
        .find(|(p, _)| p.file_name().unwrap() == name.as_str())
        .unwrap();
    let gated = run("test_readonly");
    assert!(
        gated.contains("result_first_bytecode") && gated.contains("result_other_source"),
        "{gated}"
    );
    assert_eq!(inventory(&f), cached);
    fs::write(path, b"short").unwrap();
    let damaged = inventory(&f);
    assert!(run("test_readonly").contains("result_first_source"));
    assert_eq!(inventory(&f), damaged);
    assert!(run("test_writable").contains("result_first_source"));
    assert_eq!(fs::read(path).unwrap(), *valid);
    assert!(run("test_writable").contains("result_first_bytecode"));
    fs::write(&regular, "value = 'later'\n").unwrap();
    fs::File::open(&regular)
        .unwrap()
        .set_times(fs::FileTimes::new().set_modified(mtime))
        .unwrap();
    assert!(run("test_writable").contains("result_later_source"));
    assert!(run("test_writable").contains("result_later_bytecode"));
}

#[test]
fn rewritten_assertions_match_direct_pytest_with_a_real_hit_and_a_plugin() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("plain");
    fs::create_dir(&repo).unwrap();
    let python =
        std::env::var("SHARDPACER_TEST_PYTEST").unwrap_or_else(|_| "/usr/bin/python3".into());
    fs::write(
        repo.join("fixture_plugin.py"),
        "import pytest\n@pytest.fixture\ndef operand(): return 6\n",
    )
    .unwrap();
    fs::write(
        repo.join("conftest.py"),
        r#"import builtins, sys
pytest_plugins = ['fixture_plugin']
builtins.cache_events = []
def observe(event, args):
    if event == 'marshal.loads' and b'snapshot-rewrite-354' in args[0]:
        builtins.cache_events.append('loaded')
sys.addaudithook(observe)
"#,
    )
    .unwrap();
    fs::write(
        repo.join("test_assertion.py"),
        r#"import builtins
def test_fail(operand):
    print('snapshot-rewrite-354', 'actual_cache_' + str('loaded' in builtins.cache_events))
    assert operand == 9
"#,
    )
    .unwrap();
    fs::write(
        repo.join("pytest.ini"),
        "[pytest]\nenable_assertion_pass_hook=true\n",
    )
    .unwrap();
    let direct = Command::new(&python)
        .args(["-m", "pytest", "-q", "-p", "no:cacheprovider"])
        .current_dir(&repo)
        .output()
        .unwrap();
    assert_eq!(direct.status.code(), Some(1));
    let output = String::from_utf8_lossy(&direct.stdout);
    assert!(
        output.contains("assert 6 == 9") && output.contains("test_assertion.py::test_fail"),
        "{output}"
    );
    // Repository pycs from the direct run are excluded by the snapshot manifest.
    let run = || submit(&f, &repo, &python, "test_assertion.py::test_fail");
    run();
    let warm = run();
    assert!(
        warm.contains("actual_cache_True")
            && warm.contains("assert 6 == 9")
            && warm.contains("test_assertion.py::test_fail"),
        "{warm}"
    );
    fs::write(
        repo.join("pytest.ini"),
        "[pytest]\naddopts=--assert=plain\n",
    )
    .unwrap();
    let direct = Command::new(&python)
        .args(["-m", "pytest", "-q"])
        .current_dir(&repo)
        .output()
        .unwrap();
    assert_eq!(direct.status.code(), Some(1));
    assert!(!String::from_utf8_lossy(&direct.stdout).contains("assert 6 == 9"));
    let plain = run();
    assert!(
        !plain.contains("assert 6 == 9") && plain.contains("AssertionError"),
        "{plain}"
    );
}
