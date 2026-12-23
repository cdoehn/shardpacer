//! Verify native pytest behavior on an unchanged, unconfigured repository.
use super::*;
use std::collections::BTreeMap;

fn query(f: &Fixture, id: &str, which: &str) -> BTreeMap<String, Value> {
    let out = checked(
        Command::new(binary())
            .arg("--server")
            .arg(&f.socket)
            .args(["--json", "batch", which, id])
            .output()
            .unwrap(),
    );
    serde_json::from_str::<Value>(&out).unwrap()[which]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["selector"].as_str().unwrap().to_owned(), r.clone()))
        .collect()
}

#[test]
fn shard_uses_the_collected_configuration_instead_of_the_closest_ini() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("workspace");
    fs::create_dir_all(repo.join("nested")).unwrap();
    fs::write(
        repo.join("pytest.ini"),
        "[pytest]\naddopts=--maxfail=4 --strict-markers\nmarkers=regular: registered at the root\n",
    )
    .unwrap();
    fs::write(
        repo.join("nested/pytest.ini"),
        "[pytest]\naddopts=--maxfail=1 --strict-markers\n",
    )
    .unwrap();
    fs::write(
        repo.join("nested/test_case.py"),
        r#"from pathlib import Path
import pytest
@pytest.mark.regular
def test_bound(pytestconfig):
    assert pytestconfig.getoption('maxfail') == 4
    assert pytestconfig.inipath == Path.cwd() / 'pytest.ini'
    assert pytestconfig.rootpath == Path.cwd()
"#,
    )
    .unwrap();
    fs::write(repo.join("test_other.py"), "def test_another(): pass\n").unwrap();
    let id = complete(&f, &repo, "/usr/bin/python3", &[]);
    let tests = rows(&f, &id);
    assert_eq!(tests.len(), 2);
    assert_eq!(tests[0].0, "nested/test_case.py::test_bound");
    for (_, _, _, report) in tests {
        assert_eq!(report["outcome"], "passed");
        assert_eq!(
            report["environment"]["configuration"],
            serde_json::json!({"root":".","file":"pytest.ini"})
        );
    }
}

#[test]
fn public_results_distinguish_skip_xfail_and_xpass() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("outcomes");
    fs::create_dir(&repo).unwrap();
    fs::write(
        repo.join("test_flags.py"),
        r#"import pytest
def test_passed(): pass
def test_skipped(): pytest.skip('no optional data')
@pytest.mark.xfail(reason='not implemented')
def test_xfail(): assert False
@pytest.mark.xfail(reason='fixed now')
def test_xpass(): pass
"#,
    )
    .unwrap();
    let id = complete(&f, &repo, "/usr/bin/python3", &["--single-session"]);
    let states = query(&f, &id, "tests");
    let results = query(&f, &id, "results");
    assert_eq!((states.len(), results.len()), (4, 4));
    for (status, reason) in [
        ("passed", None),
        ("skipped", Some("no optional data")),
        ("xfail", Some("not implemented")),
        ("xpass", Some("fixed now")),
    ] {
        let selector = format!("test_flags.py::test_{status}");
        for (row, key) in [
            (&states[&selector], "status"),
            (&results[&selector], "outcome"),
        ] {
            assert_eq!(row[key], status, "{row}");
            if let Some(reason) = reason {
                assert!(row["reason"].as_str().unwrap().contains(reason), "{row}");
            }
        }
    }
}
