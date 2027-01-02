//! Accept only a fresh Gradle JUnit XML report for the requested local task.
use super::*;
use crate::adapter::diagnostics::junit::{Difference, Setup};
use serde_json::json;
use std::collections::BTreeMap;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Case {
    name: String,
    skipped: bool,
    failure: Option<String>,
    seconds: f64,
}

fn files(dir: &Path) -> Result<Vec<PathBuf>> {
    if dir.canonicalize()? != dir {
        return Err(invalid("unexpected report directory link"));
    }
    let mut xml = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let filename = entry.file_name();
        let name = filename.to_string_lossy();
        if name.starts_with("TEST-") && name.ends_with(".xml") {
            let metadata = entry.metadata()?;
            if !metadata.file_type().is_file() || metadata.nlink() != 1 {
                return Err(invalid("unexpected report file type"));
            }
            xml.push(entry.path());
        }
    }
    Ok(xml)
}

// Only the private overlay is writable. Never consume a checked-in test result.
pub(super) fn clear(dir: &Path) -> Result<()> {
    if dir.try_exists()? {
        for file in files(dir)? {
            fs::remove_file(file)?;
        }
    }
    Ok(())
}

#[derive(Default)]
struct Report {
    cases: BTreeMap<String, Case>,
    reported: usize,
    inconsistent_field: Option<&'static str>,
    duplicates: std::collections::BTreeSet<String>,
    setup: BTreeMap<String, Setup>,
}

impl Report {
    fn check_totals(&self) -> Result<()> {
        if let Some(field) = self.inconsistent_field {
            return Err(invalid(format!("inconsistent report field {field}")));
        }
        Ok(())
    }
}

fn parse(xml: &str, report: &mut Report) -> Result<()> {
    let doc = roxmltree::Document::parse(xml).map_err(invalid)?;
    let suite = doc.root_element();
    if !suite.has_tag_name("testsuite") {
        return Err(invalid("expected a JUnit testsuite"));
    }
    let mut counts = [0usize; 4];
    for test in suite.children().filter(|n| n.has_tag_name("testcase")) {
        let class = test.attribute("classname").unwrap_or_default();
        let method = test.attribute("name").unwrap_or_default();
        let name = format!("{class}.{method}");
        if class.is_empty() || method.is_empty() || !selection::selectable(&name) {
            return Err(invalid("missing or ambiguous Gradle test name"));
        }
        let seconds = test
            .attribute("time")
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|s| s.is_finite() && *s >= 0.0)
            .ok_or_else(|| invalid("invalid case duration"))?;
        let mut case = Case {
            name: name.clone(),
            skipped: false,
            failure: None,
            seconds,
        };
        counts[0] += 1;
        for node in test.children().filter(|n| n.is_element()) {
            let kind = node.tag_name().name();
            if matches!(kind, "system-out" | "system-err") {
                continue;
            }
            if case.skipped || case.failure.is_some() {
                return Err(invalid("conflicting case results"));
            }
            match kind {
                "skipped" => {
                    case.skipped = true;
                    counts[1] += 1;
                }
                "failure" | "error" => {
                    counts[if kind == "failure" { 2 } else { 3 }] += 1;
                    if matches!(method, "classMethod" | "initializationError") {
                        let evidence = Setup::read(
                            node.attribute("message").unwrap_or_default(),
                            node.text().unwrap_or_default(),
                        );
                        report.setup.insert(name.clone(), evidence);
                    }
                    case.failure = Some(
                        node.attribute("message")
                            .or_else(|| node.text())
                            .unwrap_or(kind)
                            .chars()
                            .take(2048)
                            .collect(),
                    );
                }
                _ => return Err(invalid("unexpected case element")),
            }
        }
        report.reported += 1;
        if report.cases.insert(name.clone(), case).is_some() {
            report.duplicates.insert(name);
        }
    }
    for (field, count) in ["tests", "skipped", "failures", "errors"]
        .into_iter()
        .zip(counts)
    {
        if suite.attribute(field).and_then(|n| n.parse::<usize>().ok()) != Some(count) {
            // Preserve the actual list for a more specific mismatch, but
            // never admit a report whose summary contradicts its cases.
            report.inconsistent_field.get_or_insert(field);
        }
    }
    Ok(())
}

fn read(dir: &Path) -> Result<Report> {
    let mut report = Report::default();
    let reports = match files(dir) {
        Err(Error::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => vec![],
        other => other?,
    };
    if reports.is_empty() {
        return Err(Error::Missing("JUnit XML report".into()));
    }
    for path in reports {
        parse(&fs::read_to_string(path)?, &mut report)?;
    }
    Ok(report)
}

pub(super) fn discover(dir: &Path, task: &str) -> Result<Vec<String>> {
    let report = read(dir)?;
    report.check_totals()?;
    if !report.duplicates.is_empty() {
        return Err(invalid("duplicate case"));
    }
    if report.cases.is_empty() {
        return Err(invalid("no local JVM tests reported"));
    }
    report
        .cases
        .into_values()
        .map(|case| {
            if !case.skipped {
                return Err(invalid("Gradle did not perform a test dry run"));
            }
            Ok(format!("{task}#{}", case.name))
        })
        .collect()
}

pub(super) enum Selection {
    Complete(Vec<Case>),
    Mismatch(Difference, bool),
}

pub(super) fn selection(dir: Result<&Path>, names: &[&str], success: bool) -> Result<Selection> {
    let (mut report, missing_xml) = match dir.and_then(read) {
        Ok(report) => (report, false),
        Err(Error::Missing(_)) if success => (Report::default(), true),
        Err(e) => return Err(e),
    };
    // Avoid allocating sets for a valid result, including large sessions.
    // The final remove below still rejects a repeated expected member.
    if report.reported != names.len()
        || !report.duplicates.is_empty()
        || names.iter().any(|name| !report.cases.contains_key(*name))
    {
        let diff = Difference::compare(
            names,
            &report.cases,
            report.reported,
            &report.duplicates,
            &report.setup,
        );
        return Ok(Selection::Mismatch(diff, missing_xml));
    }
    report.check_totals()?;
    let cases = names
        .iter()
        .map(|name| {
            report
                .cases
                .remove(*name)
                .ok_or_else(|| invalid("Gradle ran a different test"))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(Selection::Complete(cases))
}

// The process exit describes the entire invocation. Validate every receipt
// before exposing any of them, including successful siblings of a failure.
pub(super) fn results(
    receipts: Vec<Receipt>,
    names: &[String],
    build: &Build,
    elapsed: u64,
) -> Result<Vec<MemberResult>> {
    let first = receipts
        .first()
        .ok_or_else(|| invalid("empty Gradle receipt"))?;
    let code = first.exit_code;
    let wall = first.nanos;
    if receipts.len() != names.len()
        || wall > elapsed
        || !matches!(code, 0 | 1)
        || (code == 1 && !receipts.iter().any(|r| r.case.failure.is_some()))
    {
        return Err(invalid("Gradle exit or report disagrees with selection"));
    }
    receipts
        .into_iter()
        .zip(names)
        .enumerate()
        .map(|(index, (receipt, name))| {
            if receipt.selector != *name
                || receipt.build != build.for_selector(name)?
                || receipt.nanos != wall
                || receipt.exit_code != code
            {
                return Err(invalid("unexpected result binding or duration"));
            }
            let mut result = result(receipt)?;
            if let Some(report) = result.adapter_report.as_mut() {
                report["gradle_methods"] = json!(names.len());
                if index == 0 {
                    report["gradle_invocation_nanos"] = json!(wall);
                }
            }
            Ok(result)
        })
        .collect()
}

fn result(r: Receipt) -> Result<MemberResult> {
    let native = if r.build.kind() == Kind::GradleJvm {
        "gradle_jvm"
    } else {
        "android_jvm"
    };
    let failed = r.case.failure.is_some();
    let nanos = std::time::Duration::try_from_secs_f64(r.case.seconds)
        .ok()
        .and_then(|d| u64::try_from(d.as_nanos()).ok())
        .filter(|&nanos| nanos <= r.nanos)
        .ok_or_else(|| invalid("invalid JUnit duration"))?;
    if selection::name(&r.build.task, &r.selector)? != r.case.name || (r.case.skipped && failed) {
        return Err(invalid("Gradle result disagrees with selection"));
    }
    Ok(MemberResult {
        outcome: if failed {
            Outcome::Failed
        } else {
            Outcome::Passed
        },
        runtime: if r.case.skipped {
            Runtime::Incomplete {
                lower_bound_nanos: 0,
            }
        } else {
            Runtime::Measured { nanos }
        },
        phases: vec![],
        reason: r.case.failure.clone(),
        adapter_report: Some(
            json!({"selector":r.selector,"build":r.build,"exit_code":r.exit_code,(native):r.case}),
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn selected(dir: &Path, names: &[&str]) -> Result<Vec<Case>> {
        match selection(Ok(dir), names, true)? {
            Selection::Complete(cases) => Ok(cases),
            Selection::Mismatch(..) => Err(invalid("JUnit selection mismatch")),
        }
    }

    #[test]
    fn ignore_failures_does_not_hide_a_failure_or_excuse_a_build_error() {
        let receipt = |exit_code, skipped, failed: bool| Receipt {
            selector: ":app:testDebugUnitTest#shop.Test.price".into(),
            build: Build {
                task: ":app:testDebugUnitTest".into(),
                additional_tasks: vec![],
                maven_sha256: None,
                wrapper_sha256: "a".repeat(64),
                jdk_sha256: "b".repeat(64),
                tools: BuildTools::Android {
                    platform: sdk::Platform::Api(35),
                    ndk: None,
                    android_jar_sha256: "c".repeat(64),
                    build_tools: "35.0.0".into(),
                    build_tools_sha256: "d".repeat(64),
                },
            },
            exit_code,
            case: Case {
                name: "shop.Test.price".into(),
                skipped,
                failure: failed.then(|| "incorrect price".into()),
                seconds: 0.1,
            },
            nanos: 100_000_000,
        };
        let result = |r: Receipt| {
            let build = r.build.clone();
            let name = r.selector.clone();
            results(vec![r], &[name], &build, 100_000_000).map(|mut all| all.remove(0))
        };
        for code in [0, 1] {
            let actual = result(receipt(code, false, true)).unwrap();
            assert_eq!(actual.outcome, Outcome::Failed);
            assert_eq!(actual.adapter_report.unwrap()["exit_code"], code);
            assert!(result(receipt(code, true, true)).is_err());
        }
        assert!(result(receipt(1, false, false)).is_err());
        assert!(result(receipt(1, true, false)).is_err());
        for code in [-1, 2, 137] {
            assert!(result(receipt(code, false, true)).is_err());
        }
    }

    #[test]
    fn junit_reported_zero_requires_a_valid_duration_attribute() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("TEST-example.xml");
        for (attr, seconds) in [
            (r#"time="0.000""#, Some(0.0)),
            (r#"time="0.023""#, Some(0.023)),
            ("", None),
            (r#"time="""#, None),
            (r#"time="inf""#, None),
            (r#"time="-1""#, None),
            (r#"time="NaN""#, None),
        ] {
            fs::write(&file,format!(r#"<testsuite tests="1" failures="0" errors="0" skipped="0"><testcase name="a" classname="x.T" {attr}/></testsuite>"#)).unwrap();
            let cases = selected(dir.path(), &["x.T.a"]);
            assert_eq!(cases.ok().map(|v| v[0].seconds), seconds, "{attr}");
        }
    }

    #[test]
    fn gradle_bundle_matches_the_whole_set_before_returning_any_case() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("TEST-example.xml");
        let body = r#"<testsuite tests="2" failures="0" errors="0" skipped="1"><testcase name="b" classname="x.T" time="0"><skipped/></testcase><testcase name="a" classname="x.T" time="0.023"/></testsuite>"#;
        fs::write(&file, body).unwrap();
        let names = ["x.T.a", "x.T.b"];
        let cases = selected(dir.path(), &names).unwrap();
        assert_eq!(cases[0].name, "x.T.a");
        assert!(cases[1].skipped);
        for wrong in [
            &["x.T.a"][..],
            &["x.T.a", "x.T.a"],
            &["x.T.a", "x.T.c"],
            &["x.T.a", "x.T.b", "x.T.c"],
        ] {
            assert!(selected(dir.path(), wrong).is_err());
        }
        for wrong in [
            body.replace("name=\"b\"", "name=\"a\""),
            body.replace("tests=\"2\"", "tests=\"1\""),
            body.replace("0.023", "-1"),
        ] {
            fs::write(&file, wrong).unwrap();
            assert!(selected(dir.path(), &names).is_err());
        }
    }

    #[test]
    fn a_checked_in_report_or_an_extra_case_cannot_satisfy_a_selection() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("TEST-example.xml");
        let body = r#"<testsuite tests="1" failures="0" errors="0" skipped="0"><testcase name="price" classname="shop.Test" time="0.002"/></testsuite>"#;
        fs::write(&file, body).unwrap();
        clear(dir.path()).unwrap();
        assert!(selected(dir.path(), &["shop.Test.price"]).is_err());
        fs::write(&file, body).unwrap();
        assert!(selected(dir.path(), &["shop.Test.price"]).is_ok());
        assert!(selected(dir.path(), &["shop.Test.other"]).is_err());
        assert!(discover(dir.path(), ":app:testDebugUnitTest").is_err());
        let extra = dir.path().join("TEST-more.xml");
        for text in [
            body.into(),
            body.replace("price", "other"),
            body.replace("price", "*"),
            body.replace("0.002", "NaN"),
            body.replace("failures=\"0\"", "failures=\"1\""),
        ] {
            fs::write(&extra, text).unwrap();
            assert!(selected(dir.path(), &["shop.Test.price"]).is_err());
        }
    }

    #[test]
    fn junit_mismatch_separates_setup_from_network_errors_and_normal_tests() {
        let dir = tempfile::tempdir().unwrap();
        let names = ["p.A.one", "p.A.two", "p.B.one", "p.C.one"];
        let check = |failure: &str| {
            let suite = format!(
                r#"<testsuite tests="4" failures="4" errors="0" skipped="0">
               <testcase classname="p.A" name="classMethod" time="0"><failure>{failure}</failure></testcase>
               <testcase classname="p.A" name="initializationError" time="0"><failure/></testcase>
               <testcase classname="p.B" name="initializationError" time="0"><failure/></testcase>
               <testcase classname="p.C" name="changedName" time="0"><failure>HTTP 429</failure></testcase>
             </testsuite>"#
            );
            fs::write(dir.path().join("TEST-class.xml"), suite).unwrap();
            let Selection::Mismatch(diff, false) = selection(Ok(dir.path()), &names, true).unwrap()
            else {
                panic!("expected a changed selection")
            };
            let json = serde_json::to_value(diff).unwrap();
            assert_eq!(json["failed_classes"], 2);
            assert_eq!(json["reported"], json["expected"]);
            assert_eq!(json["missing"].as_array().unwrap().len(), 3);
            assert_eq!(json["extra"].as_array().unwrap().len(), 3);
            json
        };
        for cause in [
            "java.io.IOException",
            "HTTP 200 OK pom.xml",
            "unrelated HTTP 429",
            "MavenArtifactFetcher metadata HTTP 200 OK",
        ] {
            let json = check(cause);
            assert_eq!(json["maven_fetch"], false);
            assert!(json.get("dependency").is_none() && json.get("http_status").is_none());
        }
        let json = check(
            "MavenArtifactFetcher.java:129\nCaused by: java.io.IOException\nHTTP 200 OK pom.xml",
        );
        assert_eq!(json["maven_fetch"], true);
        assert!(json.get("http_status").is_none() && json.get("dependency").is_none());
        let json = check(
            "MavenArtifactFetcher.java:129\nCaused by: java.io.IOException\nHTTP 200 OK pom.xml\nHTTP 429 Too Many Requests",
        );
        assert_eq!(json["http_status"], 429);
    }
}
