//! Only the controller's existing writer owns this state. Snapshots never run SQL.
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
pub struct WalStats {
    pub backlog_frames: Option<u32>,
    pub attempts: u64,
    pub before_bytes: Option<u64>,
    pub after_bytes: Option<u64>,
    pub duration_us: u64,
    pub busy: bool,
    pub error: Option<String>,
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
        // A WAL hook replaces SQLite's auto-checkpoint. Keep its threshold and
        // passive policy. A post-commit observation must never reject a write.
        let observer = metrics.clone();
        db.wal_hook(Some(move |wal: &mut Wal, pages| {
            if pages >= 512 {
                let pending =
                    wal.checkpoint_v2(CheckpointMode::PASSIVE)
                        .ok()
                        .and_then(|(total, done)| {
                            (total >= 0 && done >= 0).then_some((total - done).max(0) as u32)
                        });
                observer
                    .wal
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .backlog_frames = pending;
            }
            Ok(())
        }))?;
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
            state.backlog_frames = Some(0);
        }
        after?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
