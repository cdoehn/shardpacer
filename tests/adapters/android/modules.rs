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
}
