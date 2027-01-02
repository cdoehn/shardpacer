use super::*;

const BETA_JAVA: &str = ":beta:testReleaseUnitTest#probe.JavaTest.sameName";
const BETA_KOTLIN: &str = ":beta:testReleaseUnitTest#probe.KotlinTest.sameName";

fn session_project(f: &Fixture) -> PathBuf {
    let (repo, _) = modules::multi(f);
    fs::write(repo.join("gradlew"), SESSION_WRAPPER).unwrap();
    repo
}

const SESSION_WRAPPER: &str = r#"#!/bin/sh
set -eu
alpha=:alpha:testDebugUnitTest
beta=:beta:testReleaseUnitTest
echo "arguments $*"
task=
a=''
b=''
dry=0
while test "$#" -gt 0;do
    case "$1" in
      "$alpha") task=$1; seen_a=1;;
      "$beta") task=$1; seen_b=1;;
      --test-dry-run) dry=1;;
      --tests)
        shift
        case "$task" in
          "$alpha") a="$a $1";;
          "$beta") b="$b $1";;
          *) exit 61;;
        esac;;
    esac
    shift
done
write() {
    task=$1
    out="/work/generated/$task"
    shift
    /shardpacer runner-android-report "$task" "$out"
    mkdir -p "$out"
    n=0
    body=''
    skip=0
    mark=''
    if [ "$dry" = 1 ]; then mark='<skipped/>'; fi
    for name in "$@"; do
        case "$name" in
            probe.JavaTest.sameName) class=JavaTest;;
            probe.KotlinTest.sameName) class=KotlinTest;;
            *) exit 62;;
        esac
        n=$((n+1))
        skip=$((skip+dry))
        body="$body<testcase classname=\"probe.$class\" name=\"sameName\" time=\"0.001\">$mark</testcase>"
    done
    printf '<testsuite tests="%s" failures="0" errors="0" skipped="%s">%s</testsuite>' "$n" "$skip" "$body" > "$out/TEST-local.xml"
}
full='probe.JavaTest.sameName probe.KotlinTest.sameName'
if [ "${seen_a:-0}" = 1 ] && [ -z "$a" ]; then a="$full"; fi
if [ "${seen_b:-0}" = 1 ] && [ -z "$b" ]; then b="$full"; fi
if [ -n "$b" ];then write "$beta" $b; fi
if [ -n "$a" ];then write "$alpha" $a; fi
"#;

fn plain_session(f: &Fixture) -> PathBuf {
    let dir = gradle::plain_project(f, &[":alpha:test", ":beta:test"]);
    let script = SESSION_WRAPPER
        .replace(":alpha:testDebugUnitTest", ":alpha:test")
        .replace(":beta:testReleaseUnitTest", ":beta:test");
    fs::write(dir.join("gradlew"), script).unwrap();
    dir
}

#[test]
fn plain_gradle_jvm_session_filters_each_task_and_rejects_a_missing_report() {
    let f = Fixture::new(1);
    let dir = plain_session(&f);
    let submit = || {
        checked(
            command(&f, &dir, "plain", &["batch", "submit"])
                .args([
                    "--adapter",
                    "gradle-jvm",
                    "--single-session",
                    "--test",
                    ":alpha:test#probe.JavaTest.sameName",
                    "--test",
                    ":beta:test#probe.KotlinTest.sameName",
                ])
                .output()
                .unwrap(),
        )
    };
    let id = submit();
    session_exit(&f, "wait", &id, 0);
    let db = database(&f);
    let sql = "SELECT a.start,r.delivery FROM attempts a JOIN results r USING(attempt_id)
        WHERE a.batch_id=? AND r.durable IS NOT NULL";
    let mut statement = db.prepare(sql).unwrap();
    let mut rows = statement.query([id.trim()]).unwrap();
    let mut occupancies = std::collections::BTreeSet::new();
    let mut members = 0;
    while let Some(row) = rows.next().unwrap() {
        let start: Start = serde_json::from_str(&row.get::<_, String>(0).unwrap()).unwrap();
        let finish: Finish = serde_json::from_str(&row.get::<_, String>(1).unwrap()).unwrap();
        let args = fs::read_to_string(
            f.root
                .join("controller/objects")
                .join(&finish.artifacts["stdout"].sha256),
        )
        .unwrap();
        assert!(args.contains(":alpha:test --rerun --tests probe.JavaTest.sameName :beta:test --rerun --tests probe.KotlinTest.sameName"),"{args}");
        assert_eq!(finish.outcome, Outcome::Passed);
        occupancies.insert(start.occupancy_id);
        members += 1;
    }
    assert_eq!((members, occupancies.len()), (2, 1));
    let path = dir.join("gradlew");
    let script = fs::read_to_string(&path).unwrap().replace(
        r#"write "$beta" $b"#,
        r#"if [ "$dry" = 1 ]; then write "$beta" $b; fi"#,
    );
    fs::write(&path, script).unwrap();
    let bad = submit();
    session_exit(&f, "wait", &bad, 3);
    let winners: i64 = db
        .query_row(
            "SELECT count(*) FROM winners WHERE batch_id=?",
            [bad.trim()],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(winners, 0);
}

#[test]
fn android_session_binds_each_task_filter_and_reuses_the_saved_mode() {
    let f = Fixture::new(1);
    let dir = session_project(&f);
    crate::planning::cli(&f, &["config", "set", "bundle_max_tests", "1"]);
    let batch = invoke(
        &f,
        &dir,
        "alpha",
        &["batch", "submit"],
        &["--single-session", "--test", BETA_KOTLIN, "--test", JAVA],
    );
    let results = reports(&f, &batch, 0);
    assert_eq!(results.len(), 2);
    for id in [JAVA, BETA_KOTLIN] {
        let (start, finish, log) = &results[id];
        assert_eq!(start.occupancy_id, results[JAVA].0.occupancy_id);
        assert!(log.contains(":alpha:testDebugUnitTest --rerun --tests probe.JavaTest.sameName :beta:testReleaseUnitTest --rerun --tests probe.KotlinTest.sameName"),"{log}");
        assert_eq!(finish.adapter_report.as_ref().unwrap()["gradle_methods"], 2);
    }
    let show = crate::planning::cli(&f, &["--json", "batch", "show", batch.trim()]);
    assert_eq!(
        serde_json::from_str::<Value>(&show).unwrap()["submission"]["single_session"],
        true
    );
    crate::planning::cli(&f, &["batch", "save-profile", batch.trim(), "all-jvm"]);
    f.stop_controller();
    f.start_controller();
    let next = crate::planning::cli(
        &f,
        &[
            "batch",
            "submit",
            "--repo",
            dir.to_str().unwrap(),
            "--snapshot",
            "WORKTREE",
            "--profile",
            "all-jvm",
            "--all",
        ],
    );
    let all = reports(&f, &next, 0);
    assert_eq!(all.len(), 4);
    let read = |id: &str| {
        let record: String = database(&f)
            .query_row(
                "SELECT program FROM prepared_batches WHERE batch_id=?",
                [id.trim()],
                |r| r.get(0),
            )
            .unwrap();
        serde_json::from_str::<shardpacer::flow::Program>(&record).unwrap()
    };
    let subset = read(&batch);
    let complete = read(&next);
    assert!(subset.gradle_selection.is_none());
    assert!(complete.gradle_selection.is_some());
    let mut legacy = serde_json::to_value(&complete).unwrap();
    legacy.as_object_mut().unwrap().remove("gradle_selection");
    let restored: shardpacer::flow::Program = serde_json::from_value(legacy).unwrap();
    assert!(restored.gradle_selection.is_none());
    assert_eq!(restored.fingerprint, subset.fingerprint);
    for id in [JAVA, BETA_JAVA, KOTLIN, BETA_KOTLIN] {
        assert_eq!(all[id].0.occupancy_id, all[JAVA].0.occupancy_id);
        assert_eq!(all[id].1.outcome, Outcome::Passed);
        let args = &all[id].2;
        assert!(
            args.contains(":alpha:testDebugUnitTest --rerun :beta:testReleaseUnitTest --rerun"),
            "{args}"
        );
        assert!(!args.contains("--tests"), "{args}");
    }
}

#[test]
fn android_session_explicit_full_set_is_still_filtered() {
    let f = Fixture::new(1);
    let dir = session_project(&f);
    let batch = invoke(
        &f,
        &dir,
        "alpha",
        &["batch", "submit"],
        &[
            "--single-session",
            "--test",
            JAVA,
            "--test",
            BETA_JAVA,
            "--test",
            KOTLIN,
            "--test",
            BETA_KOTLIN,
        ],
    );
    let all = reports(&f, &batch, 0);
    assert_eq!(all.len(), 4);
    for (_, _, args) in all.values() {
        assert_eq!(
            args.matches("--tests probe.JavaTest.sameName").count(),
            2,
            "{args}"
        );
        assert_eq!(
            args.matches("--tests probe.KotlinTest.sameName").count(),
            2,
            "{args}"
        );
    }
}

fn session_exit(f: &Fixture, verb: &str, batch: &str, expected: i32) {
    let output = Command::new(binary())
        .arg("--server")
        .arg(&f.socket)
        .args(["batch", verb, batch.trim()])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(expected), "{output:?}");
}

fn remains_closed(f: &Fixture, batch: &str, code: i32, late_results: usize) {
    crate::collection::await_value(f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    f.stop_controller();
    f.start_controller();
    session_exit(f, "wait", batch, code);
    let db = database(f);
    let count = |sql| {
        db.query_row(sql, [batch.trim()], |r| r.get::<_, usize>(0))
            .unwrap()
    };
    assert_eq!(count("SELECT count(*) FROM attempts WHERE batch_id=?"), 4);
    assert_eq!(
        count("SELECT count(*) FROM pytest_retries WHERE batch_id=?"),
        0
    );
    assert_eq!(
        count("SELECT count(*) FROM winners WHERE batch_id=?"),
        late_results
    );
}

#[test]
fn android_session_rejects_an_ambiguous_build_before_admission() {
    let f = Fixture::new(1);
    let (repo, path) = modules::multi(&f);
    fs::write(repo.join("gradlew"), "#!/bin/sh\nexit 123\n").unwrap();
    let mut profile: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    profile["modules"][1] = profile["modules"][0].clone();
    fs::write(path, profile.to_string()).unwrap();
    let out = command(&f, &repo, "alpha", &["batch", "submit"])
        .args([
            "--adapter",
            "android-jvm",
            "--all",
            "--single-session",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let error: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(error["type"], "collection_failed");
    assert!(
        error["diagnosis"]
            .as_str()
            .unwrap()
            .contains("duplicate local Gradle task"),
        "{error}"
    );
    crate::collection::await_value(&f, "SELECT count(*) FROM batches", 0);
}

#[test]
fn android_session_missing_one_task_report_never_confirms_a_partial_selection() {
    let f = Fixture::new(1);
    let repo = session_project(&f);
    let wrapper = repo.join("gradlew");
    let script = fs::read_to_string(&wrapper).unwrap().replace(
        r#"write "$beta" $b"#,
        r#"if [ "$dry" = 1 ]; then write "$beta" $b; fi"#,
    );
    fs::write(wrapper, script).unwrap();
    let id = invoke(
        &f,
        &repo,
        "alpha",
        &["batch", "submit"],
        &["--single-session", "--all"],
    );
    crate::collection::await_value(&f, "SELECT count(*) FROM batch_terminal", 1);
    session_exit(&f, "wait", &id, 3);
    remains_closed(&f, &id, 3, 0);
    crate::collection::await_value(
        &f,
        "SELECT count(*) FROM results WHERE json_extract(delivery,'$.outcome')='infrastructure_error'",
        4,
    );
}

#[test]
fn android_session_batch_cancel_precedes_late_method_results() {
    interrupt_session(false, false);
}

#[test]
fn android_session_process_abort_never_creates_a_replacement() {
    interrupt_session(true, false);
}

#[test]
fn plain_gradle_jvm_session_abort_is_final_after_restart() {
    interrupt_session(true, true);
}

fn interrupt_session(kill_process: bool, plain: bool) {
    use shardpacer::protocol::{Reply, Request};
    let barrier = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    barrier.set_nonblocking(true).unwrap();
    let f = Fixture::new(1);
    let (repo, profile, adapter) = if plain {
        (plain_session(&f), "plain", "gradle-jvm")
    } else {
        (session_project(&f), "alpha", "android-jvm")
    };
    let wrapper = repo.join("gradlew");
    let script = fs::read_to_string(&wrapper).unwrap()
        .replace("#!/bin/sh","#!/bin/bash")
        .replace("write() {",&format!("if [ \"$dry\" = 0 ];then\nexec 3<>/dev/tcp/127.0.0.1/{}\nprintf A >&3\nread -r -t 45 reply <&3\nfi\nwrite() {{",barrier.local_addr().unwrap().port()));
    fs::write(wrapper, script).unwrap();
    let id = checked(
        command(&f, &repo, profile, &["batch", "submit"])
            .args(["--adapter", adapter, "--single-session", "--all"])
            .output()
            .unwrap(),
    );
    let mut process = crate::planning::step(&barrier, b'A');
    crate::collection::await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 1);
    if kill_process {
        let attempt: String = database(&f)
            .query_row(
                "SELECT attempt_id FROM attempts WHERE batch_id=? ORDER BY rowid DESC LIMIT 1",
                [id.trim()],
                |r| r.get(0),
            )
            .unwrap();
        let reply = f.call(&Request::RunnerAbort {
            attempt_id: attempt.try_into().unwrap(),
            reason: "stop the shared session".into(),
        });
        assert!(matches!(reply, Reply::RunnerAttempt { .. }), "{reply:?}");
    } else {
        // A terminal decision can precede the receipts from an already granted invocation.
        session_exit(&f, "cancel", &id, 4);
        session_exit(&f, "wait", &id, 4);
        std::io::Write::write_all(&mut process, b"finish\n").unwrap();
    }
    assert_eq!(std::io::Read::read(&mut process, &mut [0]).unwrap(), 0);
    crate::collection::await_value(&f, "SELECT count(*) FROM results", 4);
    crate::collection::await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    if kill_process {
        let counts: (usize,usize) = database(&f).query_row(
            "SELECT (SELECT count(*) FROM pytest_retries),(SELECT count(*) FROM batch_terminal)",[], |r|Ok((r.get(0)?,r.get(1)?))).unwrap();
        assert_eq!(counts, (0, 1));
    }
    remains_closed(&f, &id, 4, if kill_process { 0 } else { 4 });
}

// Compare Gradle's test listener with the adapter's independent JUnit receipts.
// The fixture uses a single Gradle worker, so task and method events are ordered.
fn native_session(f: &Fixture, repo: &Path, subset: bool) -> BTreeMap<String, String> {
    let mut run = reference::gradle(repo, f);
    run.arg("--continue");
    for id in [JAVA, BETA_KOTLIN] {
        let (task, method) = id.split_once('#').unwrap();
        run.args([task, "--rerun"]);
        if subset {
            run.args(["--tests", method]);
        }
    }
    let started = std::time::Instant::now();
    let output = run.output().unwrap();
    let elapsed = started.elapsed();
    let log = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        output.status.code(),
        Some(if subset { 0 } else { 1 }),
        "{log}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let mut task = None;
    let mut cases = BTreeMap::new();
    let mut unit_tasks = Vec::new();
    for line in log.lines() {
        if let Some(path) = line.strip_prefix("task-start ") {
            task = Some(path);
        }
        // Only Test.doFirst emits this marker. Java compilation tasks
        // also have names ending in UnitTest.
        if line.starts_with("task-ms ") {
            unit_tasks.push(task.expect("missing task start"));
        }
        if let Some(entry) = line.strip_prefix("case-end ") {
            let (method, status) = entry.rsplit_once(' ').unwrap();
            let id = format!(
                "{}#{method}",
                task.expect("method must belong to the active task")
            );
            assert!(cases.insert(id, status.to_owned()).is_none());
        }
    }
    assert_eq!(
        unit_tasks,
        [":alpha:testDebugUnitTest", ":beta:testReleaseUnitTest"]
    );
    assert_eq!(
        log.lines().filter(|l| l.starts_with("wrapper-ms ")).count(),
        1
    );
    let stamp = |prefix: &str| {
        log.lines()
            .find_map(|s| s.strip_prefix(prefix))
            .unwrap()
            .parse::<i64>()
            .unwrap()
    };
    let preparation = stamp("task-ms ") - stamp("wrapper-ms ");
    eprintln!(
        "Direct Gradle subset={subset} methods={} starts=1 prepare_ms={preparation} wrapper_ms={}",
        cases.len(),
        elapsed.as_millis()
    );
    cases
}

#[test]
fn android_session_real_compare_full_and_filtered_two_task_gradle_runs() {
    let _guard = GRADLE_CACHE.lock().unwrap();
    let f = Fixture::new(1);
    let (repo, _) = modules::multi(&f);
    bundles::clock_wrapper(&repo);
    let build = repo.join("build.gradle");
    let script = fs::read_to_string(&build).unwrap();
    // Require --continue to reach the second module after the first real failure.
    fs::write(
        build,
        script.replace(
            r#"ignoreFailures = project.name == "alpha""#,
            "ignoreFailures = false",
        ),
    )
    .unwrap();
    // A class-level @Ignore creates a synthetic JUnit case. Supplying
    // individual --tests arguments can drop that case from a complete run.
    fs::write(
        repo.join("beta/src/test/java/probe/IgnoredBaseTest.java"),
        r#"package probe;
        @org.junit.Ignore
        public class IgnoredBaseTest {
            @org.junit.Test public void unused() { throw new AssertionError(); }
        }"#,
    )
    .unwrap();
    let java = repo.join("beta/src/test/java/probe/JavaTest.java");
    let source = fs::read_to_string(&java).unwrap();
    fs::write(
        java,
        source.replace("@Test public", "@org.junit.Ignore @Test public"),
    )
    .unwrap();

    let run = |mode, options: &[&str], code| {
        let started = std::time::Instant::now();
        let id = invoke(&f, &repo, "alpha", &["batch", "submit"], options);
        let rows = reports(&f, &id, code);
        bundles::record(mode, &rows, 1, started.elapsed());
        rows.into_iter()
            .map(|(name, (_, finish, _))| {
                let result = match finish.outcome {
                    Outcome::Passed
                        if finish.adapter_report.as_ref().unwrap()["android_jvm"]["skipped"]
                            == true =>
                    {
                        "SKIPPED"
                    }
                    Outcome::Passed => "SUCCESS",
                    Outcome::Failed => "FAILURE",
                    other => panic!("unexpected outcome for {name}: {other:?}"),
                };
                (name, result.to_owned())
            })
            .collect::<BTreeMap<_, _>>()
    };
    let subset = run(
        "filtered",
        &["--single-session", "--test", BETA_KOTLIN, "--test", JAVA],
        0,
    );
    let full = run("complete", &["--single-session", "--all"], 1);
    assert_eq!(subset.len(), 2);
    assert_eq!(subset[JAVA], "SUCCESS");
    assert_eq!(subset[BETA_KOTLIN], "SUCCESS");
    assert_eq!(full.len(), 7, "{full:?}");
    assert!(
        full.iter()
            .any(|(id, result)| id.contains("IgnoredBaseTest") && result == "SKIPPED"),
        "{full:?}"
    );
    assert_eq!(full[BETA_JAVA], "SKIPPED");
    assert_eq!(full[BROKEN], "FAILURE");
    assert_eq!(
        full[":beta:testReleaseUnitTest#probe.KotlinTest.intentionalFailure"],
        "FAILURE"
    );
    for module in ["alpha", "beta"] {
        assert!(!repo.join(module).join("build").exists());
    }
    assert!(!repo.join(".gradle").exists());
    // Direct runs create build products and must follow both WORKTREE snapshots.
    assert_eq!(native_session(&f, &repo, true), subset);
    assert_eq!(native_session(&f, &repo, false), full);
}

fn mismatched_session(f: &Fixture, replace_reports: &str) -> (String, Value) {
    let dir = session_project(f);
    let path = dir.join("gradlew");
    let script = fs::read_to_string(&path).unwrap();
    // Discovery is correct. Execution claims success but changes its XML.
    fs::write(
        &path,
        format!("{script}\nif [ \"$dry\" = 0 ]; then\n{replace_reports}\nfi\nexit 0\n"),
    )
    .unwrap();
    let id = invoke(
        f,
        &dir,
        "alpha",
        &["batch", "submit"],
        &["--all", "--single-session"],
    );
    session_exit(f, "wait", &id, 3);
    // The first infrastructure error closes the batch. The remaining
    // deliveries can still be persisting their mandatory artifacts.
    crate::collection::await_value(
        f,
        "SELECT count(*) FROM results WHERE durable IS NOT NULL",
        4,
    );
    let response = Command::new(binary())
        .arg("--server")
        .arg(&f.socket)
        .args(["--json", "batch", "attempts", id.trim()])
        .output()
        .unwrap();
    assert!(response.status.success(), "{response:?}");
    let ledger: Value = serde_json::from_slice(&response.stdout).unwrap();
    let attempts = ledger["attempts"].as_array().unwrap();
    assert_eq!(attempts.len(), 4, "{ledger}");
    assert!(
        attempts
            .iter()
            .all(|row| row["outcome"] == "infrastructure_error"),
        "{ledger}"
    );
    (id, ledger)
}

#[test]
fn junit_mismatch_identifies_a_class_setup_failure_and_rejects_all_receipts() {
    let f = Fixture::new(1);
    let (id, ledger) = mismatched_session(
        &f,
        r#"
cat > "/work/generated/$beta/TEST-local.xml" <<'XML'
<testsuite tests="1" failures="1" errors="0" skipped="0">
  <testcase classname="probe.JavaTest" name="classMethod" time="0">
    <failure message="Failed to fetch maven artifact org.demo:sample:1.2.3">
      at MavenArtifactFetcher.java:129
      Caused by: java.io.IOException: Server returned HTTP response code: 429 for URL: https://example.invalid/private
    </failure>
  </testcase>
</testsuite>
XML"#,
    );
    for row in ledger["attempts"].as_array().unwrap() {
        let diag = row["diagnosis"].as_str().unwrap();
        for part in [
            ":beta:testReleaseUnitTest",
            "expected 2, reported 1",
            "probe.KotlinTest.sameName",
            "probe.JavaTest.classMethod",
            "class setup",
            "HTTP 429",
            "org.demo:sample:1.2.3",
            "maven_repository",
            "gradle_user_home",
        ] {
            assert!(diag.contains(part), "{part} missing in {diag}");
        }
        assert!(!diag.contains("example.invalid"), "{diag}");
    }
    remains_closed(&f, &id, 3, 0);
}

#[test]
fn junit_mismatch_separates_duplicate_missing_and_extra_cases_by_task() {
    let f = Fixture::new(1);
    let (id, ledger) = mismatched_session(
        &f,
        r#"
cat > "/work/generated/$alpha/TEST-local.xml" <<'XML'
<testsuite tests="2" failures="0" errors="0" skipped="0">
  <testcase classname="probe.JavaTest" name="sameName" time="0"/>
  <testcase classname="probe.JavaTest" name="sameName" time="0"/>
</testsuite>
XML
cat > "/work/generated/$beta/TEST-local.xml" <<'XML'
<testsuite tests="3" failures="0" errors="0" skipped="0">
  <testcase classname="probe.JavaTest" name="sameName" time="0"/>
  <testcase classname="probe.KotlinTest" name="sameName" time="0"/>
  <testcase classname="probe.Other" name="newMethod" time="0"/>
</testsuite>
XML"#,
    );
    let mut tasks = BTreeMap::new();
    for row in ledger["attempts"].as_array().unwrap() {
        let diag = row["diagnosis"].as_str().unwrap();
        let name = row["selector"].as_str().unwrap();
        let (task, _) = name.split_once('#').unwrap();
        assert!(diag.contains(task), "{diag}");
        let record: String = database(&f)
            .query_row(
                "SELECT delivery FROM results WHERE attempt_id=?",
                [row["attempt_id"].as_str().unwrap()],
                |r| r.get(0),
            )
            .unwrap();
        let delivery: Value = serde_json::from_str(&record).unwrap();
        let hint = &delivery["adapter_report"]["build_failure"];
        assert_eq!(hint["task"], task);
        let diff = &hint["junit"];
        assert_eq!(diff["expected"], 2);
        if task.starts_with(":alpha:") {
            assert!(
                diag.contains("duplicate") && diag.contains("expected 2, reported 2"),
                "{diag}"
            );
            assert_eq!(diff["reported"], 2);
            assert_eq!(diff["missing"][0], "probe.KotlinTest.sameName");
            assert_eq!(diff["duplicates"][0], "probe.JavaTest.sameName");
        } else {
            assert!(
                diag.contains("extra") && diag.contains("expected 2, reported 3"),
                "{diag}"
            );
            assert_eq!(diff["reported"], 3);
            assert_eq!(diff["extra"][0], "probe.Other.newMethod");
        }
        *tasks.entry(task).or_insert(0) += 1;
    }
    assert_eq!(tasks.into_values().collect::<Vec<_>>(), [2, 2]);
    remains_closed(&f, &id, 3, 0);
}

#[test]
fn junit_mismatch_limits_examples_and_omits_sensitive_text_in_both_cli_views() {
    let f = Fixture::new(1);
    let (id, ledger) = mismatched_session(
        &f,
        r#"
cat > "/work/generated/$alpha/TEST-local.xml" <<'XML'
<testsuite tests="7" failures="1" errors="0" skipped="0">
  <testcase classname="probe.JavaTest" name="classMethod" time="0">
    <failure message="Failed to fetch maven artifact user:password:fake">
      java.io.IOException at MavenArtifactFetcher.java:129 https://example.invalid/path?token=hidden
    </failure>
  </testcase>
  <testcase classname="probe.Suite" name="https://invalid.example/path" time="0"/>
  <testcase classname="probe.Suite" name="password=hidden" time="0"/>
  <testcase classname="probe.Suite" name="new1" time="0"/>
  <testcase classname="probe.Suite" name="new2" time="0"/>
  <testcase classname="probe.Suite" name="new3" time="0"/>
  <testcase classname="probe.Suite" name="new4" time="0"/>
</testsuite>
XML"#,
    );
    let plain = Command::new(binary())
        .arg("--server")
        .arg(&f.socket)
        .args(["batch", "attempts", id.trim()])
        .output()
        .unwrap();
    assert!(plain.status.success(), "{plain:?}");
    let normal = String::from_utf8(plain.stdout).unwrap();
    let diagnoses = &ledger["infrastructure_failures"];
    assert_eq!(diagnoses.as_array().unwrap().len(), 1);
    let diagnosis = diagnoses[0]["diagnosis"].as_str().unwrap();
    assert!(normal.contains(diagnosis), "{normal}");
    assert!(
        diagnosis.contains("expected 2, reported 7") && diagnosis.contains("probe.Suite.new2"),
        "{diagnosis}"
    );
    let attempt = ledger["attempts"][0]["attempt_id"].as_str().unwrap();
    let details = Command::new(binary())
        .arg("--server")
        .arg(&f.socket)
        .args(["--json", "attempt", "show", attempt])
        .output()
        .unwrap();
    assert!(details.status.success(), "{details:?}");
    let record: Value = serde_json::from_slice(&details.stdout).unwrap();
    let hint = &record["record"]["result"]["adapter_report"]["build_failure"]["junit"];
    assert_eq!(hint["extra"].as_array().unwrap().len(), 3);
    for secret in [
        "probe.Suite.new3",
        "example.invalid",
        "invalid.example",
        "hidden",
        "password",
        "HTTP 429",
    ] {
        assert!(
            !normal.contains(secret)
                && !ledger.to_string().contains(secret)
                && !hint.to_string().contains(secret),
            "{secret} in {diagnosis}"
        );
    }
}

#[test]
fn junit_mismatch_distinguishes_a_missing_method_from_a_same_size_substitution() {
    let f = Fixture::new(1);
    let (_id, ledger) = mismatched_session(
        &f,
        r#"
cat > "/work/generated/$alpha/TEST-local.xml" <<'XML'
<testsuite tests="1" failures="0" errors="0" skipped="0">
  <testcase classname="probe.JavaTest" name="sameName" time="0"/>
</testsuite>
XML
cat > "/work/generated/$beta/TEST-local.xml" <<'XML'
<testsuite tests="2" failures="0" errors="0" skipped="0">
  <testcase classname="probe.KotlinTest" name="sameName" time="0"/>
  <testcase classname="probe.JavaTest" name="replaced" time="0"/>
</testsuite>
XML"#,
    );
    let groups = ledger["infrastructure_failures"].as_array().unwrap();
    assert_eq!(groups.len(), 2, "{ledger}");
    for group in groups {
        assert_eq!(group["count"], 2);
        let text = group["diagnosis"].as_str().unwrap();
        if text.contains(":alpha:testDebugUnitTest") {
            assert!(
                text.contains("expected 2, reported 1")
                    && text.contains("missing probe.KotlinTest.sameName"),
                "{text}"
            );
        } else {
            for part in [
                ":beta:testReleaseUnitTest",
                "expected 2, reported 2",
                "missing probe.JavaTest.sameName",
                "extra probe.JavaTest.replaced",
            ] {
                assert!(text.contains(part), "{text}");
            }
        }
        assert!(
            !text.contains("Maven") && !text.contains("class setup"),
            "{text}"
        );
    }
}

fn download_summary(f: &Fixture, id: &str, exit: i32) -> String {
    let read = |verb: &str, code| {
        let output = Command::new(binary())
            .arg("--server")
            .arg(&f.socket)
            .args(["--json", "batch", verb, id.trim()])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(code), "{output:?}");
        let record: Value = serde_json::from_slice(&output.stdout).unwrap();
        record["diagnosis"]
            .as_str()
            .unwrap_or_else(|| panic!("{record}"))
            .to_owned()
    };
    let initial = read("wait", exit);
    // The first wait may also mention slots that still need to close.
    crate::collection::await_value(f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    let summary = read("show", 0);
    assert!(
        !summary.is_empty() && initial.ends_with(&summary),
        "{initial} / {summary}"
    );
    assert_eq!(read("wait", exit), summary);
    summary
}

#[test]
fn gradle_download_summary_counts_maven_failures_and_preserves_each_reason() {
    let f = Fixture::new(1);
    let repo = session_project(&f);
    let wrapper = repo.join("gradlew");
    let script = fs::read_to_string(&wrapper).unwrap();
    let reason = "java.lang.AssertionError: Failed to fetch maven artifact org.demo:runtime:1.2.3";
    fs::write(wrapper,format!(r#"{script}
if [ "$dry" = 0 ];then
  echo 'Downloading https://guest:pass@example.invalid/private/gradle-8.10.2-bin.zip?token=hidden'
  cat > "/work/generated/$alpha/TEST-local.xml" <<'XML'
<testsuite tests="2" failures="2" errors="0" skipped="0">
  <testcase classname="probe.JavaTest" name="sameName" time="0"><failure message="{reason}"/></testcase>
  <testcase classname="probe.KotlinTest" name="sameName" time="0"><failure message="{reason}"/></testcase>
</testsuite>
XML
fi"#)).unwrap();
    let id = invoke(
        &f,
        &repo,
        "alpha",
        &["batch", "submit"],
        &["--all", "--single-session"],
    );
    let summary = download_summary(&f, &id, 1);
    for expected in [
        "org.demo:runtime:1.2.3",
        "2 tests on 1 runner",
        "maven_repository",
        "gradle-8.10.2-bin.zip",
        "gradle_user_home",
        "matching distribution",
    ] {
        assert!(summary.contains(expected), "{summary}");
    }
    for private in ["guest", "hidden", "example.invalid", "https://"] {
        assert!(!summary.contains(private), "{summary}");
    }
    // AK-199. The human-readable show command wraps the batch, whereas
    // --json returns it directly. The diagnostic fields must agree.
    for json in [false, true] {
        let read = |action: &str, code| {
            let mut command = Command::new(binary());
            command.arg("--server").arg(&f.socket);
            if json {
                command.arg("--json");
            }
            let output = command.args(["batch", action, id.trim()]).output().unwrap();
            assert_eq!(output.status.code(), Some(code), "{output:?}");
            serde_json::from_slice::<Value>(&output.stdout).unwrap()
        };
        let show = read("show", 0);
        let batch = if json { &show } else { &show["batch"] };
        assert_eq!(batch["diagnosis"], summary);
        assert_eq!(read("wait", 1)["diagnosis"], summary);
        let results = read("results", 0);
        let attempts = read("attempts", 0);
        let failed: Vec<_> = results["results"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| row["outcome"] == "failed")
            .collect();
        assert_eq!(failed.len(), 2, "{results}");
        for row in failed {
            assert_eq!(row["reason"], reason);
            let attempt = attempts["attempts"]
                .as_array()
                .unwrap()
                .iter()
                .find(|a| a["attempt_id"] == row["attempt_id"])
                .unwrap();
            assert!(
                attempt["diagnosis"]
                    .as_str()
                    .unwrap()
                    .contains(":alpha:testDebugUnitTest"),
                "{attempt}"
            );
        }
    }
    let rows = reports(&f, &id, 1);
    assert_eq!(rows[JAVA].1.reason.as_deref(), Some(reason));
    assert_eq!(rows[KOTLIN].1.reason.as_deref(), Some(reason));
    assert_eq!(rows[BETA_JAVA].1.outcome, Outcome::Passed);
}

#[test]
fn gradle_download_summary_on_success_respects_the_configured_profile() {
    let f = Fixture::new(1);
    let repo = session_project(&f);
    let profile = f.root.join("runner/environments/alpha/android-jvm.json");
    let mut data: Value = serde_json::from_slice(&fs::read(&profile).unwrap()).unwrap();
    data.as_object_mut().unwrap().remove("gradle_user_home");
    let original = serde_json::to_vec(&data).unwrap();
    fs::write(&profile, &original).unwrap();
    let wrapper = repo.join("gradlew");
    let script = fs::read_to_string(&wrapper).unwrap();
    fs::write(
        &wrapper,
        format!(
            r#"{script}
case "$*" in *--offline*) exit 92;; esac
echo 'Downloading https://example.invalid/path/gradle-8.10.2-bin.zip'
echo 'Downloading https://example.invalid/path/gradle-8.10.2-bin.zip'
"#
        ),
    )
    .unwrap();
    let id = invoke(&f, &repo, "alpha", &["batch", "submit"], &["--all"]);
    let summary = download_summary(&f, &id, 0);
    assert_eq!(
        summary.matches("gradle-8.10.2-bin.zip").count(),
        1,
        "{summary}"
    );
    assert!(summary.contains("fresh Gradle home") && !summary.contains("example.invalid"));
    assert_eq!(fs::read(&profile).unwrap(), original);
    let rows = reports(&f, &id, 0);
    assert_eq!(rows.len(), 4);
    for (_, (_, finish, log)) in rows {
        assert!(log.contains("Downloading https://example.invalid"));
        assert_eq!(
            finish.adapter_report.unwrap()["gradle_distribution"]["prepared"],
            false
        );
    }
    f.stop_controller();
    f.start_controller();
    assert_eq!(download_summary(&f, &id, 0), summary);
}

#[test]
fn junit_reported_zero_is_not_an_unknown_duration() {
    let f = Fixture::new(1);
    let dir = session_project(&f);
    let script = dir.join("gradlew");
    fs::write(
        &script,
        fs::read_to_string(&script).unwrap().replace("0.001", "0"),
    )
    .unwrap();
    let id = invoke(
        &f,
        &dir,
        "alpha",
        &["batch", "submit"],
        &["--single-session", "--test", JAVA],
    );
    assert_eq!(reports(&f, &id, 0).len(), 1);
    let show: Value = serde_json::from_str(&crate::planning::cli(
        &f,
        &["batch", "show", "--json", id.trim()],
    ))
    .unwrap();
    assert_eq!(show["timing"]["execution"]["total_ns"], 0, "{show}");
    assert_eq!(
        show["timing"]["learning"]["junit_reported_zero"], 1,
        "{show}"
    );
    let list = ["timing", "list", "--repo", dir.to_str().unwrap()];
    let text = crate::planning::cli(&f, &list);
    assert!(text.contains("0 s (JUnit report)"), "{text}");
    let raw: Value = serde_json::from_str(&crate::planning::cli(
        &f,
        &[list.as_slice(), &["--json"]].concat(),
    ))
    .unwrap();
    assert_eq!(raw["entries"][0]["runtime"]["nanos"], 0);
    assert_eq!(raw["entries"][0]["junit_reported_zero"], true);
}
