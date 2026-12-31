//! Native tool invocations are not individual test runtimes. Account for the
//! collection once and for each granted invocation at its leader only.
use super::{InvocationTiming, PhaseTotal};
use crate::clock::Stamp;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NativeCalls {
    pub configure: PhaseTotal,
    pub build: PhaseTotal,
    pub discovery: PhaseTotal,
    pub execution: PhaseTotal,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NativeObservation {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runner: Option<String>,
    pub calls: Option<NativeCalls>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NativeRunner {
    pub calls: NativeCalls,
    pub missing_reports: u64,
    pub confirmed: u64,
    pub last_result_ns: Option<u64>,
}

impl PhaseTotal {
    pub(crate) fn time<T>(&mut self, f: impl FnOnce() -> T) -> T {
        let start = std::time::Instant::now();
        let result = f();
        self.add(start.elapsed().as_nanos().try_into().ok());
        result
    }

    fn merge(&mut self, other: &Self) {
        if other.measured > 0 {
            self.total_ns = if self.measured == 0 {
                other.total_ns
            } else {
                self.total_ns
                    .zip(other.total_ns)
                    .and_then(|(a, b)| a.checked_add(b))
            };
        }
        self.measured = self.measured.saturating_add(other.measured);
        self.unknown = self.unknown.saturating_add(other.unknown);
    }
}

impl NativeCalls {
    pub(crate) fn phases(&self) -> [&PhaseTotal; 4] {
        [
            &self.configure,
            &self.build,
            &self.discovery,
            &self.execution,
        ]
    }
    fn merge(&mut self, other: &Self) {
        self.configure.merge(&other.configure);
        self.build.merge(&other.build);
        self.discovery.merge(&other.discovery);
        self.execution.merge(&other.execution);
    }
}

pub(super) fn initial(discovery: &InvocationTiming) -> Option<BTreeMap<String, NativeRunner>> {
    let observation = discovery.native.as_deref()?;
    Some(BTreeMap::from([(
        observation.runner.clone()?,
        NativeRunner {
            missing_reports: u64::from(observation.calls.is_none()),
            calls: observation.calls.clone().unwrap_or_default(),
            ..Default::default()
        },
    )]))
}

pub(super) fn observe(
    runners: &mut BTreeMap<String, NativeRunner>,
    row: &rusqlite::Row<'_>,
    leader: Option<&InvocationTiming>,
    received: &Stamp,
) -> rusqlite::Result<()> {
    let runner = runners.entry(row.get("runner")?).or_default();
    if let Some(timing) = leader {
        if let Some(calls) = timing.native.as_ref().and_then(|obs| obs.calls.as_ref()) {
            runner.calls.merge(calls);
        } else {
            runner.missing_reports += 1;
        }
    }
    if row.get::<_, bool>("winner")? {
        let elapsed = row
            .get_ref("durable")?
            .as_str()
            .ok()
            .and_then(|v| serde_json::from_str::<Stamp>(v).ok())
            .and_then(|v| v.elapsed_since(received));
        runner.last_result_ns = if runner.confirmed == 0 {
            elapsed
        } else {
            runner.last_result_ns.zip(elapsed).map(|(a, b)| a.max(b))
        };
        runner.confirmed += 1;
    }
    Ok(())
}
