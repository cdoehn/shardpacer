//! Exercise Java and Kotlin without an Android project, SDK or variant.
use super::*;

pub(super) fn plain_project(f: &Fixture, tasks: &[&str]) -> PathBuf {
    let dir = f.root.join("plain java");
    fs::create_dir_all(dir.join("gradle/wrapper")).unwrap();
    let wrapper = PathBuf::from(env("SHARDPACER_TEST_GRADLE_WRAPPER"));
    for file in [
        "gradlew",
        "gradle/wrapper/gradle-wrapper.jar",
        "gradle/wrapper/gradle-wrapper.properties",
    ] {
        fs::copy(wrapper.join(file), dir.join(file)).unwrap();
    }
    let profile = f.root.join("runner/environments/plain");
    fs::create_dir_all(&profile).unwrap();
    let mut data = json!({
        "version":1,"jdk":env("SHARDPACER_TEST_JDK"),
        "gradle_user_home":env("SHARDPACER_TEST_GRADLE_HOME")
    });
    if !tasks.is_empty() {
        data["tasks"] = json!(tasks);
    }
    fs::write(profile.join("gradle-jvm.json"), data.to_string()).unwrap();
    f.add();
    dir
}

fn java_project(f: &Fixture) -> PathBuf {
    let dir = plain_project(f, &[]);
    fs::write(dir.join("settings.gradle"), "rootProject.name = 'plain'").unwrap();
    fs::write(
        dir.join("build.gradle"),
        r#"
plugins { id 'java' }
repositories { mavenCentral() }
dependencies { testImplementation 'junit:junit:4.13.2' }
assert !System.getenv('ANDROID_HOME') && !System.getenv('ANDROID_SDK_ROOT')
"#,
    )
    .unwrap();
    fs::write(
        dir.join("gradle.properties"),
        "org.gradle.jvmargs=-Xmx512m -XX:ActiveProcessorCount=2\n",
    )
    .unwrap();
    let src = dir.join("src/test/java/example");
    fs::create_dir_all(&src).unwrap();
    fs::write(
        src.join("SimpleTest.java"),
        r#"
package example;
import org.junit.*;
public class SimpleTest {
    @Test public void normal() { Assert.assertEquals(4, 2+2); }
    @Ignore @Test public void skipped() { Assert.fail(); }
    @Test public void broken() { Assert.assertEquals(4, 3); }
}
"#,
    )
    .unwrap();
    dir
}

#[test]
fn plain_gradle_jvm_matches_java_without_android() {
    let _guard = GRADLE_CACHE.lock().unwrap();
    let f = Fixture::new(1);
    let dir = java_project(&f);
    let invoke = |action: &[&str], args: &[&str]| {
        checked(
            command(&f, &dir, "plain", action)
                .args(["--adapter", "gradle-jvm"])
                .args(args)
                .output()
                .unwrap(),
        )
    };
    let list = invoke(&["test", "list"], &[]);
    assert_eq!(list.lines().count(), 3);
    let id = invoke(&["batch", "submit"], &["--all", "--single-session"]);
    let batch = |verb: &str| {
        Command::new(binary())
            .arg("--server")
            .arg(&f.socket)
            .args(["--json", "batch", verb, id.trim()])
            .output()
            .unwrap()
    };
    let wait = batch("wait");
    assert_eq!(wait.status.code(), Some(1), "{wait:?}");
    let result: Value = serde_json::from_str(&checked(batch("results"))).unwrap();
    let mut actual = BTreeMap::new();
    for row in result["results"].as_array().unwrap() {
        let name = row["selector"].as_str().unwrap();
        assert!(list.lines().any(|id| id == name));
        assert!(
            actual
                .insert(name.to_owned(), row["outcome"].as_str().unwrap())
                .is_none()
        );
    }
    assert!(!dir.join("build").exists());
    // Read a fresh direct build only after both ShardPacer snapshots have finished.
    let direct = Command::new(dir.join("gradlew"))
        .current_dir(&dir)
        .env("JAVA_HOME", env("SHARDPACER_TEST_JDK"))
        .env("GRADLE_USER_HOME", env("SHARDPACER_TEST_GRADLE_HOME"))
        .env_remove("ANDROID_HOME")
        .env_remove("ANDROID_SDK_ROOT")
        .args([
            "--offline",
            "--no-daemon",
            "--max-workers=1",
            "--no-build-cache",
            ":test",
            "--rerun",
        ])
        .output()
        .unwrap();
    assert_eq!(direct.status.code(), Some(1), "{direct:?}");
    let text = fs::read_to_string(dir.join("build/test-results/test/TEST-example.SimpleTest.xml"))
        .unwrap();
    let doc = roxmltree::Document::parse(&text).unwrap();
    let mut expected = BTreeMap::new();
    for case in doc.descendants().filter(|n| n.has_tag_name("testcase")) {
        let state = if case.children().any(|n| n.has_tag_name("skipped")) {
            "skipped"
        } else if case.children().any(|n| n.has_tag_name("failure")) {
            "failed"
        } else {
            "passed"
        };
        expected.insert(
            format!(
                ":test#example.SimpleTest.{}",
                case.attribute("name").unwrap()
            ),
            state,
        );
    }
    assert_eq!(expected.len(), 3);
    assert_eq!(actual, expected);
}

fn kotlin_project(f: &Fixture) -> PathBuf {
    let repo = plain_project(f, &[":beta:test", ":alpha:test"]);
    fs::write(
        repo.join("settings.gradle"),
        "rootProject.name='plain'\ninclude ':alpha', ':beta'",
    )
    .unwrap();
    fs::write(repo.join("gradle.properties"), "kotlin.compiler.execution.strategy=in-process\norg.gradle.jvmargs=-Xmx768m -XX:ActiveProcessorCount=2\n").unwrap();
    fs::write(
        repo.join("build.gradle"),
        r#"
buildscript {
    repositories { mavenCentral() }
    dependencies {
        classpath 'org.jetbrains.kotlin:kotlin-gradle-plugin:2.1.10'
        // Match the version in the shared offline Gradle test cache.
        classpath 'com.google.code.gson:gson:2.10.1'
    }
}
assert !System.getenv('ANDROID_HOME') && !System.getenv('ANDROID_SDK_ROOT')
subprojects {
    apply plugin: 'org.jetbrains.kotlin.jvm'
    repositories { mavenCentral() }
    dependencies {
        implementation 'org.jetbrains.kotlin:kotlin-stdlib:2.1.10'
        testImplementation 'junit:junit:4.13.2'
    }
    test {
        reports.junitXml.outputLocation.set(layout.buildDirectory.dir("effective reports"))
    }
}
"#,
    )
    .unwrap();
    for module in ["alpha", "beta"] {
        let src = repo.join(module).join("src/test/kotlin/probe");
        fs::create_dir_all(&src).unwrap();
        fs::write(
            src.join("KotlinTest.kt"),
            include_str!("../../fixtures/android/src/test/kotlin/probe/KotlinTest.kt"),
        )
        .unwrap();
        fs::write(
            src.join("Values.kt"),
            r#"
package probe
import org.junit.*
import org.junit.runner.RunWith
import org.junit.runners.Parameterized

@RunWith(Parameterized::class)
class Values(val input: Int) {
    companion object {
        @JvmStatic @Parameterized.Parameters fun inputs() = listOf(2, 4)
    }
    @Test fun even() { Assert.assertEquals(0, input % 2) }
}
"#,
        )
        .unwrap();
    }
    repo
}

#[test]
fn plain_gradle_jvm_matches_kotlin_across_two_modules_and_keeps_subset_exact() {
    let _guard = GRADLE_CACHE.lock().unwrap();
    let f = Fixture::new(1);
    let dir = kotlin_project(&f);
    let invoke = |action: &[&str], args: &[&str]| {
        checked(
            command(&f, &dir, "plain", action)
                .args(["--adapter", "gradle-jvm"])
                .args(args)
                .output()
                .unwrap(),
        )
    };
    let list = invoke(&["test", "list"], &[]);
    assert_eq!(list.lines().count(), 8, "{list}");
    let run = |selection: &[&str], code| {
        let id = invoke(&["batch", "submit"], selection);
        let batch = |verb: &str| {
            Command::new(binary())
                .arg("--server")
                .arg(&f.socket)
                .args(["--json", "batch", verb, id.trim()])
                .output()
                .unwrap()
        };
        let wait = batch("wait");
        assert_eq!(wait.status.code(), Some(code), "{wait:?}");
        let result: Value = serde_json::from_str(&checked(batch("results"))).unwrap();
        let mut actual = BTreeMap::new();
        for row in result["results"].as_array().unwrap() {
            let name = row["selector"].as_str().unwrap();
            assert!(list.lines().any(|id| id == name));
            assert!(
                actual
                    .insert(name.to_owned(), row["outcome"].as_str().unwrap().to_owned())
                    .is_none()
            );
        }
        let db = database(&f);
        let mut stm = db
            .prepare(
                "SELECT a.start,r.delivery FROM attempts a JOIN results r USING(attempt_id)
        WHERE a.batch_id=? AND r.durable IS NOT NULL AND a.grant_sent IS NOT NULL",
            )
            .unwrap();
        let mut rows = stm.query([id.trim()]).unwrap();
        let mut invocation = None;
        let mut count = 0;
        let mut wall_reports = 0;
        while let Some(row) = rows.next().unwrap() {
            let start: Start = serde_json::from_str(&row.get::<_, String>(0).unwrap()).unwrap();
            let finish: Finish = serde_json::from_str(&row.get::<_, String>(1).unwrap()).unwrap();
            finish.validate_for(&start).unwrap();
            assert_eq!(start.identity.adapter, "gradle-jvm/v1");
            assert_eq!(
                &start.occupancy_id,
                invocation.get_or_insert_with(|| start.occupancy_id.clone())
            );
            let report = finish.adapter_report.as_ref().unwrap();
            let (task, method) = start.selector.as_ref().unwrap().split_once('#').unwrap();
            assert_eq!(report["build"]["task"], task);
            assert_eq!(report["gradle_jvm"]["name"], method);
            assert!(report.get("android_jvm").is_none());
            assert!(report["build"].get("platform").is_none());
            assert_eq!(report["gradle_methods"], actual.len());
            if let Some(duration) = report.get("gradle_invocation_nanos") {
                assert!(duration.as_u64().unwrap() > 0);
                wall_reports += 1;
            }
            let secs = report["gradle_jvm"]["seconds"].as_f64().unwrap();
            assert!(
                matches!(finish.runtime,Runtime::Measured{nanos} if u128::from(nanos)==std::time::Duration::from_secs_f64(secs).as_nanos())
            );
            count += 1;
        }
        assert_eq!(count, actual.len());
        assert_eq!(wall_reports, 1);
        actual
    };
    let all = run(&["--all", "--single-session"], 1);
    let beta = ":beta:test#probe.KotlinTest.sameName";
    assert_eq!(
        run(&["--test", beta], 0),
        BTreeMap::from([(beta.to_owned(), "passed".to_owned())])
    );
    for module in ["alpha", "beta"] {
        assert!(!dir.join(module).join("build").exists());
    }
    let direct = Command::new(dir.join("gradlew"))
        .current_dir(&dir)
        .env("JAVA_HOME", env("SHARDPACER_TEST_JDK"))
        .env("GRADLE_USER_HOME", env("SHARDPACER_TEST_GRADLE_HOME"))
        .env_remove("ANDROID_HOME")
        .env_remove("ANDROID_SDK_ROOT")
        .args([
            "--offline",
            "--no-daemon",
            "--max-workers=1",
            "--no-build-cache",
            "--continue",
            ":alpha:test",
            "--rerun",
            ":beta:test",
            "--rerun",
        ])
        .output()
        .unwrap();
    assert_eq!(direct.status.code(), Some(1), "{direct:?}");
    let mut expected = BTreeMap::new();
    for module in ["alpha", "beta"] {
        for class in ["KotlinTest", "Values"] {
            let text = fs::read_to_string(dir.join(format!(
                "{module}/build/effective reports/TEST-probe.{class}.xml"
            )))
            .unwrap();
            let doc = roxmltree::Document::parse(&text).unwrap();
            for case in doc.descendants().filter(|n| n.has_tag_name("testcase")) {
                let key = format!(
                    ":{module}:test#probe.{class}.{}",
                    case.attribute("name").unwrap()
                );
                let state = if case.children().any(|n| n.has_tag_name("failure")) {
                    "failed"
                } else {
                    "passed"
                };
                assert!(expected.insert(key, state.to_owned()).is_none());
            }
        }
    }
    assert_eq!(expected.len(), 8);
    assert_eq!(all, expected);
}

// No dependency on an external checkout or Gradle download. Both adapters run
// the same four JUnit receipts through the real runner and durable controller.
#[test]
fn jvm_diagnosis_keeps_four_failures_in_three_groups_for_both_adapters() {
    for (adapter, profile, task) in [
        ("android-jvm", "alpha", ":alpha:testDebugUnitTest"),
        ("gradle-jvm", "plain", ":test"),
    ] {
        let f = Fixture::new(1);
        let dir = if adapter == "gradle-jvm" {
            plain_project(&f, &[])
        } else {
            project(&f)
        };
        let wrapper = r#"#!/bin/sh
set -eu
out="/work/fixture-results"
task=@TASK@
/shardpacer runner-android-report "$task" "$out"
mkdir -p "$out"
status=1
case " $* " in *" --test-dry-run "*) status=0;; esac
write_case() {
    printf '<testcase classname="sample.ImageTest" name="%s" time="0">' "$1"
    if test "$status" -eq 1; then
        printf '<failure message="%s"/>' "$2"
    else
        printf '<skipped/>'
    fi
    printf '</testcase>'
}
{
    printf '<testsuite tests="4" failures="%s" errors="0" skipped="%s">' "$((status * 4))" "$(((1 - status) * 4))"
    write_case 'tinyImage[0:/private/file]' 'java.lang.RuntimeException: java.lang.UnsupportedOperationException: https://bad.invalid/?token=do-not-show'
    write_case widthFirst 'java.lang.AssertionError: expected:&lt;379&gt; but was:&lt;11&gt;'
    write_case widthAgain 'java.lang.AssertionError: expected:&lt;379&gt; but was:&lt;11&gt;'
    write_case height 'java.lang.AssertionError: private value'
    printf '</testsuite>'
} > "$out/TEST-local.xml"
exit "$status"
"#;
        fs::write(dir.join("gradlew"), wrapper.replace("@TASK@", task)).unwrap();
        let id = checked(
            command(&f, &dir, profile, &["batch", "submit"])
                .args(["--adapter", adapter, "--all", "--single-session"])
                .output()
                .unwrap(),
        );
        let id = id.trim();
        let wait = Command::new(binary())
            .arg("--server")
            .arg(&f.socket)
            .args(["batch", "wait", id])
            .output()
            .unwrap();
        assert_eq!(wait.status.code(), Some(1), "{wait:?}");
        f.stop_controller();
        f.start_controller();
        let text = crate::planning::cli(&f, &["batch", "diagnose", id]);
        let raw = crate::planning::cli(&f, &["--json", "batch", "diagnose", id]);
        for output in [&text, &raw] {
            for label in [
                task,
                "ImageTest.tinyImage",
                "UnsupportedOperationException",
                "comparison failure",
                "assertion failure",
                "attempt show",
            ] {
                assert!(output.contains(label), "{label}: {output}");
            }
            for private in [
                "private",
                "do-not-show",
                "bad.invalid",
                "<379>",
                "expected:<",
                "[0:",
                "sample.ImageTest",
            ] {
                assert!(!output.contains(private), "{private}: {output}");
            }
        }
        let doc: Value = serde_json::from_str(&raw).unwrap();
        let report = &doc["report"];
        assert_eq!(report["exit_code"], 1);
        assert_eq!(report["confirmed_tests"], 4);
        let groups = report["groups"].as_array().unwrap();
        assert_eq!(groups.len(), 3);
        let pair = groups.iter().find(|g| g["tests"] == 2).unwrap();
        assert!(
            pair["example"]
                .as_str()
                .unwrap()
                .starts_with("ImageTest.width")
        );
        assert!(
            pair["diagnosis"]
                .as_str()
                .unwrap()
                .contains("comparison failure")
        );
        assert_eq!(pair["attempts"].as_array().unwrap().len(), 2);
        assert_eq!(pair["runners"][0]["tests"], 2);
    }
}
