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
