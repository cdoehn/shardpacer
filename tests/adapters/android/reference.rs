//! Exercise the same project through the CLI and its Gradle wrapper. The oracle
//! reads Gradle's reports independently of the adapter.
use super::*;
use sha2::{Digest, Sha256};

fn check_inputs(build: &Value, root: &Path) {
    for (field, base, paths) in [
        (
            "wrapper_sha256",
            root.to_owned(),
            &[
                "gradlew",
                "gradle/wrapper/gradle-wrapper.jar",
                "gradle/wrapper/gradle-wrapper.properties",
            ][..],
        ),
        (
            "jdk_sha256",
            PathBuf::from(env("SHARDPACER_TEST_JDK")),
            &["release", "bin/java", "bin/javac"][..],
        ),
        (
            "build_tools_sha256",
            PathBuf::from(env("SHARDPACER_TEST_ANDROID_SDK")).join("build-tools/35.0.0"),
            &["source.properties", "aapt2", "core-lambda-stubs.jar"][..],
        ),
    ] {
        let mut hash = Sha256::new();
        for path in paths {
            let bytes = fs::read(base.join(path)).unwrap();
            hash.update((bytes.len() as u64).to_be_bytes());
            hash.update(bytes);
        }
        assert_eq!(build[field], format!("{:x}", hash.finalize()));
    }
    let api =
        PathBuf::from(env("SHARDPACER_TEST_ANDROID_SDK")).join("platforms/android-35/android.jar");
    assert_eq!(
        build["android_jar_sha256"],
        format!("{:x}", Sha256::digest(fs::read(api).unwrap()))
    );
}

fn trace(text: &str, task: &str, jdk: &Path, sdk: &Path) -> Vec<String> {
    let events = |prefix| {
        text.lines()
            .filter_map(move |line| line.strip_prefix(prefix))
            .collect::<Vec<_>>()
    };
    let module = task.rsplit_once(':').unwrap().0;
    for tasks in [events("> Task "), events("task-start ")] {
        let mut unit = Vec::new();
        for entry in tasks {
            let path = entry.split_whitespace().next().unwrap();
            let (owner, name) = path.rsplit_once(':').unwrap();
            assert_eq!(owner, module, "{path}");
            assert!(
                !name.contains("AndroidTest")
                    && !name.contains("DeviceTest")
                    && !name.contains("connected"),
                "{path}"
            );
            if name.starts_with("test") && name.ends_with("UnitTest") {
                unit.push(path);
            }
        }
        assert_eq!(unit, [task]);
    }
    assert_eq!(events("gradle-version "), ["8.10.2"]);
    assert_eq!(events("test-jvm "), [jdk.to_str().unwrap()]);
    assert_eq!(events("android-sdk "), [sdk.to_str().unwrap()]);
    assert_eq!(events("android-tools "), ["android-35 35.0.0"]);
    let mut cases = events("case-end ")
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    cases.sort();
    cases
}

fn event(selector: &str, failed: bool) -> String {
    let name = selector.split_once('#').unwrap().1;
    let status = if failed { "FAILURE" } else { "SUCCESS" };
    format!("{name} {status}")
}

pub(super) fn gradle(dir: &Path, f: &Fixture) -> Command {
    let sdk = env("SHARDPACER_TEST_ANDROID_SDK");
    let mut run = Command::new(dir.join("gradlew"));
    run.current_dir(dir)
        .env("JAVA_HOME", env("SHARDPACER_TEST_JDK"))
        .env("ANDROID_HOME", &sdk)
        .env("ANDROID_SDK_ROOT", &sdk)
        .env("ANDROID_USER_HOME", f.root.join("direct-android"))
        .env("GRADLE_USER_HOME", env("SHARDPACER_TEST_GRADLE_HOME"))
        .args([
            "--no-daemon",
            "--max-workers=1",
            "--offline",
            "--no-build-cache",
            "--console=plain",
        ]);
    run
}

// Ask Gradle for one task at a time, independently of the combined invocation.
pub(super) fn listed(dir: &Path, f: &Fixture, task: &str) -> Vec<String> {
    let output = gradle(dir, f)
        .args([task, "--rerun", "--test-dry-run"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let cases = trace(
        &String::from_utf8_lossy(&output.stdout),
        task,
        &fs::canonicalize(env("SHARDPACER_TEST_JDK")).unwrap(),
        &fs::canonicalize(env("SHARDPACER_TEST_ANDROID_SDK")).unwrap(),
    );
    cases
        .into_iter()
        .map(|case| {
            let (name, status) = case.rsplit_once(' ').unwrap();
            assert_eq!(status, "SKIPPED");
            format!("{task}#{name}")
        })
        .collect()
}

pub(super) fn native(
    dir: &Path,
    mut run: Command,
    module: &str,
    selectors: &[String],
    exit: i32,
) -> BTreeMap<String, Option<String>> {
    let sdk = env("SHARDPACER_TEST_ANDROID_SDK");
    let task = format!(":{module}:testDebugUnitTest");
    run.args([&task, "--rerun"]);
    for name in selectors {
        run.args(["--tests", name.split_once('#').unwrap().1]);
    }
    let output = run.output().unwrap();
    assert_eq!(output.status.code(), Some(exit), "{output:?}");
    let cases = trace(
        &String::from_utf8_lossy(&output.stdout),
        &task,
        &fs::canonicalize(env("SHARDPACER_TEST_JDK")).unwrap(),
        &fs::canonicalize(&sdk).unwrap(),
    );
    let mut results = BTreeMap::new();
    for file in fs::read_dir(
        dir.join(module)
            .join("build/test-results/testDebugUnitTest"),
    )
    .unwrap()
    {
        let path = file.unwrap().path();
        if path.extension().and_then(|v| v.to_str()) != Some("xml") {
            continue;
        }
        let xml = fs::read_to_string(path).unwrap();
        let doc = roxmltree::Document::parse(&xml).unwrap();
        for case in doc.descendants().filter(|n| n.has_tag_name("testcase")) {
            assert!(
                !case
                    .children()
                    .any(|n| n.has_tag_name("skipped") || n.has_tag_name("error"))
            );
            let key = format!(
                "{task}#{}.{}",
                case.attribute("classname").unwrap(),
                case.attribute("name").unwrap()
            );
            let failure = case
                .children()
                .find(|n| n.has_tag_name("failure"))
                .map(|n| n.attribute("message").unwrap().to_string());
            assert!(results.insert(key, failure).is_none());
        }
    }
    assert_eq!(results.len(), selectors.len());
    let mut expected = results
        .iter()
        .map(|(key, failure)| event(key, failure.is_some()))
        .collect::<Vec<_>>();
    expected.sort();
    assert_eq!(cases, expected);
    results
}

#[test]
fn matches_direct_gradle_for_the_same_local_test_in_two_modules_and_a_native_failure() {
    let _guard = GRADLE_CACHE.lock().unwrap();
    let f = Fixture::new(1);
    let dir = project(&f);
    let listed = invoke(&f, &dir, "beta", &["test", "list"], &[]);
    assert_eq!(
        listed.lines().collect::<Vec<_>>(),
        [JAVA, BROKEN, KOTLIN].map(|s| s.replace(":alpha:", ":beta:"))
    );
    let mut batches = Vec::new();
    for (module, ids, exit) in [("alpha", [JAVA, BROKEN], 0), ("beta", [BROKEN, KOTLIN], 1)] {
        let selected = ids.map(|name| name.replace(":alpha:", &format!(":{module}:")));
        let id = invoke(
            &f,
            &dir,
            module,
            &["batch", "submit"],
            &["--test", &selected[0], "--test", &selected[1]],
        );
        // Both batches must fail, including the module with ignoreFailures.
        let results = reports(&f, &id, 1);
        assert_eq!(results.len(), selected.len());
        batches.push((module, selected, exit, results));
    }
    for (module, selected, exit, results) in batches {
        let expected = native(&dir, gradle(&dir, &f), module, &selected, exit);
        for id in &selected {
            let (_, finish, stdout) = &results[id];
            let failure = &expected[id];
            let report = finish.adapter_report.as_ref().unwrap();
            let actual = trace(
                stdout,
                id.split_once('#').unwrap().0,
                Path::new("/tools/jdk"),
                Path::new("/tools/android"),
            );
            assert_eq!(actual, [event(id, failure.is_some())]);
            assert_eq!(
                report["exit_code"],
                if failure.is_some() { exit } else { 0 }
            );
            check_inputs(&report["build"], &dir);
            assert_eq!(report["android_jvm"]["failure"], json!(failure));
            assert_eq!(report["android_jvm"]["skipped"], false);
            if let Some(message) = failure {
                assert!(message.contains("intentional-107"));
                assert_eq!(finish.outcome, Outcome::Failed);
            } else {
                assert_eq!(finish.outcome, Outcome::Passed);
            }
        }
    }
}
