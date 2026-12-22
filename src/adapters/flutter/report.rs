//! Keep Flutter's complete machine stream in the mandatory stdout artifact.
//! The durable result needs only the validated counts and invocation binding.
use super::*;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::io::{BufRead, BufReader};

fn number(value: &Value) -> Result<u64> {
    value.as_u64().ok_or_else(|| invalid("missing event ID"))
}

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
struct Counts {
    passed: u64,
    failed: u64,
    skipped: u64,
}

impl Counts {
    fn empty(&self) -> bool {
        self == &Self::default()
    }

    fn exit_code(&self) -> i32 {
        if self.empty() {
            79
        } else {
            i32::from(self.failed != 0)
        }
    }

    fn outcome(&self) -> (Outcome, Option<&'static str>) {
        if self.failed != 0 {
            (Outcome::Failed, None)
        } else if self.passed != 0 {
            (Outcome::Passed, None)
        } else if self.empty() {
            (
                Outcome::Skipped,
                Some("No runnable Flutter VM tests in this file"),
            )
        } else {
            (
                Outcome::Skipped,
                Some("All Flutter tests in this file were skipped"),
            )
        }
    }
}

// Skips are terminal and can affect batch exit status. Check the same native
// counts and selector again when accepting the delivery on the controller.
pub(crate) fn validate_skip(start: &Start, finish: &crate::domain::Finish) -> Result<()> {
    let report = finish
        .adapter_report
        .as_ref()
        .ok_or_else(|| invalid("missing skip report"))?;
    let data = &report["flutter"];
    let counts = Counts::deserialize(data)?;
    let (outcome, reason) = counts.outcome();
    if start.identity.adapter != Kind::Flutter.id()
        || start.selector.as_deref() != Some(&start.identity.logical_path)
        || report["selector"] != start.identity.logical_path
        || outcome != finish.outcome
        || reason != finish.reason.as_deref()
        || report["exit_code"] != counts.exit_code()
        || data.get("no_vm_tests") != counts.empty().then_some(&Value::Bool(true))
        || !matches!(
            finish.runtime,
            Runtime::Incomplete {
                lower_bound_nanos: 0
            }
        )
    {
        return Err(invalid("inconsistent skipped file report"));
    }
    Ok(())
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
                if started
                    || suite.is_some()
                    || suite_count.is_some()
                    || event["protocolVersion"].as_str().is_none_or(str::is_empty)
                {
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
                if suite.is_some()
                    || value["path"].as_str() != path.to_str()
                    || value.get("platform").is_some_and(|p| p != "vm")
                {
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
    let counts = Counts {
        passed,
        failed,
        skipped,
    };
    let ok = failed == 0;
    let empty = counts.empty();
    // A platform filter can remove the suite entirely. An empty main() leaves
    // the successful hidden loader as the only test. Both return exit 79.
    let complete = match (suite, suite_count) {
        (None, Some(0)) => seen.is_empty() && empty,
        (Some(_), Some(1)) => !seen.is_empty(),
        (Some(_), None) => !empty && !seen.is_empty(),
        _ => false,
    };
    if !complete
        || !running.is_empty()
        || success != Some(ok)
        || (empty && !started)
        || (error && ok)
        || exit_code != counts.exit_code()
    {
        return Err(invalid("incomplete report or conflicting process outcome"));
    }
    Ok(counts)
}

pub(super) fn read(input: File, receipt: Receipt) -> Result<MemberResult> {
    let counts = summarize(BufReader::new(input), &receipt.selector, receipt.exit_code)?;
    let (outcome, reason) = counts.outcome();
    let mut flutter = serde_json::to_value(&counts)?;
    flutter["events"] = "stdout".into();
    if counts.empty() {
        flutter["no_vm_tests"] = true.into();
    }
    Ok(MemberResult {
        outcome,
        runtime: if outcome == Outcome::Skipped {
            Runtime::Incomplete {
                lower_bound_nanos: 0,
            }
        } else {
            Runtime::Measured {
                nanos: receipt.nanos,
            }
        },
        phases: vec![],
        reason: reason.map(str::to_owned),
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

    #[test]
    fn only_a_complete_empty_vm_run_matches_exit_79() {
        let start = r#"{"type":"start","protocolVersion":"0.1.1"}"#;
        let none = r#"{"type":"allSuites","count":0}"#;
        let one = r#"{"type":"allSuites","count":1}"#;
        let done = r#"{"type":"done","success":true}"#;
        let filtered = format!("{start}\n{none}\n{done}");
        let hidden = format!(
            "{start}\n{}",
            VALID
                .replace(r#""hidden":false"#, r#""hidden":true"#)
                .replace(done, &format!("{one}\n{done}"))
        );
        let at = |s: &str, code| summarize(s.as_bytes(), "test/a_test.dart", code);
        for stream in [&filtered, &hidden] {
            assert_eq!(at(stream, 79).unwrap(), Counts::default());
            for code in [0, 1, 2, -1] {
                assert!(at(stream, code).is_err());
            }
        }
        let visible = VALID.replace(r#""skipped":false"#, r#""skipped":true"#);
        assert_eq!(at(&visible, 0).unwrap().skipped, 1);
        for broken in [
            format!("{start}\n{none}"),
            format!("{start}\n{done}"),
            format!("{none}\n{done}"),
            filtered.replace(none, one),
            hidden.replace(one, none),
            format!("{start}\n{none}\n{none}\n{done}"),
            filtered.replace(
                done,
                &format!("{}\n{done}", r#"{"type":"error","error":"load failed"}"#),
            ),
            hidden.replace(r#""result":"success""#, r#""result":"error""#),
            hidden.replace("a_test.dart", "other_test.dart"),
            hidden.replace(r#""success":true"#, r#""success":false"#),
            hidden.replace(r#""hidden":true"#, r#""hidden":false"#),
            visible,
        ] {
            assert!(at(&broken, 79).is_err(), "{broken}");
        }
    }
}
