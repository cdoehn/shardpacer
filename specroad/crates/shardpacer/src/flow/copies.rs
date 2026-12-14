//! One durable copy right per logical test and target host, independent of its slot count.
use super::{Engine, Program, RunItems, Slot, Task, planning};
use crate::clock::Stamp;
use crate::domain::{BatchId, Purpose, Start};
use crate::learning::{Candidate, profile};
use crate::pytest::Item;
use crate::{Error, Result};
use rusqlite::{Connection, OptionalExtension, params};

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS end_copy_members(batch_id TEXT NOT NULL,selector TEXT NOT NULL,
    PRIMARY KEY(batch_id,selector));
CREATE TABLE IF NOT EXISTS end_copy_orders(batch_id TEXT NOT NULL,unit_no INTEGER NOT NULL,test_id TEXT NOT NULL,
    host TEXT NOT NULL,origin TEXT NOT NULL,attempt TEXT UNIQUE,revoked INTEGER NOT NULL DEFAULT 0,
    original_remaining_ns INTEGER,copy_ns INTEGER,PRIMARY KEY(batch_id,unit_no));
CREATE TABLE IF NOT EXISTS end_copy_closed(origin TEXT PRIMARY KEY);
CREATE UNIQUE INDEX IF NOT EXISTS end_copy_host ON end_copy_orders(batch_id,test_id,host) WHERE revoked=0;";

struct Origin {
    start: Start,
    item: Item,
    program: Program,
    environment: String,
    class: String,
    ready: Stamp,
}

fn origin(db: &Connection, batch: &str) -> Result<Option<Origin>> {
    let candidate = db.prepare_cached("SELECT a.start, i.value, pb.program, c.environment, c.profile, a.ready
        FROM batch_work w JOIN batches b USING(batch_id) JOIN prepared_batches pb USING(batch_id)
        JOIN end_copy_members m USING(batch_id) JOIN reservations r USING(batch_id,selector)
        JOIN runner_parts p ON p.attempt=r.attempt_id JOIN runner_bookings k ON k.attempt=p.leader AND k.active
        JOIN execution_starts e ON e.attempt=p.leader JOIN attempts a ON a.attempt_id=p.attempt
        JOIN learning_context c ON c.attempt=p.attempt JOIN prepared_units u USING(batch_id,unit_no)
        JOIN json_each(u.items) i ON json_extract(i.value,'$.nodeid')=m.selector
        WHERE w.batch_id=? AND w.remaining=1 AND b.open AND a.grant_sent IS NOT NULL
          AND NOT EXISTS(SELECT 1 FROM winners WHERE batch_id=w.batch_id AND test_id=a.test_id)
          AND NOT EXISTS(SELECT 1 FROM end_copy_closed WHERE origin=p.attempt)
          AND NOT EXISTS(SELECT 1 FROM results WHERE attempt_id=p.attempt)
          AND NOT EXISTS(SELECT 1 FROM pending_deliveries WHERE attempt_id=p.attempt)
          AND NOT EXISTS(SELECT 1 FROM batch_omissions WHERE batch_id=w.batch_id AND selector=r.selector)
          AND NOT EXISTS(SELECT 1 FROM batch_failfast WHERE batch_id=w.batch_id AND stopped)")?
        .query_row([batch], |r| Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,
            r.get(3)?,r.get(4)?,r.get::<_,String>(5)?))).optional()?;
    candidate
        .map(|(start, item, program, environment, class, ready)| {
            Ok(Origin {
                start: serde_json::from_str(&start)?,
                item: serde_json::from_str(&item)?,
                program: serde_json::from_str(&program)?,
                environment,
                class,
                ready: serde_json::from_str(&ready)?,
            })
        })
        .transpose()
}

impl Origin {
    fn remaining(&self, db: &Connection, now: &Stamp) -> Result<Option<u64>> {
        if self.ready.domain != now.domain || now.nanos < self.ready.nanos {
            return Ok(None);
        }
        let cost = planning::durable_cost(
            db,
            &self.start.key.test_id,
            &self.start.host_id,
            &self.class,
            &self.environment,
        )?;
        Ok(cost.map(|ns| ns.saturating_sub(now.nanos - self.ready.nanos)))
    }

    fn target_cost(&self, db: &Connection, slot: &Slot, preparation: u64) -> Result<Option<u64>> {
        if slot.0 == self.start.host_id {
            return Ok(None);
        }
        let Some(class) = profile(db, slot)? else {
            return Ok(None);
        };
        Ok(planning::durable_cost(
            db,
            &self.start.key.test_id,
            &slot.0,
            &class,
            &self.environment,
        )?
        .map(|ns| ns.saturating_add(preparation)))
    }
}

impl Engine {
    pub(super) fn confirm_copy_origin(&self, batch: &BatchId, unit: i64) -> Result<()> {
        let raw: String=self.store.read()?.query_row("SELECT a.start FROM end_copy_orders c JOIN attempts a ON a.attempt_id=c.origin WHERE c.batch_id=? AND c.unit_no=?",params![batch.as_str(),unit],|r|r.get(0))?;
        let original: Start = serde_json::from_str(&raw)?;
        if self
            .runners
            .member_executing(&original)
            .map_err(|e| Error::Conflict(format!("ssh_retry_pending: {e}")))?
        {
            return Ok(());
        }
        self.store.write(move |db| {
            db.execute(
                "INSERT OR IGNORE INTO end_copy_closed VALUES(?)",
                [original.key.attempt_id.as_str()],
            )?;
            Ok(())
        })?;
        Err(Error::Conflict(
            "original execution finished or unobservable".into(),
        ))
    }

    pub(super) fn end_copy(
        &self,
        db: &Connection,
        batch: &str,
        candidates: &[Candidate],
    ) -> Result<Option<(Slot, Task)>> {
        let Some(origin) = origin(db, batch)? else {
            return Ok(None);
        };
        let Some(remaining) = origin.remaining(db, &self.clock.now())? else {
            return Ok(None);
        };
        let source = self.verified_source(&origin.program.snapshot)?;
        let mut best = None;
        for target in candidates
            .iter()
            .filter(|target| !target.disk_wait && target.slot.0 != origin.start.host_id)
        {
            let slot = &target.slot;
            let issued: bool = db
                .prepare_cached(
                    "SELECT EXISTS(SELECT 1 FROM end_copy_orders
                WHERE batch_id=? AND test_id=? AND host=? AND revoked=0)",
                )?
                .query_row(
                    params![batch, origin.start.key.test_id.as_str(), slot.0.as_str()],
                    |r| r.get(0),
                )?;
            if issued {
                continue;
            }
            let (warm, setup) =
                self.runners
                    .source_hint(&slot.0, &origin.program.snapshot, source.distinct_bytes);
            if !warm && setup == 0 {
                continue;
            }
            if let Some(cost) = origin.target_cost(db, slot, setup)?
                && cost < remaining
                && best.as_ref().is_none_or(|(prior, _)| cost < *prior)
            {
                best = Some((cost, slot.clone()));
            }
        }
        let Some((_, slot)) = best else {
            return Ok(None);
        };
        let batch = BatchId::try_from(batch.to_owned())?;
        let (id, original, test, host) = (
            batch.as_str().to_owned(),
            origin.start.key.attempt_id,
            origin.start.key.test_id,
            slot.0.clone(),
        );
        let items = vec![origin.item];
        let raw = serde_json::to_string(&items)?;
        let unit=self.store.write(move|db|{
            let tx=db.transaction()?;
            let n:i64=tx.query_row("SELECT coalesce(max(unit_no),-1)+1 FROM prepared_units WHERE batch_id=?", [&id],|r|r.get(0))?;
            tx.execute("INSERT INTO end_copy_orders(batch_id,unit_no,test_id,host,origin) VALUES(?,?,?,?,?)",
                params![id,n,test.as_str(),host.as_str(),original.as_str()])?;
            tx.execute("INSERT INTO prepared_units(batch_id,unit_no,items,state) VALUES(?,?,?,'dispatching')",params![id,n,raw])?;
            tx.commit()?;Ok(n)
        })?;
        Ok(Some((
            slot,
            Task::Run {
                batch,
                unit,
                data: RunItems {
                    items,
                    estimates: None,
                },
                program: origin.program,
                saved: None,
                purpose: Purpose::Copy,
            },
        )))
    }
}

/// Called by the booking writer, before inserting the slot, the attempt and its durable grant.
pub(crate) fn book(db: &Connection, start: &Start, unit: i64, now: &Stamp) -> Result<()> {
    let batch = start.key.batch_id.as_str();
    let ineligible = || Error::Conflict("end_copy_no_longer_eligible".into());
    let original = origin(db, batch)?.ok_or_else(ineligible)?;
    let target = (start.host_id.clone(), start.worker_id.as_str().into());
    if original.start.key.test_id != start.key.test_id || original.start.selector != start.selector
    {
        return Err(ineligible());
    }
    let remaining = original.remaining(db, now)?.ok_or_else(ineligible)?;
    // Source transfer has finished by the booking boundary.
    let cost = original
        .target_cost(db, &target, 0)?
        .ok_or_else(ineligible)?;
    if cost >= remaining {
        return Err(ineligible());
    }
    let updated=db.prepare_cached("UPDATE end_copy_orders SET attempt=?6,original_remaining_ns=?7,copy_ns=?8
        WHERE batch_id=?1 AND unit_no=?2 AND test_id=?3 AND host=?4 AND origin=?5 AND attempt IS NULL AND revoked=0
        AND EXISTS(SELECT 1 FROM runner_inventory WHERE host=?4 AND mode='ready' AND occupied<slots
                   AND CAST(substr(?9,8) AS INTEGER) BETWEEN 1 AND slots)
        AND NOT EXISTS(SELECT 1 FROM collection_slots WHERE host=?4 AND slot=?9)
        AND NOT EXISTS(SELECT 1 FROM learning_replacements WHERE host=?4 AND slot=?9)
        AND NOT EXISTS(SELECT 1 FROM runner_bookings k JOIN runner_parts p ON p.leader=k.attempt
                   JOIN attempts a ON a.attempt_id=p.attempt
                   WHERE k.active AND k.host=?4 AND a.batch_id=?1 AND a.test_id=?3)")?
        .execute(params![batch,unit,start.key.test_id.as_str(),start.host_id.as_str(),original.start.key.attempt_id.as_str(),
            start.key.attempt_id.as_str(),remaining,cost,start.worker_id.as_str()])?;
    if updated != 1 {
        return Err(ineligible());
    }
    Ok(())
}

/// A preparation which never committed a grant can be discarded after failure or restart.
pub(crate) fn discard_drafts(db: &Connection, batch: Option<(&str, i64)>) -> Result<()> {
    let (b, n) = batch.unzip();
    db.prepare_cached(
        "UPDATE end_copy_orders SET revoked=1 WHERE attempt IS NULL AND revoked=0
        AND (?1 IS NULL OR (batch_id=?1 AND unit_no=?2))",
    )?
    .execute(params![b, n])?;
    db.prepare_cached("UPDATE prepared_units SET state='not_run' WHERE state IN ('ready','dispatching','resume','blocked')
        AND (?1 IS NULL OR (batch_id=?1 AND unit_no=?2))
        AND EXISTS(SELECT 1 FROM end_copy_orders c WHERE c.batch_id=prepared_units.batch_id AND c.unit_no=prepared_units.unit_no AND c.revoked)")?.execute(params![b,n])?;
    Ok(())
}
