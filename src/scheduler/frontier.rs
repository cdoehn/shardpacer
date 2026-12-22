//! Verified execution on higher-ranked batches opens otherwise idle capacity.
use super::{Engine, Program, Queue};
use crate::Result;
use crate::domain::{BatchId, Start};
use rusqlite::{Connection, OptionalExtension, params};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub(crate) const RANK: &str = "SELECT batch_id,priority FROM batches WHERE open=1
    AND NOT EXISTS(SELECT 1 FROM calibration_candidates c WHERE c.batch_id=batches.batch_id)
    ORDER BY priority DESC,batch_id IS (SELECT batch_id FROM queue_focus WHERE singleton=1) DESC,seq";

/// A submitted discovery competes for the next start. A list-only inquiry
/// has no priority, and an equal priority leaves the active batch in front.
pub(crate) fn yields_to_discovery(priority: i64, discovery: Option<i64>) -> bool {
    discovery.is_some_and(|pending| pending > priority)
}

fn endphase(db: &Connection, batch: &str) -> Result<bool> {
    // Rows without prepared-unit evidence include older and externally
    // admitted work. They retain their rank until the outcome is known.
    Ok(db.prepare_cached("SELECT EXISTS(SELECT 1 FROM prepared_batches WHERE batch_id=?1)
      AND NOT EXISTS(SELECT 1 FROM prepared_units u WHERE u.batch_id=?1
        AND u.state NOT IN ('done','not_run')
        AND NOT EXISTS(SELECT 1 FROM end_copy_orders c WHERE c.batch_id=u.batch_id AND c.unit_no=u.unit_no)
        AND (u.state NOT IN ('resume','dispatching') OR NOT EXISTS(
          SELECT 1 FROM runner_parts p JOIN runner_bookings b ON b.attempt=p.leader AND b.active
          WHERE p.batch_id=u.batch_id AND p.unit_no=u.unit_no AND p.attempt=p.leader AND (
            EXISTS(SELECT 1 FROM execution_starts s WHERE s.attempt=p.leader)
            OR NOT EXISTS(SELECT 1 FROM runner_parts m WHERE m.leader=p.leader AND NOT EXISTS(
              SELECT 1 FROM results r WHERE r.attempt_id=m.attempt AND json_extract(r.delivery,'$.outcome') IN ('passed','failed','skipped')
              UNION ALL SELECT 1 FROM pending_deliveries d WHERE d.attempt_id=m.attempt AND json_extract(d.delivery,'$.outcome') IN ('passed','failed','skipped')))))))")?
        .query_row([batch],|r|r.get(0))?)
}

/// Called again inside the durable reservation transaction after any change
/// of priority, runner capacity or unit state.
pub(crate) fn reachable(db: &Connection, batch: &str) -> Result<bool> {
    let mut ranked = db.prepare_cached(RANK)?;
    let mut rows = ranked.query([])?;
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        if id == batch {
            return Ok(true);
        }
        if !endphase(db, &id)? {
            return Ok(false);
        }
    }
    Ok(false)
}

pub(super) enum Work {
    AwaitProfile,
    Ready(Ready),
    Copy(super::Slot, Box<super::Task>),
}

pub(super) struct Ready {
    pub batch: BatchId,
    pub first: i64,
    pub generation: u64,
    pub program: Program,
}

impl Engine {
    pub(super) fn ready_batch(
        self: &Arc<Self>,
        db: &Connection,
        q: &mut Queue,
        pending: Option<i64>,
        candidates: &[crate::learning::Candidate],
    ) -> Result<Option<Work>> {
        let mut ranked = db.prepare_cached(RANK)?;
        let mut rows = ranked.query([])?;
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            let priority: i64 = row.get(1)?;
            if yields_to_discovery(priority, pending) {
                break;
            }
            let next=db.prepare_cached("SELECT u.unit_no,p.program,(SELECT generation FROM queue_focus) FROM prepared_units u LEFT JOIN prepared_batches p USING(batch_id)
                LEFT JOIN pytest_retries t USING(batch_id,unit_no) WHERE u.batch_id=? AND u.state='ready'
                AND (p.program IS NOT NULL OR u.reason=?2)
                AND NOT EXISTS(SELECT 1 FROM learning_replacements x JOIN runner_parts xp ON xp.attempt=x.attempt WHERE xp.leader=t.previous_leader)
                AND (t.available_ms IS NULL OR t.available_ms<=unixepoch('subsec')*1000) ORDER BY u.unit_no LIMIT 1")?
                .query_row(params![id,super::script::MISSING],|r|Ok((r.get(0)?,r.get::<_,Option<String>>(1)?,r.get(2)?))).optional()?;
            if let Some((first, raw, generation)) = next {
                let Some(raw) = raw else {
                    self.bind_script(db, q, &id, candidates)?;
                    return Ok(Some(Work::AwaitProfile));
                };
                let program = serde_json::from_str(&raw)?;
                return Ok(Some(Work::Ready(Ready {
                    batch: id.try_into()?,
                    first,
                    generation,
                    program,
                })));
            }
            let wait:Option<i64>=db.prepare_cached("SELECT min(t.available_ms)-CAST(unixepoch('subsec')*1000 AS INTEGER) FROM pytest_retries t JOIN prepared_units u USING(batch_id,unit_no) WHERE t.batch_id=? AND u.state='ready' AND t.available_ms>unixepoch('subsec')*1000")?.query_row([&id],|r|r.get(0))?;
            if let Some(ms) = wait {
                q.retry_deadline =
                    Some(Instant::now() + Duration::from_millis(ms.clamp(1, 30_000) as u64));
            }
            let copy_possible: bool = db.prepare_cached("SELECT EXISTS(SELECT 1 FROM batch_work w
                WHERE w.batch_id=? AND w.remaining=1 AND EXISTS(SELECT 1 FROM end_copy_members m WHERE m.batch_id=w.batch_id))")?
                .query_row([&id], |r|r.get(0))?;
            if copy_possible && let Some((slot, task)) = self.end_copy(db, q, &id, candidates)? {
                return Ok(Some(Work::Copy(slot, Box::new(task))));
            }
            if !endphase(db, &id)? {
                if copy_possible || rows.next()?.is_some() {
                    self.observe_frontier(db, q, &id)?;
                }
                break;
            }
        }
        Ok(None)
    }

    fn observe_frontier(self: &Arc<Self>, db: &Connection, q: &mut Queue, id: &str) -> Result<()> {
        let mut query=db.prepare_cached("SELECT a.original,p.unit_no,o.unit_no IS NULL FROM runner_parts p
            JOIN runner_bookings b ON b.attempt=p.leader AND b.active JOIN full_attempts a ON a.attempt_id=p.leader
            LEFT JOIN optional_sessions o USING(batch_id,unit_no) WHERE p.batch_id=? AND p.attempt=p.leader AND a.grant_sent IS NOT NULL
            AND NOT EXISTS(SELECT 1 FROM execution_starts e WHERE e.attempt=p.leader)")?;
        let rows = query.query_map([id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, bool>(2)?,
            ))
        })?;
        for entry in rows {
            let (raw, unit, indivisible) = entry?;
            let start: Start = serde_json::from_str(&raw)?;
            self.watch_start(q, start, unit, indivisible);
        }
        Ok(())
    }

    pub(super) fn after_grant(self: &Arc<Self>, grants: &[Start], unit: i64) {
        let mut q = self.queue.lock().unwrap();
        if let [copy] = grants
            && copy.purpose == crate::domain::Purpose::Copy
        {
            self.watch_start(&mut q, copy.clone(), unit, true);
        }
        q.epoch = q.epoch.wrapping_add(1);
        self.wake.notify_all();
    }

    fn watch_start(self: &Arc<Self>, q: &mut Queue, start: Start, unit: i64, indivisible: bool) {
        let key = (
            start.key.batch_id.clone(),
            unit,
            start.key.attempt_id.clone(),
        );
        if let Some(retry) = q.observing.get(&key) {
            match retry {
                None => return,
                Some(at) if *at > Instant::now() => {
                    q.retry_deadline = Some(q.retry_deadline.map_or(*at, |d| d.min(*at)));
                    return;
                }
                Some(_) => (),
            }
        }
        q.observing.insert(key.clone(), None);
        let engine = self.clone();
        std::thread::spawn(move || {
            let result = engine
                .runners
                .observe_unit_start(&start, indivisible)
                .and_then(|entered| {
                    if entered {
                        engine.store.write(move |c| {
                            c.execute(
                                "INSERT OR IGNORE INTO execution_starts VALUES(?)",
                                params![start.key.attempt_id.as_str()],
                            )?;
                            Ok(())
                        })?;
                    }
                    Ok(())
                });
            let mut queue = engine.queue.lock().unwrap();
            if let Err(e) = result
                && let Some(retry) = queue.observing.get_mut(&key)
            {
                eprintln!("execution observation: {e}");
                *retry = Some(Instant::now() + Duration::from_secs(1));
            }
            queue.epoch = queue.epoch.wrapping_add(1);
            engine.wake.notify_one();
        });
    }
}
