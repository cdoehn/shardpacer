//! Read a consistent view of actual grants, unpublished copy preparations and their logical winner.
use crate::clock::{Interval, Stamp};
use crate::domain::{BatchId, Runtime};
use crate::store::Store;
use crate::{Error, Result};
use rusqlite::{Row, params};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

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
pub(crate) enum Filter<'a> {
    Single(Option<&'a str>),
    Page(&'a str),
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
    let sql=format!("WITH ledger AS (
            SELECT a.rowid seq,0 draft,a.test_id,{selector} selector,a.attempt_id,
                json_extract(a.start,'$.host_id') host,json_extract(a.start,'$.worker_id') worker,
                json_extract(a.start,'$.purpose') purpose,c.origin,c.original_remaining_ns,c.copy_ns,
                a.grant_sent,c.revoked
            FROM attempts a LEFT JOIN end_copy_orders c ON c.attempt=a.attempt_id
            WHERE a.batch_id=?1 AND {regular}
            UNION ALL
            SELECT c.unit_no,1,c.test_id,json_extract(u.items,'$[0].nodeid'),NULL,c.host,NULL,'copy',
                c.origin,c.original_remaining_ns,c.copy_ns,NULL,c.revoked
            FROM end_copy_orders c JOIN prepared_units u USING(batch_id,unit_no)
            WHERE c.batch_id=?1 AND c.attempt IS NULL AND
                {copy})
            SELECT l.test_id,l.selector,l.attempt_id,l.host,l.worker,l.purpose,
                CASE WHEN l.revoked THEN 'withdrawn' WHEN l.draft THEN 'preparing' WHEN r.attempt_id IS NOT NULL THEN 'confirmed'
                    WHEN pending.attempt_id IS NOT NULL THEN 'awaiting_artifacts' WHEN e.attempt IS NOT NULL THEN 'started'
                    WHEN allowed.attempt IS NOT NULL THEN 'permitted' WHEN l.grant_sent IS NOT NULL THEN 'accepted'
                    ELSE 'reserved' END,
                CASE WHEN l.revoked OR l.draft THEN 0 WHEN e.attempt IS NOT NULL
                    OR json_extract(r.delivery,'$.outcome') IN ('passed','failed') THEN 1 END,
                json_extract(r.delivery,'$.outcome'),l.origin,w.attempt_id,l.original_remaining_ns,l.copy_ns,
                l.grant_sent,r.durable,r.binding,t.runtime,json_extract(r.delivery,'$.phases'),NOT k.active
            FROM ledger l LEFT JOIN winners w ON w.batch_id=?1 AND w.test_id=l.test_id
            LEFT JOIN results r ON r.attempt_id=l.attempt_id LEFT JOIN pending_deliveries pending ON pending.attempt_id=l.attempt_id
            LEFT JOIN timings t ON t.attempt_id=l.attempt_id LEFT JOIN execution_starts e ON e.attempt=l.attempt_id
            LEFT JOIN permitted_tests allowed ON allowed.attempt=l.attempt_id LEFT JOIN runner_parts p ON p.attempt=l.attempt_id
            LEFT JOIN runner_bookings k ON k.attempt=coalesce(p.leader,l.attempt_id) ORDER BY l.draft,l.seq LIMIT ?3");
    let mut stmt = tx.prepare_cached(&sql)?;
    let mut rows = stmt.query(params![batch.as_str(), value, limit])?;
    let mut summaries = Vec::new();
    while let Some(row) = rows.next()? {
        summaries.push(AttemptSummary {
            test_id: row.get(0)?,
            selector: row.get(1)?,
            attempt_id: row.get(2)?,
            host_id: row.get(3)?,
            worker_id: row.get(4)?,
            purpose: row.get(5)?,
            state: row.get(6)?,
            started: row.get(7)?,
            outcome: row.get(8)?,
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
