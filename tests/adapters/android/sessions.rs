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
    interrupt_session(false);
}

#[test]
fn android_session_process_abort_never_creates_a_replacement() {
    interrupt_session(true);
}

fn interrupt_session(kill_process: bool) {
    use shardpacer::protocol::{Reply, Request};
    let barrier = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    barrier.set_nonblocking(true).unwrap();
    let f = Fixture::new(1);
    let repo = session_project(&f);
    let wrapper = repo.join("gradlew");
    let script = fs::read_to_string(&wrapper).unwrap()
        .replace("#!/bin/sh","#!/bin/bash")
        .replace("write() {",&format!("if [ \"$dry\" = 0 ];then\nexec 3<>/dev/tcp/127.0.0.1/{}\nprintf A >&3\nread -r -t 45 reply <&3\nfi\nwrite() {{",barrier.local_addr().unwrap().port()));
    fs::write(wrapper, script).unwrap();
    let id = invoke(
        &f,
        &repo,
        "alpha",
        &["batch", "submit"],
        &["--single-session", "--all"],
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
