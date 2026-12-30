//! FIFO group commit for complete, independently validated deliveries.
use super::{CheckedDelivery, Job, RunnerReceipt, Store, json};
use crate::{Error, Result, domain::Ack, learning::UpdatedTiming};
use rusqlite::{Connection, OptionalExtension, params};
use std::sync::mpsc;
use std::time::Instant;

const MAX_GROUP: usize = 32;

// The crash test reads SQLite run counts for these exact cache keys.
pub(super) const FIND_BINDING: &str = "SELECT binding FROM results WHERE attempt_id=?";
pub(super) const INSERT_TIMING: &str =
    "INSERT INTO timing_values(attempt_id,value,evidence) VALUES(?,?,?)";
pub(super) const INSERT_ARTIFACT_REF: &str = "INSERT INTO artifact_refs VALUES(?,?,?,?)";
pub(super) const STAMP_RESULT: &str = "UPDATE results SET durable=? WHERE attempt_id=?";

enum Stored {
    Replay,
    New(Option<UpdatedTiming>),
}

pub(crate) struct PendingReceipt(mpsc::Receiver<Result<(RunnerReceipt, Stored)>>);

impl PendingReceipt {
    /// Notify the scheduler outside the SQLite writer. It can hold the queue
    /// lock when it synchronously sends writes to this same connection.
    pub(crate) fn wait(self, store: &Store) -> Result<RunnerReceipt> {
        let (receipt, stored) = self.0.recv().map_err(|_| Error::Closed)??;
        if let Stored::New(changed) = stored
            && let Some(engine) = store.scheduler.get().and_then(std::sync::Weak::upgrade)
        {
            engine.measurements_changed(changed.as_ref());
        }
        Ok(receipt)
    }
}

pub(super) struct Delivery {
    checked: CheckedDelivery,
    entered: Instant,
    reply: mpsc::SyncSender<Result<(RunnerReceipt, Stored)>>,
    store: Store,
}

impl CheckedDelivery {
    fn receipt(self) -> RunnerReceipt {
        RunnerReceipt {
            ack: Ack {
                key: self.finish.key,
                binding_sha256: self.binding,
            },
            host: self.start.host_id,
            occupancy: self.start.occupancy_id,
            has_optional: !self.finish.optional_artifacts.is_empty(),
        }
    }

    fn insert(&self, tx: &Connection) -> Result<Stored> {
        let Self {
            finish,
            start,
            raw,
            binding,
            ..
        } = self;
        let a = finish.key.attempt_id.as_str();
        let prior: Option<String> = tx
            .prepare_cached(FIND_BINDING)?
            .query_row([a], |r| r.get(0))
            .optional()?;
        if let Some(value) = prior {
            if value != *binding {
                return Err(Error::Conflict(
                    "different content for completed attempt".into(),
                ));
            }
            return Ok(Stored::Replay);
        }
        tx.prepare_cached(
            "INSERT INTO results(attempt_id,delivery,binding,observed_at_ms)
                     VALUES(?,?,?,CAST(unixepoch('subsec')*1000 AS INTEGER))",
        )?
        .execute(params![a, raw, binding])?;
        tx.prepare_cached("DELETE FROM pending_deliveries WHERE attempt_id=?")?
            .execute([a])?;
        tx.prepare_cached("DELETE FROM fixture_waits WHERE attempt_id=?")?
            .execute([a])?;
        for name in &finish.optional_artifacts {
            tx.prepare_cached("INSERT INTO optional_deliveries(attempt_id,name) VALUES(?,?)")?
                .execute(params![a, name])?;
        }
        for (name, object) in &finish.artifacts {
            tx.prepare_cached(INSERT_ARTIFACT_REF)?.execute(params![
                a,
                name,
                object.sha256,
                object.length
            ])?;
        }
        let runtime = match finish.runtime {
            crate::domain::Runtime::Measured { nanos } if nanos <= i64::MAX as u64 => {
                rusqlite::types::Value::Integer(nanos as i64)
            }
            _ => rusqlite::types::Value::Text(json(&finish.runtime)?),
        };
        let changed = crate::learning::finished(tx, start, finish)?;
        let evidence =
            crate::learning::evidence::Evidence::record(tx, start, finish, changed.as_ref())?;
        tx.prepare_cached(INSERT_TIMING)?
            .execute(params![a, runtime, evidence])?;
        crate::learning::stops::confirm(tx, finish)?;
        crate::monitor::invocations::delivered(tx, start, finish)?;
        if finish.outcome.is_test_result() {
            let newly_completed = tx
                .prepare_cached("INSERT INTO winners VALUES(?,?,?) ON CONFLICT DO NOTHING")?
                .execute(params![
                    finish.key.batch_id.as_str(),
                    finish.key.test_id.as_str(),
                    a
                ])?;
            if newly_completed == 1 {
                crate::batch::complete(tx, start)?;
            }
        }
        if start.identity.adapter == crate::adapter::Kind::Pytest.id()
            && let Some(exit) = crate::pytest::SessionExit::from_finish(finish)?
        {
            crate::failfast::record_pytest_exit(tx, &finish.key, &exit)?;
        }
        if finish.outcome == crate::domain::Outcome::InfrastructureError
            && crate::adapter::Kind::from_id(&start.identity.adapter).is_some()
        {
            crate::flow::retry::assess_infrastructure(tx, a)?;
        }
        Ok(Stored::New(changed))
    }
}

impl Store {
    pub(super) fn submit_delivery(&self, checked: CheckedDelivery) -> Result<PendingReceipt> {
        // A replay of a cleaned attempt still needs the original content binding,
        // checked by check_delivery. Its bytes may already have been reclaimed.
        let cleaned = checked.previous.is_some()
            && self.read()?.query_row(
                "SELECT EXISTS(SELECT 1 FROM cleaned_attempts WHERE attempt=?)",
                [checked.finish.key.attempt_id.as_str()],
                |r| r.get::<_, bool>(0),
            )?;
        if !cleaned {
            for object in checked.finish.artifacts.values() {
                self.objects.require(object)?;
            }
        }
        let (reply, result) = mpsc::sync_channel(1);
        if checked.previous.is_some() {
            reply
                .send(Ok((checked.receipt(), Stored::Replay)))
                .map_err(|_| Error::Closed)?;
        } else {
            self.metrics.enqueue();
            self.writer
                .send(Job::Ready(Box::new(Delivery {
                    checked,
                    reply,
                    store: self.clone(),
                    entered: Instant::now(),
                })))
                .map_err(|_| Error::Closed)?;
        }
        Ok(PendingReceipt(result))
    }
}

/// Take only the contiguous, already queued prefix. Any other operation
/// (including priority, abort and profiling changes) remains a FIFO barrier.
pub(super) fn drain(
    db: &mut Connection,
    first: Delivery,
    jobs: &mpsc::Receiver<Job>,
) -> Option<Job> {
    let mut group = vec![first];
    let mut deferred = None;
    while group.len() < MAX_GROUP {
        match jobs.try_recv() {
            Ok(Job::Ready(item)) => {
                item.store.metrics.start();
                group.push(*item)
            }
            Ok(other) => {
                deferred = Some(other);
                break;
            }
            Err(_) => break,
        }
    }
    let result = commit(db, &group);
    // Always release the waiters, including on failure of the observation
    // transaction. Never synthesize a durable timestamp on that path.
    {
        let (counter, change) = &*group[0].store.batch_changes;
        let mut state = counter.lock().unwrap();
        state.observing.clear();
        state.generation = state.generation.wrapping_add(1);
        change.notify_all();
    }
    match result {
        Ok(outcomes) => {
            for (item, result) in group.into_iter().zip(outcomes) {
                let _ = item
                    .reply
                    .send(result.map(|stored| (item.checked.receipt(), stored)));
            }
        }
        Err(error) => {
            // A transaction failure must never produce an ACK for any member.
            // Retain the original error for the first caller.
            let cause = error.to_string();
            let mut items = group.into_iter();
            let _ = items.next().expect("nonempty group").reply.send(Err(error));
            for item in items {
                let _ = item
                    .reply
                    .send(Err(std::io::Error::other(cause.clone()).into()));
            }
        }
    }
    deferred
}

fn commit(db: &mut Connection, group: &[Delivery]) -> Result<Vec<Result<Stored>>> {
    let mut tx = db.transaction()?;
    let mut outcomes = Vec::with_capacity(group.len());
    for item in group {
        if group.len() == 1 {
            outcomes.push(Ok(item.checked.insert(&tx)?));
        } else {
            // A conflicting delivery must not undo valid neighbours or leave
            // any of its own timing, winner or artifact rows behind.
            let guard = tx.savepoint()?;
            let result = item.checked.insert(&guard);
            if result.is_ok() {
                guard.commit()?;
            } else {
                guard.finish()?;
            }
            outcomes.push(result);
        }
    }
    // Mark affected batches before any reader can see their terminal rows.
    // No mutex is held during either SQLite commit.
    {
        let mut state = group[0].store.batch_changes.0.lock().unwrap();
        for (item, outcome) in group.iter().zip(&outcomes) {
            let id = &item.checked.finish.key.batch_id;
            if matches!(outcome, Ok(Stored::New(_))) && !state.observing.contains(id) {
                state.observing.push(id.clone());
            }
        }
    }
    #[cfg(test)]
    crate::storage::crash_test::checkpoint("before_commit");
    tx.commit()?;
    #[cfg(test)]
    crate::storage::crash_test::checkpoint("commit_before_observation");
    // All newly stored members became durable at the same commit. A restart
    // between these transactions leaves the observation explicitly missing.
    let store = &group[0].store;
    let durable = store.clock.now();
    let stamp = json(&durable)?;
    let stamps = db.transaction()?;
    {
        let mut update = stamps.prepare_cached(STAMP_RESULT)?;
        for (item, outcome) in group.iter().zip(&outcomes) {
            if matches!(outcome, Ok(Stored::New(_))) {
                store.receipt_latency.record(item.entered.elapsed());
                store.durable_ack(&item.checked.start, durable.clone());
                update.execute(params![stamp, item.checked.finish.key.attempt_id.as_str()])?;
            }
        }
    }
    stamps.commit()?;
    #[cfg(test)]
    for (item, outcome) in group.iter().zip(&outcomes) {
        if matches!(outcome, Ok(Stored::New(_))) {
            crate::storage::crash_test::observed(db, item.checked.finish.key.attempt_id.as_str());
        }
    }
    Ok(outcomes)
}

#[cfg(test)]
mod tests;
