use super::*;

const BETA_JAVA: &str = ":beta:testReleaseUnitTest#probe.JavaTest.sameName";
const BETA_KOTLIN: &str = ":beta:testReleaseUnitTest#probe.KotlinTest.sameName";

fn session_project(f: &Fixture) -> PathBuf {
    let (repo, _) = modules::multi(f);
    fs::write(repo.join("gradlew"),r#"#!/bin/sh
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
      "$alpha"|"$beta") task=$1;;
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
if [ "$dry" = 1 ];then
    a='probe.JavaTest.sameName probe.KotlinTest.sameName'
    b="$a"
fi
if [ -n "$b" ];then write "$beta" $b; fi
if [ -n "$a" ];then write "$alpha" $a; fi
"#).unwrap();
    repo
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
    for id in [JAVA, BETA_JAVA, KOTLIN, BETA_KOTLIN] {
        assert_eq!(all[id].0.occupancy_id, all[JAVA].0.occupancy_id);
        assert_eq!(all[id].1.outcome, Outcome::Passed);
    }
}
