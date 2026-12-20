//! Counters have one writing thread. Monitor snapshots never acquire its SQLite lock.
use crate::Result;
use rusqlite::{Connection, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::path::Path;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering::Relaxed},
};
use std::time::{Duration, Instant};
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DatabaseStats {
    pub location: Option<String>,
    pub bytes: u64,
    pub free_disk_bytes: Option<u64>,
    pub wal_bytes: u64,
    pub wal: super::wal::WalStats,
    pub queued: u64,
    pub writes: u64,
    pub average_us: u64,
    pub max_us: u64,
    pub contentions: u64,
    pub retries: u64,
    pub waiting_ms: u64,
    pub paused: bool,
    pub connected: bool,
}
#[derive(Default)]
pub(crate) struct Metrics {
    pub(super) wal: std::sync::Mutex<super::wal::WalStats>,
    queued: AtomicU64,
    count: AtomicU64,
    total: AtomicU64,
    maximum: AtomicU64,
    contentions: AtomicU64,
    retries: AtomicU64,
    blocked: std::sync::Mutex<Option<Instant>>,
}
impl Metrics {
    pub(super) fn work_pending(&self) -> bool {
        self.queued.load(Relaxed) != 0
    }
    pub fn enqueue(&self) {
        self.queued.fetch_add(1, Relaxed);
    }
    pub fn start(&self) -> Instant {
        self.queued.fetch_sub(1, Relaxed);
        Instant::now()
    }
    pub fn completed(&self, start: Instant) {
        let us = start.elapsed().as_micros() as u64;
        self.count.fetch_add(1, Relaxed);
        self.total.fetch_add(us, Relaxed);
        self.maximum.fetch_max(us, Relaxed);
        self.clear();
    }
    pub(crate) fn clear(&self) {
        *self.blocked.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
    pub fn waiting(&self) -> u64 {
        self.blocked
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .map_or(0, |t| t.elapsed().as_millis() as u64)
    }
    pub fn snapshot(&self, db: &Path) -> DatabaseStats {
        let writes = self.count.load(Relaxed);
        let waiting_ms = self.waiting();
        DatabaseStats {
            location: db.to_str().map(str::to_owned),
            bytes: db.metadata().map_or(0, |m| m.len()),
            free_disk_bytes: db
                .parent()
                .and_then(|root| crate::runner::isolation::free_bytes(root).ok()),
            wal_bytes: db
                .with_extension("sqlite3-wal")
                .metadata()
                .map_or(0, |m| m.len()),
            wal: self.wal.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            queued: self.queued.load(Relaxed),
            writes,
            average_us: self
                .total
                .load(Relaxed)
                .checked_div(writes)
                .unwrap_or_default(),
            max_us: self.maximum.load(Relaxed),
            contentions: self.contentions.load(Relaxed),
            retries: self.retries.load(Relaxed),
            waiting_ms,
            paused: waiting_ms >= 1000,
            connected: true,
        }
    }
}
thread_local! {static ACTIVE:RefCell<Option<Arc<Metrics>>>=const{RefCell::new(None)};}
pub(crate) fn activate(m: &Arc<Metrics>) {
    ACTIVE.with(|c| *c.borrow_mut() = Some(m.clone()));
}
thread_local! { static NOWAIT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
/// Switch only this writer's busy callback to immediate refusal, including on early returns.
pub(super) fn without_wait<T>(operation: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            NOWAIT.set(self.0);
        }
    }
    let _reset = Restore(NOWAIT.replace(true));
    operation()
}
fn retry(count: i32) -> bool {
    if NOWAIT.get() {
        return false;
    }
    ACTIVE.with(|c| {
        if let Some(m) = c.borrow().as_ref() {
            let mut lock = m.blocked.lock().unwrap_or_else(|e| e.into_inner());
            if lock.is_none() {
                *lock = Some(Instant::now());
                m.contentions.fetch_add(1, Relaxed);
            }
            m.retries.fetch_add(1, Relaxed);
        }
    });
    std::thread::sleep(Duration::from_millis(1 << count.clamp(0, 6)));
    true
}
pub(crate) fn configure(db: &mut Connection) -> Result<()> {
    db.busy_handler(Some(retry))?;
    // Never promote a stale WAL read snapshot to a write transaction.
    db.set_transaction_behavior(TransactionBehavior::Immediate);
    db.execute_batch("PRAGMA journal_mode=WAL;PRAGMA synchronous=FULL;PRAGMA wal_autocheckpoint=512;PRAGMA journal_size_limit=8388608;")?;
    Ok(())
}
pub(crate) fn checkpoint(db: &Connection) -> Result<()> {
    db.query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |_| Ok(()))?;
    Ok(())
}
