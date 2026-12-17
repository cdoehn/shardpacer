//! Deadline and slot bookkeeping share the same scheduler lock as ordinary dispatch.
//! Only the SSH cancellation runs off that lock. The SQLite intent precedes transmission.
use super::{Engine, Program, Queue, Slot, Task};
use crate::clock::Stamp;
use crate::domain::{AttemptId, BatchId, HostId, Purpose, Start};
use crate::learning::{Candidate, profile, replacement, stops};
use crate::{Error, Result};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Watch {
    pub active: bool,
    pub holds: bool,
    pub deadline: Option<Instant>,
    sent: BTreeSet<AttemptId>,
    rejected: BTreeMap<(AttemptId, Slot), (Instant, u32)>,
    retry: BTreeMap<AttemptId, (Instant, u32)>,
}
fn backoff<K: Ord>(timers: &mut BTreeMap<K, (Instant, u32)>, key: K) {
    let count = timers.get(&key).map_or(0, |(_, n)| *n + 1).min(5);
    let at = Instant::now() + Duration::from_secs((1u64 << count).min(30));
    timers.insert(key, (at, count));
}
impl Watch {
    pub(super) fn restored() -> Self {
        Self {
            active: true,
            holds: true,
            ..Self::default()
        }
    }

    fn wake_at(&mut self, time: Option<Instant>) {
        if let Some(time) = time {
            self.deadline = Some(self.deadline.map_or(time, |prev| prev.min(time)));
        }
    }
    fn wait_reference(
        &mut self,
        start: &Stamp,
        now: &Stamp,
        reference: u64,
        minutes: u64,
        at: Instant,
    ) -> bool {
        if start.domain != now.domain {
            return false;
        }
        let deadline = u128::from(start.nanos) + stops::limit_nanos(reference, minutes);
        if deadline <= u128::from(now.nanos) {
            return true;
        }
        if let Ok(remaining) = u64::try_from(deadline - u128::from(now.nanos)) {
            self.wake_at(at.checked_add(Duration::from_nanos(remaining)));
        }
        false
    }
}

impl Engine {
    pub(crate) fn measurements_changed(&self, changed: Option<&crate::learning::UpdatedMean>) {
        let mut q = self.queue.lock().unwrap();
        let updated = changed
            .zip(q.agenda.as_mut())
            .is_some_and(|(m, agenda)| agenda.update_mean(m, self.clock.now().nanos));
        if updated {
            q.plan_version = q.plan_version.wrapping_add(1);
        }
        if updated
            || self
                .learning_updates
                .load(std::sync::atomic::Ordering::Acquire)
        {
            q.epoch = q.epoch.wrapping_add(1);
            self.wake.notify_one();
        }
    }
    pub(crate) fn learning_started(&self) {
        let mut q = self.queue.lock().unwrap();
        q.learning.active = true;
        self.learning_updates
            .store(true, std::sync::atomic::Ordering::Release);
        q.epoch = q.epoch.wrapping_add(1);
        self.wake.notify_one();
    }

    pub(crate) fn verify_replacement(
        &self,
        start: &Start,
        slot: &Slot,
    ) -> Result<crate::runner::transport::PreparedSource> {
        let raw: String = self.store.read()?.query_row(
            "SELECT program FROM prepared_batches WHERE batch_id=?",
            [start.key.batch_id.as_str()],
            |r| r.get(0),
        )?;
        let program: Program = serde_json::from_str(&raw)?;
        let source = self.verified_source(&start.snapshot_id)?;
        let attempt = start.key.attempt_id.as_str().to_owned();
        let lease = format!("replacement-{attempt}");
        let (key, host, worker) = (lease.clone(), slot.0.clone(), slot.1.clone());
        self.store.write(move |db|{
            if db.execute("INSERT OR IGNORE INTO collection_slots(id,host,slot)
                SELECT ?1,host,slot FROM learning_replacements WHERE attempt=?2 AND host=?3 AND slot=?4",
                params![key,attempt,host.as_str(),worker])?==0 {
                return Err(Error::Conflict("replacement slot is no longer available for discovery".into()));
            }
            Ok(())
        })?;
        // A live priority change can release the promised retry. The actual discovery
        // still owns its slot until the remote adapter has finished.
        let result = (|| {
            let pin = self.runners.reserve_source(
                &slot.0,
                &source.snapshot,
                &self.root,
                source.distinct_bytes,
                None,
            )?;
            crate::pytest::execution::check_replacement(
                &self.runners,
                &slot.0,
                &pin.path,
                &program,
                &source.identity,
                start,
            )?;
            Ok(pin)
        })();
        self.store.write(move |db| {
            db.execute("DELETE FROM collection_slots WHERE id=?", [lease])?;
            Ok(())
        })?;
        self.notify();
        result
    }

    pub(super) fn held_retry(
        &self,
        db: &Connection,
        q: &mut Queue,
    ) -> Result<Option<(Slot, Task)>> {
        if !q.learning.holds {
            return Ok(None);
        }
        // Holds last across restart and are surrendered if an urgent batch or discovery needs the slot.
        let holds = self.store.write(|db| {
            let tx = db.transaction()?;
            replacement::prune(&tx)?;
            let any = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM learning_replacements)",
                [],
                |r| r.get(0),
            )?;
            tx.commit()?;
            Ok(any)
        })?;
        q.learning.holds = holds;
        if !holds {
            return Ok(None);
        }
        let mut lookup=db.prepare_cached("SELECT x.host,x.slot,x.batch,t.unit_no,u.items,v.program
            FROM learning_replacements x JOIN runner_parts p ON p.attempt=x.attempt
            JOIN pytest_retries t ON t.previous_leader=p.leader JOIN prepared_units u ON u.batch_id=x.batch AND u.unit_no=t.unit_no
            JOIN prepared_batches v ON v.batch_id=x.batch WHERE u.state='ready' AND NOT EXISTS(SELECT 1 FROM calibrations s WHERE s.host=x.host AND s.active) ORDER BY t.unit_no")?;
        let mut rows = lookup.query([])?;
        while let Some(row) = rows.next()? {
            let host = HostId::try_from(row.get::<_, String>(0)?)?;
            let slot = (host, row.get(1)?);
            let batch = BatchId::try_from(row.get::<_, String>(2)?)?;
            let unit: i64 = row.get(3)?;
            if q.busy.contains(&slot)
                || q.units.contains(&(batch.clone(), unit))
                || q.delays.contains_key(&slot.0)
            {
                continue;
            }
            let data = serde_json::from_str(&row.get::<_, String>(4)?)?;
            let program: Program = serde_json::from_str(&row.get::<_, String>(5)?)?;
            let id = batch.as_str().to_owned();
            let claimed = self.store.write(move |db| {
                Ok(db.execute(
                    "UPDATE prepared_units SET state='dispatching'
                WHERE batch_id=? AND unit_no=? AND state='ready'",
                    params![id, unit],
                )? == 1)
            })?;
            if !claimed {
                continue;
            }
            q.busy.insert(slot.clone());
            q.units.insert((batch.clone(), unit));
            return Ok(Some((
                slot,
                Task::Run {
                    batch,
                    unit,
                    data: super::RunItems {
                        ready: None,
                        items: data,
                        estimates: None,
                    },
                    program,
                    saved: None,
                    purpose: Purpose::Retry,
                },
            )));
        }
        Ok(None)
    }

    pub(super) fn check_learning(
        self: &Arc<Self>,
        db: &Connection,
        q: &mut Queue,
        free: &[Candidate],
    ) -> Result<bool> {
        q.learning.deadline = None;
        if !q.learning.active {
            return Ok(false);
        }
        let mut query = db.prepare_cached(
            "SELECT c.attempt,c.started,c.test,c.host,c.environment,
                EXISTS(SELECT 1 FROM learning_stops s WHERE s.attempt=c.attempt)
            FROM learning_active x JOIN learning_context c USING(attempt) WHERE c.runtime_version=1 ORDER BY c.attempt",
        )?;
        let mut rows = query.query([])?;
        let mut active = BTreeSet::new();
        let minutes = db.query_row(
            "SELECT tolerance_minutes FROM learning_policy WHERE id=1",
            [],
            |r| r.get::<_, u64>(0),
        )?;
        let at = Instant::now();
        let now = self.clock.now();
        while let Some(row) = rows.next()? {
            let id = AttemptId::try_from(row.get::<_, String>(0)?)?;
            active.insert(id.clone());
            if q.learning.sent.contains(&id) {
                continue;
            }
            if let Some((retry, _)) = q.learning.retry.get(&id).copied()
                && retry > at
            {
                q.learning.wake_at(Some(retry));
                continue;
            }
            let since: Stamp = serde_json::from_str(&row.get::<_, String>(1)?)?;
            let test: String = row.get(2)?;
            let host: String = row.get(3)?;
            let env: String = row.get(4)?;
            let prior: bool = row.get(5)?;
            if !prior {
                let Some(reference) = stops::reference(db, &test, &host, &env)? else {
                    continue;
                };
                if !q
                    .learning
                    .wait_reference(&since, &now, reference.nanos, minutes, at)
                {
                    continue;
                }
            }
            let stored: String = db.query_row(
                "SELECT original FROM full_attempts WHERE attempt_id=?",
                [id.as_str()],
                |r| r.get(0),
            )?;
            let start: Start = serde_json::from_str(&stored)?;
            let mut candidates = Vec::new();
            for worker in free
                .iter()
                .filter(|w| !w.disk_wait && w.slot.0 != start.host_id)
            {
                if let Some((retry, _)) = q
                    .learning
                    .rejected
                    .get(&(id.clone(), worker.slot.clone()))
                    .copied()
                    && retry > at
                {
                    q.learning.wake_at(Some(retry));
                    continue;
                }
                let Some(series) = profile(db, &worker.slot)? else {
                    continue;
                };
                let measured:Option<f64>=db.prepare_cached("SELECT duration_ns FROM learning_latest WHERE test=? AND host=? AND profile=? AND environment=?")?
                    .query_row(params![test,worker.slot.0.as_str(),series,env],|r|r.get(0)).optional()?;
                if let Some(mean) = measured {
                    let ns = mean.ceil() as u64;
                    if q.learning.wait_reference(&since, &now, ns, minutes, at) {
                        candidates.push((ns, worker.slot.clone()));
                    }
                }
            }
            candidates.sort();
            let route = match self.store.reserve_learning_stop(
                &start,
                now.clone(),
                candidates.into_iter().map(|(_, slot)| slot).collect(),
            ) {
                Ok(target) => target,
                Err(Error::Conflict(_)) => continue,
                Err(e) => return Err(e),
            };
            q.learning.sent.insert(id.clone());
            q.learning.holds = true;
            q.epoch = q.epoch.wrapping_add(1);
            let engine = self.clone();
            std::thread::spawn(move || {
                if let Err(e) = engine.runners.abort(&id, stops::TIMEOUT.into()) {
                    eprintln!("learning cutoff {id:?}: {e}");
                    let issued = engine
                        .store
                        .read()
                        .and_then(|db| {
                            Ok(db.query_row(
                                "SELECT EXISTS(SELECT 1 FROM learning_issued WHERE attempt=?)",
                                [id.as_str()],
                                |r| r.get::<_, bool>(0),
                            )?)
                        })
                        .unwrap_or(true);
                    let mut q = engine.queue.lock().unwrap();
                    q.learning.active = true;
                    q.learning.sent.remove(&id);
                    if let Some(slot) = route
                        && !issued
                    {
                        backoff(&mut q.learning.rejected, (id, slot));
                    } else {
                        backoff(&mut q.learning.retry, id);
                    }
                    q.epoch = q.epoch.wrapping_add(1);
                    engine.wake.notify_one();
                }
            });
            return Ok(true);
        }
        q.learning.active = !active.is_empty();
        self.learning_updates
            .store(q.learning.active, std::sync::atomic::Ordering::Release);
        q.learning.sent.retain(|id| active.contains(id));
        q.learning.retry.retain(|id, _| active.contains(id));
        q.learning.rejected.retain(|(id, _), _| active.contains(id));
        Ok(false)
    }
}
