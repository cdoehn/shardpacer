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

#[test]
fn build_diagnoses_distinguish_success_without_a_report_from_failed_compilation() {
    let f = Fixture::new(1);
    let repo = project(&f);
    let misleading = "echo 'e: file:///work/Old.kt:7:1 Historical error' >&2";
    let text = failed_discovery(&f, &repo, misleading);
    assert!(
        text.contains("missing JUnit XML")
            && text.contains(":alpha:testDebugUnitTest")
            && !text.contains("Old.kt"),
        "{text}"
    );
    let xml = r#"<testsuite tests="1" failures="0" errors="0" skipped="1"><testcase classname="probe.JavaTest" name="sameName" time="0"><skipped/></testcase></testsuite>"#;
    for (script, needle) in [
        (misleading, "missing JUnit XML"),
        (
            "echo 'e: file:///work/View.kt:27:3 Invalid type' >&2; exit 1",
            "View.kt:27",
        ),
        (
            "echo 'Could not resolve org.sample:module:1.2.' >&2; echo 'HTTP 429 Too Many Requests' >&2; exit 1",
            "prepared local cache",
        ),
    ] {
        fs::write(
            repo.join("gradlew"),
            format!(
                r#"#!/bin/sh
set -eu
case "$*" in
    *--test-dry-run*)
        out=alpha/build/test-results/testDebugUnitTest
        mkdir -p "$out"
        printf '%s' '{xml}' > "$out/TEST-local.xml"
        exit 0 ;;
esac
{script}
"#
            ),
        )
        .unwrap();
        let id = invoke(&f, &repo, "alpha", &["batch", "submit"], &["--test", JAVA]);
        let call = |action: &str| {
            Command::new(binary())
                .arg("--server")
                .arg(&f.socket)
                .args(["--json", "batch", action, id.trim()])
                .output()
                .unwrap()
        };
        let wait = call("wait");
        assert_eq!(wait.status.code(), Some(3), "{wait:?}");
        let ledger: Value = serde_json::from_slice(&call("attempts").stdout).unwrap();
        let attempts = ledger["attempts"].as_array().unwrap();
        assert_eq!(attempts.len(), 1, "{ledger}");
        let diagnosis = attempts[0]["diagnosis"].as_str().unwrap();
        assert!(
            diagnosis.contains(needle) && !diagnosis.contains("Old.kt"),
            "{diagnosis}"
        );
        assert_eq!(ledger["infrastructure_failures"][0]["diagnosis"], diagnosis);
        for name in ["stdout", "stderr"] {
            let hash = attempts[0]["logs"][name]["sha256"].as_str().unwrap();
            let dest = f.root.join(format!("{}-{name}", id.trim()));
            let output = Command::new(binary())
                .arg("--server")
                .arg(&f.socket)
                .args(["artifact", "get", hash, "--output"])
                .arg(&dest)
                .output()
                .unwrap();
            assert!(output.status.success(), "{output:?}");
            let bytes = fs::read(dest).unwrap();
            assert_eq!(shardpacer::domain::digest(&bytes), hash);
        }
    }
}
