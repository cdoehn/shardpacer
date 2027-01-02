//! Preserve the full native event stream in stdout. Only counts, the package
//! clock and the binding belong in the durable summary.
use super::*;
use serde_json::json;
use std::collections::HashSet;
use std::io::{BufRead, BufReader};
use std::time::Duration;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Event {
    action: String,
    package: Option<String>,
    test: Option<String>,
    elapsed: Option<f64>,
    failed_build: Option<String>,
    output: Option<String>,
}

#[derive(Default, Debug, Serialize, Deserialize)]
struct Summary {
    passed: u64,
    failed: u64,
    skipped: u64,
    package_ns: u64,
}

fn summarize(reader: impl BufRead, name: &str, code: i32) -> Result<Summary> {
    let mut started = false;
    let mut ended = false;
    let mut running = HashSet::new();
    let mut counts = Summary::default();
    let mut build_marker = false;
    for line in reader.lines() {
        let line = line?;
        let event: Event =
            serde_json::from_str(&line).map_err(|_| invalid("invalid test event JSON"))?;
        if ended {
            return Err(invalid("unexpected event after package result"));
        }
        if event.action == "build-fail" || event.failed_build.is_some() {
            return Err(invalid("package build failed"));
        }
        if event.action == "build-output" && event.package.is_none() {
            continue;
        }
        if event.package.as_deref() != Some(name) {
            return Err(invalid("unexpected package in test events"));
        }
        match (event.action.as_str(), event.test) {
            ("start", None) if !started => started = true,
            _ if !started => return Err(invalid("missing package start")),
            ("run", Some(test)) if !test.is_empty() => {
                if !running.insert(test) {
                    return Err(invalid("duplicate active test"));
                }
            }
            ("pause" | "cont", Some(test)) if running.contains(&test) => (),
            (status @ ("pass" | "skip" | "fail"), Some(test)) if running.remove(&test) => {
                match status {
                    "pass" => counts.passed += 1,
                    "skip" => counts.skipped += 1,
                    _ => counts.failed += 1,
                }
            }
            // Older Go releases only report setup and compilation errors
            // in the package-level FAIL line preceding the terminal event.
            ("output", None) => {
                build_marker = event.output.as_deref().is_some_and(|line| {
                    let mut fields = line.split_whitespace();
                    fields.next() == Some("FAIL")
                        && fields.next() == Some(name)
                        && matches!(fields.next(), Some("[build" | "[setup"))
                        && fields.next() == Some("failed]")
                        && fields.next().is_none()
                });
            }
            ("fail", None) if build_marker => return Err(invalid("package build failed")),
            (status @ ("pass" | "fail"), None) => {
                if !running.is_empty()
                    || code != i32::from(status == "fail")
                    || (status == "pass" && counts.failed != 0)
                {
                    return Err(invalid("inconsistent package result"));
                }
                let seconds = event
                    .elapsed
                    .ok_or_else(|| invalid("missing package duration"))?;
                counts.package_ns = Duration::try_from_secs_f64(seconds)
                    .ok()
                    .and_then(|v| v.as_nanos().try_into().ok())
                    .ok_or_else(|| invalid("invalid package duration"))?;
                ended = true;
            }
            ("output" | "attr" | "bench", _) => (),
            _ => return Err(invalid("unexpected test event")),
        }
    }
    if !ended {
        return Err(invalid("incomplete package event stream"));
    }
    Ok(counts)
}

impl Summary {
    fn observation(&self, code: i32) -> Result<(Outcome, Runtime)> {
        match code {
            0 if self.failed == 0 => Ok((
                Outcome::Passed,
                Runtime::Measured {
                    nanos: self.package_ns,
                },
            )),
            // A panic or failing TestMain can cut the package short.
            1 => Ok((
                Outcome::Failed,
                Runtime::Incomplete {
                    lower_bound_nanos: self.package_ns,
                },
            )),
            _ => Err(invalid("inconsistent package result")),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Report {
    #[serde(flatten)]
    binding: Binding,
    build: Build,
    exit_code: i32,
    go: Summary,
}

// A durable delivery must refer to the granted package. Reuse the same rule
// for the package clock on both sides of the transport, including redelivery.
pub(crate) fn validate(grant: &Start, finish: &crate::domain::Finish) -> Result<()> {
    let report = finish
        .adapter_report
        .as_ref()
        .ok_or_else(|| invalid("missing package report"))?;
    let parsed = Report::deserialize(report)?;
    if parsed.binding != Binding::from_grant(grant)?
        || report["go"]["events"] != "stdout"
        || !finish.artifacts.contains_key("stdout")
        || parsed.go.observation(parsed.exit_code)? != (finish.outcome, finish.runtime.clone())
    {
        return Err(invalid("package report differs from the grant or result"));
    }
    Ok(())
}

pub(super) fn read(dir: &Path, grant: &Start, build: &Build, elapsed: u64) -> Result<MemberResult> {
    let receipt: Receipt = serde_json::from_reader(File::open(dir.join(REPORT))?)?;
    if receipt.binding != Binding::from_grant(grant)? || receipt.build != *build {
        return Err(invalid("result differs from package or toolchain"));
    }
    let counts = summarize(
        BufReader::new(File::open(dir.join("stdout"))?),
        &receipt.binding.selector,
        receipt.exit_code,
    )?;
    // Go rounds its package clock to milliseconds. Reject implausible values.
    if counts.package_ns > elapsed.saturating_add(1_000_000) {
        return Err(invalid("package duration exceeds the invocation"));
    }
    let (outcome, runtime) = counts.observation(receipt.exit_code)?;
    let mut report = serde_json::to_value(Report {
        binding: receipt.binding,
        build: receipt.build,
        exit_code: receipt.exit_code,
        go: counts,
    })?;
    report["go"]["events"] = json!("stdout");
    Ok(MemberResult {
        outcome,
        runtime,
        reason: None,
        phases: vec![],
        adapter_report: Some(report),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const START: &str = r#"{"Action":"start","Package":"example/p"}"#;
    const PASS: &str = r#"{"Action":"pass","Package":"example/p","Elapsed":0.012}"#;

    #[test]
    fn only_a_consistent_package_result_supplies_a_duration() {
        let complete = format!("{START}\n{PASS}");
        assert_eq!(
            summarize(complete.as_bytes(), "example/p", 0)
                .unwrap()
                .package_ns,
            12_000_000
        );
        assert!(summarize(complete.as_bytes(), "other", 0).is_err());
        assert!(summarize(complete.as_bytes(), "example/p", 1).is_err());
        for malformed in [
            START.into(),
            PASS.into(),
            format!("{complete}\n{PASS}"),
            format!("{START}\n{{"),
            format!("{START}\n{START}\n{PASS}"),
        ] {
            assert!(summarize(malformed.as_bytes(), "example/p", 0).is_err());
        }
    }

    #[test]
    fn build_failures_and_unfinished_cases_never_count_as_completed_tests() {
        let fail = r#"{"Action":"fail","Package":"example/p","Elapsed":0}"#;
        for stream in [
            format!(
                r#"{{"Action":"build-fail","ImportPath":"example/missing"}}
{START}
{fail}"#
            ),
            format!(
                "{START}\n{}",
                r#"{"Action":"fail","FailedBuild":"other","Package":"example/p","Elapsed":0}"#
            ),
            format!(
                "{START}\n{}\n{fail}",
                r#"{"Action":"output","Package":"example/p","Output":"FAIL\texample/p [build failed]\n"}"#
            ),
        ] {
            assert_eq!(
                summarize(stream.as_bytes(), "example/p", 1)
                    .unwrap_err()
                    .to_string(),
                "Go: package build failed"
            );
        }
        let start_case = r#"{"Action":"run","Package":"example/p","Test":"TestBad"}"#;
        let end_case = r#"{"Action":"fail","Package":"example/p","Test":"TestBad","Elapsed":1.0}"#;
        for stream in [
            format!("{START}\n{start_case}\n{PASS}"),
            format!("{START}\n{start_case}\n{end_case}\n{PASS}"),
            format!("{START}\n{}", PASS.replace("0.012", "-0.1")),
            format!("{START}\n{}", PASS.replace("0.012", "1e60")),
            format!("{START}\n{}", PASS.replace("Elapsed", "Other")),
        ] {
            assert!(summarize(stream.as_bytes(), "example/p", 0).is_err());
        }
    }
}
