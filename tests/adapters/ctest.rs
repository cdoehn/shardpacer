use crate::{
    Fixture, binary,
    collection::{await_value, checked, command, database},
};
use serde_json::{Value, json};
use shardpacer::domain::{Finish, Outcome, Start};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn project(f: &Fixture, source: &str) -> PathBuf {
    let repo = f.root.join("plain-cmake");
    fs::create_dir(&repo).unwrap();
    fs::write(repo.join("CMakeLists.txt"), source).unwrap();
    let env = f.root.join("runner/environments/native");
    fs::create_dir_all(&env).unwrap();
    let profile = json!({
        "version":1,"configuration":"Debug",
        "ctest":std::env::var("SHARDPACER_TEST_CTEST").unwrap_or_else(|_|"/usr/bin/ctest".into()),
        "ninja":std::env::var("SHARDPACER_TEST_NINJA").ok(),
        "compiler_prefix":std::env::var("SHARDPACER_TEST_COMPILER_PREFIX").ok()
    });
    fs::write(env.join("ctest.json"), profile.to_string()).unwrap();
    f.add();
    repo
}

fn invoke(f: &Fixture, repo: &Path, action: &[&str], opts: &[&str]) -> String {
    checked(
        command(f, repo, "native", action)
            .args(["--adapter", "ctest"])
            .args(opts)
            .output()
            .unwrap(),
    )
}

fn reports(f: &Fixture, batch: &str, code: i32) -> BTreeMap<String, (Start, Finish)> {
    let batch = batch.trim();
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
    let status = Command::new(binary())
        .arg("--server")
        .arg(&f.socket)
        .args(["--json", "batch", "wait", batch])
        .output()
        .unwrap();
    let db = database(f);
    let mut q = db
        .prepare(
            "SELECT a.start,r.delivery FROM attempts a JOIN results r USING(attempt_id)
        WHERE a.batch_id=? AND r.durable IS NOT NULL AND a.grant_sent IS NOT NULL",
        )
        .unwrap();
    let mut results = BTreeMap::new();
    for row in q
        .query_map([batch], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })
        .unwrap()
    {
        let (start, finish) = row.unwrap();
        let start: Start = serde_json::from_str(&start).unwrap();
        let finish: Finish = serde_json::from_str(&finish).unwrap();
        let name = start.selector.clone().unwrap();
        assert_eq!(start.identity.adapter, "ctest/v1");
        assert_eq!(name, start.identity.logical_path);
        finish.validate_for(&start).unwrap();
        if !finish.outcome.is_test_result() {
            let stderr = finish.artifacts.get("stderr").and_then(|a| {
                fs::read_to_string(f.root.join("controller/objects").join(&a.sha256)).ok()
            });
            panic!("{name} unexpected {finish:?}, diagnostics {stderr:?}");
        }
        let report = finish.adapter_report.as_ref().unwrap();
        assert_eq!(report["selector"], name);
        assert_eq!(report["build"]["configuration"], "Debug");
        assert!(results.insert(name, (start, finish)).is_none());
    }
    assert_eq!(status.status.code(), Some(code), "{status:?} {results:?}");
    assert_eq!(
        serde_json::from_slice::<Value>(&status.stdout).unwrap()["batch_id"],
        batch
    );
    results
}

#[test]
fn lists_and_runs_registered_c_and_cpp_programs_in_an_unchanged_snapshot() {
    let f = Fixture::new(1);
    let repo = project(
        &f,
        r#"
cmake_minimum_required(VERSION 3.21)
project(ordinary LANGUAGES C CXX)
enable_testing()
if(NOT CMAKE_BUILD_TYPE STREQUAL "Debug")
  message(FATAL_ERROR "wrong configuration")
endif()
add_executable(c_program ordinary.c)
add_executable(cxx_program ordinary.cpp)
add_test(NAME "literal & [c]" COMMAND c_program)
add_test(NAME cxx.case COMMAND cxx_program)
"#,
    );
    fs::write(repo.join("ordinary.c"), "int main(void) { return 0; }\n").unwrap();
    fs::write(
        repo.join("ordinary.cpp"),
        "#include <string>\nint main() { return std::string(\"abc\").size() == 3 ? 5 : 0; }\n",
    )
    .unwrap();
    let names = invoke(&f, &repo, &["test", "list"], &[]);
    assert_eq!(
        names.lines().collect::<Vec<_>>(),
        ["literal & [c]", "cxx.case"]
    );
    let batch = invoke(&f, &repo, &["batch", "submit"], &["--all"]);
    let results = reports(&f, &batch, 1);
    assert_eq!(results.len(), 2);
    let (a, t) = &results["literal & [c]"];
    let (b, u) = &results["cxx.case"];
    assert_eq!((t.outcome, u.outcome), (Outcome::Passed, Outcome::Failed));
    assert_ne!(a.occupancy_id, b.occupancy_id);
    assert_eq!(a.snapshot_id, b.snapshot_id);
    assert_eq!(t.adapter_report.as_ref().unwrap()["ctest"]["status"], "run");
    assert_eq!(
        u.adapter_report.as_ref().unwrap()["ctest"]["status"],
        "fail"
    );
    let single = invoke(
        &f,
        &repo,
        &["batch", "submit"],
        &["--test", "literal & [c]"],
    );
    let one = reports(&f, &single, 0);
    assert_eq!(one.len(), 1);
    assert_eq!(a.key.test_id, one["literal & [c]"].0.key.test_id);
    assert_eq!(fs::read_dir(repo).unwrap().count(), 3);
}

#[test]
fn fixture_helpers_stay_native_and_depends_does_not_expand_a_subset() {
    let f = Fixture::new(2);
    let repo = project(
        &f,
        r#"
cmake_minimum_required(VERSION 3.21)
project(fixtures NONE)
enable_testing()
add_test(NAME setup COMMAND "${CMAKE_COMMAND}" -E touch ready)
set_tests_properties(setup PROPERTIES FIXTURES_SETUP store)
add_test(NAME teardown COMMAND "${CMAKE_COMMAND}" -E rm ready)
set_tests_properties(teardown PROPERTIES FIXTURES_CLEANUP store)
add_test(NAME prerequisite COMMAND "${CMAKE_COMMAND}" -E false)
add_test(NAME one COMMAND /usr/bin/test -f ready)
add_test(NAME two COMMAND /usr/bin/test -f ready)
set_tests_properties(one two PROPERTIES FIXTURES_REQUIRED store RESOURCE_LOCK resource DEPENDS prerequisite)
"#,
    );
    let opts = ["--test", "one", "--test", "two", "--request-id", "fixtures"];
    let batch = invoke(&f, &repo, &["batch", "submit"], &opts);
    assert_eq!(batch, invoke(&f, &repo, &["batch", "submit"], &opts));
    let results = reports(&f, &batch, 0);
    assert_eq!(results.len(), 2);
    let (a, t) = &results["one"];
    let (b, u) = &results["two"];
    assert_eq!(a.occupancy_id, b.occupancy_id);
    assert_eq!((t.outcome, u.outcome), (Outcome::Passed, Outcome::Passed));
    let fixtures = &t.adapter_report.as_ref().unwrap()["fixtures"];
    assert_eq!(fixtures.as_object().unwrap().len(), 2);
    for name in ["setup", "teardown"] {
        assert_eq!(fixtures[name]["status"], "run");
    }
    assert!(u.adapter_report.as_ref().unwrap().get("fixtures").is_none());
    assert_eq!(fs::read_dir(repo).unwrap().count(), 1);
}

mod reference;

mod profiles;
mod revision;

fn timing(f: &Fixture, id: &str) -> Value {
    let json: Value = serde_json::from_str(&crate::planning::cli(
        f,
        &["--json", "batch", "show", id.trim()],
    ))
    .unwrap();
    json["timing"].clone()
}

#[test]
fn native_calls_measure_implicit_discovery_and_each_isolated_ctest_command() {
    let f = Fixture::new(1);
    let repo = project(
        &f,
        r#"
cmake_minimum_required(VERSION 3.21)
project(independent LANGUAGES NONE)
enable_testing()
foreach(name a b c)
 add_test(NAME ${name} COMMAND "${CMAKE_COMMAND}" -E true)
endforeach()
"#,
    );
    let id = invoke(&f, &repo, &["batch", "submit"], &["--all"]);
    let reports = reports(&f, &id, 0);
    assert_eq!(reports.len(), 3);
    let t = timing(&f, &id);
    let d = &t["discovery"]["native"];
    assert_eq!(d["runner"], "fixture", "{t}");
    assert_eq!(d["calls"]["discovery"]["measured"], 1);
    assert_eq!(d["calls"]["execution"]["measured"], 0);
    let runner = &t["native_runners"]["fixture"];
    assert_eq!(runner["confirmed"], 3);
    assert_eq!(runner["missing_reports"], 0);
    assert!(runner["last_result_ns"].as_u64().unwrap() > 0);
    // Once to list everything and then both full and filtered registrations per grant.
    for (phase, count) in [
        ("configure", 4),
        ("build", 4),
        ("discovery", 7),
        ("execution", 3),
    ] {
        let part = &runner["calls"][phase];
        assert_eq!(part["measured"], count, "{t}");
        assert_eq!(part["unknown"], 0);
        assert!(part["total_ns"].as_u64().unwrap() > 0);
    }
    assert_eq!(t["execution"]["measured"], 3);
    assert_eq!(
        t["execution"]["total_ns"],
        reports
            .values()
            .map(
                |(_, finish)| finish.adapter_report.as_ref().unwrap()["ctest"]["nanos"]
                    .as_u64()
                    .unwrap()
            )
            .sum::<u64>()
    );
    let text = crate::planning::cli(&f, &["batch", "show", id.trim()]);
    assert!(text.contains("Native calls per runner") && text.contains("Test commands"));
    eprintln!("CTEST calls={runner}");
}
