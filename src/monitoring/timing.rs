//! Invocation timing is diagnostic. It never feeds single-test runtime learning.
mod native;
mod session;
use crate::learning::evidence::{Evidence, Sample};
use crate::{Result, domain::Runtime};
pub use native::{NativeCalls, NativeObservation, NativeRunner};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
pub use session::SessionTiming;

/// Shared costs of one process, kept apart from the individual member times.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvocationTiming {
    pub preparation_ns: Option<u64>,
    pub selection_ns: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native: Option<Box<NativeObservation>>,
}

impl InvocationTiming {
    pub(crate) fn selection(start: std::time::Instant) -> Self {
        Self {
            preparation_ns: None,
            native: None,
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
    pub(crate) fn add(&mut self, value: Option<u64>) {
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

/// Disjoint receipt counts. Marking and a duration of zero from a JUnit
/// report are independent properties, not additional attempts.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearningSummary {
    pub confirmed_attempts: u64,
    pub marked_attempts: Option<u64>,
    pub new_pairs: Option<u64>,
    pub repeat_samples: u64,
    pub skipped: u64,
    pub expected_failures: u64,
    pub opaque_parameters: u64,
    pub incomplete: u64,
    pub estimated: u64,
    pub failed: u64,
    pub unknown: u64,
    pub junit_reported_zero: Option<u64>,
}

impl LearningSummary {
    fn add(&mut self, evidence: Option<Evidence>) {
        if self.confirmed_attempts == 0 {
            self.marked_attempts = Some(0);
            self.new_pairs = Some(0);
            self.junit_reported_zero = Some(0);
        }
        self.confirmed_attempts += 1;
        let Some(e) = evidence else {
            self.unknown += 1;
            self.marked_attempts = None;
            self.new_pairs = None;
            self.junit_reported_zero = None;
            return;
        };
        self.marked_attempts = self.marked_attempts.map(|n| n + u64::from(e.marked));
        self.junit_reported_zero = self
            .junit_reported_zero
            .map(|n| n + u64::from(e.junit_zero));
        match e.sample {
            Sample::First => self.new_pairs = self.new_pairs.map(|n| n + 1),
            Sample::Repeat => self.repeat_samples += 1,
            Sample::Skipped => self.skipped += 1,
            Sample::ExpectedFailure => self.expected_failures += 1,
            Sample::OpaqueParameters => self.opaque_parameters += 1,
            Sample::Incomplete => self.incomplete += 1,
            Sample::Estimated => self.estimated += 1,
            Sample::Failed => self.failed += 1,
            Sample::Unknown => self.unknown += 1,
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
    #[serde(default)]
    pub learning: LearningSummary,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub single_sessions: Option<Vec<SessionTiming>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_runners: Option<std::collections::BTreeMap<String, NativeRunner>>,
}

impl BatchTiming {
    // Only explicit batch inspections need this projection. The attempt primary
    // key rules out duplicate uploads, including a replay after a lost ACK.
    pub(crate) fn read(
        db: &Connection,
        batch: &str,
        context: Option<(&crate::clock::Stamp, bool)>,
    ) -> Result<Self> {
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
        // A regular measurement is already an integer in the timing store.
        // Leave cleared samples unknown. Reading the delivery as a fallback
        // would restore a deleted measurement and decode every report.
        // Preserve the cheap projection for ordinary batches. Explicit sessions
        // also need pending members so a partial response never looks complete.
        macro_rules! members {
            ($fields:literal, $join:literal, $extra:literal) => {
                concat!(
                    "SELECT p.attempt=p.leader,
                    CASE WHEN p.attempt=p.leader AND t.value IS NOT NULL
                         THEN r.delivery -> '$.adapter_report.invocation_timing' END,
                    t.value,t.evidence",
                    $fields,
                    "
             FROM runner_parts p ",
                    $join,
                    " JOIN results r ON r.attempt_id=p.attempt
             LEFT JOIN timing_values t ON t.attempt_id=p.attempt ",
                    $extra,
                    " WHERE p.batch_id=?"
                )
            };
        }
        let session_received = context
            .filter(|(_, session)| *session)
            .map(|(stamp, _)| stamp);
        report.native_runners = report.discovery.as_ref().and_then(native::initial);
        let mut sessions = session::Sessions::default();
        let mut stmt = db.prepare_cached(if session_received.is_some() || report.native_runners.is_some() {
            members!(",p.leader,json_extract(a.start,'$.host_id') AS runner,a.grant_sent,
                      r.durable,w.attempt_id IS NOT NULL AND r.durable IS NOT NULL AS winner,r.attempt_id IS NOT NULL AS delivered",
                      "LEFT", "JOIN attempts a ON a.attempt_id=p.attempt
                       LEFT JOIN winners w ON w.batch_id=p.batch_id AND w.test_id=a.test_id
                                          AND w.attempt_id=p.attempt")
        } else {
            members!("","","")
        })?;
        let mut rows = stmt.query([batch])?;
        while let Some(row) = rows.next()? {
            let nanos = match row.get_ref(2)? {
                rusqlite::types::ValueRef::Null => None,
                value => match crate::store::timing::runtime(value) {
                    Ok(Runtime::Measured { nanos }) => Some(nanos),
                    _ => None,
                },
            };
            if session_received.is_some() {
                sessions.observe(row, nanos)?;
            }
            if (session_received.is_some() || report.native_runners.is_some())
                && !row.get::<_, bool>("delivered")?
            {
                continue;
            }
            let mut leader = None;
            if row.get::<_, bool>(0)? {
                let timing: InvocationTiming = row
                    .get_ref(1)?
                    .as_str()
                    .ok()
                    .and_then(|s| serde_json::from_str(s).ok())
                    .unwrap_or_default();
                report.preparation.add(timing.preparation_ns);
                report.selection.add(timing.selection_ns);
                leader = Some(timing);
            }
            if let (Some(runners), Some((received, _))) = (&mut report.native_runners, context) {
                native::observe(runners, row, leader.as_ref(), received)?;
            }
            report.learning.add(Evidence::decode(row.get(3)?));
            report.execution.add(nanos);
        }
        report.single_sessions = session_received.map(|received| sessions.finish(received));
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
        crate::store::timing::install(&db).unwrap();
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
            INSERT INTO timings VALUES
                ('a','{"quality":"measured","nanos":0}'),
                ('b','{"quality":"incomplete","lower_bound_nanos":8}'),
                ('c','{"quality":"measured","nanos":42}');
        "#).unwrap();
        let data = BatchTiming::read(&db, "old", None).unwrap();
        assert_eq!(data.discovery, None);
        assert_eq!(data.learning.new_pairs, None);
        assert_eq!(data.learning.unknown, 3);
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
    #[test]
    fn ten_thousand_cases_keep_integer_precision_and_respect_timing_cleanup() {
        let db = database();
        db.execute_batch(r#"
          WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i+1 FROM n WHERE i<9999)
          INSERT INTO runner_parts SELECT 'a'||i,'a'||(i/100*100),'cold',i FROM n;
          INSERT INTO results SELECT attempt,
            '{"runtime":{"quality":"measured","nanos":3500001},"adapter_report":{"invocation_timing":{"preparation_ns":1000001,"selection_ns":47001}}}'
          FROM runner_parts;
          INSERT INTO timing_values(attempt_id,value,evidence) SELECT attempt,3500001,1 FROM runner_parts;
        "#).unwrap();
        let start = std::time::Instant::now();
        let data = BatchTiming::read(&db, "cold", None).unwrap();
        eprintln!(
            "Timing query for 10000 cases across 100 invocations: {:?}",
            start.elapsed()
        );
        assert_eq!(data.execution.total_ns, Some(35_000_010_000));
        assert_eq!(data.execution.measured, 10000);
        assert_eq!(data.learning.new_pairs, Some(10000));
        assert_eq!(data.selection.total_ns, Some(4_700_100));
        assert_eq!(data.preparation.total_ns, Some(100_000_100));
        assert_eq!(data.preparation.measured, 100);
        db.execute("DELETE FROM timing_values WHERE attempt_id='a0'", [])
            .unwrap();
        let after = BatchTiming::read(&db, "cold", None).unwrap();
        assert_eq!(after.execution.measured, 9999);
        assert_eq!(after.learning.new_pairs, None);
        assert_eq!(after.learning.unknown, 1);
        assert_eq!(after.execution.unknown, 1);
        assert_eq!(after.preparation.measured, 99);
        assert_eq!(after.preparation.unknown, 1);
    }

    fn sessions_db() -> Connection {
        let db = database();
        db.execute_batch(r#"
             CREATE TABLE attempts(attempt_id TEXT PRIMARY KEY, test_id TEXT, start TEXT, grant_sent TEXT);
             CREATE TABLE winners(batch_id TEXT, test_id TEXT, attempt_id TEXT, PRIMARY KEY(batch_id,test_id));
             ALTER TABLE results ADD COLUMN durable TEXT;
             INSERT INTO runner_parts VALUES ('a','a','old',0),('b','a','old',0);
             INSERT INTO attempts VALUES ('a','first','{"host_id":"east"}','{"domain":"boot","nanos":30}'),
                                         ('b','second','{"host_id":"east"}','{"domain":"boot","nanos":30}');
             INSERT INTO results VALUES
                 ('a','{}','{"domain":"boot","nanos":140}'),
                 ('b','{}','{"domain":"boot","nanos":90}');
             INSERT INTO winners VALUES ('old','first','a'),('old','second','b');
             INSERT INTO timing_values(attempt_id,value) VALUES ('a',0),('b',14);
        "#).unwrap();
        db
    }

    fn sessions(db: &Connection, domain: &str, received: u64) -> Vec<SessionTiming> {
        let start = crate::clock::Stamp {
            domain: domain.into(),
            nanos: received,
        };
        BatchTiming::read(db, "old", Some((&start, true)))
            .unwrap()
            .single_sessions
            .unwrap()
    }

    #[test]
    fn explicit_session_separates_wait_and_work_from_the_last_confirmation() {
        let db = sessions_db();
        let initial = sessions(&db, "boot", 10).pop().unwrap();
        assert_eq!(initial.runner, "east");
        assert_eq!((initial.wait_ns, initial.elapsed_ns), (Some(20), Some(110)));
        assert_eq!(
            initial.execution,
            PhaseTotal {
                total_ns: Some(14),
                measured: 2,
                unknown: 0
            }
        );
        for (domain, time, wait) in [
            ("boot", 30, Some(0)),
            ("boot", 31, None),
            ("old-boot", 1, None),
        ] {
            let item = sessions(&db, domain, time).pop().unwrap();
            assert_eq!(item.wait_ns, wait);
            assert_eq!(item.elapsed_ns, initial.elapsed_ns);
        }
        // A slower receipt need not be the last row in query order.
        db.execute_batch(
            r#"UPDATE results SET durable='{"domain":"boot","nanos":200}' WHERE attempt_id='b';
                            DELETE FROM timing_values WHERE attempt_id='b';"#,
        )
        .unwrap();
        let after = sessions(&db, "boot", 10).pop().unwrap();
        assert_eq!(after.elapsed_ns, Some(170));
        assert_eq!(
            after.execution,
            PhaseTotal {
                total_ns: Some(0),
                measured: 1,
                unknown: 1
            }
        );
    }

    #[test]
    fn explicit_session_rejects_reversals_missing_stamps_and_cross_boot_intervals() {
        for mutation in [
            "UPDATE results SET durable=NULL",
            "UPDATE results SET durable='invalid'",
            r#"UPDATE results SET durable='{"domain":"other","nanos":140}' WHERE attempt_id='b'"#,
            r#"UPDATE results SET durable='{"domain":"boot","nanos":29}' WHERE attempt_id='b'"#,
            "DELETE FROM winners WHERE attempt_id='a'",
            "DELETE FROM runner_parts WHERE attempt='a'",
        ] {
            let db = sessions_db();
            db.execute_batch(mutation).unwrap();
            assert_eq!(sessions(&db, "boot", 10)[0].elapsed_ns, None, "{mutation}");
        }
        for mutation in [
            "UPDATE attempts SET grant_sent=NULL WHERE attempt_id='b'",
            r#"UPDATE attempts SET grant_sent='{"domain":"boot","nanos":31}' WHERE attempt_id='b'"#,
            r#"UPDATE attempts SET grant_sent='{"domain":"","nanos":30}'"#,
        ] {
            let db = sessions_db();
            db.execute_batch(mutation).unwrap();
            let item = sessions(&db, "boot", 10).pop().unwrap();
            assert_eq!((item.wait_ns, item.elapsed_ns), (None, None), "{mutation}");
        }
    }

    #[test]
    fn explicit_session_never_uses_an_aborted_grant_or_pending_member_to_finish_another() {
        let db = sessions_db();
        db.execute_batch(r#"
            INSERT INTO runner_parts VALUES ('c','c','old',0),('d','d','old',0);
            INSERT INTO attempts VALUES
              ('c','first','{"host_id":"east"}','{"domain":"boot","nanos":12}'),
              ('d','second','{"host_id":"west"}','{"domain":"boot","nanos":60}');
            INSERT INTO results VALUES ('c','{"outcome":"aborted"}','{"domain":"boot","nanos":700}');
        "#).unwrap();
        let reports = sessions(&db, "boot", 10);
        assert_eq!(reports.len(), 3);
        assert_eq!(reports[0].elapsed_ns, Some(110));
        assert_eq!(reports[1].runner, "east");
        assert_eq!(reports[2].runner, "west");
        for report in &reports[1..] {
            assert_eq!(report.confirmed, 0);
            assert_eq!(report.elapsed_ns, None);
            assert_eq!(report.execution.unknown, 1);
        }
        assert_eq!(reports, sessions(&db, "boot", 10));
    }
}
