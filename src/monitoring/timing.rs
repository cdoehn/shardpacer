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
                 CASE WHEN p.attempt=p.leader AND json_type(r.delivery,'$.adapter_report.invocation_timing')='object'
                      THEN json_extract(r.delivery,'$.adapter_report.invocation_timing') END,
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

#[cfg(test)]
mod tests {
    use super::*;
    fn database() -> Connection {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("
            CREATE TABLE prepared_batches(batch_id TEXT PRIMARY KEY, program TEXT NOT NULL);
            CREATE TABLE runner_parts(attempt TEXT PRIMARY KEY,leader TEXT,batch_id TEXT,unit_no INTEGER);
            CREATE INDEX unit_attempts ON runner_parts(batch_id,unit_no);
            CREATE TABLE results(attempt_id TEXT PRIMARY KEY,delivery TEXT NOT NULL);
            CREATE TABLE timings(attempt_id TEXT PRIMARY KEY,runtime TEXT NOT NULL);
            CREATE TABLE pytest_counts(batch_id TEXT PRIMARY KEY,invocations INTEGER);
            INSERT INTO prepared_batches VALUES ('old','{}');").unwrap();
        db
    }
    #[test]
    fn old_deliveries_partial_results_and_missing_leaders_remain_unknown() {
        let db = database();
        db.execute_batch(r#"
            INSERT INTO runner_parts VALUES ('a','a','old',0),('b','a','old',1),('c','c','old',2),('d','d','unrelated',0);
            INSERT INTO pytest_counts VALUES ('old',3);
            INSERT INTO results VALUES
             ('a','{"runtime":{"quality":"measured","nanos":0}}'),
             ('b','{"runtime":{"quality":"incomplete","lower_bound_nanos":8},"adapter_report":{"invocation_timing":{"preparation_ns":6,"selection_ns":3}}}'),
             ('c','{"adapter_report":{"invocation_timing":7}}'),
             ('d','{"runtime":{"quality":"measured","nanos":999}}');
            INSERT INTO timings VALUES('c','{"quality":"measured","nanos":42}');
        "#).unwrap();
        let data = BatchTiming::read(&db, "old").unwrap();
        assert_eq!(data.discovery, None);
        assert_eq!(
            data.preparation,
            PhaseTotal {
                total_ns: None,
                measured: 0,
                unknown: 3
            }
        );
        assert_eq!(data.selection, data.preparation);
        assert_eq!(
            data.execution,
            PhaseTotal {
                total_ns: Some(42),
                measured: 2,
                unknown: 1
            }
        );
    }
    #[test]
    fn overflow_cannot_turn_into_a_plausible_short_duration() {
        let mut total = PhaseTotal::default();
        for ns in [Some(u64::MAX), Some(1), None, Some(12)] {
            total.add(ns);
        }
        assert_eq!(
            total,
            PhaseTotal {
                total_ns: None,
                measured: 3,
                unknown: 1
            }
        );
    }
}
