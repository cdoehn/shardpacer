//! A sequential replacement holds a concrete free slot until its new grant takes ownership.
use super::{Slot, profile};
use crate::domain::{HostId, Start};
use crate::{Error, Result};
use rusqlite::{Connection, OptionalExtension, params};

/// A held replacement and its targeted discovery use the same physical slot.
pub(crate) fn occupied(db: &Connection, host: &HostId) -> Result<u32> {
    Ok(db
        .prepare_cached(
            "SELECT (SELECT count(*) FROM runner_bookings WHERE host=?1 AND active)
        +(SELECT count(*) FROM collection_slots WHERE host=?1)
        +(SELECT count(*) FROM learning_replacements x WHERE host=?1 AND NOT EXISTS(
            SELECT 1 FROM collection_slots c WHERE c.host=x.host AND c.slot=x.slot))",
        )?
        .query_row([host.as_str()], |r| r.get(0))?)
}

pub(super) fn reserve(
    db: &Connection,
    start: &Start,
    slot: &Slot,
    env: &str,
    elapsed: u64,
    tolerance: u64,
) -> Result<Option<super::stops::Reference>> {
    if slot.0 == start.host_id || !crate::pytest::execution::can_repeat_active_unit(db, start)? {
        return Ok(None);
    }
    let Some(class) = profile(db, slot)? else {
        return Ok(None);
    };
    let measured: Option<f64> = db
        .prepare_cached(
            "SELECT s.mean_ns FROM learning_means s JOIN runner_hosts h USING(host)
         WHERE s.test=?1 AND s.host=?2 AND s.profile=?3 AND s.environment=?4 AND h.mode='ready'
         AND CAST(substr(?5,8) AS INTEGER) BETWEEN 1 AND json_extract(h.registration,'$.slots')
         AND ?6<json_extract(h.registration,'$.slots')
         AND NOT EXISTS(SELECT 1 FROM runner_bookings WHERE host=?2 AND slot=?5 AND active)
         AND NOT EXISTS(SELECT 1 FROM collection_slots WHERE host=?2 AND slot=?5)",
        )?
        .query_row(
            params![
                start.key.test_id.as_str(),
                slot.0.as_str(),
                class,
                env,
                slot.1,
                occupied(db, &slot.0)?
            ],
            |r| r.get(0),
        )
        .optional()?;
    let Some(nanos) = measured.map(|mean| mean.ceil() as u64) else {
        return Ok(None);
    };
    if !super::stops::due(nanos, tolerance, elapsed) {
        return Ok(None);
    }
    let reserved = db
        .prepare_cached("INSERT OR IGNORE INTO learning_replacements VALUES(?,?,?,?,?)")?
        .execute(params![
            start.key.attempt_id.as_str(),
            start.key.batch_id.as_str(),
            slot.0.as_str(),
            slot.1,
            class
        ])?;
    Ok((reserved == 1).then(|| super::stops::Reference {
        runner: slot.0.clone(),
        performance: class,
        nanos,
    }))
}

/// Returns capacity to the normal queue on focus, hardware, slot, or terminal changes.
pub(crate) fn prune(db: &Connection) -> Result<()> {
    db.prepare_cached(
        "DELETE FROM learning_replacements AS x WHERE NOT EXISTS(
          SELECT 1 FROM runner_hosts h JOIN learning_hosts l USING(host) JOIN batches b ON b.batch_id=x.batch
          JOIN queue_focus q ON q.batch_id=b.batch_id JOIN attempts a ON a.attempt_id=x.attempt
          WHERE h.host=x.host AND h.mode='ready' AND b.open
          AND CAST(substr(x.slot,8) AS INTEGER)<=json_extract(h.registration,'$.slots')
          AND (SELECT count(*) FROM runner_bookings k WHERE k.host=x.host AND k.active)
              +(SELECT count(*) FROM collection_slots k WHERE k.host=x.host AND NOT EXISTS(
                  SELECT 1 FROM learning_replacements held WHERE held.host=k.host AND held.slot=k.slot))
              +(SELECT count(*) FROM learning_replacements k WHERE k.host=x.host
                  AND CAST(substr(k.slot,8) AS INTEGER)<=CAST(substr(x.slot,8) AS INTEGER))<=json_extract(h.registration,'$.slots')
          AND x.profile=l.hardware||'/'||coalesce((SELECT class FROM learning_classes WHERE host=h.host AND worker=x.slot),
              (SELECT class FROM learning_classes WHERE host=h.host AND worker=''),'')
          AND NOT EXISTS(SELECT 1 FROM winners w WHERE w.batch_id=x.batch AND w.test_id=a.test_id)
          AND NOT EXISTS(SELECT 1 FROM batch_terminal t WHERE t.batch_id=x.batch)
          AND NOT EXISTS(SELECT 1 FROM batch_failfast f WHERE f.batch_id=x.batch AND f.stopped)
          AND NOT EXISTS(SELECT 1 FROM collection_queue WHERE priority>b.priority))")?.execute([])?;
    Ok(())
}

pub(crate) fn owner(
    db: &Connection,
    host: &HostId,
    slot: &str,
) -> Result<Option<(String, Option<i64>)>> {
    Ok(db.prepare_cached("SELECT x.batch,t.unit_no FROM learning_replacements x
        JOIN runner_parts p ON p.attempt=x.attempt LEFT JOIN pytest_retries t ON t.previous_leader=p.leader
        WHERE x.host=? AND x.slot=?")?.query_row(params![host.as_str(),slot],|r|Ok((r.get(0)?,r.get(1)?))).optional()?)
}

pub(crate) fn consume(db: &Connection, start: &Start, unit: Option<i64>) -> Result<()> {
    if let Some((batch, next)) = owner(db, &start.host_id, start.worker_id.as_str())? {
        if next.is_none() || next != unit || batch != start.key.batch_id.as_str() {
            return Err(Error::Conflict(
                "slot_reserved_for_learning_replacement".into(),
            ));
        }
        prune(db)?;
        if db
            .prepare_cached("DELETE FROM learning_replacements WHERE host=? AND slot=?")?
            .execute(params![start.host_id.as_str(), start.worker_id.as_str()])?
            == 0
        {
            return Err(Error::Conflict(
                "reserved replacement no longer eligible".into(),
            ));
        }
    }
    Ok(())
}

/// A durable result for this batch makes further replacement preparation unnecessary.
pub(crate) fn target(db: &Connection, start: &Start) -> Result<Option<Slot>> {
    let saved: Option<(String, String)> = db
        .prepare_cached(
            "SELECT x.host,x.slot FROM learning_replacements x
        WHERE x.attempt=? AND NOT EXISTS(SELECT 1 FROM winners WHERE batch_id=? AND test_id=?)",
        )?
        .query_row(
            params![
                start.key.attempt_id.as_str(),
                start.key.batch_id.as_str(),
                start.key.test_id.as_str()
            ],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    saved
        .map(|(host, slot)| Ok((host.try_into()?, slot)))
        .transpose()
}

pub(super) fn discard_unissued(db: &Connection, attempt: &str) -> Result<()> {
    for sql in [
        "DELETE FROM learning_stop_routes WHERE attempt=?1 AND NOT EXISTS(SELECT 1 FROM learning_issued WHERE attempt=?1)",
        "DELETE FROM learning_stops WHERE attempt=?1 AND confirmed=0 AND NOT EXISTS(SELECT 1 FROM learning_issued WHERE attempt=?1)",
    ] {
        db.prepare_cached(sql)?.execute([attempt])?;
    }
    Ok(())
}

pub(crate) fn failed_check(db: &mut Connection, attempt: &str, slot: &Slot) -> Result<()> {
    let tx = db.transaction()?;
    tx.execute(
        "DELETE FROM learning_replacements WHERE attempt=?1 AND host=?2 AND slot=?3
         AND NOT EXISTS(SELECT 1 FROM learning_issued WHERE attempt=?1)
         AND NOT EXISTS(SELECT 1 FROM collection_slots WHERE id='replacement-'||?1)",
        params![attempt, slot.0.as_str(), slot.1],
    )?;
    let pending: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM learning_replacements WHERE attempt=?1)
        OR EXISTS(SELECT 1 FROM collection_slots WHERE id='replacement-'||?1)",
        [attempt],
        |row| row.get(0),
    )?;
    if !pending {
        discard_unissued(&tx, attempt)?;
    }
    tx.commit()?;
    Ok(())
}
