//! AK-105 compares the observed partial order, not a particular order of
//! independently runnable tests. Both paths use the same local tools and source.
use super::*;
use shardpacer::domain::Runtime;
use std::collections::BTreeSet;
use std::env;
use std::net::UdpSocket;

fn attempt(f: &Fixture, id: &str) -> Value {
    let output = Command::new(binary())
        .arg("--server")
        .arg(&f.socket)
        .args(["--json", "attempt", "show", id])
        .output()
        .unwrap();
    serde_json::from_str::<Value>(&checked(output)).unwrap()["record"]["result"].take()
}

#[test]
fn failed_fixture_cleanup_fails_the_batch_without_changing_passed_results() {
    let f = Fixture::new(2);
    let repo = project(
        &f,
        r#"
cmake_minimum_required(VERSION 3.21)
project(cleanup NONE)
enable_testing()
add_test(NAME peer COMMAND /bin/true)
add_test(NAME user COMMAND /bin/true)
add_test(NAME cleanup COMMAND /bin/false)
set_tests_properties(peer user PROPERTIES RESOURCE_LOCK shared)
set_tests_properties(user PROPERTIES FIXTURES_REQUIRED state)
set_tests_properties(cleanup PROPERTIES FIXTURES_CLEANUP state)
"#,
    );
    let native = Native::new(&f, &repo).run(&["peer", "user"], 8);
    assert_eq!(native["cleanup"], "fail");
    assert_eq!(native["peer"], "run");
    assert_eq!(native["user"], "run");
    let batch = invoke(
        &f,
        &repo,
        &["batch", "submit"],
        &["--test", "peer", "--test", "user"],
    );
    let results = reports(&f, &batch, 1);
    assert_eq!(results.len(), 2);
    let mut helpers = 0;
    for (_, result) in results.values() {
        let report = result.adapter_report.as_ref().unwrap();
        assert_eq!(report["ctest"]["status"], "run");
        assert_eq!(result.outcome, Outcome::Passed);
        let visible = attempt(&f, result.key.attempt_id.as_str());
        assert_eq!(visible["outcome"], "passed");
        if let Some(fixtures) = report.get("fixtures") {
            assert_eq!(fixtures["cleanup"]["status"], "fail");
            assert_eq!(visible["adapter_report"]["invocation_failed"], true);
            helpers += 1;
        }
    }
    assert_eq!(helpers, 1);
    // Exercise recovery from the durable winners without a terminal projection.
    f.stop_controller();
    assert_eq!(
        database(&f)
            .execute(
                "DELETE FROM batch_terminal WHERE batch_id=?",
                [batch.trim()]
            )
            .unwrap(),
        1
    );
    f.start_controller();
    assert_eq!(reports(&f, &batch, 1), results);
}

struct Native {
    dir: PathBuf,
    ctest: PathBuf,
}

impl Native {
    fn new(f: &Fixture, repo: &Path) -> Self {
        Self::configured(f, repo, &[])
    }

    fn configured(f: &Fixture, repo: &Path, args: &[&str]) -> Self {
        let ctest = PathBuf::from(
            env::var_os("SHARDPACER_TEST_CTEST").unwrap_or_else(|| "/usr/bin/ctest".into()),
        );
        let dir = f.root.join("reference");
        let cmake = || {
            let mut cmd = Command::new(ctest.with_file_name("cmake"));
            if let Some(prefix) = env::var_os("SHARDPACER_TEST_COMPILER_PREFIX").map(PathBuf::from)
            {
                let path = env::var_os("PATH").unwrap();
                cmd.env(
                    "PATH",
                    env::join_paths(
                        std::iter::once(prefix.join("bin")).chain(env::split_paths(&path)),
                    )
                    .unwrap(),
                );
                cmd.env(
                    "LD_LIBRARY_PATH",
                    env::join_paths(
                        ["lib/x86_64-linux-gnu", "lib64", "lib"].map(|part| prefix.join(part)),
                    )
                    .unwrap(),
                );
            }
            cmd
        };
        let mut configure = cmake();
        configure
            .arg("-S")
            .arg(repo)
            .arg("-B")
            .arg(&dir)
            .arg("-DCMAKE_BUILD_TYPE=Debug");
        if let Ok(ninja) = env::var("SHARDPACER_TEST_NINJA") {
            configure
                .args(["-G", "Ninja"])
                .arg(format!("-DCMAKE_MAKE_PROGRAM={ninja}"));
        } else {
            configure.args(["-G", "Unix Makefiles"]);
        }
        configure.current_dir(repo).args(args);
        checked(configure.output().unwrap());
        checked(
            cmake()
                .arg("--build")
                .arg(&dir)
                .args(["--parallel", "1"])
                .output()
                .unwrap(),
        );
        Self { dir, ctest }
    }

    fn command(&self) -> Command {
        let mut cmd = Command::new(&self.ctest);
        cmd.current_dir(&self.dir).args(["-C", "Debug"]);
        cmd
    }

    fn run(&self, names: &[&str], code: i32) -> BTreeMap<String, String> {
        // Exact regex selection for the simple alphanumeric fixture names,
        // independent of the adapter's index-based selection.
        let xml = self.dir.join("report.xml");
        if xml.exists() {
            fs::remove_file(&xml).unwrap();
        }
        let run = self
            .command()
            .args([
                "-j2",
                "-R",
                &format!("^({})$", names.join("|")),
                "--output-junit",
                "report.xml",
            ])
            .output()
            .unwrap();
        assert_eq!(run.status.code(), Some(code), "{run:?}");
        let bytes = fs::read_to_string(xml).unwrap();
        let doc = roxmltree::Document::parse(&bytes).unwrap();
        let mut statuses = BTreeMap::new();
        for case in doc
            .root_element()
            .children()
            .filter(|n| n.has_tag_name("testcase"))
        {
            assert!(
                statuses
                    .insert(
                        case.attribute("name").unwrap().to_owned(),
                        case.attribute("status").unwrap().to_owned()
                    )
                    .is_none()
            );
        }
        statuses
    }
}

// Both the native program and its isolated copy send their own CLOCK_MONOTONIC
// events to a fresh loopback port. No shared writable path or inferred start time.
const PROJECT: &str = r#"
cmake_minimum_required(VERSION 3.21)
project(observe LANGUAGES C CXX)
if(NOT CMAKE_BUILD_TYPE STREQUAL "Debug")
  message(FATAL_ERROR "expected Debug")
endif()
enable_testing()
add_executable(probe probe.c)
add_executable(suite suite.cpp)
foreach(n setup cleanup before after left right lock1 lock2 badsetup blocked other release)
  add_test(NAME ${n} COMMAND probe ${n})
endforeach()
add_test(NAME multi COMMAND suite)
set_tests_properties(setup PROPERTIES FIXTURES_SETUP shared)
set_tests_properties(cleanup PROPERTIES FIXTURES_CLEANUP shared)
set_tests_properties(left right PROPERTIES FIXTURES_REQUIRED shared RESOURCE_LOCK slot DEPENDS before)
set_tests_properties(lock1 lock2 PROPERTIES RESOURCE_LOCK independent)
set_tests_properties(after PROPERTIES DEPENDS before)
set_tests_properties(badsetup PROPERTIES FIXTURES_SETUP broken)
set_tests_properties(blocked other PROPERTIES FIXTURES_REQUIRED broken)
set_tests_properties(release PROPERTIES FIXTURES_CLEANUP broken)
"#;

fn observed_project(f: &Fixture, socket: &UdpSocket) -> PathBuf {
    let repo = project(f, PROJECT);
    let events = r#"
#include <arpa/inet.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>
#include <unistd.h>
static void event(const char *name, const char *phase) {
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC,&t)) abort();
    char buf[128];
    int n = snprintf(buf, sizeof buf, "%s %s %ld%09ld",name,phase,t.tv_sec,t.tv_nsec);
    int fd = socket(AF_INET, SOCK_DGRAM, 0);
    struct sockaddr_in addr = {0};
    addr.sin_family=AF_INET;
    addr.sin_port=htons(PORT);
    addr.sin_addr.s_addr=htonl(INADDR_LOOPBACK);
    if (sendto(fd,buf,n,0,(struct sockaddr *)&addr,sizeof addr)!=n) abort();
    close(fd);
}
"#
    .replace(
        "htons(PORT)",
        &format!("htons({})", socket.local_addr().unwrap().port()),
    );
    fs::write(repo.join("trace.h"), events).unwrap();
    fs::write(
        repo.join("probe.c"),
        r#"
#include "trace.h"
#include <string.h>
int main(int argc, char **argv) {
    const char *name=argv[1];
    event(name,"start");
    // Make a lost resource lock observable even for a very fast test.
    if (!strncmp(name,"lock",4) || !strcmp(name,"left") || !strcmp(name,"right")) usleep(20000);
    event(name,"end");
    return !strcmp(name,"badsetup");
}
"#,
    )
    .unwrap();
    fs::write(
        repo.join("suite.cpp"),
        r#"
#include "trace.h"
#include <array>
int main() {
    event("multi","start");
    const std::array<int,2> v{2,3};
    bool check_length = v.size()==2;
    bool check_sum = v[0]+v[1]==6;
    event("multi","end");
    return !(check_length && check_sum);
}
"#,
    )
    .unwrap();
    repo
}

fn assert_trace(socket: &UdpSocket, expected: &BTreeMap<String, String>, origin: &str) {
    let mut stamps = BTreeMap::new();
    let mut buf = [0; 128];
    loop {
        match socket.recv(&mut buf) {
            Ok(n) => {
                let line = std::str::from_utf8(&buf[..n]).unwrap();
                let (event, ns) = line.rsplit_once(' ').unwrap();
                assert!(
                    stamps
                        .insert(event.to_owned(), ns.parse::<u64>().unwrap())
                        .is_none(),
                    "repeated event: {event}"
                );
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
            Err(e) => panic!("{e}"),
        }
    }
    let mut spans = BTreeMap::new();
    for (name, status) in expected {
        if status == "notrun" {
            continue;
        }
        let start = stamps
            .remove(&format!("{name} start"))
            .unwrap_or_else(|| panic!("{origin}: missing start of {name}"));
        let end = stamps
            .remove(&format!("{name} end"))
            .unwrap_or_else(|| panic!("{origin}: missing end of {name}"));
        assert!(start <= end);
        spans.insert(name.as_str(), (start, end));
    }
    assert!(stamps.is_empty(), "unexpected events: {stamps:?}");
    println!("{origin} monotonic ns {spans:?}");
    let before = |a: &str, b: &str| spans[a].1 <= spans[b].0;
    for user in ["left", "right"] {
        if spans.contains_key(user) {
            assert!(before("setup", user) && before(user, "cleanup"));
        }
    }
    if spans.contains_key("after") {
        assert!(before("before", "after"));
    }
    if spans.contains_key("badsetup") {
        assert!(before("badsetup", "release"));
    }
    for (a, b) in [("left", "right"), ("lock1", "lock2")] {
        if spans.contains_key(a) && spans.contains_key(b) {
            assert!(before(a, b) || before(b, a), "overlapping lock: {spans:?}");
        }
    }
}

#[test]
fn matches_parallel_ctest_for_real_starts_locks_order_failures_and_fixture_expansion() {
    let f = Fixture::new(2);
    let events = UdpSocket::bind("127.0.0.1:0").unwrap();
    events.set_nonblocking(true).unwrap();
    let repo = observed_project(&f, &events);
    let direct = Native::new(&f, &repo);
    let listed = checked(
        direct
            .command()
            .arg("--show-only=json-v1")
            .output()
            .unwrap(),
    );
    let json: Value = serde_json::from_str(&listed).unwrap();
    let names: Vec<_> = json["tests"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    let actual = invoke(&f, &repo, &["test", "list"], &[]);
    assert_eq!(names, actual.lines().collect::<Vec<_>>());
    assert_eq!(names.iter().filter(|n| **n == "multi").count(), 1);

    let compare = |selection: &[&str], helpers: &[&str], failed: bool| {
        let expected = direct.run(selection, if failed { 8 } else { 0 });
        println!("selected {selection:?} native statuses {expected:?}");
        assert_eq!(
            expected.keys().map(String::as_str).collect::<BTreeSet<_>>(),
            selection.iter().chain(helpers).copied().collect()
        );
        for (name, status) in &expected {
            assert_eq!(
                status,
                match name.as_str() {
                    "badsetup" | "multi" => "fail",
                    "blocked" | "other" => "notrun",
                    _ => "run",
                }
            );
        }
        assert_trace(&events, &expected, "direct");
        let args: Vec<_> = selection
            .iter()
            .flat_map(|&name| ["--test", name])
            .collect();
        let batch = invoke(&f, &repo, &["batch", "submit"], &args);
        let selected = reports(&f, &batch, i32::from(failed));
        assert_eq!(selected.len(), selection.len());
        let mut observed = BTreeMap::new();
        for &name in selection {
            let (start, finish) = &selected[name];
            let public = attempt(&f, start.key.attempt_id.as_str());
            let report = &public["adapter_report"];
            assert_eq!(report["build"]["configuration"], "Debug");
            let case = &report["ctest"];
            let status = case["status"].as_str().unwrap();
            assert!(
                observed
                    .insert(name.to_owned(), status.to_owned())
                    .is_none()
            );
            assert_eq!(
                finish.outcome,
                if status == "run" {
                    Outcome::Passed
                } else {
                    Outcome::Failed
                }
            );
            if status == "notrun" {
                assert_eq!(case["message"], "Fixture dependency failed");
                assert!(matches!(finish.runtime, Runtime::Incomplete { .. }));
            } else {
                assert_eq!(
                    finish.runtime,
                    Runtime::Measured {
                        nanos: case["nanos"].as_u64().unwrap()
                    }
                );
            }
            if let Some(extra) = report["fixtures"].as_object() {
                for (id, event) in extra {
                    assert!(
                        observed
                            .insert(id.clone(), event["status"].as_str().unwrap().to_owned())
                            .is_none()
                    );
                }
            }
        }
        assert_eq!(observed, expected);
        assert_trace(&events, &expected, "ShardPacer");
        let same = |a: &str, b: &str| selected[a].0.occupancy_id == selected[b].0.occupancy_id;
        if selection.contains(&"right") {
            assert!(same("right", "left"));
        }
        if selection.contains(&"lock2") {
            assert!(same("lock1", "lock2"));
        }
        if selection.contains(&"before") {
            assert!(same("before", "after"));
            assert!(!same("after", "multi"));
        }
    };
    compare(&["left"], &["setup", "cleanup"], false);
    compare(&["right", "left"], &["setup", "cleanup"], false);
    compare(&["lock1", "lock2"], &[], false);
    compare(&["after", "before", "multi"], &[], true);
    compare(&["blocked", "other"], &["badsetup", "release"], true);
    assert_eq!(fs::read_dir(repo).unwrap().count(), 4);
}

#[test]
fn broken_build_reports_the_snapshot_configuration_and_compiler_diagnostic() {
    let f = Fixture::new(1);
    let repo = project(
        &f,
        "cmake_minimum_required(VERSION 3.21)\nproject(broken C)\nenable_testing()\nadd_executable(test_bin broken.c)\nadd_test(NAME broken COMMAND test_bin)\n",
    );
    fs::write(repo.join("broken.c"), "#error CTEST_DIAGNOSTIC_MARKER\n").unwrap();
    let output = command(&f, &repo, "native", &["--json", "batch", "submit"])
        .args(["--adapter", "ctest", "--all"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let error: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(error["type"], "collection_failed");
    assert_eq!(error["origin"], "ctest");
    let report = &error["timing"]["native"];
    assert_eq!(report["runner"], "fixture");
    for (phase, count) in [
        ("configure", 1),
        ("build", 1),
        ("discovery", 0),
        ("execution", 0),
    ] {
        assert_eq!(report["calls"][phase]["measured"], count, "{error}");
    }
    let id = error["snapshot"].as_str().unwrap();
    assert!(id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit()));
    let reason = error["diagnosis"].as_str().unwrap();
    assert!(
        reason.contains("Debug") && reason.contains("CTEST_DIAGNOSTIC_MARKER"),
        "{reason}"
    );
    assert_eq!(
        database(&f)
            .query_row("SELECT count(*) FROM batches", [], |row| row
                .get::<_, usize>(0))
            .unwrap(),
        0
    );
}

#[test]
fn a_disabled_registration_or_intentional_skip_is_not_a_runner_failure() {
    let f = Fixture::new(1);
    let repo = project(
        &f,
        r#"
cmake_minimum_required(VERSION 3.21)
project(skipped NONE)
enable_testing()
add_test(NAME inactive COMMAND /bin/false)
set_tests_properties(inactive PROPERTIES DISABLED TRUE)
add_test(NAME intentional COMMAND /bin/false)
set_tests_properties(intentional PROPERTIES SKIP_RETURN_CODE 1)
add_test(NAME unavailable COMMAND /bin/echo unavailable)
set_tests_properties(unavailable PROPERTIES SKIP_REGULAR_EXPRESSION "unavailable")
add_test(NAME missing COMMAND /does-not-exist/ctest-program)
"#,
    );
    let direct = Native::new(&f, &repo);
    for (name, expected, failed) in [
        ("inactive", "disabled", false),
        ("intentional", "notrun", false),
        ("unavailable", "notrun", false),
        ("missing", "notrun", true),
    ] {
        let native = direct.run(&[name], if failed { 8 } else { 0 });
        assert_eq!(native[name], expected);
        let batch = invoke(&f, &repo, &["batch", "submit"], &["--test", name]);
        let results = reports(&f, &batch, i32::from(failed));
        let expected_status = if failed { "failed" } else { "skipped" };
        crate::collection::check_single_outcome(&f, &batch, expected_status);
        let result = &results[name].1;
        assert_eq!(
            result.outcome,
            if failed {
                Outcome::Failed
            } else {
                Outcome::Passed
            }
        );
        assert!(matches!(result.runtime, Runtime::Incomplete { .. }));
        assert_eq!(
            result.adapter_report.as_ref().unwrap()["ctest"]["status"],
            expected
        );
    }
}

// AK-160. The profile lives on the runner. Only CMake's own files live in the source tree.
#[test]
fn profile_definitions_and_presets_match_native_list_and_subset() {
    for (profile, args) in [
        (
            json!({"definitions":{"ENABLE_CHECKS":true,"UNWANTED":false}}),
            vec!["-DENABLE_CHECKS:BOOL=ON", "-DUNWANTED:BOOL=OFF"],
        ),
        (
            json!({"configure_preset":"checks"}),
            vec!["--preset", "checks"],
        ),
    ] {
        let f = Fixture::new(1);
        let repo = project(
            &f,
            r#"
cmake_minimum_required(VERSION 3.21)
project(flags NONE)
option(ENABLE_CHECKS "Enable checks" OFF)
option(UNWANTED "Skip checks" ON)
enable_testing()
if(ENABLE_CHECKS AND NOT UNWANTED)
  add_test(NAME setup COMMAND /usr/bin/touch ready)
  add_test(NAME chosen COMMAND /usr/bin/test -f ready)
  add_test(NAME unrelated COMMAND /usr/bin/false)
  add_test(NAME cleanup COMMAND /usr/bin/rm ready)
  set_tests_properties(setup PROPERTIES FIXTURES_SETUP storage)
  set_tests_properties(chosen PROPERTIES FIXTURES_REQUIRED storage)
  set_tests_properties(cleanup PROPERTIES FIXTURES_CLEANUP storage)
endif()
"#,
        );
        let presets = json!({"version":3,"configurePresets":[
            {"name":"base","hidden":true,"cacheVariables":{"ENABLE_CHECKS":true,"UNWANTED":false}},
            {"name":"checks","inherits":"base","binaryDir":"${sourceDir}/out"}
        ]});
        fs::write(repo.join("CMakePresets.json"), presets.to_string()).unwrap();
        // Before applying the requested profile, this same project registers nothing.
        let empty = command(&f, &repo, "native", &["--json", "test", "list"])
            .args(["--adapter", "ctest"])
            .output()
            .unwrap();
        let reply: Value = serde_json::from_str(&checked(empty)).unwrap();
        assert_eq!(reply["selectors"], json!([]));
        for key in profile.as_object().unwrap().keys() {
            assert!(reply["diagnosis"].as_str().unwrap().contains(key));
        }
        let file = f.root.join("runner/environments/native/ctest.json");
        let mut settings: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        settings
            .as_object_mut()
            .unwrap()
            .extend(profile.as_object().unwrap().clone());
        fs::write(file, settings.to_string()).unwrap();
        let direct = Native::configured(&f, &repo, &args);
        let raw = checked(
            direct
                .command()
                .arg("--show-only=json-v1")
                .output()
                .unwrap(),
        );
        let list: Value = serde_json::from_str(&raw).unwrap();
        let expected: Vec<_> = list["tests"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(expected, ["setup", "chosen", "unrelated", "cleanup"]);
        assert_eq!(
            invoke(&f, &repo, &["test", "list"], &[])
                .lines()
                .collect::<Vec<_>>(),
            expected
        );
        let actual = direct.run(&["chosen"], 0);
        assert_eq!(
            actual.keys().map(String::as_str).collect::<Vec<_>>(),
            ["chosen", "cleanup", "setup"]
        );
        let batch = invoke(&f, &repo, &["batch", "submit"], &["--test", "chosen"]);
        let results = reports(&f, &batch, 0);
        assert_eq!(results.len(), 1);
        let report = results["chosen"].1.adapter_report.as_ref().unwrap();
        for (key, value) in profile.as_object().unwrap() {
            assert_eq!(report["build"]["options"][key], *value);
        }
        for (name, status) in actual {
            let record = if name == "chosen" {
                &report["ctest"]
            } else {
                &report["fixtures"][&name]
            };
            assert_eq!(record["status"], status);
        }
        assert_eq!(fs::read_dir(&repo).unwrap().count(), 2);
    }
}

#[test]
fn invalid_options_refuse_collection_before_admission() {
    let f = Fixture::new(1);
    let repo = project(
        &f,
        r#"
cmake_minimum_required(VERSION 3.21)
project(check NONE)
enable_testing()
set(TESTS OFF CACHE BOOL "force incompatible value" FORCE)
add_test(NAME forbidden COMMAND /usr/bin/false)
"#,
    );
    let presets = json!({"version":3,"configurePresets":[
        {"name":"base","hidden":true,"cacheVariables":{"TESTS":"OFF"}},
        {"name":"child","inherits":["base"]},
        {"name":"outside","binaryDir":"${sourceDir}/../escape"},
        {"name":"tool","cacheVariables":{"CMAKE_MAKE_PROGRAM":"/usr/bin/false"}},
        {"name":"redirect","toolchainFile":"../other.cmake"}
    ]});
    fs::write(repo.join("CMakePresets.json"), presets.to_string()).unwrap();
    let file = f.root.join("runner/environments/native/ctest.json");
    let base = fs::read_to_string(&file).unwrap();
    for (fields, reason) in [
        (
            r#""definitions":{"TESTS":true,"TESTS":false}"#,
            "duplicate CMake definition",
        ),
        (
            r#""definitions":{"CMAKE_BUILD_TYPE":true}"#,
            "protected CMake definition",
        ),
        (
            r#""definitions":{"FLAG:PATH":true}"#,
            "invalid or protected",
        ),
        (r#""definitions":{"TESTS":"ON"}"#, "boolean"),
        (
            r#""configure_preset":"unknown""#,
            "unknown project configure preset",
        ),
        (
            r#""configure_preset":"../other""#,
            "invalid configure preset",
        ),
        (r#""configure_preset":"outside""#, "binaryDir"),
        (r#""configure_preset":"tool""#, "CMAKE_MAKE_PROGRAM"),
        (r#""configure_preset":"redirect""#, "toolchainFile"),
        (r#""configure_preset":"base""#, "hidden configure preset"),
        (
            r#""configure_preset":"child","definitions":{"TESTS":true}"#,
            "conflicts with configure preset",
        ),
        (
            r#""definitions":{"TESTS":true}"#,
            "changed requested definition TESTS",
        ),
    ] {
        let text = format!("{},{fields}}}", base.strip_suffix('}').unwrap());
        fs::write(&file, text).unwrap();
        let reply = command(&f, &repo, "native", &["--json", "batch", "submit"])
            .args(["--adapter", "ctest", "--all"])
            .output()
            .unwrap();
        let obj: Value = serde_json::from_slice(&reply.stdout).unwrap();
        assert_eq!(reply.status.code(), Some(2), "{fields}: {obj}");
        assert_eq!(obj["type"], "collection_failed", "{fields}: {obj}");
        assert!(
            obj["diagnosis"].as_str().unwrap().contains(reason),
            "{fields}: {obj}"
        );
    }
    assert_eq!(
        database(&f)
            .query_row("SELECT count(*) FROM batches", [], |row| row
                .get::<_, usize>(0))
            .unwrap(),
        0
    );
}

// AK-175. An empty registry is a valid list but cannot be submitted as a batch.
#[test]
fn empty_ctest_registry_explains_profile_options_without_inventing_selectors() {
    let f = Fixture::new(1);
    let repo = project(
        &f,
        "cmake_minimum_required(VERSION 3.21)\nproject(empty NONE)\nenable_testing()\n",
    );
    let list = command(&f, &repo, "native", &["test", "list"])
        .args(["--adapter", "ctest"])
        .output()
        .unwrap();
    assert!(list.status.success(), "{list:?}");
    assert!(list.stdout.is_empty());
    let hint = String::from_utf8(list.stderr).unwrap();
    for term in ["no registered tests", "definitions", "configure_preset"] {
        assert!(hint.contains(term), "{hint:?}");
    }
    for (action, code) in [
        (&["--json", "test", "list"][..], 0),
        (&["--json", "batch", "submit", "--all"][..], 2),
    ] {
        let reply = command(&f, &repo, "native", action)
            .args(["--adapter", "ctest"])
            .output()
            .unwrap();
        assert_eq!(reply.status.code(), Some(code), "{reply:?}");
        let obj: Value = serde_json::from_slice(&reply.stdout).unwrap();
        assert_eq!(obj["diagnosis"], hint.trim());
        if code == 0 {
            assert_eq!(obj["selectors"], json!([]));
        } else {
            assert_eq!(obj["type"], "collection_failed");
            assert_eq!(obj["origin"], "ctest");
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

#[test]
fn empty_registry_advice_never_masks_unknown_tests_or_cmake_errors() {
    let f = Fixture::new(1);
    let repo = project(
        &f,
        "cmake_minimum_required(VERSION 3.21)\nproject(visible NONE)\nenable_testing()\nadd_test(NAME known COMMAND /bin/true)\n",
    );
    let list = command(&f, &repo, "native", &["--json", "test", "list"])
        .args(["--adapter", "ctest"])
        .output()
        .unwrap();
    let data: Value = serde_json::from_str(&checked(list)).unwrap();
    assert_eq!(data["selectors"], json!(["known"]));
    assert!(data.get("diagnosis").is_none());
    let check_failure = |options: &[&str], expected: &str| {
        let reply = command(&f, &repo, "native", &["--json", "batch", "submit"])
            .args(["--adapter", "ctest"])
            .args(options)
            .output()
            .unwrap();
        assert_eq!(reply.status.code(), Some(2), "{reply:?}");
        let obj: Value = serde_json::from_slice(&reply.stdout).unwrap();
        let why = obj["diagnosis"].as_str().unwrap();
        assert!(why.contains(expected), "{why}");
        assert!(!why.contains("no registered tests"), "{why}");
    };
    check_failure(&["--test", "absent"], "empty or unknown test selection");
    fs::write(repo.join("CMakeLists.txt"),"cmake_minimum_required(VERSION 3.21)\nproject(broken NONE)\nmessage(FATAL_ERROR configuration_broken)\n").unwrap();
    check_failure(&["--all"], "configuration_broken");
    assert_eq!(
        database(&f)
            .query_row("SELECT count(*) FROM batches", [], |row| row
                .get::<_, usize>(0))
            .unwrap(),
        0
    );
}
