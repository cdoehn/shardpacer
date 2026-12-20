//! Each SQLite writer observes its own regular checkpoints. Snapshots never run SQL.
use super::health::{Metrics, without_wait};
use super::maintenance::controller_idle;
use crate::Result;
use rusqlite::{Connection, hooks::Wal, wal::CheckpointMode};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering::Relaxed},
};
use std::time::Instant;

const THRESHOLD: u64 = 8 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WalStats {
    pub measured_unix_ms: Option<u64>,
    pub progress_unix_ms: Option<u64>,
    pub stalled: bool,

    pub backlog_frames: Option<u32>,
    pub attempts: u64,
    pub before_bytes: Option<u64>,
    pub after_bytes: Option<u64>,
    pub duration_us: u64,
    pub busy: bool,
    pub error: Option<String>,
}

fn wall_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[derive(Default)]
struct Progress {
    copied: i32,
    pending_since: Option<u64>,
}
impl Progress {
    fn record(&mut self, stats: &mut WalStats, frames: Option<(i32, i32)>, at: u64) {
        stats.measured_unix_ms = Some(at);
        stats.stalled = false;
        let Some((total, copied)) = frames.filter(|&(total, done)| done >= 0 && total >= done)
        else {
            stats.backlog_frames = None;
            self.pending_since = None;
            return;
        };
        let pending = (total - copied) as u32;
        // SQLite reports a cumulative position for the current WAL cycle.
        // Re-observing the same pinned prefix is not progress.
        let advanced = copied > 0 && (copied != self.copied || stats.backlog_frames == Some(0));
        if advanced {
            stats.progress_unix_ms = Some(at);
        }
        if pending == 0 || advanced {
            self.pending_since = None;
        }
        if pending > 0 {
            let since = *self.pending_since.get_or_insert(at);
            stats.stalled = at.saturating_sub(since) >= 1000;
        }
        self.copied = copied;
        stats.backlog_frames = Some(pending);
    }
}

// Replace SQLite's 512-page auto-checkpoint with the same passive policy.
// A failed observation after commit must never cause a retry of the transaction.
pub(crate) fn observe_passive(db: &mut Connection, metrics: &Arc<Metrics>) -> Result<()> {
    let observer = metrics.clone();
    let mut progress = Progress::default();
    db.wal_hook(Some(move |wal: &mut Wal, pages| {
        if pages >= 512 {
            let frames = wal.checkpoint_v2(CheckpointMode::PASSIVE).ok();
            let mut stats = observer.wal.lock().unwrap_or_else(|e| e.into_inner());
            progress.record(&mut stats, frames, wall_ms());
        }
        Ok(())
    }))?;
    Ok(())
}

pub(super) struct Idle {
    path: PathBuf,
    changed: Arc<AtomicBool>,
    armed: bool,
}

impl Idle {
    pub fn watch(db: &mut Connection, path: &Path, metrics: &Arc<Metrics>) -> Result<Self> {
        let changed = Arc::new(AtomicBool::new(true));
        let flag = changed.clone();
        db.update_hook(Some(move |_, schema: &str, table: &str, _| {
            if schema == "main"
                && matches!(
                    table,
                    "batches"
                        | "runner_bookings"
                        | "pending_deliveries"
                        | "collection_queue"
                        | "collection_slots"
                        | "calibrations"
                        | "clean_jobs"
                        | "clean_sites"
                        | "optional_deliveries"
                        | "artifact_refs"
                        | "runner_source_offers"
                )
            {
                flag.store(true, Relaxed);
            }
        }))?;
        observe_passive(db, metrics)?;
        Ok(Self {
            path: path.with_extension("sqlite3-wal"),
            changed,
            armed: true,
        })
    }

    pub fn poll(&mut self, db: &Connection, metrics: &Metrics) {
        if !self.changed.swap(false, Relaxed) || !db.is_autocommit() {
            return;
        }
        let stats = || metrics.wal.lock().unwrap_or_else(|e| e.into_inner());
        if let Err(e) = without_wait(|| self.check(db, metrics)) {
            stats().error = Some(e.to_string());
        }
    }

    fn check(&mut self, db: &Connection, metrics: &Metrics) -> Result<()> {
        if !controller_idle(db)? {
            self.armed = true;
            return Ok(());
        }
        if !self.armed {
            return Ok(());
        }
        if metrics.work_pending() {
            self.changed.store(true, Relaxed);
            return Ok(());
        }
        let before = self.path.metadata()?.len();
        if metrics.work_pending() {
            self.changed.store(true, Relaxed);
            return Ok(());
        }
        self.armed = false;
        if before <= THRESHOLD {
            return Ok(());
        }
        let timer = Instant::now();
        let checkpoint = db.query_row("PRAGMA main.wal_checkpoint(TRUNCATE)", [], |r| {
            r.get::<_, bool>(0)
        });
        let elapsed = timer.elapsed();
        let after = self.path.metadata();
        let mut state = metrics.wal.lock().unwrap_or_else(|e| e.into_inner());
        state.attempts += 1;
        state.before_bytes = Some(before);
        state.after_bytes = after.as_ref().ok().map(std::fs::Metadata::len);
        state.duration_us = elapsed.as_micros() as u64;
        state.busy = matches!(checkpoint, Ok(true));
        state.error = None;
        if !checkpoint? {
            let at = wall_ms();
            state.measured_unix_ms = Some(at);
            state.progress_unix_ms = Some(at);
            state.stalled = false;
            state.backlog_frames = Some(0);
        }
        after?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
