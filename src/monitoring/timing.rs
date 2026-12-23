//! Invocation timing is diagnostic. It never feeds single-test runtime learning.
use crate::{Result, domain::Runtime};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

/// Shared costs of one process, kept apart from the individual member times.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvocationTiming {
    pub preparation_ns: Option<u64>,
    pub selection_ns: Option<u64>,
}

impl InvocationTiming {
    pub(crate) fn selection(start: std::time::Instant) -> Self {
        Self {
            preparation_ns: None,
            selection_ns: start.elapsed().as_nanos().try_into().ok(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhaseTotal {
    pub total_ns: Option<u64>,
    pub measured: u64,
    pub unknown: u64,
}

impl PhaseTotal {
    fn add(&mut self, value: Option<u64>) {
        if let Some(nanos) = value {
            self.total_ns = if self.measured == 0 {
                Some(nanos)
            } else {
                self.total_ns.and_then(|total| total.checked_add(nanos))
            };
            self.measured += 1;
        } else {
            self.unknown += 1;
        }
    }
}

/// Work across processes. Overlapping calls contribute independently.
/// No sum in this report is elapsed wall time.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchTiming {
    pub discovery: Option<InvocationTiming>,
    pub preparation: PhaseTotal,
    pub selection: PhaseTotal,
    pub execution: PhaseTotal,
}

impl BatchTiming {
    // Only explicit batch inspections need this projection. The attempt primary
    // key rules out duplicate uploads, including a replay after a lost ACK.
    pub(crate) fn read(db: &Connection, batch: &str) -> Result<Self> {
        let discovery: Option<String> = db
            .query_row(
                "SELECT json_extract(program,'$.discovery') FROM prepared_batches WHERE batch_id=?",
                [batch],
                |r| r.get(0),
            )
            .optional()?
            .flatten();
        let mut report = Self {
            discovery: discovery.as_deref().map(serde_json::from_str).transpose()?,
            ..Default::default()
        };
        let mut stmt=db.prepare_cached(
            "SELECT p.attempt=p.leader,
                 CASE WHEN p.attempt=p.leader THEN json_extract(r.delivery,'$.adapter_report.invocation_timing') END,
                 coalesce(t.runtime,json_extract(r.delivery,'$.runtime'))
               FROM runner_parts p JOIN results r ON r.attempt_id=p.attempt
               LEFT JOIN timings t ON t.attempt_id=p.attempt WHERE p.batch_id=?")?;
        let mut rows = stmt.query([batch])?;
        while let Some(row) = rows.next()? {
            if row.get::<_, bool>(0)? {
                let raw: Option<String> = row.get(1)?;
                let timing: InvocationTiming = raw
                    .as_deref()
                    .and_then(|s| serde_json::from_str(s).ok())
                    .unwrap_or_default();
                report.preparation.add(timing.preparation_ns);
                report.selection.add(timing.selection_ns);
            }
            let raw: Option<String> = row.get(2)?;
            report.execution.add(
                match raw.as_deref().and_then(|s| serde_json::from_str(s).ok()) {
                    Some(Runtime::Measured { nanos }) => Some(nanos),
                    _ => None,
                },
            );
        }
        // A permission request can prove an interpreter was started even
        // when it exited before returning its leader's timings.
        let started: Option<u64> = db
            .query_row(
                "SELECT invocations FROM pytest_counts WHERE batch_id=?",
                [batch],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(count) = started {
            for phase in [&mut report.preparation, &mut report.selection] {
                phase.unknown = phase.unknown.max(count.saturating_sub(phase.measured));
            }
        }
        Ok(report)
    }
}
