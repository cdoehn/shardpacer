//! Run unchanged modules through both the native Go command and a real runner.
mod boundaries;
mod interruptions;

use crate::{
    Fixture, binary,
    collection::{checked, command, database},
};
use serde_json::{Value, json};
use shardpacer::domain::{Finish, Outcome, Runtime, Start};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const FIRST: &str = "example.invalid/pacer/alpha/same";
const SECOND: &str = "example.invalid/pacer/beta/same";

fn go() -> PathBuf {
    std::env::var_os("SHARDPACER_TEST_GO")
        .map(PathBuf::from)
        .unwrap_or_else(|| "/usr/bin/go".into())
        .canonicalize()
        .expect("install Go or set SHARDPACER_TEST_GO to bin/go")
}

fn project(f: &Fixture) -> PathBuf {
    let dir = f.root.join("plain module");
    for path in ["alpha/same", "beta/same", "empty"] {
        fs::create_dir_all(dir.join(path)).unwrap();
    }
    fs::write(
        dir.join("go.mod"),
        "module example.invalid/pacer\n\ngo 1.22\n",
    )
    .unwrap();
    fs::write(dir.join("empty/lib.go"), "package empty\n").unwrap();
    fs::write(
        dir.join("alpha/same/local_test.go"),
        r#"package same
import ("fmt"; "testing"; "os")
func TestMain(m *testing.M) { fmt.Println("MAIN-ALPHA"); os.Exit(m.Run()) }
func TestLocal(t *testing.T) {
    for _, name := range []string{"dynamic case","other"} {
        t.Run(name,func(t *testing.T){ t.Parallel() })
    }
    t.Run("skip",func(t *testing.T){ t.Skip() })
}
"#,
    )
    .unwrap();
    fs::write(
        dir.join("beta/same/external_test.go"),
        r#"package same_test
import "testing"
func TestLocal(t *testing.T) { t.Log("EXTERNAL-BETA") }
"#,
    )
    .unwrap();
    let profile = f.root.join("runner/environments/toolkit");
    fs::create_dir_all(&profile).unwrap();
    let cache = f.root.join("go-build");
    fs::create_dir(&cache).unwrap();
    fs::write(
        profile.join("go.json"),
        json!({"version":1,"go":go(),"build_cache":cache}).to_string(),
    )
    .unwrap();
    f.add();
    dir
}

fn invoke(f: &Fixture, dir: &Path, action: &[&str], options: &[&str]) -> String {
    checked(
        command(f, dir, "toolkit", action)
            .args(["--adapter", "go"])
            .args(options)
            .output()
            .unwrap(),
    )
}

fn reports(f: &Fixture, batch: &str, exit: i32) -> BTreeMap<String, (Finish, String)> {
    let batch = batch.trim();
    let status = Command::new(binary())
        .arg("--server")
        .arg(&f.socket)
        .args(["--json", "batch", "wait", batch])
        .output()
        .unwrap();
    let db = database(f);
    let mut stmt = db
        .prepare(
            "SELECT a.original,r.delivery FROM full_attempts a JOIN results r USING(attempt_id)
        WHERE a.batch_id=? AND r.durable IS NOT NULL AND a.grant_sent IS NOT NULL",
        )
        .unwrap();
    let mut results = BTreeMap::new();
    for row in stmt
        .query_map([batch], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .unwrap()
    {
        let (start, delivery) = row.unwrap();
        let start: Start = serde_json::from_str(&start).unwrap();
        let finish: Finish = serde_json::from_str(&delivery).unwrap();
        finish.validate_for(&start).unwrap();
        if finish.outcome.is_test_result() {
            for field in ["selector", "directory"] {
                let mut other = finish.clone();
                other.adapter_report.as_mut().unwrap()[field] = json!("another/package");
                assert!(other.validate_for(&start).is_err());
            }
            let mut altered = finish.clone();
            let clock = &mut altered.adapter_report.as_mut().unwrap()["go"]["package_ns"];
            *clock = json!(clock.as_u64().unwrap() + 1);
            assert!(altered.validate_for(&start).is_err());
            let mut altered = finish.clone();
            altered.outcome = if finish.outcome == Outcome::Passed {
                Outcome::Failed
            } else {
                Outcome::Passed
            };
            assert!(altered.validate_for(&start).is_err());
        }
        assert_eq!(start.identity.adapter, "go/v1");
        assert_eq!(start.selector.as_ref(), Some(&start.identity.logical_path));
        let content = |name: &str| {
            finish
                .artifacts
                .get(name)
                .and_then(|a| {
                    fs::read_to_string(f.root.join("controller/objects").join(&a.sha256)).ok()
                })
                .unwrap_or_default()
        };
        let stdout = content("stdout");
        let stderr = content("stderr");
        assert!(
            if exit == 3 {
                finish.outcome == Outcome::InfrastructureError
            } else {
                finish.outcome.is_test_result()
            },
            "{finish:?} {stderr} {stdout}"
        );
        assert!(
            results
                .insert(start.identity.logical_path, (finish, stdout))
                .is_none()
        );
    }
    assert_eq!(status.status.code(), Some(exit), "{status:?} {results:?}");
    results
}

fn cases(stdout: &str) -> BTreeMap<(String, String), String> {
    stdout
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .filter_map(|v| {
            let action = v["Action"].as_str()?;
            matches!(action, "pass" | "fail" | "skip").then(|| {
                (
                    (
                        v["Package"].as_str().unwrap().into(),
                        v["Test"].as_str().unwrap_or_default().into(),
                    ),
                    action.into(),
                )
            })
        })
        .collect()
}

#[test]
fn selects_whole_go_packages_and_preserves_native_subtests_over_ssh() {
    let f = Fixture::new(1);
    let dir = project(&f);
    let files = invoke(&f, &dir, &["test", "list"], &[]);
    assert_eq!(files.lines().collect::<Vec<_>>(), [FIRST, SECOND]);
    let reference = checked(
        Command::new(go())
            .current_dir(&dir)
            .env("GOCACHE", f.root.join("go-build"))
            .env("GOTOOLCHAIN", "local")
            .env("GOENV", "off")
            .args([
                "test",
                "-count=1",
                "-json",
                "-p=1",
                "./alpha/same",
                "./beta/same",
            ])
            .output()
            .unwrap(),
    );
    let all = invoke(&f, &dir, &["batch", "submit"], &["--all"]);
    let results = reports(&f, &all, 0);
    assert_eq!(results.len(), 2);
    let mut observed = BTreeMap::new();
    for (name, (finish, stdout)) in &results {
        observed.extend(cases(stdout));
        assert_eq!(finish.outcome, Outcome::Passed);
        let report = finish.adapter_report.as_ref().unwrap();
        assert_eq!(&report["selector"], name);
        assert_eq!(report["go"]["events"], "stdout");
        let last: Value = serde_json::from_str(stdout.lines().last().unwrap()).unwrap();
        let nanos =
            std::time::Duration::from_secs_f64(last["Elapsed"].as_f64().unwrap()).as_nanos() as u64;
        assert_eq!(report["go"]["package_ns"], nanos);
        assert_eq!(finish.runtime, Runtime::Measured { nanos });
    }
    assert_eq!(observed, cases(&reference));
    let count_samples = || {
        database(&f)
            .query_row(
                "SELECT coalesce(sum(samples),0) FROM learning_latest",
                [],
                |row| row.get::<_, usize>(0),
            )
            .unwrap()
    };
    assert_eq!(count_samples(), 2);
    f.stop_controller();
    f.start_controller();
    assert_eq!(reports(&f, &all, 0), results);
    assert_eq!(count_samples(), 2);
    let (finish, alpha) = &results[FIRST];
    assert_eq!(alpha.matches("MAIN-ALPHA").count(), 1);
    assert!(alpha.contains("TestLocal/dynamic_case"));
    assert_eq!(finish.adapter_report.as_ref().unwrap()["go"]["skipped"], 1);
    let selected = invoke(&f, &dir, &["batch", "submit"], &["--test", SECOND]);
    let only = reports(&f, &selected, 0);
    assert_eq!(only.len(), 1);
    assert!(only[SECOND].1.contains("EXTERNAL-BETA"));
    assert!(!only[SECOND].1.contains("MAIN-ALPHA"));
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 4);
}
