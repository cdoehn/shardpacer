//! Public, batch-scoped queries use a single read snapshot and never change scheduling.
use crate::domain::{Artifact, BatchId};
use crate::store::Store;
use crate::{Error, Result};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Serialize, Deserialize)]
pub struct BatchSummary {
    pub batch_id: String,
    pub source: String,
    pub snapshot: String,
    pub batch_priority: i64,
    pub tests: u64,
    pub exit_code: Option<i32>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TestResult {
    pub test_id: String,
    pub selector: String,
    pub attempt_id: String,
    pub host_id: String,
    pub outcome: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub artifacts: BTreeMap<String, Artifact>,
}

impl Store {
    pub fn list_batches(&self, source: Option<&str>) -> Result<Vec<BatchSummary>> {
        let db = self.read()?;
        let mut query = db.prepare(
            "SELECT b.batch_id,b.source,b.snapshot,b.priority,
            json_array_length(b.selection),t.exit_code FROM batches b
            LEFT JOIN batch_terminal t USING(batch_id)
            WHERE (?1 IS NULL OR b.source=?1) ORDER BY b.seq",
        )?;
        Ok(query
            .query_map([source], |row| {
                Ok(BatchSummary {
                    batch_id: row.get(0)?,
                    source: row.get(1)?,
                    snapshot: row.get(2)?,
                    batch_priority: row.get(3)?,
                    tests: row.get(4)?,
                    exit_code: row.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn logical_results(&self, batch: &BatchId, test: Option<&str>) -> Result<Vec<TestResult>> {
        let mut db = self.read()?;
        let tx = db.transaction()?;
        let id = batch.as_str();
        tx.query_row("SELECT 1 FROM batches WHERE batch_id=?", [id], |_| Ok(()))
            .optional()?
            .ok_or_else(|| Error::Missing("batch".into()))?;
        let mut stmt=tx.prepare(&format!("WITH chosen AS (
                SELECT a.test_id,a.attempt_id,coalesce(json_extract(a.start,'$.selector'),m.selector,
                       json_extract(a.start,'$.identity.logical_path')) AS selector,
                       json_extract(a.start,'$.host_id') AS host,{} AS outcome,
                       json_extract(r.delivery,'$.adapter_report.outcome') AS native, json_extract(r.delivery,'$.reason') AS reason
                FROM winners w JOIN attempts a USING(attempt_id) JOIN results r USING(attempt_id)
                LEFT JOIN reservations m USING(attempt_id) WHERE w.batch_id=?1 AND NOT EXISTS(SELECT 1 FROM cleaned_attempts z WHERE z.attempt=a.attempt_id))
            SELECT c.test_id,c.attempt_id,c.selector,c.host,c.outcome,f.name,f.sha256,f.length,c.native,c.reason
            FROM chosen c LEFT JOIN artifact_refs f USING(attempt_id)
            WHERE (?2 IS NULL OR c.test_id=?2 OR c.selector=?2) ORDER BY c.test_id,f.name",crate::history::DISPLAY_OUTCOME))?;
        let mut rows = stmt.query(params![id, test])?;
        let mut result: Vec<TestResult> = Vec::new();
        while let Some(row) = rows.next()? {
            let test_id: String = row.get(0)?;
            if result.last().is_none_or(|last| last.test_id != test_id) {
                result.push(TestResult {
                    test_id,
                    attempt_id: row.get(1)?,
                    selector: row.get(2)?,
                    host_id: row.get(3)?,
                    outcome: crate::pytest::public_status(
                        &row.get::<_, String>(4)?,
                        row.get::<_, Option<String>>(8)?.as_deref(),
                    )
                    .into(),
                    reason: row.get(9)?,
                    artifacts: BTreeMap::new(),
                });
            }
            if let Some(name) = row.get::<_, Option<String>>(5)? {
                result
                    .last_mut()
                    .expect("winner inserted")
                    .artifacts
                    .insert(
                        name,
                        Artifact {
                            sha256: row.get(6)?,
                            length: row.get(7)?,
                        },
                    );
            }
        }
        Ok(result)
    }

    pub fn cancel_batch(&self, batch: BatchId) -> Result<i32> {
        let code = self.write(move |db| {
            let tx = db.transaction()?;
            let id = batch.as_str();
            let open: bool = tx
                .query_row("SELECT open FROM batches WHERE batch_id=?", [id], |r| {
                    r.get(0)
                })
                .optional()?
                .ok_or_else(|| Error::Missing("batch".into()))?;
            if open && tx.execute("INSERT OR IGNORE INTO batch_terminal VALUES(?,4)", [id])? == 1 {
                tx.execute("UPDATE batches SET open=0 WHERE batch_id=?", [id])?;
                crate::failfast::stop_after_terminal(&tx, id, "batch_cancelled")?;
            }
            let code = tx.query_row(
                "SELECT exit_code FROM batch_terminal WHERE batch_id=?",
                [id],
                |r| r.get(0),
            )?;
            tx.commit()?;
            Ok(code)
        })?;
        self.wake_waiters();
        Ok(code)
    }
}
