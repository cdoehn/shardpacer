use shardpacer::monitor::{BatchTiming, InvocationTiming, PhaseTotal};

fn value(nanos: Option<u64>) -> String {
    nanos
        .map(crate::presentation::nanos)
        .unwrap_or_else(|| "Unknown".into())
}

pub(super) fn discovery(timing: &InvocationTiming) -> String {
    format!(
        "Preparation {} · Selection {}",
        value(timing.preparation_ns),
        value(timing.selection_ns)
    )
}

fn total(phase: &PhaseTotal) -> String {
    format!(
        "{} ({} measured, {} unknown)",
        value(phase.total_ns),
        phase.measured,
        phase.unknown
    )
}

pub(super) fn summary(timing: &BatchTiming) -> serde_json::Value {
    serde_json::json!({
        "Discovery": timing.discovery.as_ref().map(discovery).unwrap_or_else(|| "Unknown".to_owned()),
        "Cumulative worker time (parallel work included)": {
            "Process preparation": total(&timing.preparation),
            "Test selection": total(&timing.selection),
            "Test execution": total(&timing.execution),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_json_stays_unrounded_when_human_units_change() {
        let timing = BatchTiming {
            discovery: Some(InvocationTiming {
                preparation_ns: Some(0),
                selection_ns: None,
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
