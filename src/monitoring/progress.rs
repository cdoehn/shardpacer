//! Measurements of live byte streams are volatile. A durable wait or result survives restart.
use crate::Result;
use crate::clock::Stamp;
use crate::domain::{Artifact, AttemptKey, BatchId, Finish};
use crate::store::Store;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub(crate) const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS fixture_waits(
    attempt_id TEXT PRIMARY KEY REFERENCES attempts, batch_id TEXT NOT NULL);
    CREATE INDEX IF NOT EXISTS batch_fixture_wait ON fixture_waits(batch_id);";
pub(crate) fn await_teardown(db: &Connection, key: &AttemptKey) -> Result<()> {
    db.prepare_cached("INSERT OR IGNORE INTO fixture_waits SELECT ?1,?2 WHERE NOT EXISTS(SELECT 1 FROM results WHERE attempt_id=?1)")?
        .execute(params![key.attempt_id.as_str(),key.batch_id.as_str()])?;
    Ok(())
}

/// Latest measured cost of the local publication or commit, sampled after success.
#[derive(Default)]
pub(crate) struct Latency(AtomicU64);
impl Latency {
    pub(crate) fn record(&self, elapsed: Duration) {
        self.0.store(
            elapsed.as_nanos().clamp(1, u128::from(u64::MAX)) as u64,
            Ordering::Relaxed,
        );
    }
    pub(crate) fn get(&self) -> Option<Duration> {
        let nanos = self.0.load(Ordering::Relaxed);
        (nanos != 0).then(|| Duration::from_nanos(nanos))
    }
}
/// Parallel uploads become ready independently. Their commits use one writer.
fn last_commit(mut ready: Vec<Duration>, commit: Duration) -> Duration {
    ready.sort_unstable();
    ready.into_iter().fold(Duration::ZERO, |done, at| {
        done.max(at).saturating_add(commit)
    })
}
#[derive(Default, Clone)]
pub(crate) struct Streams(Arc<Mutex<BTreeMap<String, Vec<Arc<Sample>>>>>);
struct Sample {
    start: Instant,
    bytes: AtomicU64,
    last_ns: AtomicU64,
}
pub(crate) struct Observed<'a> {
    streams: &'a Streams,
    hash: &'a str,
    sample: Arc<Sample>,
}
impl Streams {
    pub(crate) fn observe<'a>(&'a self, hash: &'a str) -> Observed<'a> {
        let sample = Arc::new(Sample {
            start: Instant::now(),
            bytes: AtomicU64::new(0),
            last_ns: AtomicU64::new(0),
        });
        self.0
            .lock()
            .unwrap()
            .entry(hash.into())
            .or_default()
            .push(sample.clone());
        Observed {
            streams: self,
            hash,
            sample,
        }
    }
    pub(crate) fn remaining(&self, object: &Artifact) -> Option<Duration> {
        self.0
            .lock()
            .unwrap()
            .get(&object.sha256)?
            .iter()
            .filter_map(|s| {
                let bytes = s.bytes.load(Ordering::Acquire);
                let elapsed = s.start.elapsed();
                let last = Duration::from_nanos(s.last_ns.load(Ordering::Relaxed));
                projected(elapsed, last, bytes, object.length)
            })
            .min()
    }
}
fn projected(elapsed: Duration, last: Duration, bytes: u64, total: u64) -> Option<Duration> {
    if bytes == 0 || bytes >= total || elapsed.saturating_sub(last) > Duration::from_secs(2) {
        return None;
    }
    let nanos = elapsed
        .as_nanos()
        .saturating_mul(u128::from(total - bytes))
        .div_ceil(u128::from(bytes));
    Some(Duration::from_nanos(
        nanos.clamp(1, u128::from(u64::MAX)) as u64
    ))
}
impl Observed<'_> {
    pub(crate) fn advanced(&self, bytes: u64) {
        self.sample.last_ns.store(
            self.sample
                .start
                .elapsed()
                .as_nanos()
                .min(u128::from(u64::MAX)) as u64,
            Ordering::Relaxed,
        );
        self.sample.bytes.fetch_add(bytes, Ordering::Release);
    }
}
impl Drop for Observed<'_> {
    fn drop(&mut self) {
        let mut streams = self.streams.0.lock().unwrap();
        if let Some(active) = streams.get_mut(self.hash) {
            active.retain(|sample| !Arc::ptr_eq(sample, &self.sample));
            if active.is_empty() {
                streams.remove(self.hash);
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Completion {
    pub remaining_tests: u64,
    pub server_transfers: crate::transfer::TransferStatus,
    #[serde(default)]
    pub server_transfer_buffers: crate::transfer::BufferStatus,
    pub estimated_finish_unix_ms: Option<u64>,
    pub remaining_ms: Option<u64>,
    pub wait_reason: Option<String>,
    pub last_required_result: Option<Stamp>,
    pub occupied_after_completion: u32,
    #[serde(default)]
    pub outstanding_after_completion: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cleanup_note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
}

// One slot may execute multiple tests. Acknowledged results can precede
// release, so neither the number of slots nor the number of grants suffices.
pub(crate) const LIVE_COUNTS: &str = "count(DISTINCT b.attempt),count(*)-count(r.attempt_id)
    FROM runner_bookings b INDEXED BY runner_live CROSS JOIN attempts a ON a.attempt_id=b.attempt
    LEFT JOIN runner_parts p ON p.leader=b.attempt
    LEFT JOIN results r ON r.attempt_id=coalesce(p.attempt,b.attempt)
    WHERE b.active";

pub(crate) fn live_usage(db: &Connection, batch: &str) -> Result<(u32, u64)> {
    let sql = format!("SELECT {LIVE_COUNTS} AND a.batch_id=?");
    Ok(db
        .prepare_cached(&sql)?
        .query_row([batch], |r| Ok((r.get(0)?, r.get(1)?)))?)
}

pub(crate) fn cleanup_note(batch: &str, (slots, pending): (u32, u64)) -> Option<String> {
    (slots>0).then(||format!("Batch closed. Pending results: {pending}. Slots still occupied: {slots}. Follow cleanup with batch show {batch}."))
}

impl Store {
    pub(crate) fn completion(
        &self,
        db: &Connection,
        id: &BatchId,
        observed_unix_ms: u64,
        observed_usage: Option<(u32, u64)>,
    ) -> Result<Completion> {
        let batch = id.as_str();
        let (open,remaining,exit_code):(bool,u64,Option<i32>)=db.query_row("SELECT b.open,w.remaining,t.exit_code FROM batches b JOIN batch_work w USING(batch_id) LEFT JOIN batch_terminal t USING(batch_id) WHERE b.batch_id=?",[batch],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
        let mut status = Completion {
            remaining_tests: remaining,
            server_transfers: self.transfers.status(),
            server_transfer_buffers: self.transfers.buffer_status(),
            estimated_finish_unix_ms: None,
            remaining_ms: None,
            wait_reason: None,
            last_required_result: None,
            occupied_after_completion: 0,
            outstanding_after_completion: 0,
            cleanup_note: None,
            exit_code,
        };
        if !open {
            status.remaining_ms = Some(0);
            let receipt:Option<(Option<String>,Option<u64>)>=db.query_row("SELECT r.durable,r.observed_at_ms FROM winners w JOIN results r USING(attempt_id) JOIN batch_terminal t ON t.batch_id=w.batch_id WHERE w.batch_id=? AND t.exit_code IN (0,1,2) ORDER BY r.rowid DESC LIMIT 1",[batch],|r|Ok((r.get(0)?,r.get(1)?))).optional()?;
            if let Some((stamp, finish)) = receipt {
                status.last_required_result =
                    stamp.map(|s| serde_json::from_str(&s)).transpose()?;
                status.estimated_finish_unix_ms = finish;
            }
            let usage = match observed_usage {
                Some(known) => known,
                None => live_usage(db, batch)?,
            };
            (
                status.occupied_after_completion,
                status.outstanding_after_completion,
            ) = usage;
            status.cleanup_note = cleanup_note(batch, usage);
            return Ok(status);
        }
        let missing = crate::adapter::script::MISSING_PROFILE;
        if db.prepare_cached(
            "SELECT EXISTS(SELECT 1 FROM prepared_units WHERE batch_id=? AND state='ready' AND reason=?)"
        )?.query_row([batch,missing],|r|r.get::<_,bool>(0))? {
            status.wait_reason=Some(missing.into());
            return Ok(status);
        }
        let teardown:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM fixture_waits f JOIN attempts a USING(attempt_id) LEFT JOIN winners w ON w.batch_id=a.batch_id AND w.test_id=a.test_id LEFT JOIN pending_deliveries p USING(attempt_id) WHERE f.batch_id=? AND w.attempt_id IS NULL AND p.attempt_id IS NULL)",[batch],|r|r.get(0))?;
        if teardown {
            status.wait_reason = Some("shared_fixture_teardown".into());
            return Ok(status);
        }
        let mut stmt=db.prepare("SELECT p.delivery FROM pending_deliveries p JOIN attempts a USING(attempt_id) LEFT JOIN winners w ON w.batch_id=a.batch_id AND w.test_id=a.test_id WHERE a.batch_id=? AND w.attempt_id IS NULL")?;
        let mut estimates = BTreeMap::new();
        let mut pending = false;
        for raw in stmt.query_map([batch], |r| r.get::<_, String>(0))? {
            let finish: Finish = serde_json::from_str(&raw?)?;
            pending = true;
            if !finish.outcome.is_test_result() {
                continue;
            }
            let mut active = Vec::new();
            for object in finish.artifacts.values() {
                if !self.objects().verified_here(object) {
                    active.push(self.objects().transfer_remaining(object));
                }
            }
            if active.is_empty() || active.iter().any(Option::is_none) {
                continue;
            }
            if let Some(publish) = self.objects().publication_latency() {
                let at = active
                    .into_iter()
                    .flatten()
                    .max()
                    .unwrap()
                    .saturating_add(publish);
                estimates
                    .entry(finish.key.test_id)
                    .and_modify(|previous: &mut Duration| *previous = (*previous).min(at))
                    .or_insert(at);
            }
        }
        if pending
            && estimates.len() as u64 == remaining
            && let Some(commit) = self.receipt_latency.get()
        {
            let end = last_commit(estimates.into_values().collect(), commit);
            let ms = end.as_nanos().div_ceil(1_000_000).min(u128::from(u64::MAX)) as u64;
            status.remaining_ms = Some(ms);
            status.estimated_finish_unix_ms = Some(observed_unix_ms.saturating_add(ms));
        } else {
            status.wait_reason = Some(
                if pending {
                    "required_artifacts"
                } else {
                    "execution_pending"
                }
                .into(),
            );
        }
        Ok(status)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn estimate_reaches_the_last_durable_commit_after_concurrent_transfers() {
        let ms = Duration::from_millis;
        assert_eq!(
            last_commit(vec![ms(100), ms(190), ms(100)], ms(15)),
            ms(205)
        );
        assert_eq!(last_commit(vec![ms(100), ms(100)], ms(15)), ms(130));
    }
    #[test]
    fn transfer_prediction_uses_remaining_bytes_and_expires_without_progress() {
        let two = Duration::from_secs(2);
        assert_eq!(
            projected(two, two, 2000, 5000),
            Some(Duration::from_secs(3))
        );
        assert_eq!(projected(two, two, 0, 5000), None);
        assert_eq!(projected(Duration::from_secs(5), two, 2000, 5000), None);
        assert_eq!(projected(two, two, 5000, 5000), None);
    }
}
