//! Durable SSH session rejection totals. Only the controller writer changes SQL.
//! A request is counted once by its transport, irrespective of how many diagnostics
//! the SSH client emits. An empty batch key means no unique batch was known.
use super::{Connection, Job, Result};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::{Duration, Instant};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS ssh_rejections(
 host TEXT NOT NULL,origin TEXT NOT NULL CHECK(origin IN ('runtime','probe')),
 batch_id TEXT NOT NULL CHECK(origin='runtime' OR batch_id=''),
 count INTEGER NOT NULL CHECK(count>0), first_utc_ms INTEGER NOT NULL,last_utc_ms INTEGER NOT NULL,
 PRIMARY KEY(host,origin,batch_id)
) WITHOUT ROWID;";
const WINDOW: Duration = Duration::from_millis(250);
#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Count {
    pub count: u64,
    pub first_utc_ms: Option<i64>,
    pub last_utc_ms: Option<i64>,
}
impl Count {
    fn add(&mut self, n: u64, first: i64, last: i64) {
        self.count += n;
        self.first_utc_ms = Some(self.first_utc_ms.map_or(first, |old| old.min(first)));
        self.last_utc_ms = Some(self.last_utc_ms.map_or(last, |old| old.max(last)));
    }
}
#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    pub runtime: Count,
    pub probe: Count,
    pub unassigned: Count,
    pub pending: u64,
    pub write_delayed: bool,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    host: String,
    origin: String,
    batch: String,
}
#[derive(Default)]
struct State {
    rows: BTreeMap<Key, Count>,
    hosts: BTreeMap<String, Summary>,
    dirty: BTreeMap<Key, u64>,
    runtime_reports: BTreeMap<String, u64>,
    write_delayed: bool,
}
impl State {
    fn add(&mut self, key: &Key, n: u64, first: i64, last: i64) {
        self.rows
            .entry(key.clone())
            .or_default()
            .add(n, first, last);
        let host = self.hosts.entry(key.host.clone()).or_default();
        if key.origin == "probe" {
            host.probe.add(n, first, last);
        } else {
            host.runtime.add(n, first, last);
            if key.batch.is_empty() {
                host.unassigned.add(n, first, last);
            }
        }
    }
}

pub(super) struct Ledger {
    generation: String,
    state: Mutex<State>,
    dirty: AtomicBool,
}

#[derive(Clone)]
pub(crate) struct Recorder {
    data: Arc<Ledger>,
    wake: mpsc::SyncSender<Job>,
}

impl Recorder {
    pub(super) fn new(data: Arc<Ledger>, wake: mpsc::SyncSender<Job>) -> Self {
        Self { data, wake }
    }
    pub(crate) fn runtime(&self, host: &str, batch: Option<&str>) {
        self.record(host, "runtime", batch.unwrap_or_default());
    }
    pub(crate) fn probe(&self, host: &str) {
        self.record(host, "probe", "");
    }
    fn record(&self, host: &str, origin: &str, batch: &str) {
        let now = chrono::Utc::now().timestamp_millis();
        let key = Key {
            host: host.to_owned(),
            origin: origin.to_owned(),
            batch: batch.to_owned(),
        };
        let mut state = self.data.state.lock().unwrap();
        state.add(&key, 1, now, now);
        let first = if origin == "runtime" {
            let count = state.runtime_reports.entry(host.to_owned()).or_default();
            *count += 1;
            *count == 1
        } else {
            false
        };
        state.hosts.get_mut(host).unwrap().pending += 1;
        *state.dirty.entry(key).or_default() += 1;
        if !self.data.dirty.swap(true, Ordering::AcqRel) {
            // A full queue already guarantees that the writer will wake up.
            let _ = self.wake.try_send(Job::Ssh);
        }
        drop(state);
        if first {
            eprintln!(
                "Warning {host}: SSH runtime session rejected. Further rejections are counted in runner details"
            );
        }
    }
    pub(crate) fn summary(&self, host: &str) -> Summary {
        self.data
            .state
            .lock()
            .unwrap()
            .hosts
            .get(host)
            .cloned()
            .unwrap_or_default()
    }
    pub(super) fn finish(&self, db: &mut Connection) -> Result<()> {
        self.data.flush(db)?;
        let reports = std::mem::take(&mut self.data.state.lock().unwrap().runtime_reports);
        for (host, n) in reports {
            if n > 1 {
                eprintln!("SSH {host}: {n} runtime session rejections in total");
            }
        }
        Ok(())
    }
    pub(crate) fn pending(&self) -> bool {
        self.data.dirty.load(Ordering::Acquire)
    }
}

struct Row {
    key: Key,
    value: Count,
    pending: u64,
}
impl Ledger {
    pub(super) fn load(db: &Connection) -> Result<Arc<Self>> {
        db.execute_batch(SCHEMA)?;
        let generation =
            db.query_row("SELECT generation FROM clean_generation", [], |r| r.get(0))?;
        let mut state = State::default();
        let mut query = db.prepare(
            "SELECT host,origin,batch_id,count,first_utc_ms,last_utc_ms FROM ssh_rejections",
        )?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            let key = Key {
                host: row.get(0)?,
                origin: row.get(1)?,
                batch: row.get(2)?,
            };
            state.add(&key, row.get(3)?, row.get(4)?, row.get(5)?);
        }
        Ok(Arc::new(Self {
            generation,
            state: Mutex::new(state),
            dirty: AtomicBool::new(false),
        }))
    }
    fn snapshot(&self) -> Vec<Row> {
        let state = self.state.lock().unwrap();
        state
            .dirty
            .iter()
            .map(|(key, &pending)| Row {
                key: key.clone(),
                value: state.rows[key].clone(),
                pending,
            })
            .collect()
    }
    fn save(&self, db: &mut Connection, rows: &[Row]) -> Result<()> {
        let tx = db.transaction()?;
        // Never restore deleted history if a reset overtook this flush.
        if tx.query_row("SELECT generation FROM clean_generation", [], |r| {
            r.get::<_, String>(0)
        })? != self.generation
        {
            return Ok(());
        }
        {
            // Publish absolute totals. Replaying a committed snapshot, even after
            // another update, cannot increase the count or reset the timestamps.
            let mut upsert = tx.prepare_cached(
                "INSERT INTO ssh_rejections VALUES(?,?,?,?,?,?)
                ON CONFLICT(host,origin,batch_id) DO UPDATE SET count=excluded.count,
                first_utc_ms=excluded.first_utc_ms,last_utc_ms=excluded.last_utc_ms
                WHERE excluded.count>ssh_rejections.count",
            )?;
            for Row { key, value, .. } in rows {
                upsert.execute(params![
                    key.host,
                    key.origin,
                    key.batch,
                    value.count,
                    value.first_utc_ms,
                    value.last_utc_ms
                ])?;
            }
        }
        Ok(tx.commit()?)
    }
    fn flush(&self, db: &mut Connection) -> Result<()> {
        let rows = self.snapshot();
        if rows.is_empty() {
            return Ok(());
        }
        let result = self.save(db, &rows);
        let mut state = self.state.lock().unwrap();
        let changed = state.write_delayed != result.is_err();
        state.write_delayed = result.is_err();
        for row in rows {
            let host = state.hosts.get_mut(&row.key.host).unwrap();
            host.write_delayed = result.is_err();
            if result.is_ok() {
                host.pending -= row.pending;
                let remaining = state.dirty.get_mut(&row.key).unwrap();
                *remaining -= row.pending;
                if *remaining == 0 {
                    state.dirty.remove(&row.key);
                }
            }
        }
        self.dirty.store(!state.dirty.is_empty(), Ordering::Release);
        drop(state);
        if changed {
            if result.is_err() {
                eprintln!("Warning: SSH statistics write delayed. Pending counts retained");
            } else {
                eprintln!("SSH statistics writes resumed");
            }
        }
        result
    }
    pub(super) fn next(
        &self,
        db: &mut Connection,
        jobs: &mpsc::Receiver<Job>,
        deadline: &mut Option<Instant>,
    ) -> Option<Job> {
        loop {
            if !self.dirty.load(Ordering::Acquire) {
                return jobs.recv().ok();
            }
            let at = *deadline.get_or_insert_with(|| Instant::now() + WINDOW);
            match jobs.recv_timeout(at.saturating_duration_since(Instant::now())) {
                Ok(job) => return Some(job),
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    let _ = self.flush(db);
                    return None;
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    // A queued grant or durable receipt always wins over telemetry.
                    let _ = super::health::without_wait(|| self.flush(db));
                    *deadline = None;
                }
            }
        }
    }
}
impl Summary {
    pub fn lines(&self) -> [String; 3] {
        let last = |v: &Count| {
            v.last_utc_ms
                .and_then(chrono::DateTime::from_timestamp_millis)
                .map_or_else(
                    || "never".to_owned(),
                    |time| time.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
                )
        };
        [
            format!(
                "SSH runtime rejections {} · last {} · unassigned {}",
                self.runtime.count,
                last(&self.runtime),
                self.unassigned.count
            ),
            format!(
                "SSH probe rejections {} · last {}",
                self.probe.count,
                last(&self.probe)
            ),
            format!(
                "SSH statistics pending {}{}",
                self.pending,
                if self.write_delayed {
                    " · write delayed"
                } else {
                    ""
                }
            ),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::Store;

    #[test]
    fn one_wake_per_burst_and_idempotent_replay_after_later_commits() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE clean_generation(generation TEXT);INSERT INTO clean_generation VALUES ('first');").unwrap();
        let data = Ledger::load(&db).unwrap();
        let (wake, jobs) = mpsc::sync_channel(4096);
        let counts = Recorder::new(data.clone(), wake);
        let events = [
            ("alpha", Some("batch-a")),
            ("alpha", Some("batch-b")),
            ("beta", Some("batch-a")),
            ("alpha", None),
        ];
        let mut expected = BTreeMap::new();
        for index in 0..10_003 {
            let (host, batch) = events[index % events.len()];
            counts.runtime(host, batch);
            *expected.entry((host, batch)).or_insert(0_u64) += 1;
        }
        counts.probe("beta");
        assert!(matches!(jobs.try_recv(), Ok(Job::Ssh)));
        assert!(matches!(jobs.try_recv(), Err(mpsc::TryRecvError::Empty)));
        let old = data.snapshot();
        assert_eq!(old.len(), 5);
        data.save(&mut db, &old).unwrap();
        counts.runtime("alpha", Some("batch-b"));
        *expected.get_mut(&("alpha", Some("batch-b"))).unwrap() += 1;
        data.flush(&mut db).unwrap();
        data.save(&mut db, &old).unwrap();
        for ((host, batch), n) in expected {
            let value:u64=db.query_row("SELECT count FROM ssh_rejections WHERE host=? AND batch_id=? AND origin='runtime'",params![host,batch.unwrap_or_default()],|r|r.get(0)).unwrap();
            assert_eq!(value, n);
        }
        let restarted = Recorder::new(Ledger::load(&db).unwrap(), counts.wake.clone());
        for host in ["alpha", "beta"] {
            assert_eq!(restarted.summary(host), counts.summary(host));
            assert_eq!(restarted.summary(host).pending, 0);
        }
        assert_eq!(restarted.summary("beta").probe.count, 1);
        assert_eq!(restarted.summary("alpha").unassigned.count, 2500);
        db.execute_batch(
            "DELETE FROM ssh_rejections;UPDATE clean_generation SET generation='reset'",
        )
        .unwrap();
        data.save(&mut db, &old).unwrap();
        assert_eq!(
            db.query_row("SELECT COUNT(*) FROM ssh_rejections", [], |r| r
                .get::<_, usize>(0))
                .unwrap(),
            0
        );
        eprintln!(
            "AK-147 10004 observations, one wake, five rows and no duplicates after stale replay"
        );
    }

    #[test]
    fn locked_database_keeps_counts_visible_and_the_writer_available() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let db = Connection::open(&store.db).unwrap();
        db.execute_batch("BEGIN IMMEDIATE").unwrap();
        for _ in 0..256 {
            store.ssh.runtime("alpha", Some("batch-a"));
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        while !store.ssh.summary("alpha").write_delayed {
            assert!(Instant::now() < deadline, "dirty data not reported");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(store.ssh.summary("alpha").pending, 256);
        let (done, receiver) = mpsc::channel();
        let writer = store.clone();
        let check = std::thread::spawn(move || {
            writer
                .write(|db| Ok(db.query_row("SELECT 1", [], |_| Ok(()))?))
                .unwrap();
            let _ = done.send(());
        });
        let live = receiver.recv_timeout(Duration::from_secs(2));
        db.execute_batch("ROLLBACK").unwrap();
        check.join().unwrap();
        live.expect("a statistics retry blocked the writer");
        store.ssh.runtime("alpha", Some("batch-a"));
        let deadline = Instant::now() + Duration::from_secs(5);
        while store.ssh.summary("alpha").pending > 0 {
            assert!(Instant::now() < deadline, "automatic retry missing");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!store.ssh.summary("alpha").write_delayed);
        store.ssh.runtime("alpha", None);
        store.flush_ssh().unwrap();
        let final_counts = store.ssh.summary("alpha");
        assert_eq!(final_counts.runtime.count, 258);
        assert_eq!(final_counts.unassigned.count, 1);
        drop(store);
        let restarted = Store::open(root.path()).unwrap();
        assert_eq!(restarted.ssh.summary("alpha"), final_counts);
        eprintln!("AK-147 retry after lock and flush on stop {final_counts:?}");
    }
}
