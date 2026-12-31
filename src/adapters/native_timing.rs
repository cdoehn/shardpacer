//! Native measurements are diagnostic. They never enter a build fingerprint
//! or replace a test result. A killed sandbox may leave no timing record.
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

fn read(dir: &Path, elapsed: u64) -> Option<NativeCalls> {
    let file = File::open(dir.join(MOUNT.0)).ok()?;
    let mut data = Vec::new();
    file.take(2049).read_to_end(&mut data).ok()?;
    if data.len() > 2048 {
        return None;
    }
    let calls: NativeCalls = serde_json::from_slice(&data).ok()?;
    if calls.configure.measured > 1 || calls.build.measured > 1 || calls.execution.measured > 1 {
        return None;
    }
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
    Some(calls)
}

pub(super) fn discovery(dir: &Path, start: std::time::Instant) -> InvocationTiming {
    let mut observation = InvocationTiming::selection(start);
    let elapsed = observation.selection_ns.unwrap_or_default();
    observation.native = Some(Box::new(NativeObservation {
        runner: None,
        calls: read(dir, elapsed),
    }));
    observation
}

/// Only the leading result carries the shared command totals. The controller
/// attributes the invocation to the host recorded with the start grant.
pub(super) fn attach(dir: &Path, elapsed: u64, result: &mut MemberResult) -> Result<()> {
    if let Some(calls) = read(dir, elapsed) {
        let timing = InvocationTiming {
            native: Some(Box::new(NativeObservation {
                runner: None,
                calls: Some(calls),
            })),
            ..Default::default()
        };
        let report = result
            .adapter_report
            .get_or_insert_with(|| serde_json::json!({}));
        report["invocation_timing"] = serde_json::to_value(timing)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitor::PhaseTotal;
    use std::fs;

    #[test]
    fn native_calls_reject_truncation_overflow_and_inconsistent_counts() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(MOUNT.0);
        let sample = |n| PhaseTotal {
            total_ns: Some(n),
            measured: 1,
            unknown: 0,
        };
        let mut calls = NativeCalls {
            configure: sample(2),
            build: sample(3),
            ..Default::default()
        };
        let check = |calls: &NativeCalls, elapsed| {
            fs::write(&path, serde_json::to_vec(calls).unwrap()).unwrap();
            read(dir.path(), elapsed)
        };
        assert_eq!(check(&calls, 5).unwrap(), calls);
        assert!(check(&calls, 4).is_none());
        calls.build = sample(u64::MAX);
        assert!(check(&calls, u64::MAX).is_none());
        calls.build = sample(0);
        assert!(check(&calls, 2).is_some());
        calls.build.measured = 0;
        assert!(check(&calls, 2).is_none());
        calls.build.measured = 2;
        assert!(check(&calls, 2).is_none());
        calls.build = sample(3);
        let raw = serde_json::to_vec(&calls).unwrap();
        fs::write(&path, &raw[..raw.len() - 1]).unwrap();
        assert!(read(dir.path(), 5).is_none());
        fs::write(&path, [raw, vec![b' '; 2048]].concat()).unwrap();
        assert!(read(dir.path(), 5).is_none());
    }
}
