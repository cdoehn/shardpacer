//! Read a consistent view of actual grants, unpublished copy preparations and their logical winner.
use crate::clock::{Interval, Stamp};
use crate::domain::{Artifact, BatchId, Runtime};
use crate::store::Store;
use crate::{Error, Result};
use rusqlite::{Row, params};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// All three diagnostic views use the same failed pytest phase. Only a
/// candidate missing executable requires looking at the stored traceback.
/// No log files or other artifacts are opened. The results alias is r.
pub(crate) const PROCESS_TRACE: &str = "CASE
 WHEN json_extract(r.delivery,'$.outcome')='failed'
 AND json_extract(r.delivery,'$.reason') GLOB 'FileNotFoundError: *'
 THEN (SELECT json_extract(p.value,'$.details')
       FROM json_each(r.delivery,'$.adapter_report.reports') p
       WHERE json_extract(p.value,'$.outcome')='failed'
         AND json_extract(p.value,'$.when')=CASE json_extract(r.delivery,'$.adapter_report.outcome')
             WHEN 'setup_error' THEN 'setup' WHEN 'teardown_error' THEN 'teardown' WHEN 'failed' THEN 'call' END
       LIMIT 1) END";

/// CTest and Android store an intentional skip as a successful delivery with
/// an incomplete time. Preserve that receipt and project the native result at
/// read time, including on databases from earlier versions. The result table
/// is always aliased as r. A failure must never be downgraded to a skip.
pub(crate) const DISPLAY_OUTCOME: &str = "CASE
    WHEN json_extract(r.delivery,'$.runtime.quality')='incomplete/censored'
      AND json_extract(r.delivery,'$.outcome')='passed' AND (
        json_type(r.delivery,'$.adapter_report.android_jvm.skipped')='true'
        OR json_type(r.delivery,'$.adapter_report.gradle_jvm.skipped')='true'
        OR json_extract(r.delivery,'$.adapter_report.ctest.status')='disabled'
        OR (json_extract(r.delivery,'$.adapter_report.ctest.status')='notrun'
            AND json_extract(r.delivery,'$.adapter_report.ctest.message') GLOB 'SKIP_*'))
    THEN 'skipped' ELSE json_extract(r.delivery,'$.outcome') END";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AttemptSummary {
    pub test_id: String,
    pub selector: Option<String>,
    pub attempt_id: Option<String>,
    pub host_id: String,
    pub worker_id: Option<String>,
    pub purpose: String,
    pub state: String,
    /// An absent observation leaves the actual entry unknown, including after a lost reply.
    pub started: Option<bool>,
    pub outcome: Option<String>,
    pub origin_attempt_id: Option<String>,
    pub winning_attempt_id: Option<String>,
    pub original_remaining_ns: Option<u64>,
    pub copy_ns: Option<u64>,
    pub grant_sent: Option<Stamp>,
    pub result_durable: Option<Stamp>,
    pub acknowledgement_sha256: Option<String>,
    pub runtime: Option<Runtime>,
    pub phases: Vec<Interval>,
    pub slot_released: Option<bool>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub logs: BTreeMap<String, Artifact>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagnosis: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FailureGroup {
    pub diagnosis: String,
    pub count: usize,
    pub runners: BTreeSet<String>,
}

pub(crate) fn infrastructure_failures(attempts: &[AttemptSummary]) -> Vec<FailureGroup> {
    let mut groups = BTreeMap::new();
    for a in attempts {
        if a.outcome.as_deref() != Some("infrastructure_error") {
            continue;
        }
        if let Some(reason) = &a.diagnosis {
            let group = groups.entry(reason).or_insert_with(|| FailureGroup {
                diagnosis: reason.clone(),
                count: 0,
                runners: BTreeSet::new(),
            });
            group.count += 1;
            group.runners.insert(a.host_id.clone());
        }
    }
    groups.into_values().collect()
}

fn field<T: DeserializeOwned>(row: &Row<'_>, column: usize) -> Result<Option<T>> {
    let raw: Option<String> = row.get(column)?;
    Ok(raw.as_deref().map(serde_json::from_str).transpose()?)
}

impl Store {
    pub fn batch_attempts(
        &self,
        batch: &BatchId,
        test: Option<&str>,
    ) -> Result<Vec<AttemptSummary>> {
        let mut db = self.read()?;
        let tx = db.transaction()?;
        attempts(&tx, batch, Filter::Single(test))
    }
}
/// Only winners for the entire accepted selection, confirmed on the starting
/// monotonic clock, define a comparable batch duration.
pub(crate) fn confirmed_batch_elapsed(
    db: &rusqlite::Connection,
    batch: &str,
    start: &Stamp,
) -> Result<Option<u64>> {
    let (total,comparable,last,expected):(usize,usize,Option<u64>,usize)=db.prepare_cached(
        "SELECT count(*),count(CASE WHEN json_extract(r.durable,'$.domain')=?2 THEN 1 END),
                max(json_extract(r.durable,'$.nanos')),(SELECT count(*) FROM batch_members WHERE batch_id=?1)
         FROM winners w JOIN results r USING(attempt_id) WHERE w.batch_id=?1"
    )?.query_row(params![batch,start.domain],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?)))?;
    Ok(last
        .filter(|_| total == expected && comparable == expected)
        .and_then(|last| last.checked_sub(start.nanos)))
}

/// Resolve the receipt which stopped a calibration clock through the same
/// attempt and timing history used by batch inspection.
pub(crate) fn closing_attempt(
    db: &rusqlite::Connection,
    batch: &str,
    start: &Stamp,
    duration_ns: u64,
) -> Result<Option<AttemptSummary>> {
    use rusqlite::OptionalExtension;
    let end = start
        .nanos
        .checked_add(duration_ns)
        .ok_or_else(|| Error::Invalid("invalid calibration interval".into()))?;
    let witness=db.prepare_cached(
        "SELECT w.test_id,w.attempt_id FROM winners w JOIN results r USING(attempt_id)
         WHERE w.batch_id=? AND json_extract(r.durable,'$.domain')=? AND json_extract(r.durable,'$.nanos')=?
         ORDER BY w.test_id LIMIT 1"
    )?.query_row(params![batch,start.domain,end],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?))).optional()?;
    let Some((test, id)) = witness else {
        return Ok(None);
    };
    Ok(attempts(
        db,
        &batch.to_owned().try_into()?,
        Filter::Single(Some(&test)),
    )?
    .into_iter()
    .find(|attempt| attempt.attempt_id.as_deref() == Some(&id)))
}
pub(crate) enum Filter<'a> {
    Single(Option<&'a str>),
    Page(&'a str),
    Selector(&'a str),
}
pub(crate) fn attempts(
    tx: &rusqlite::Connection,
    batch: &BatchId,
    filter: Filter<'_>,
) -> Result<Vec<AttemptSummary>> {
    let exists: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM batches WHERE batch_id=?)",
        [batch.as_str()],
        |r| r.get(0),
    )?;
    if !exists {
        return Err(Error::Missing("batch".into()));
    }
    // Old grants may predate the transmitted selector. Prefer the actual reserved node ID;
    // a logical path is the final fallback for callers that never used reservations.
    let selector = "coalesce(json_extract(a.start,'$.selector'),(SELECT selector FROM reservations z WHERE z.attempt_id=a.attempt_id),json_extract(a.start,'$.identity.logical_path'))";
    let (regular, copy, value, limit) = match filter {
        // A monitor selection is a selector, never a request for all tests
        // or a possibly identical-looking proof. Keep the selector index usable.
        Filter::Selector(name)=>(
            format!("(json_extract(a.start,'$.selector')=?2 OR (json_extract(a.start,'$.selector') IS NULL AND {selector}=?2))"),
            "json_extract(u.items,'$[0].nodeid')=?2",Some(name),-1_i64),
        Filter::Single(value) => (
            format!("(?2 IS NULL OR a.test_id=?2 OR {selector}=?2)"),
            "(?2 IS NULL OR c.test_id=?2 OR json_extract(u.items,'$[0].nodeid')=?2)",
            value,
            -1_i64,
        ),
        Filter::Page(values) => (
            format!("(json_extract(a.start,'$.selector') IN (SELECT value FROM json_each(?2))
                OR (json_extract(a.start,'$.selector') IS NULL AND {selector} IN (SELECT value FROM json_each(?2))))"),
            "json_extract(u.items,'$[0].nodeid') IN (SELECT value FROM json_each(?2))",
            Some(values),
            257,
        ),
    };
    let pytest = crate::adapter::Kind::Pytest.id();
    let sql=format!("WITH ledger AS (
            SELECT a.rowid seq,0 draft,a.test_id,{selector} selector,a.attempt_id,
                json_extract(a.start,'$.host_id') host,json_extract(a.start,'$.worker_id') worker,
                json_extract(a.start,'$.purpose') purpose,c.origin,c.original_remaining_ns,c.copy_ns,
                a.grant_sent,c.revoked,json_extract(a.start,'$.identity.adapter') adapter
            FROM attempts a LEFT JOIN end_copy_orders c ON c.attempt=a.attempt_id
            WHERE a.batch_id=?1 AND {regular}
            UNION ALL
            SELECT c.unit_no,1,c.test_id,json_extract(u.items,'$[0].nodeid'),NULL,c.host,NULL,'copy',
                c.origin,c.original_remaining_ns,c.copy_ns,NULL,c.revoked,NULL
            FROM end_copy_orders c JOIN prepared_units u USING(batch_id,unit_no)
            WHERE c.batch_id=?1 AND c.attempt IS NULL AND
                {copy})
            SELECT l.test_id,l.selector,l.attempt_id,l.host,l.worker,l.purpose,
                CASE WHEN l.revoked THEN 'withdrawn' WHEN l.draft THEN 'preparing' WHEN r.attempt_id IS NOT NULL THEN 'confirmed'
                    WHEN pending.attempt_id IS NOT NULL THEN 'awaiting_artifacts' WHEN e.attempt IS NOT NULL THEN 'started'
                    WHEN allowed.attempt IS NOT NULL THEN 'permitted' WHEN l.grant_sent IS NOT NULL THEN 'accepted'
                    ELSE 'reserved' END,
                CASE WHEN l.revoked OR l.draft THEN 0 WHEN e.attempt IS NOT NULL
                    OR json_extract(r.delivery,'$.outcome') IN ('passed','failed','skipped') THEN 1 END,
                {DISPLAY_OUTCOME},l.origin,w.attempt_id,l.original_remaining_ns,l.copy_ns,
                l.grant_sent,r.durable,r.binding,coalesce(t.runtime,json_extract(r.delivery,'$.runtime')),json_extract(r.delivery,'$.phases'),NOT k.active,
                CASE WHEN json_extract(r.delivery,'$.outcome') IN ('failed','infrastructure_error') THEN
                   (SELECT json_group_object(name,json_object('sha256',sha256,'length',length))
                    FROM artifact_refs WHERE attempt_id=l.attempt_id AND name IN ('stdout','stderr')) END,
                CASE json_extract(r.delivery,'$.outcome')
                  WHEN 'infrastructure_error' THEN json_extract(r.delivery,'$.phase')
                  WHEN 'failed' THEN CASE WHEN l.adapter='{pytest}' THEN CAST(json_extract(r.delivery,'$.adapter_report.outcome') AS TEXT) END END,
                CASE json_extract(r.delivery,'$.outcome')
                  WHEN 'infrastructure_error' THEN json_extract(r.delivery,'$.reason')
                  WHEN 'failed' THEN CAST(json_extract(r.delivery,'$.adapter_report.build.task') AS TEXT) END,
                CASE WHEN json_type(r.delivery,'$.adapter_report.build_failure')='object' THEN json_extract(r.delivery,'$.adapter_report.build_failure') END,
                CASE WHEN json_extract(r.delivery,'$.outcome')='failed' THEN json_extract(r.delivery,'$.reason') END,
                {PROCESS_TRACE}
            FROM ledger l LEFT JOIN winners w ON w.batch_id=?1 AND w.test_id=l.test_id
            LEFT JOIN results r ON r.attempt_id=l.attempt_id LEFT JOIN pending_deliveries pending ON pending.attempt_id=l.attempt_id
            LEFT JOIN timings t ON t.attempt_id=l.attempt_id LEFT JOIN execution_starts e ON e.attempt=l.attempt_id
            LEFT JOIN permitted_tests allowed ON allowed.attempt=l.attempt_id LEFT JOIN runner_parts p ON p.attempt=l.attempt_id
            LEFT JOIN runner_bookings k ON k.attempt=coalesce(p.leader,l.attempt_id) WHERE NOT EXISTS(SELECT 1 FROM cleaned_attempts z WHERE z.attempt=l.attempt_id) ORDER BY l.draft,l.seq LIMIT ?3");
    let mut stmt = tx.prepare_cached(&sql)?;
    let mut rows = stmt.query(params![batch.as_str(), value, limit])?;
    let mut summaries = Vec::new();
    while let Some(row) = rows.next()? {
        let outcome: Option<String> = row.get(8)?;
        let diagnosis = match outcome.as_deref() {
            Some("infrastructure_error") => Some(crate::adapter::diagnostics::summary(
                row.get::<_, Option<String>>(20)?.as_deref(),
                row.get::<_, Option<String>>(21)?.as_deref(),
                row.get::<_, Option<String>>(22)?.as_deref(),
            )),
            Some("failed") => {
                let native: Option<String> = row.get(20)?;
                let reason: Option<String> = row.get(23)?;
                let trace: Option<String> = row.get(24)?;
                let observed = crate::adapter::diagnostics::cause::pytest(
                    reason.as_deref().unwrap_or_default(),
                    trace.as_deref().filter(|_| native.is_some()),
                );
                Some(crate::adapter::diagnostics::failed_test(
                    native.as_deref(),
                    row.get::<_, Option<String>>(21)?.as_deref(),
                    row.get::<_, Option<String>>(22)?.as_deref(),
                    observed.as_ref(),
                ))
            }
            _ => None,
        };
        summaries.push(AttemptSummary {
            logs: field(row, 19)?.unwrap_or_default(),
            diagnosis,
            test_id: row.get(0)?,
            selector: row.get(1)?,
            attempt_id: row.get(2)?,
            host_id: row.get(3)?,
            worker_id: row.get(4)?,
            purpose: row.get(5)?,
            state: row.get(6)?,
            started: row.get(7)?,
            outcome,
            origin_attempt_id: row.get(9)?,
            winning_attempt_id: row.get(10)?,
            original_remaining_ns: row.get(11)?,
            copy_ns: row.get(12)?,
            grant_sent: field(row, 13)?,
            result_durable: field(row, 14)?,
            acknowledgement_sha256: row.get(15)?,
            runtime: field(row, 16)?,
            phases: field(row, 17)?.unwrap_or_default(),
            slot_released: row.get(18)?,
        });
    }
    Ok(summaries)
}

#[cfg(test)]
mod calibration_tests {
    use super::*;
    #[test]
    fn durable_receipts_outvote_process_exit_and_require_the_full_comparable_selection() {
        let db = rusqlite::Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE batch_members(batch_id,selector);
            CREATE TABLE winners(batch_id,test_id,attempt_id);
            CREATE TABLE results(attempt_id,durable,process_exit_ns);
            INSERT INTO batch_members VALUES('four','one'),('four','two'),('six','one'),('six','two'),('eight','one'),('eight','two');").unwrap();
        let start = Stamp {
            domain: "boot".into(),
            nanos: 1000,
        };
        for (batch, process_seconds, durable_seconds) in
            [("four", 30, 35), ("six", 20, 40), ("eight", 12, 16)]
        {
            for i in 1..=2 {
                let attempt = format!("{batch}-{i}");
                let domain = if batch == "eight" && i == 2 {
                    "rebooted"
                } else {
                    "boot"
                };
                let receipt = Stamp {
                    domain: domain.into(),
                    nanos: start.nanos + durable_seconds * 1_000_000_000 - (2 - i),
                };
                db.execute(
                    "INSERT INTO results VALUES(?,?,?)",
                    params![
                        attempt,
                        serde_json::to_string(&receipt).unwrap(),
                        start.nanos + process_seconds * 1_000_000_000
                    ],
                )
                .unwrap();
                db.execute(
                    "INSERT INTO winners VALUES(?,?,?)",
                    params![batch, i, attempt],
                )
                .unwrap();
            }
        }
        let mut valid: Vec<_> = ["four", "six", "eight"]
            .iter()
            .filter_map(|&batch| {
                confirmed_batch_elapsed(&db, batch, &start)
                    .unwrap()
                    .map(|ns| (ns, batch))
            })
            .collect();
        valid.sort();
        assert_eq!(
            valid,
            vec![(35_000_000_000, "four"), (40_000_000_000, "six")]
        );
        db.execute("DELETE FROM results WHERE attempt_id='four-2'", [])
            .unwrap();
        assert_eq!(confirmed_batch_elapsed(&db, "four", &start).unwrap(), None);
    }
}
