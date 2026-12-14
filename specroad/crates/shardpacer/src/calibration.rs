//! Durable ownership of a runner and the observations made by an explicit calibration.
use crate::clock::Stamp;
use crate::domain::{HostId, Purpose, SnapshotId, Start};
use crate::store::{Store, json};
use crate::{Error, Result};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::PathBuf;

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS calibrations(
    id TEXT PRIMARY KEY, host TEXT NOT NULL, snapshot TEXT NOT NULL, inputs TEXT NOT NULL,
    permanent_slots INTEGER NOT NULL, active INTEGER NOT NULL DEFAULT 1,
    state TEXT NOT NULL DEFAULT 'reserved', conditions TEXT, winner INTEGER);
CREATE UNIQUE INDEX IF NOT EXISTS calibration_host ON calibrations(host) WHERE active=1;
CREATE TABLE IF NOT EXISTS calibration_candidates(
    series TEXT NOT NULL REFERENCES calibrations(id), position INTEGER NOT NULL, workers INTEGER NOT NULL,
    state TEXT NOT NULL DEFAULT 'queued', batch_id TEXT UNIQUE REFERENCES batches(batch_id),
    started TEXT, duration_ns INTEGER, reason TEXT, PRIMARY KEY(series,position), UNIQUE(series,workers));
CREATE TABLE IF NOT EXISTS runner_calibration_limits(host TEXT PRIMARY KEY,series TEXT NOT NULL REFERENCES calibrations(id));
CREATE VIEW IF NOT EXISTS calibration_reservations AS
 SELECT s.host,s.id,s.permanent_slots,c.workers FROM calibrations s LEFT JOIN calibration_candidates c
 ON c.series=s.id AND (c.state IN ('preparing','interrupted','running') OR
    (c.state='cancelled' AND s.state='cancelling' AND c.batch_id IS NOT NULL AND EXISTS(
      SELECT 1 FROM runner_parts p JOIN runner_bookings k ON k.attempt=p.leader WHERE p.batch_id=c.batch_id AND k.active=1)))
 WHERE s.active=1;
CREATE VIEW IF NOT EXISTS calibration_work AS SELECT c.batch_id,c.workers,s.host,s.id FROM calibration_candidates c
 JOIN calibrations s ON s.id=c.series WHERE s.active=1 AND s.state='running' AND c.state='running';";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Inputs {
    pub host: HostId,
    pub repo: PathBuf,
    pub revision: String,
    pub environment: String,
    pub tests: Vec<String>,
    pub workers: Vec<u32>,
}
impl Inputs {
    pub(crate) fn validate(&self) -> Result<()> {
        if self.workers.is_empty()
            || self.workers.contains(&0)
            || self.workers.iter().collect::<BTreeSet<_>>().len() != self.workers.len()
        {
            return Err(Error::Invalid(
                "supply distinct positive worker counts".into(),
            ));
        }
        if self.tests.is_empty()
            || self.tests.iter().any(|id| id.trim().is_empty())
            || self.tests.iter().collect::<BTreeSet<_>>().len() != self.tests.len()
        {
            return Err(Error::Invalid(
                "supply a nonempty list of distinct pytest node IDs".into(),
            ));
        }
        if self.revision.trim().is_empty() || self.environment.trim().is_empty() {
            return Err(Error::Invalid(
                "snapshot and pytest environment are required".into(),
            ));
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Reservation {
    pub calibration_id: String,
    pub permanent_slots: u32,
    pub candidate_slots: Option<u32>,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Measurement {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_result: Option<crate::history::AttemptSummary>,
    pub workers: u32,
    pub state: String,
    pub batch_id: Option<String>,
    pub started: Option<Stamp>,
    pub duration_ns: Option<u64>,
    pub reason: Option<String>,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Report {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_calibration: Option<String>,
    pub effective_slots: u32,
    pub calibration_id: String,
    pub inputs: Inputs,
    pub snapshot: SnapshotId,
    pub permanent_slots: u32,
    pub state: String,
    pub active: bool,
    pub winner: Option<u32>,
    pub test_ids: Vec<crate::domain::TestId>,
    pub candidates: Vec<Measurement>,
}
#[derive(Clone)]
pub(crate) struct Candidate {
    pub series: String,
    pub position: usize,
    pub host: HostId,
    pub snapshot: SnapshotId,
}
pub(crate) struct Binding {
    pub candidate: Candidate,
    pub conditions: String,
    pub started: Stamp,
}
impl Binding {
    pub fn admit(&self, db: &Connection, batch: &str) -> Result<()> {
        let c = &self.candidate;
        let matched=db.execute("UPDATE calibrations SET conditions=coalesce(conditions,?2),state='running'
            WHERE id=?1 AND active=1 AND state<>'cancelling' AND (conditions IS NULL OR conditions=?2)",
            params![c.series,self.conditions])?;
        if matched != 1 {
            return Err(Error::Conflict(
                "calibration cancelled or test identities, environment or host conditions changed"
                    .into(),
            ));
        }
        let n = db.execute(
            "UPDATE calibration_candidates SET state='running',batch_id=?,started=?
            WHERE series=? AND position=? AND state='preparing'",
            params![batch, json(&self.started)?, c.series, c.position],
        )?;
        if n != 1 {
            return Err(Error::Conflict("calibration candidate changed".into()));
        }
        Ok(())
    }
}
pub(crate) fn reservation(db: &Connection, host: &str) -> Result<Option<Reservation>> {
    Ok(db
        .prepare_cached(
            "SELECT id,permanent_slots,workers FROM calibration_reservations WHERE host=?",
        )?
        .query_row([host], |r| {
            Ok(Reservation {
                calibration_id: r.get(0)?,
                permanent_slots: r.get(1)?,
                candidate_slots: r.get(2)?,
            })
        })
        .optional()?)
}
pub(crate) fn ensure_free(db: &Connection, host: &str) -> Result<()> {
    if let Some(r) = reservation(db, host)? {
        return Err(Error::Conflict(format!(
            "calibration_reserved {}",
            r.calibration_id
        )));
    }
    Ok(())
}
/// Recheck ownership in the transaction which creates a booking. A direct protocol caller
/// goes through the same gate as the regular scheduler.
pub(crate) fn grant_limit(db: &Connection, start: &Start) -> Result<Option<u32>> {
    let host = start.host_id.as_str();
    if start.purpose != Purpose::Calibration {
        let owner: Option<String> = db
            .prepare_cached(
                "SELECT id FROM calibrations WHERE host=?1 AND active=1
             UNION ALL SELECT id FROM calibration_work WHERE batch_id=?2 LIMIT 1",
            )?
            .query_row(params![host, start.key.batch_id.as_str()], |r| r.get(0))
            .optional()?;
        if let Some(id) = owner {
            return Err(Error::Conflict(format!("calibration_reserved {id}")));
        }
        return Ok(None);
    }
    let limit: u32 = db
        .prepare_cached("SELECT workers FROM calibration_work WHERE host=? AND batch_id=?")?
        .query_row(params![host, start.key.batch_id.as_str()], |r| r.get(0))
        .optional()?
        .ok_or_else(|| Error::Conflict("inactive or foreign calibration candidate".into()))?;
    let worker = start
        .worker_id
        .as_str()
        .strip_prefix("worker-")
        .and_then(|v| v.parse::<u32>().ok());
    if !worker
        .is_some_and(|w| w > 0 && w <= limit && format!("worker-{w}") == start.worker_id.as_str())
    {
        return Err(Error::Conflict("slot_limit".into()));
    }
    Ok(Some(limit))
}
pub(crate) fn close_batch(db: &Connection, batch: &str, reason: &str) -> Result<()> {
    db.execute("INSERT OR IGNORE INTO batch_terminal VALUES(?,3)", [batch])?;
    db.execute("UPDATE batches SET open=0 WHERE batch_id=?", [batch])?;
    crate::failfast::stop_after_terminal(db, batch, reason)
}
pub(crate) fn cancel(db: &Connection, id: &str) -> Result<()> {
    let active: bool = db
        .query_row("SELECT active FROM calibrations WHERE id=?", [id], |r| {
            r.get(0)
        })
        .optional()?
        .ok_or_else(|| Error::Missing("calibration".into()))?;
    if active {
        db.execute(
            "UPDATE calibrations SET state='cancelling' WHERE id=?",
            [id],
        )?;
        let running: Option<String> = db
            .query_row(
                "SELECT batch_id FROM calibration_candidates WHERE series=? AND state='running'",
                [id],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(batch) = running {
            close_batch(db, &batch, "calibration_cancelled")?;
        }
        db.execute(
            "UPDATE calibration_candidates SET state='cancelled',reason='calibration_cancelled'
            WHERE series=? AND state IN ('queued','running')",
            [id],
        )?;
    }
    Ok(())
}
/// Complete the reservation and publish the permanent limit in the same writer
/// transaction. A replay after completion also preserves subsequent manual edits.
pub(crate) fn finish_series(db: &Connection, series: &str) -> Result<()> {
    let owner = db.prepare_cached(
        "SELECT host,state FROM calibrations WHERE id=?1 AND active=1
         AND NOT EXISTS(SELECT 1 FROM calibration_candidates
                        WHERE series=?1 AND state IN ('queued','preparing','running','interrupted'))"
    )?.query_row([series], |r| Ok((r.get::<_,String>(0)?, r.get::<_,String>(1)?))).optional()?;
    let Some((host, state)) = owner else {
        return Ok(());
    };
    let (state, winner) = if state == "cancelling" {
        ("cancelled", None)
    } else {
        let winner = db
            .prepare_cached(
                "SELECT workers FROM calibration_candidates WHERE series=? AND state='measured'
             AND duration_ns IS NOT NULL ORDER BY duration_ns,workers LIMIT 1",
            )?
            .query_row([series], |r| r.get::<_, u32>(0))
            .optional()?;
        if let Some(slots) = winner {
            if db.execute(
                "UPDATE runner_hosts SET registration=json_set(registration,'$.slots',?)
                WHERE host=? AND mode IN ('ready','disk_reserve')",
                params![slots, host],
            )? != 1
            {
                return Err(Error::Conflict(
                    "calibration host changed before completion".into(),
                ));
            }
            db.execute("INSERT INTO runner_calibration_limits VALUES(?,?) ON CONFLICT(host) DO UPDATE SET series=excluded.series",
                params![host,series])?;
            ("completed", winner)
        } else {
            ("invalid", None)
        }
    };
    db.execute(
        "UPDATE calibrations SET active=0,state=?,winner=? WHERE id=?",
        params![state, winner, series],
    )?;
    Ok(())
}
impl Store {
    pub(crate) fn reserve_calibration(
        &self,
        inputs: Inputs,
        snapshot: SnapshotId,
    ) -> Result<String> {
        self.write(move |db|{
            let tx=db.transaction()?;
            ensure_free(&tx,inputs.host.as_str())?;
            let (slots,mode):(u32,String)=tx.query_row("SELECT slots,mode FROM runner_inventory WHERE host=?",[inputs.host.as_str()],|r|Ok((r.get(0)?,r.get(1)?)))
                .optional()?.ok_or_else(||Error::Missing("runner".into()))?;
            if !matches!(mode.as_str(),"ready"|"disk_reserve"){return Err(Error::Conflict(format!("runner_{mode}")));}
            let id:String=tx.query_row("INSERT INTO calibrations(id,host,snapshot,inputs,permanent_slots) VALUES('cal-'||lower(hex(randomblob(16))),?,?,?,?) RETURNING id",
                params![inputs.host.as_str(),snapshot.as_str(),json(&inputs)?,slots],|r|r.get(0))?;
            for (position,workers) in inputs.workers.iter().enumerate(){
                tx.execute("INSERT INTO calibration_candidates(series,position,workers) VALUES(?,?,?)",params![id,position,workers])?;
            }
            tx.commit()?; Ok(id)
        })
    }
    pub fn cancel_calibration(&self, id: String) -> Result<()> {
        self.write(move |db| {
            let tx = db.transaction()?;
            cancel(&tx, &id)?;
            Ok(tx.commit()?)
        })
    }
    pub fn calibration(&self, id: &str) -> Result<Report> {
        let mut db = self.read()?;
        let tx = db.transaction()?;
        read_report(&tx, id)
    }
    pub fn calibrations(&self) -> Result<Vec<Report>> {
        let mut db = self.read()?;
        let tx = db.transaction()?;
        let mut ids = tx.prepare("SELECT id FROM calibrations ORDER BY rowid")?;
        ids.query_map([], |r| r.get::<_, String>(0))?
            .map(|id| read_report(&tx, &id?))
            .collect()
    }
}
fn read_report(db: &Connection, id: &str) -> Result<Report> {
    let (inputs,snapshot,permanent_slots,state,active,winner,test_ids,effective_slots,selected_calibration)=db.query_row(
        "SELECT s.inputs,s.snapshot,s.permanent_slots,s.state,s.active,s.winner,json_extract(s.conditions,'$[0]'),
                json_extract(h.registration,'$.slots'),chosen.series
         FROM calibrations s JOIN runner_hosts h USING(host) LEFT JOIN runner_calibration_limits chosen USING(host)
         WHERE s.id=?",[id],
        |r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get::<_,Option<String>>(6)?,r.get(7)?,r.get(8)?)))
        .optional()?.ok_or_else(||Error::Missing("calibration".into()))?;
    let mut query=db.prepare_cached("SELECT workers,state,batch_id,started,duration_ns,reason FROM calibration_candidates WHERE series=? ORDER BY position")?;
    let mut rows = query.query([id])?;
    let mut candidates = Vec::new();
    while let Some(r) = rows.next()? {
        let started: Option<String> = r.get(3)?;
        let started: Option<Stamp> = started.as_deref().map(serde_json::from_str).transpose()?;
        let batch_id: Option<String> = r.get(2)?;
        let duration_ns: Option<u64> = r.get(4)?;
        let last_result = match (batch_id.as_deref(), started.as_ref(), duration_ns) {
            (Some(batch), Some(start), Some(ns)) => {
                crate::history::closing_attempt(db, batch, start, ns)?
            }
            _ => None,
        };
        candidates.push(Measurement {
            last_result,
            workers: r.get(0)?,
            state: r.get(1)?,
            batch_id,
            started,
            duration_ns,
            reason: r.get(5)?,
        });
    }
    Ok(Report {
        selected_calibration,
        effective_slots,
        calibration_id: id.into(),
        inputs: serde_json::from_str(&inputs)?,
        snapshot: snapshot.try_into()?,
        permanent_slots,
        state,
        active,
        winner,
        test_ids: test_ids
            .as_deref()
            .map(serde_json::from_str)
            .transpose()?
            .unwrap_or_default(),
        candidates,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fastest_valid_durable_time_wins_once_with_a_smaller_exact_tie() {
        let cases = [
            (
                [
                    Some(32_000_000_000u64),
                    Some(24_000_000_000),
                    Some(16_000_000_000),
                ],
                false,
                Some(6),
            ),
            (
                [Some(35_000_000_000), Some(40_000_000_000), None],
                false,
                Some(4),
            ),
            (
                [Some(24_000_000_000), Some(24_000_000_000), None],
                false,
                Some(4),
            ),
            (
                [Some(24_000_000_002), Some(24_000_000_001), None],
                false,
                Some(6),
            ),
            ([None, None, Some(1)], false, None),
            ([Some(1), None, None], true, None),
        ];
        for (samples, cancelled, expected) in cases {
            let mut db = Connection::open_in_memory().unwrap();
            db.execute_batch(
                "CREATE TABLE batches(batch_id TEXT PRIMARY KEY);
                CREATE TABLE runner_hosts(host TEXT PRIMARY KEY,mode TEXT,registration TEXT);
                INSERT INTO runner_hosts VALUES('H','ready','{\"slots\":3}');",
            )
            .unwrap();
            db.execute_batch(SCHEMA).unwrap();
            db.execute(
                "INSERT INTO calibrations(id,host,snapshot,inputs,permanent_slots,state)
                VALUES('id','H','snapshot','{}',3,?)",
                [if cancelled { "cancelling" } else { "running" }],
            )
            .unwrap();
            for ((position, duration), workers) in samples.into_iter().enumerate().zip([4u32, 6, 8])
            {
                let state = if duration.is_some() && workers != 8 {
                    "measured"
                } else {
                    "invalid"
                };
                db.execute(
                    "INSERT INTO calibration_candidates(series,position,workers,state,duration_ns)
                    VALUES('id',?,?,?,?)",
                    params![position, workers, state, duration],
                )
                .unwrap();
            }
            let tx = db.transaction().unwrap();
            finish_series(&tx, "id").unwrap();
            tx.commit().unwrap();
            let (winner,active,permanent):(Option<u32>,bool,u32)=db.query_row(
                "SELECT s.winner,s.active,json_extract(h.registration,'$.slots') FROM calibrations s JOIN runner_hosts h USING(host)",
                [],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap();
            assert_eq!(
                (winner, active, permanent),
                (expected, false, expected.unwrap_or(3))
            );
            db.execute(
                "UPDATE runner_hosts SET registration=json_set(registration,'$.slots',7)",
                [],
            )
            .unwrap();
            finish_series(&db, "id").unwrap();
            let after: u32 = db
                .query_row(
                    "SELECT json_extract(registration,'$.slots') FROM runner_hosts",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(after, 7);
        }
    }
}
