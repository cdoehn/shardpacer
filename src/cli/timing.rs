use shardpacer::monitor::{BatchTiming, InvocationTiming, PhaseTotal};

fn value(nanos: Option<u64>) -> String {
    nanos
        .map(crate::presentation::nanos)
        .unwrap_or_else(|| "Unknown".into())
}

pub(super) fn discovery(timing: &InvocationTiming) -> String {
    if let Some(t) = &timing.native {
        let Some(calls) = &t.calls else {
            return format!(
                "Native timings unavailable · Overall {}",
                value(timing.selection_ns)
            );
        };
        return format!(
            "{} · Configure {} · Build {} · Discovery {} · Overall {}",
            t.runner.as_deref().unwrap_or("Runner"),
            native_total(&calls.configure),
            native_total(&calls.build),
            native_total(&calls.discovery),
            value(timing.selection_ns)
        );
    }
    format!(
        "Preparation {} · Selection {}",
        value(timing.preparation_ns),
        value(timing.selection_ns)
    )
}

fn native_total(phase: &PhaseTotal) -> String {
    if phase.measured == 0 && phase.unknown == 0 {
        return "No recorded calls".into();
    }
    total(phase)
}

fn total(phase: &PhaseTotal) -> String {
    format!(
        "{} ({} measured, {} unknown)",
        value(phase.total_ns),
        phase.measured,
        phase.unknown
    )
}

fn count(n: Option<u64>) -> String {
    n.map(|v| v.to_string()).unwrap_or_else(|| "Unknown".into())
}

use shardpacer::learning::history::{Sample, Timing};

#[derive(serde::Serialize)]
struct Entry<'a> {
    #[serde(flatten)]
    row: &'a Timing,
    #[serde(rename = "Series sample")]
    status: String,
    #[serde(rename = "Measured duration")]
    duration: String,
}

pub(super) fn list(entries: &[Timing]) -> serde_json::Result<String> {
    // Keep references to the original rows. Avoid building a second copy of
    // the entire history as a JSON tree to add two display fields.
    #[derive(serde::Serialize)]
    #[serde(tag = "type", rename_all = "snake_case")]
    enum Display<'a> {
        Timings { entries: Vec<Entry<'a>> },
    }
    serde_json::to_string_pretty(&Display::Timings {
        entries: entries.iter().map(entry).collect(),
    })
}

fn entry(row: &Timing) -> Entry<'_> {
    use shardpacer::domain::Runtime;
    let reason = match row.sample_reason {
        Some(Sample::First) => "First accepted sample for this runner series",
        Some(Sample::Repeat) => "Repeat sample for this runner series",
        Some(Sample::Skipped) => "Skipped",
        Some(Sample::ExpectedFailure) => "Expected failure",
        Some(Sample::OpaqueParameters) => "Opaque parameters prevent reliable comparison",
        Some(Sample::Incomplete) => "Incomplete measurement",
        Some(Sample::Estimated) => "Estimated duration",
        Some(Sample::Failed) => "Failed test",
        Some(Sample::Unknown) | None => "Reason unknown",
    };
    let status = match row.measured_series_sample {
        Some(true) => "Eligible",
        Some(false) => "Excluded",
        None => "Eligibility unknown",
    };
    let duration = match row.runtime {
        Runtime::Measured { nanos: 0 } if row.junit_reported_zero == Some(true) => {
            "0 s (JUnit report)".into()
        }
        Runtime::Measured { nanos } => value(Some(nanos)),
        _ => value(None),
    };
    Entry {
        row,
        status: format!("{status} · {reason}"),
        duration,
    }
}

pub(super) fn summary(timing: &BatchTiming) -> serde_json::Value {
    let l = &timing.learning;
    let mut report = serde_json::json!({
        "Discovery": timing.discovery.as_ref().map(discovery).unwrap_or_else(|| "Unknown".to_owned()),
        "Confirmed attempts": l.confirmed_attempts,
        "Marked learning attempts": count(l.marked_attempts),
        "JUnit reports with zero duration": count(l.junit_reported_zero),
        "Learning at confirmation": {
            "New test-runner pairs": count(l.new_pairs),
            "Repeat samples": l.repeat_samples,
            "Skipped": l.skipped,
            "Expected failures": l.expected_failures,
            "Opaque parameters": l.opaque_parameters,
            "Incomplete": l.incomplete,
            "Estimated": l.estimated,
            "Failed": l.failed,
            "Unknown": l.unknown,
        },
        "Cumulative worker time (parallel work included)": {
            "Process preparation": total(&timing.preparation),
            "Test selection": total(&timing.selection),
            "Test execution": total(&timing.execution),
        }
    });
    if let Some(runners) = &timing.native_runners {
        report["Native calls per runner (including discovery)"] = serde_json::Value::Array(
            runners
                .iter()
                .map(|(name, r)| {
                    serde_json::json!({
                        "Runner": name,
                        "Configure": native_total(&r.calls.configure),
                        "Build": native_total(&r.calls.build),
                        "Discovery": native_total(&r.calls.discovery),
                        "Test commands": native_total(&r.calls.execution),
                        "Missing reports": r.missing_reports,
                        "Confirmed results": r.confirmed,
                        "Batch receipt to last confirmed result": value(r.last_result_ns),
                    })
                })
                .collect(),
        );
    }
    if let Some(sessions) = &timing.single_sessions {
        report["Single sessions"] = serde_json::Value::Array(
            sessions
                .iter()
                .map(|session| {
                    serde_json::json!({
                        "Runner": session.runner,
                        "Leader attempt":session.leader,
                        "Members":session.members,
                        "Confirmed results":session.confirmed,
                        "Wait before grant": value(session.wait_ns),
                        "Grant to last required result": value(session.elapsed_ns),
                        "Individual test times":total(&session.execution),
                    })
                })
                .collect(),
        );
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_calls_keep_absence_separate_from_a_measured_zero() {
        let mut phase = PhaseTotal::default();
        assert_eq!(native_total(&phase), "No recorded calls");
        phase.measured = 1;
        phase.total_ns = Some(0);
        assert!(native_total(&phase).starts_with("0 s (1 measured"));
        assert_eq!(serde_json::to_value(&phase).unwrap()["total_ns"], 0);
        phase.total_ns = None;
        assert!(native_total(&phase).starts_with("Unknown"));
    }

    #[test]
    fn exact_json_stays_unrounded_when_human_units_change() {
        let timing = BatchTiming {
            discovery: Some(InvocationTiming {
                preparation_ns: Some(0),
                selection_ns: None,
                native: None,
            }),
            execution: PhaseTotal {
                total_ns: Some(3_312_345_678),
                measured: 2,
                unknown: 1,
            },
            ..Default::default()
        };
        let report = summary(&timing);
        assert_eq!(report["Discovery"], "Preparation 0 s · Selection Unknown");
        assert_eq!(
            report["Cumulative worker time (parallel work included)"]["Test execution"],
            "3.31 s (2 measured, 1 unknown)"
        );
        assert_eq!(
            serde_json::to_value(&timing).unwrap()["execution"]["total_ns"],
            3_312_345_678_u64
        );
    }
}
