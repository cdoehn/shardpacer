use super::*;

// A tiny deterministic Gradle double exercises the real SSH, sandbox, task
// callback and durable delivery path. The native comparison uses Gradle itself.
fn library(f: &Fixture) -> PathBuf {
    let dir = project(f);
    fs::write(dir.join("gradlew"),r#"#!/bin/sh
set -eu
out="/work/results/alpha"
/shardpacer runner-android-report :alpha:testDebugUnitTest "$out"
mkdir -p "$out"
args="$*"
echo "wrapper $args"
skipped=0
mark=''
n=0
body=''
add() {
    n=$((n+1))
    body="$body<testcase classname=\"probe.$1\" name=\"sameName\" time=\"$2\">$mark</testcase>"
}
case "$args" in
    *--test-dry-run*) skipped=2; mark='<skipped/>'; add KotlinTest 0; add JavaTest 0 ;;
    *)
        case "$args" in *'--tests probe.KotlinTest.sameName'*) add KotlinTest 0.002 ;; esac
        case "$args" in *'--tests probe.JavaTest.sameName'*) add JavaTest 0.001 ;; esac
        ;;
esac
printf '<testsuite tests="%s" failures="0" errors="0" skipped="%s">%s</testsuite>' "$n" "$skipped" "$body" > "$out/TEST-local.xml"
"#).unwrap();
    dir
}

#[test]
fn gradle_bundle_shares_one_start_after_learning_and_keeps_each_junit_time() {
    let f = Fixture::new(1);
    let dir = library(&f);
    for known in [false, true] {
        let batch = invoke(&f, &dir, "alpha", &["batch", "submit"], &["--all"]);
        let result = reports(&f, &batch, 0);
        assert_eq!(result.len(), 2);
        let (java, _, _) = &result[JAVA];
        let (kotlin, _, _) = &result[KOTLIN];
        assert_eq!(java.occupancy_id == kotlin.occupancy_id, known);
        assert_ne!(java.key.attempt_id, kotlin.key.attempt_id);
        let count = if known { 2 } else { 1 };
        let mut starts = 0;
        for (method, nanos) in [(JAVA, 1_000_000), (KOTLIN, 2_000_000)] {
            let (_, finish, log) = &result[method];
            assert_eq!(finish.runtime, Runtime::Measured { nanos });
            assert_eq!(finish.outcome, Outcome::Passed);
            assert_eq!(log.matches("--tests ").count(), count);
            let report = finish.adapter_report.as_ref().unwrap();
            assert_eq!(report["gradle_methods"], count);
            starts += usize::from(report["gradle_invocation_nanos"].is_u64());
        }
        assert_eq!(starts, if known { 1 } else { 2 });
        crate::collection::await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    }
}

fn after_learning(f: &Fixture, body: &str) -> (PathBuf, String) {
    let dir = library(f);
    let path = dir.join("gradlew");
    let script=fs::read_to_string(&path).unwrap().replace("#!/bin/sh","#!/bin/bash")
        .replace("echo \"wrapper $args\"", &format!("echo \"wrapper $args\"\ncase \"$args\" in *'--tests '*'--tests '*)\n{body}\n;; esac"));
    fs::write(path, script).unwrap();
    let first = invoke(f, &dir, "alpha", &["batch", "submit"], &["--all"]);
    let cold = reports(f, &first, 0);
    assert_ne!(cold[JAVA].0.occupancy_id, cold[KOTLIN].0.occupancy_id);
    crate::collection::await_value(f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    let batch = invoke(f, &dir, "alpha", &["batch", "submit"], &["--all"]);
    (dir, batch.trim().to_owned())
}

#[test]
fn gradle_bundle_exit_one_keeps_passed_sibling_and_replays_each_result_after_restart() {
    use shardpacer::protocol::{Reply, Request};
    let f = Fixture::new(1);
    let (dir, batch) = after_learning(
        &f,
        r#"
cat > "$out/TEST-local.xml" <<'XML'
<testsuite tests="2" failures="1" errors="0" skipped="0">
<testcase classname="probe.JavaTest" name="sameName" time="0"/>
<testcase classname="probe.KotlinTest" name="sameName" time="0.001"><failure message="intentional"/></testcase>
</testsuite>
XML
exit 1"#,
    );
    let result = reports(&f, &batch, 1);
    assert_eq!(result[JAVA].0.occupancy_id, result[KOTLIN].0.occupancy_id);
    assert_eq!(result[JAVA].1.outcome, Outcome::Passed);
    assert_eq!(result[JAVA].1.runtime, Runtime::Measured { nanos: 0 });
    assert_eq!(result[KOTLIN].1.outcome, Outcome::Failed);
    assert_eq!(result[KOTLIN].1.reason.as_deref(), Some("intentional"));
    crate::collection::await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    f.stop_controller();
    f.start_controller();
    for (_, finish, _) in result.values() {
        let Reply::Ack(ack) = f.call(&Request::Result(finish.clone())) else {
            panic!("identical replay rejected")
        };
        assert_eq!(ack.key, finish.key);
        let mut changed = finish.clone();
        changed.reason = Some("tampered".into());
        assert!(matches!(
            f.call(&Request::Result(changed)),
            Reply::Error { .. }
        ));
    }
    assert_eq!(reports(&f, &batch, 1).len(), 2);
    assert!(!dir.join("results").exists());
}

#[test]
fn gradle_bundle_abort_of_a_member_stops_the_shared_process_and_releases_its_slot() {
    use shardpacer::protocol::{Reply, Request};
    let f = Fixture::new(1);
    let barrier = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    barrier.set_nonblocking(true).unwrap();
    let (_, batch) = after_learning(
        &f,
        &format!(
            "exec 3<>/dev/tcp/127.0.0.1/{}\nprintf A >&3\nread -r -t 45 reply <&3",
            barrier.local_addr().unwrap().port()
        ),
    );
    let mut process = crate::planning::step(&barrier, b'A');
    let db = database(&f);
    let attempt: String = db
        .query_row(
            "SELECT attempt_id FROM attempts WHERE batch_id=? ORDER BY rowid DESC LIMIT 1",
            [&batch],
            |r| r.get(0),
        )
        .unwrap();
    let reply = f.call(&Request::RunnerAbort {
        attempt_id: attempt.try_into().unwrap(),
        reason: "stop shared Gradle".into(),
    });
    assert!(matches!(reply, Reply::RunnerAttempt { .. }), "{reply:?}");
    assert_eq!(std::io::Read::read(&mut process, &mut [0]).unwrap(), 0);
    crate::collection::await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    let mut q = db
        .prepare(
            "SELECT r.delivery FROM attempts a JOIN results r USING(attempt_id) WHERE a.batch_id=?",
        )
        .unwrap();
    let deliveries = q
        .query_map([batch], |r| r.get::<_, String>(0))
        .unwrap()
        .map(|r| serde_json::from_str::<Finish>(&r.unwrap()).unwrap())
        .collect::<Vec<_>>();
    crate::collection::await_value(
        &f,
        "SELECT count(*) FROM batch_terminal WHERE exit_code=4",
        1,
    );
    crate::collection::await_value(&f, "SELECT count(*) FROM pytest_retries", 0);
    assert_eq!(deliveries.len(), 2);
    for finish in deliveries {
        assert_eq!(finish.outcome, Outcome::Aborted);
        assert!(matches!(finish.runtime, Runtime::Incomplete { .. }));
    }
}

/// Measure one invocation once even though both method receipts link the
/// shared Gradle output. Times here describe the real wrapper on this runner.
pub(super) fn clock_wrapper(dir: &Path) {
    let path = dir.join("gradlew");
    let script = fs::read_to_string(&path).unwrap().replacen(
        '\n',
        "\necho \"wrapper-ms $(date +%s%3N)\"\n",
        1,
    );
    fs::write(path, script).unwrap();
    let path = dir.join("build.gradle");
    let script = fs::read_to_string(&path).unwrap().replacen(
        "doFirst {",
        "doFirst {\n                logger.lifecycle('task-ms ' + System.currentTimeMillis())",
        1,
    );
    fs::write(path, script).unwrap();
}

pub(super) fn record(
    mode: &str,
    rows: &BTreeMap<String, (Start, Finish, String)>,
    expected: usize,
    elapsed: std::time::Duration,
) {
    let mut starts = 0;
    let mut preparation = 0;
    let mut wrapper_ms = 0;
    let mut occupancies = std::collections::BTreeSet::new();
    for (start, finish, log) in rows.values() {
        occupancies.insert(start.occupancy_id.as_str());
        let Some(nanos) =
            finish.adapter_report.as_ref().unwrap()["gradle_invocation_nanos"].as_u64()
        else {
            continue;
        };
        assert_eq!(
            log.lines().filter(|s| s.starts_with("wrapper-ms ")).count(),
            1
        );
        let stamp = |prefix: &str| {
            log.lines()
                .find_map(|s| s.strip_prefix(prefix))
                .unwrap()
                .parse::<i64>()
                .unwrap()
        };
        preparation += stamp("task-ms ") - stamp("wrapper-ms ");
        starts += 1;
        wrapper_ms += nanos / 1_000_000;
    }
    assert_eq!(occupancies.len(), expected);
    assert_eq!(starts, expected);
    eprintln!(
        "Gradle {mode} methods={} starts={starts} prepare_ms={preparation} wrapper_ms={wrapper_ms} batch_ms={}",
        rows.len(),
        elapsed.as_millis()
    );
}
