use super::*;

const BETA: &str = ":beta:testReleaseUnitTest#probe.KotlinTest.sameName";

fn multi(f: &Fixture) -> (PathBuf, PathBuf) {
    let repo = project(f);
    let path = f.root.join("runner/environments/alpha/android-jvm.json");
    let mut profile: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let data = profile.as_object_mut().unwrap();
    data.remove("module");
    data.remove("variant");
    profile["modules"] = json!([
        {"module":":beta","variant":"release"},
        {"module":":alpha","variant":"debug"}
    ]);
    fs::write(&path, profile.to_string()).unwrap();
    (repo, path)
}

#[test]
fn lists_two_variants_and_runs_only_selected_methods_in_their_own_tasks() {
    let _guard = GRADLE_CACHE.lock().unwrap();
    let f = Fixture::new(1);
    let (repo, _) = multi(&f);
    let list = invoke(&f, &repo, "alpha", &["test", "list"], &[]);
    assert_eq!(
        list.lines().collect::<Vec<_>>(),
        [
            JAVA,
            BROKEN,
            KOTLIN,
            ":beta:testReleaseUnitTest#probe.JavaTest.sameName",
            ":beta:testReleaseUnitTest#probe.KotlinTest.intentionalFailure",
            BETA
        ]
    );
    let batch = invoke(
        &f,
        &repo,
        "alpha",
        &["batch", "submit"],
        &["--test", JAVA, "--test", BETA],
    );
    let results = reports(&f, &batch, 0);
    assert_eq!(results.len(), 2);
    for (name, other) in [(JAVA, ":beta:"), (BETA, ":alpha:")] {
        let (_, finish, log) = &results[name];
        assert_eq!(finish.outcome, Outcome::Passed);
        assert!(log.contains(name.split_once('#').unwrap().0));
        assert!(
            !log.contains(other) && !log.contains("AndroidTest"),
            "{log}"
        );
    }
    let direct = [":alpha:testDebugUnitTest", ":beta:testReleaseUnitTest"]
        .into_iter()
        .flat_map(|task| reference::listed(&repo, &f, task))
        .collect::<Vec<_>>();
    assert_eq!(list.lines().collect::<Vec<_>>(), direct);
}

fn reject(f: &Fixture, dir: &Path, needle: &str) {
    let out = command(f, dir, "alpha", &["batch", "submit"])
        .args(["--adapter", "android-jvm", "--all", "--json"])
        .output()
        .unwrap();
    assert!(!out.status.success(), "{out:?}");
    let error: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(error["type"], "collection_failed");
    assert_eq!(error["origin"], "android");
    assert!(
        error["diagnosis"].as_str().unwrap().contains(needle),
        "{error}"
    );
    assert_eq!(
        database(f)
            .query_row("SELECT count(*) FROM batches", [], |row| row
                .get::<_, usize>(0))
            .unwrap(),
        0
    );
}

#[test]
fn rejects_empty_duplicate_mixed_and_incomplete_module_profiles_before_collection() {
    let f = Fixture::new(1);
    let (repo, path) = multi(&f);
    fs::write(repo.join("gradlew"), "#!/bin/sh\nexit 123\n").unwrap();
    let base: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    for (fields, needle) in [
        (json!({"modules":[]}), "expected local tasks"),
        (json!({"module":":app","variant":"debug"}), "either module"),
        (json!({"module":":app"}), "either module"),
        (
            json!({"module":":app","variant":"debug","modules":null}),
            "invalid type",
        ),
        (
            json!({"modules":[{"module":":app","variant":"debug"},{"module":":app","variant":"debug"}]}),
            "duplicate local Gradle task",
        ),
        (json!({"modules":[{"module":":app"}]}), "missing field"),
        (
            json!({"modules":[{"module":":app","variant":"debug","task":"other"}]}),
            "unknown field",
        ),
        (
            json!({"modules":[{"module":":app","variant":"debug"},{"module":"../bad","variant":"release"}]}),
            "expected :module",
        ),
    ] {
        let mut profile = base.clone();
        profile
            .as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        fs::write(&path, profile.to_string()).unwrap();
        reject(&f, &repo, needle);
    }
}

#[test]
fn missing_second_report_cannot_admit_a_partial_batch_or_reuse_stale_xml() {
    let f = Fixture::new(1);
    let (repo, _) = multi(&f);
    let second = repo.join("beta/build/test-results/testReleaseUnitTest");
    fs::create_dir_all(&second).unwrap();
    let xml = r#"<testsuite tests="1" failures="0" errors="0" skipped="1"><testcase classname="probe.JavaTest" name="sameName" time="0"><skipped/></testcase></testsuite>"#;
    fs::write(second.join("TEST-old.xml"), xml).unwrap();
    fs::write(repo.join("gradlew"),format!("#!/bin/sh\nset -eu\nout=alpha/build/test-results/testDebugUnitTest\n/shardpacer runner-android-report :alpha:testDebugUnitTest \"$PWD/$out\"\nmkdir -p $out\nprintf '%s' '{xml}' > $out/TEST-local.xml\n")).unwrap();
    reject(&f, &repo, ":beta:testReleaseUnitTest");
    assert_eq!(
        fs::read_to_string(second.join("TEST-old.xml")).unwrap(),
        xml
    );
}

#[test]
fn missing_task_rejects_submission_and_a_failure_keeps_the_other_modules_result() {
    let _guard = GRADLE_CACHE.lock().unwrap();
    let f = Fixture::new(1);
    let (repo, path) = multi(&f);
    let mut profile: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    profile["modules"][0]["module"] = json!(":missing");
    fs::write(&path, profile.to_string()).unwrap();
    reject(&f, &repo, ":missing");
    profile["modules"][0]["module"] = json!(":beta");
    profile["modules"].as_array_mut().unwrap().reverse();
    fs::write(&path, profile.to_string()).unwrap();
    let batch = invoke(
        &f,
        &repo,
        "alpha",
        &["batch", "submit"],
        &["--test", BROKEN, "--test", BETA],
    );
    let results = reports(&f, &batch, 1);
    assert_eq!(results.len(), 2);
    assert_eq!(results[BROKEN].1.outcome, Outcome::Failed);
    assert_eq!(results[BETA].1.outcome, Outcome::Passed);
    assert!(
        results[BROKEN]
            .1
            .reason
            .as_ref()
            .unwrap()
            .contains("intentional-107")
    );
    assert!(!results[BETA].2.contains(":alpha:"));
}
