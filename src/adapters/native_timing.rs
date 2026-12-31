//! Keep diagnostic measurements outside the signed-off build identity and
//! the test report. A killed sandbox can leave no timing record at all.
use super::MemberResult;
use crate::Result;
use crate::monitor::{InvocationTiming, NativeCalls, NativeObservation};
use std::fs::File;
use std::io::Read;
use std::path::Path;

pub(super) const MOUNT: (&str, &str) = ("native-timing.json", "/run/native-timing.json");

/// Also report completed commands when a later build or discovery fails.
pub(super) fn capture(run: impl FnOnce(&mut NativeCalls) -> Result<()>) -> Result<()> {
    let mut calls = NativeCalls::default();
    let result = run(&mut calls);
    if let Ok(file) = File::create(MOUNT.1) {
        let _ = serde_json::to_writer(std::io::BufWriter::new(file), &calls);
    }
    result
}

pub(super) fn read(dir: &Path, elapsed: u64) -> Option<Box<NativeObservation>> {
    let file = File::open(dir.join(MOUNT.0)).ok()?;
    let calls: NativeCalls = serde_json::from_reader(file.take(2048)).ok()?;
    // These are disjoint commands in one sandbox. Reject impossible totals.
    let mut remaining = elapsed;
    for phase in calls.phases() {
        if phase.unknown != 0
            || phase.measured > u32::MAX.into()
            || (phase.measured == 0) != phase.total_ns.is_none()
        {
            return None;
        }
        remaining = remaining.checked_sub(phase.total_ns.unwrap_or_default())?;
    }
    Some(Box::new(NativeObservation {
        runner: None,
        calls,
    }))
}

pub(super) fn attach(dir: &Path, elapsed: u64, result: &mut MemberResult) -> Result<()> {
    if let Some(native) = read(dir, elapsed) {
        let timing = InvocationTiming {
            native: Some(native),
            ..Default::default()
        };
        let report = result
            .adapter_report
            .get_or_insert_with(|| serde_json::json!({}));
        report["invocation_timing"] = serde_json::to_value(timing)?;
    }
    Ok(())
}
