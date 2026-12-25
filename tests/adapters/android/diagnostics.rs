use super::*;

fn failed_discovery(f: &Fixture, repo: &Path, script: &str) -> String {
    fs::write(
        repo.join("gradlew"),
        format!("#!/bin/sh\nset -eu\n{script}\n"),
    )
    .unwrap();
    let output = command(f, repo, "alpha", &["batch", "submit"])
        .args(["--adapter", "android-jvm", "--all", "--json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let error: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(error["type"], "collection_failed");
    assert_eq!(error["origin"], "android");
    assert_eq!(
        database(f)
            .query_row("SELECT count(*) FROM batches", [], |row| row
                .get::<_, usize>(0))
            .unwrap(),
        0
    );
    error["diagnosis"].as_str().unwrap().into()
}

// AK-178 / AK-179. Exercise the regular CLI, runner namespace and collector.
#[test]
fn build_diagnoses_prioritize_the_cause_over_gradle_summary_and_missing_xml() {
    let f = Fixture::new(1);
    let repo = project(&f);
    let text = failed_discovery(
        &f,
        &repo,
        r#"
echo 'w: file:///work/Example.kt:2:1 Unused symbol' >&2
echo 'e: file:///work/Example.kt:12:8 Unresolved reference: widget' >&2
echo 'e: file:///work/Example.kt:16:9 Another error' >&2
echo "Execution failed for task ':alpha:compileKotlin'." >&2
echo 'No JUnit XML report, BUILD FAILED' >&2
exit 1"#,
    );
    assert!(
        text.contains("Example.kt:12")
            && text.contains("Unresolved reference")
            && text.contains(":alpha:compileKotlin"),
        "{text}"
    );
    assert!(
        !text.contains("Unused") && !text.contains("Another error") && !text.contains("No JUnit"),
        "{text}"
    );
    let text = failed_discovery(
        &f,
        &repo,
        r#"
echo '> Could not resolve org.sample:widgets:2.1.'
echo '> Could not GET https://user:pass@example.org/cache?token=hidden. Received status code 429 from server: Too Many Requests'
echo 'No XML file'
exit 1"#,
    );
    assert!(
        text.contains("HTTP 429")
            && text.contains("org.sample:widgets:2.1")
            && text.contains("prepared local cache"),
        "{text}"
    );
    assert!(
        !text.contains("user:pass") && !text.contains("hidden") && !text.contains("XML"),
        "{text}"
    );
}
