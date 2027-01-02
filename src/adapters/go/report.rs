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
}

#[derive(Default, Debug, Serialize)]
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

pub(super) fn read(dir: &Path, package: &str, build: &Build, elapsed: u64) -> Result<MemberResult> {
    let receipt: Receipt = serde_json::from_reader(File::open(dir.join(REPORT))?)?;
    if receipt.package != package || receipt.build != *build {
        return Err(invalid("result differs from package or toolchain"));
    }
    let counts = summarize(
        BufReader::new(File::open(dir.join("stdout"))?),
        package,
        receipt.exit_code,
    )?;
    // Go rounds its package clock to milliseconds. Reject implausible values.
    if counts.package_ns > elapsed.saturating_add(1_000_000) {
        return Err(invalid("package duration exceeds the invocation"));
    }
    let mut report =
        json!({"selector":package,"build":build,"exit_code":receipt.exit_code,"go":counts});
    report["go"]["events"] = json!("stdout");
    Ok(MemberResult {
        outcome: if receipt.exit_code == 0 {
            Outcome::Passed
        } else {
            Outcome::Failed
        },
        runtime: Runtime::Measured {
            nanos: counts.package_ns,
        },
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
}
