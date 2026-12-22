//! Keep Flutter's complete machine stream in the mandatory stdout artifact.
//! The durable result needs only the validated counts and invocation binding.
use super::*;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::io::{BufRead, BufReader};

fn number(value: &Value) -> Result<u64> {
    value.as_u64().ok_or_else(|| invalid("missing event ID"))
}

pub(super) fn read(input: File, receipt: Receipt) -> Result<MemberResult> {
    let path = Path::new("/work").join(&receipt.selector);
    let mut suite = None;
    let mut seen = BTreeSet::new();
    let mut running = BTreeSet::new();
    let (mut passed, mut failed, mut skipped) = (0u64, 0u64, 0u64);
    let mut success = None;
    for line in BufReader::new(input).lines() {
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
                match event["result"].as_str() {
                    Some("failure" | "error") => failed += 1,
                    Some("success") if event["hidden"] == true => (),
                    Some("success") if event["skipped"] == true => skipped += 1,
                    Some("success") => passed += 1,
                    _ => return Err(invalid("unknown native result")),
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
    if suite.is_none()
        || seen.is_empty()
        || !running.is_empty()
        || success != Some(ok)
        || receipt.exit_code != i32::from(!ok)
    {
        return Err(invalid("incomplete report or conflicting process outcome"));
    }
    Ok(MemberResult {
        outcome: if ok { Outcome::Passed } else { Outcome::Failed },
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
        reason: None,
        adapter_report: Some(json!({
            "selector":receipt.selector,"build":receipt.build,"exit_code":receipt.exit_code,
            "flutter":{"passed":passed,"failed":failed,"skipped":skipped,"events":"stdout"}
        })),
    })
}
