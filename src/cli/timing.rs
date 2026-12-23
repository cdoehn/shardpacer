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
