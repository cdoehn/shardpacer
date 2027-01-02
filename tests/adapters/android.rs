mod bundles;
mod diagnostics;
mod gradle;
mod maven;
mod modules;
mod reference;
mod sdk;
mod sessions;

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

// The direct Gradle comparison writes to the shared offline cache.
static GRADLE_CACHE: std::sync::Mutex<()> = std::sync::Mutex::new(());

const JAVA: &str = ":alpha:testDebugUnitTest#probe.JavaTest.sameName";
const KOTLIN: &str = ":alpha:testDebugUnitTest#probe.KotlinTest.sameName";
const BROKEN: &str = ":alpha:testDebugUnitTest#probe.KotlinTest.intentionalFailure";

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("missing Android test prerequisite {name}"))
}

fn project(f: &Fixture) -> PathBuf {
    let dir = f.root.join("Android library");
    fs::create_dir_all(dir.join("gradle/wrapper")).unwrap();
    let wrapper = PathBuf::from(env("SHARDPACER_TEST_GRADLE_WRAPPER"));
    for file in [
        "gradlew",
        "gradle/wrapper/gradle-wrapper.jar",
        "gradle/wrapper/gradle-wrapper.properties",
    ] {
        fs::copy(wrapper.join(file), dir.join(file)).unwrap();
    }
    for (name, data) in [
        (
            "settings.gradle",
            include_str!("../fixtures/android/settings.gradle"),
        ),
        (
            "build.gradle",
            include_str!("../fixtures/android/build.gradle"),
        ),
        (
            "gradle.properties",
            include_str!("../fixtures/android/gradle.properties"),
        ),
    ] {
        fs::write(dir.join(name), data).unwrap();
    }
    for module in ["alpha", "beta"] {
        let src = dir.join(module).join("src");
        for (path, text) in [
            (
                "main/AndroidManifest.xml",
                include_str!("../fixtures/android/src/main/AndroidManifest.xml"),
            ),
            (
                "test/java/probe/JavaTest.java",
                include_str!("../fixtures/android/src/test/java/probe/JavaTest.java"),
            ),
            (
                "test/kotlin/probe/KotlinTest.kt",
                include_str!("../fixtures/android/src/test/kotlin/probe/KotlinTest.kt"),
            ),
            (
                "androidTest/java/probe/DeviceTest.java",
                include_str!("../fixtures/android/src/androidTest/java/probe/DeviceTest.java"),
            ),
        ] {
            let path = src.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
    }
    for module in ["alpha", "beta"] {
        let profile = f.root.join("runner/environments").join(module);
        fs::create_dir_all(&profile).unwrap();
        fs::write(
            profile.join("android-jvm.json"),
            json!({
               "version":1,"module":format!(":{module}"),"variant":"debug","platform":35,
               "build_tools":"35.0.0","jdk":env("SHARDPACER_TEST_JDK"),
               "android_sdk":env("SHARDPACER_TEST_ANDROID_SDK"),
               "gradle_user_home":env("SHARDPACER_TEST_GRADLE_HOME")
            })
            .to_string(),
        )
        .unwrap();
    }
    f.add();
    dir
}

fn invoke(f: &Fixture, dir: &Path, module: &str, action: &[&str], options: &[&str]) -> String {
    checked(
        command(f, dir, module, action)
            .args(["--adapter", "android-jvm"])
            .args(options)
            .output()
            .unwrap(),
    )
}
fn reports(f: &Fixture, batch: &str, exit: i32) -> BTreeMap<String, (Start, Finish, String)> {
    reports_for(f, batch, exit, json!(35))
}
fn reports_for(
    f: &Fixture,
    batch: &str,
    exit: i32,
    platform: Value,
) -> BTreeMap<String, (Start, Finish, String)> {
    let batch = batch.trim();
    let status = Command::new(binary())
        .arg("--server")
        .arg(&f.socket)
        .args(["--json", "batch", "wait", batch])
        .output()
        .unwrap();
    let db = database(f);
    let mut query = db
        .prepare(
            "SELECT a.start,r.delivery FROM attempts a JOIN results r USING(attempt_id)
        WHERE a.batch_id=? AND r.durable IS NOT NULL AND a.grant_sent IS NOT NULL",
        )
        .unwrap();
    let mut reports = BTreeMap::new();
    for row in query
        .query_map([batch], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .unwrap()
    {
        let (start, delivery) = row.unwrap();
        let start: Start = serde_json::from_str(&start).unwrap();
        let finish: Finish = serde_json::from_str(&delivery).unwrap();
        let file = start.selector.clone().unwrap();
        assert_eq!(start.identity.adapter, "android-jvm/v1");
        assert_eq!(file, start.identity.logical_path);
        finish.validate_for(&start).unwrap();
        let content = |name: &str| {
            finish.artifacts.get(name).and_then(|a| {
                fs::read_to_string(f.root.join("controller/objects").join(&a.sha256)).ok()
            })
        };
        assert!(
            finish.outcome.is_test_result(),
            "{file} {finish:?}, diagnostics {:?}",
            content("stderr")
        );
        let stdout = content("stdout").unwrap();
        let report = finish.adapter_report.as_ref().unwrap();
        assert_eq!(report["selector"], file);
        assert_eq!(report["build"]["task"], file.split_once('#').unwrap().0);
        assert_eq!(
            report["android_jvm"]["name"],
            file.split_once('#').unwrap().1
        );
        assert_eq!(report["build"]["platform"], platform);
        assert_eq!(report["build"]["build_tools"], "35.0.0");
        for field in [
            "wrapper_sha256",
            "android_jar_sha256",
            "jdk_sha256",
            "build_tools_sha256",
        ] {
            assert_eq!(report["build"][field].as_str().unwrap().len(), 64);
        }
        if report["android_jvm"]["skipped"] == true {
            assert!(matches!(finish.runtime, Runtime::Incomplete { .. }));
        } else {
            let seconds = report["android_jvm"]["seconds"].as_f64().unwrap();
            let expected = std::time::Duration::from_secs_f64(seconds).as_nanos();
            assert!(
                matches!(finish.runtime,Runtime::Measured{nanos} if u128::from(nanos)==expected)
            );
        }
        assert!(reports.insert(file, (start, finish, stdout)).is_none());
    }
    assert_eq!(status.status.code(), Some(exit), "{status:?} {reports:?}");
    assert_eq!(
        serde_json::from_slice::<Value>(&status.stdout).unwrap()["batch_id"],
        batch
    );
    reports
}

#[test]
fn lists_and_runs_local_kotlin_and_java_without_device_tests_over_ssh() {
    let _guard = GRADLE_CACHE.lock().unwrap();
    let f = Fixture::new(1);
    let dir = project(&f);
    bundles::clock_wrapper(&dir);
    let files = invoke(&f, &dir, "alpha", &["test", "list"], &[]);
    assert_eq!(files.lines().collect::<Vec<_>>(), [JAVA, BROKEN, KOTLIN]);
    assert!(
        !fs::read_dir(f.root.join("runner")).unwrap().any(|e| e
            .unwrap()
            .file_name()
            .as_encoded_bytes()
            .starts_with(b"collect-")),
        "Gradle discovery left a private workspace behind"
    );
    for (phase, limit, expected) in [
        ("learning", "1", 2),
        ("individual", "1", 2),
        ("automatic", "1000", 1),
    ] {
        crate::planning::cli(&f, &["config", "set", "bundle_max_tests", limit]);
        let started = std::time::Instant::now();
        let batch = invoke(
            &f,
            &dir,
            "alpha",
            &["batch", "submit"],
            &["--test", JAVA, "--test", KOTLIN],
        );
        let result = reports(&f, &batch, 0);
        assert_eq!(result.len(), 2);
        for name in [JAVA, KOTLIN] {
            let (_, finish, stdout) = &result[name];
            assert_eq!(finish.outcome, Outcome::Passed);
            assert_eq!(
                finish.adapter_report.as_ref().unwrap()["android_jvm"]["skipped"],
                false
            );
            assert!(stdout.contains("> Task :alpha:testDebugUnitTest"));
            assert!(!stdout.contains(":beta:") && !stdout.contains("AndroidTest"));
        }
        bundles::record(phase, &result, expected, started.elapsed());
        crate::collection::await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    }
    assert!(!dir.join("alpha/build").exists() && !dir.join(".gradle").exists());
}

#[test]
fn respects_project_configuration_cache_during_discovery_and_execution() {
    let _guard = GRADLE_CACHE.lock().unwrap();
    let f = Fixture::new(1);
    let dir = project(&f);
    fs::write(
        dir.join("gradle.properties"),
        // The offline fixture ships aapt2 with Build Tools, not as a Maven artifact.
        include_str!("../fixtures/android/gradle.properties")
            .replace("configuration-cache=false", "configuration-cache=true")
            + "android.aapt2FromMavenOverride=/tools/android/build-tools/35.0.0/aapt2\n",
    )
    .unwrap();
    // AK-183. Both discovery and execution must honor the relocated build
    // directory even when Gradle stores its configuration.
    fs::write(dir.join("alpha/build.gradle"),
        "layout.buildDirectory.set(rootProject.layout.projectDirectory.dir('out/alpha artifacts'))\n").unwrap();
    let batch = invoke(&f, &dir, "alpha", &["batch", "submit"], &["--test", JAVA]);
    let results = reports(&f, &batch, 0);
    assert!(!dir.join("out").exists());
    assert_eq!(results.len(), 1);
    assert_eq!(results[JAVA].1.outcome, Outcome::Passed);
    assert!(!dir.join("alpha/build").exists() && !dir.join(".gradle").exists());
}

// AK-174. Compare a real JUnit skip and the stored logical result after recovery.
#[test]
fn ignored_jvm_method_stays_skipped_when_the_controller_reopens() {
    let _guard = GRADLE_CACHE.lock().unwrap();
    let f = Fixture::new(1);
    let repo = project(&f);
    let java = repo.join("alpha/src/test/java/probe/JavaTest.java");
    let source = fs::read_to_string(&java).unwrap();
    fs::write(
        java,
        source.replace("@Test public", "@org.junit.Ignore @Test public"),
    )
    .unwrap();
    let batch = invoke(&f, &repo, "alpha", &["batch", "submit"], &["--test", JAVA]);
    let result = reports(&f, &batch, 0);
    let finish = &result[JAVA].1;
    assert_eq!(
        finish.adapter_report.as_ref().unwrap()["android_jvm"]["skipped"],
        true
    );
    assert!(matches!(finish.runtime, Runtime::Incomplete { .. }));
    f.stop_controller();
    f.start_controller();
    crate::collection::check_single_outcome(&f, &batch, "skipped");
}
