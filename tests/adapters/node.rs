//! Compare complete native test files with the pinned SSH runner.
mod behavior;
mod faults;
mod jest;
mod managers;
use crate::{
    Fixture, binary,
    collection::{checked, command, database},
};
use serde_json::{Value, json};
use shardpacer::domain::{Finish, Outcome, Runtime, Start};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const FIRST: &str = "web/a (1)/same.test.ts";
const SECOND: &str = "web/deeper/web/a (1)/same.test.ts";
const THIRD: &str = "web/b/same.test.js";

fn var(name: &str) -> PathBuf {
    PathBuf::from(
        std::env::var_os(name).unwrap_or_else(|| panic!("set {name} as in the Ubuntu workflow")),
    )
    .canonicalize()
    .unwrap()
}
fn modules() -> PathBuf {
    var("SHARDPACER_TEST_NODE_MODULES")
}
fn node() -> PathBuf {
    var("SHARDPACER_TEST_NODE_BIN")
}
fn put(root: &Path, path: &str, data: &str) {
    let target = root.join(path);
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(target, data).unwrap();
}
fn project(f: &Fixture) -> PathBuf {
    let dir = f.root.join("plain web project");
    put(
        &dir,
        "package.json",
        r#"{"private":true,"type":"module","devDependencies":{"vitest":"4.0.18"}}"#,
    );
    put(
        &dir,
        "vitest.config.mjs",
        r#"export default { test: { include: ['web/**/*.test.{ts,js}'], setupFiles: ['./setup.js'] } }"#,
    );
    put(
        &dir,
        "setup.js",
        r#"import { beforeAll, afterAll } from 'vitest'
beforeAll(()=> { globalThis.testValue=42; console.log("before file") })
afterAll(()=>console.log("after file"))"#,
    );
    put(
        &dir,
        FIRST,
        r#"import {test, expect} from 'vitest'
test("identity",()=>{const n:number=42; expect(globalThis.testValue).toBe(n)})
test.skip("skipped",()=>{})
test.todo("later")"#,
    );
    put(
        &dir,
        SECOND,
        r#"import {test} from 'vitest'
test("other",()=>{throw new Error('deselected failure')})"#,
    );
    put(
        &dir,
        THIRD,
        r#"import {test,expect} from 'vitest'
test("JavaScript",()=>expect(globalThis.testValue).toBe(42))"#,
    );
    put(
        &dir,
        "ignored.test.js",
        "throw new Error('excluded by configuration')",
    );
    put(
        &f.root,
        "runner/environments/web/node.json",
        &json!({"version":1,"node":node(),"modules":modules()}).to_string(),
    );
    f.add();
    dir
}

fn invoke(f: &Fixture, dir: &Path, action: &[&str], opts: &[&str]) -> String {
    checked(
        command(f, dir, "web", action)
            .args(["--adapter", "vitest"])
            .args(opts)
            .output()
            .unwrap(),
    )
}
fn finish(f: &Fixture, batch: &str, exit: i32) -> Finish {
    let status = Command::new(binary())
        .arg("--server")
        .arg(&f.socket)
        .args(["--json", "batch", "wait", batch.trim()])
        .output()
        .unwrap();
    let db = database(f);
    let mut stmt=db.prepare("SELECT a.original,r.delivery FROM full_attempts a JOIN results r USING(attempt_id) WHERE a.batch_id=? AND r.durable IS NOT NULL AND a.grant_sent IS NOT NULL").unwrap();
    let deliveries: Vec<_> = stmt
        .query_map([batch.trim()], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .unwrap()
        .map(|r| r.unwrap())
        .collect();
    assert_eq!(deliveries.len(), 1, "{status:?}");
    let (a, r) = &deliveries[0];
    let grant: Start = serde_json::from_str(a).unwrap();
    let result: Finish = serde_json::from_str(r).unwrap();
    result.validate_for(&grant).unwrap();
    if result.outcome == Outcome::Passed {
        for (pointer, value) in [
            ("/build/adapter", json!("go")),
            ("/node/passed", json!(0)),
            ("/node/message", json!("hook failed")),
            ("/node/duration_ns", json!(0)),
            ("/file", json!("different.js")),
        ] {
            let mut changed = result.clone();
            *changed
                .adapter_report
                .as_mut()
                .unwrap()
                .pointer_mut(pointer)
                .unwrap() = value;
            assert!(changed.validate_for(&grant).is_err(), "{pointer}");
        }
    }
    let stderr = result
        .artifacts
        .get("stderr")
        .and_then(|a| fs::read_to_string(f.root.join("controller/objects").join(&a.sha256)).ok());
    assert_eq!(
        status.status.code(),
        Some(exit),
        "{status:?} {result:?} {stderr:?}"
    );
    result
}

fn native_project(f: &Fixture, dir: &Path) -> PathBuf {
    let reference = f.root.join("reference");
    for (from, to) in [
        (dir.to_owned(), reference.clone()),
        (modules(), reference.join("node_modules")),
    ] {
        checked(
            Command::new("cp")
                .args(["-a", "--reflink=auto"])
                .arg(from)
                .arg(to)
                .output()
                .unwrap(),
        );
    }
    reference
}
fn native_vitest(dir: &Path) -> Command {
    let mut command = Command::new(node());
    command
        .current_dir(dir)
        .env("CI", "true")
        .arg(dir.join("node_modules/vitest/vitest.mjs"));
    command
}
#[test]
fn selects_exact_vitest_file_with_native_js_and_ts_discovery_over_ssh() {
    let f = Fixture::new(1);
    let dir = project(&f);
    let reference = native_project(&f, &dir);
    checked(
        native_vitest(&reference)
            .args(["list", "--filesOnly", "--json=files.json", "--maxWorkers=1"])
            .output()
            .unwrap(),
    );
    let list: Vec<Value> =
        serde_json::from_slice(&fs::read(reference.join("files.json")).unwrap()).unwrap();
    let mut filenames: Vec<_> = list
        .iter()
        .map(|v| {
            Path::new(v["file"].as_str().unwrap())
                .strip_prefix(&reference)
                .unwrap()
                .to_str()
                .unwrap()
        })
        .collect();
    filenames.sort();
    assert_eq!(filenames, [FIRST, THIRD, SECOND]);
    let actual = invoke(&f, &dir, &["test", "list"], &[]);
    assert_eq!(actual.lines().collect::<Vec<_>>(), filenames);
    checked(
        native_vitest(&reference)
            .args([
                "run",
                FIRST,
                "--exclude=web/deeper/**",
                "--maxWorkers=1",
                "--reporter=json",
                "--outputFile=report.json",
            ])
            .output()
            .unwrap(),
    );
    let expected: Value =
        serde_json::from_slice(&fs::read(reference.join("report.json")).unwrap()).unwrap();
    let id = invoke(&f, &dir, &["batch", "submit"], &["--test", FIRST]);
    let result = finish(&f, &id, 0);
    assert_eq!(result.outcome, Outcome::Passed);
    assert!(matches!(result.runtime,Runtime::Measured{nanos} if nanos>0));
    let report = result.adapter_report.unwrap();
    assert_eq!(report["file"], FIRST);
    let native = &expected["testResults"][0]["assertionResults"];
    let cases = &report["node"]["cases"];
    assert_eq!(cases.as_array().unwrap().len(), 3);
    for i in 0..3 {
        for field in ["fullName", "status"] {
            assert_eq!(cases[i][field], native[i][field]);
        }
    }
    assert_eq!(report["node"]["skipped"], 1);
    assert_eq!(report["node"]["todo"], 1);
    checked(
        native_vitest(&reference)
            .args([
                "run",
                THIRD,
                "--maxWorkers=1",
                "--reporter=json",
                "--outputFile=js.json",
            ])
            .output()
            .unwrap(),
    );
    let expected: Value =
        serde_json::from_slice(&fs::read(reference.join("js.json")).unwrap()).unwrap();
    let id = invoke(&f, &dir, &["batch", "submit"], &["--test", THIRD]);
    let js = finish(&f, &id, 0);
    assert_eq!(js.outcome, Outcome::Passed);
    let received = js.adapter_report.unwrap();
    let native = &expected["testResults"][0]["assertionResults"];
    assert_eq!(native.as_array().unwrap().len(), 1);
    assert_eq!(received["node"]["cases"].as_array().unwrap().len(), 1);
    for field in ["fullName", "status"] {
        assert_eq!(received["node"]["cases"][0][field], native[0][field]);
    }
    assert!(!dir.join("node_modules").exists());
    assert!(!dir.join("report.json").exists());
}
