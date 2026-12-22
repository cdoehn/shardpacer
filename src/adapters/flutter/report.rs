//! Keep Flutter's complete machine stream in the mandatory stdout artifact.
//! The durable result needs only the validated counts and invocation binding.
use super::*;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::io::{BufRead, BufReader};

fn number(value: &Value) -> Result<u64> {
    value.as_u64().ok_or_else(|| invalid("missing event ID"))
}

#[derive(Debug, Default, PartialEq)]
struct Counts {
    passed: u64,
    failed: u64,
    skipped: u64,
}

fn summarize(input: impl BufRead, selector: &str, exit_code: i32) -> Result<Counts> {
    let path = Path::new("/work").join(selector);
    let mut started = false;
    let mut suite_count = None;
    let mut suite = None;
    let mut error = false;
    let mut seen = BTreeSet::new();
    let mut running = BTreeSet::new();
    let (mut passed, mut failed, mut skipped) = (0u64, 0u64, 0u64);
    let mut success = None;
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let event: Value = serde_json::from_str(&line)?;
        // Flutter also emits arrays with tool events, e.g. the VM service URI.
        if event.is_array() {
            continue;
        }
        if success.is_some() {
            return Err(invalid("unexpected event after completion"));
        }
        match event["type"].as_str() {
            Some("start") => {
                if started || suite.is_some() || suite_count.is_some() {
                    return Err(invalid("unexpected protocol start"));
                }
                started = true;
            }
            Some("allSuites") => {
                if suite_count.replace(number(&event["count"])?).is_some() {
                    return Err(invalid("duplicate suite count"));
                }
            }
            Some("error") => error = true,
            Some("suite") => {
                let value = &event["suite"];
                if suite.is_some() || value["path"].as_str() != path.to_str() {
                    return Err(invalid("unselected or duplicate suite"));
                }
                suite = Some(number(&value["id"])?);
            }
            Some("testStart") => {
                let test = &event["test"];
                let id = number(&test["id"])?;
                if Some(number(&test["suiteID"])?) != suite || !seen.insert(id) {
                    return Err(invalid("wrong suite or duplicate test start"));
                }
                running.insert(id);
            }
            Some("testDone") => {
                if !running.remove(&number(&event["testID"])?) {
                    return Err(invalid("unexpected test completion"));
                }
                // The SDK reports skips as successes. A missing flag must never
                // turn a skip or a hidden loader into a measured passing test.
                match (
                    event["result"].as_str(),
                    event["hidden"].as_bool(),
                    event["skipped"].as_bool(),
                ) {
                    (Some("failure" | "error"), Some(_), Some(false)) => failed += 1,
                    (Some("success"), Some(true), Some(_)) => (),
                    (Some("success"), Some(false), Some(true)) => skipped += 1,
                    (Some("success"), Some(false), Some(false)) => passed += 1,
                    _ => return Err(invalid("invalid native completion")),
                }
            }
            Some("done") => {
                success = Some(
                    event["success"]
                        .as_bool()
                        .ok_or_else(|| invalid("missing final result"))?,
                )
            }
            Some(_) => (),
            None => return Err(invalid("missing event type")),
        }
    }
    let ok = failed == 0;
    let empty = passed + failed + skipped == 0;
    // A platform filter can remove the suite entirely. An empty main() leaves
    // the successful hidden loader as the only test. Both return exit 79.
    let complete = match (suite, suite_count) {
        (None, Some(0)) => seen.is_empty() && empty,
        (Some(_), Some(1)) => !seen.is_empty(),
        (Some(_), None) => !empty && !seen.is_empty(),
        _ => false,
    };
    let expected = if empty { 79 } else { i32::from(!ok) };
    if !complete
        || !running.is_empty()
        || success != Some(ok)
        || (empty && !started)
        || (error && ok)
        || exit_code != expected
    {
        return Err(invalid("incomplete report or conflicting process outcome"));
    }
    Ok(Counts {
        passed,
        failed,
        skipped,
    })
}

pub(super) fn read(input: File, receipt: Receipt) -> Result<MemberResult> {
    let Counts {
        passed,
        failed,
        skipped,
    } = summarize(BufReader::new(input), &receipt.selector, receipt.exit_code)?;
    let empty = passed + failed + skipped == 0;
    let (outcome, reason) = if failed > 0 {
        (Outcome::Failed, None)
    } else if passed > 0 {
        (Outcome::Passed, None)
    } else if empty {
        (
            Outcome::Skipped,
            Some("No runnable Flutter VM tests in this file".into()),
        )
    } else {
        (
            Outcome::Skipped,
            Some("All Flutter tests in this file were skipped".into()),
        )
    };
    let mut flutter = json!({"passed":passed,"failed":failed,"skipped":skipped,"events":"stdout"});
    if empty {
        flutter["no_vm_tests"] = true.into();
    }
    Ok(MemberResult {
        outcome,
        runtime: if passed + failed == 0 {
            Runtime::Incomplete {
                lower_bound_nanos: 0,
            }
        } else {
            Runtime::Measured {
                nanos: receipt.nanos,
            }
        },
        phases: vec![],
        reason,
        adapter_report: Some(json!({
            "selector":receipt.selector,"build":receipt.build,"exit_code":receipt.exit_code,
            "flutter":flutter
        })),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID: &str = r#"{"type":"suite","suite":{"id":0,"path":"/work/test/a_test.dart"}}
{"type":"testStart","test":{"suiteID":0,"id":1}}
{"type":"testDone","testID":1,"result":"success","hidden":false,"skipped":false}
{"type":"done","success":true}"#;

    fn parse(text: &str) -> Result<Counts> {
        summarize(text.as_bytes(), "test/a_test.dart", 0)
    }

    #[test]
    fn completion_flags_cannot_turn_a_damaged_result_into_a_pass() {
        assert_eq!(
            parse(VALID).unwrap(),
            Counts {
                passed: 1,
                ..Counts::default()
            }
        );
        for broken in [
            VALID.replace(r#","hidden":false"#, ""),
            VALID.replace(r#","skipped":false"#, ""),
            VALID.replace(r#""skipped":false"#, r#""skipped":"false""#),
        ] {
            assert!(parse(&broken).is_err(), "{broken}");
        }
    }

    #[test]
    fn rejects_incomplete_misbound_and_contradictory_reports() {
        let mut lines: Vec<_> = VALID.lines().collect();
        let done = lines.pop().unwrap();
        assert!(parse(&lines.join("\n")).is_err());
        let close = lines.pop().unwrap();
        let start = lines.join("\n");
        for broken in [
            format!("{start}\n{done}"),
            format!("{start}\n{close}\n{close}\n{done}"),
            format!("{VALID}\n{done}"),
            VALID.replace("a_test.dart", "other_test.dart"),
            VALID.replace(r#""testID":1"#, r#""testID":2"#),
            VALID.replace(r#""suiteID":0"#, r#""suiteID":1"#),
            VALID.replace(r#""success":true"#, r#""success":false"#),
        ] {
            assert!(parse(&broken).is_err(), "{broken}");
        }
        assert!(summarize(VALID.as_bytes(), "test/a_test.dart", 1).is_err());
    }
}
