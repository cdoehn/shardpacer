use crate::{Error, Result, store::Store};
use rusqlite::params;
use std::collections::BTreeMap;
use std::sync::{Condvar, Mutex};

mod buffers;
pub use buffers::BufferStatus;
pub(crate) use buffers::Stream;

const KEY: &str = "transfer_concurrency_limit";
const DEFAULT: u32 = 4;

/// Independent execution limits. Transport windows still use milliseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BundleLimits {
    pub tests: u32,
    pub nanos: u128,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct BlockLimits {
    bundle_tests: u32,
    pub bundle_unmeasured: bool,
    bundle_seconds: u64,
    pub revision: u64,
    pub plan_generation: u64,
    pub max_tests: u32,
    pub max_bytes: u64,
    pub target_ms: u64,
    pub prefetch: bool,
    pub shared: bool,
    pub ram_bytes: u64,
}

impl BlockLimits {
    pub fn session(self) -> BundleLimits {
        let mut limits = BundleLimits {
            tests: self.bundle_tests,
            nanos: u128::from(self.bundle_seconds) * 1_000_000_000,
        };
        // A disabled cross-block session is the one explicit exception:
        // stop before the transport layer would require another process.
        if !self.shared {
            limits.tests = limits.tests.min(self.max_tests);
            if self.target_ms > 0 {
                limits.nanos = limits.nanos.min(u128::from(self.target_ms) * 1_000_000);
            }
        }
        limits
    }

    fn settings(self) -> BTreeMap<String, u64> {
        BTreeMap::from([
            ("bundle_max_tests".into(), u64::from(self.bundle_tests)),
            ("bundle_target_seconds".into(), self.bundle_seconds),
            (
                "bundle_unmeasured_parameters".into(),
                u64::from(self.bundle_unmeasured),
            ),
            ("test_block_max_tests".into(), u64::from(self.max_tests)),
            ("test_block_max_bytes".into(), self.max_bytes),
            ("test_block_target_duration".into(), self.target_ms),
            ("prefetch_enabled".into(), u64::from(self.prefetch)),
            (
                "test_block_shared_pytest_session".into(),
                u64::from(self.shared),
            ),
            ("prefetch_host_ram_budget".into(), self.ram_bytes),
        ])
    }

    fn set(&mut self, key: &str, value: &str) -> Result<()> {
        let invalid = || Error::Invalid(format!("invalid value for {key}"));
        let n = || {
            value
                .parse::<u64>()
                .ok()
                .filter(|n| *n <= i64::MAX as u64)
                .ok_or_else(invalid)
        };
        let positive = || n().and_then(|v| if v > 0 { Ok(v) } else { Err(invalid()) });
        match key {
            "bundle_max_tests" => {
                let max = positive()?;
                if max > 1000 {
                    return Err(invalid());
                }
                self.bundle_tests = max as u32;
            }
            "bundle_target_seconds" => self.bundle_seconds = positive()?,
            "test_block_max_tests" => {
                self.max_tests = u32::try_from(positive()?).map_err(|_| invalid())?
            }
            "test_block_max_bytes" => self.max_bytes = positive()?,
            "test_block_target_duration" => self.target_ms = n()?,
            "prefetch_host_ram_budget" => self.ram_bytes = n()?,
            "prefetch_enabled"
            | "test_block_shared_pytest_session"
            | "bundle_unmeasured_parameters" => {
                let yes = match value {
                    "true" | "1" => true,
                    "false" | "0" => false,
                    _ => return Err(invalid()),
                };
                match key {
                    "prefetch_enabled" => self.prefetch = yes,
                    "bundle_unmeasured_parameters" => self.bundle_unmeasured = yes,
                    _ => self.shared = yes,
                }
            }
            _ => return Err(Error::Invalid("unknown service setting".into())),
        }
        Ok(())
    }
}

pub(crate) struct Transfers {
    state: Mutex<State>,
    counters: buffers::Counters,
    stream_available: Condvar,
    blocks: Mutex<BlockLimits>,
    available: Condvar,
    optional_available: Condvar,
}

struct State {
    buffers: BufferStatus,
    limit: u32,
    active: u32,
    waiting: u32,
    optional_waiting: u32,
}

impl Transfers {
    pub(crate) fn load(tx: &rusqlite::Transaction<'_>) -> Result<Self> {
        tx.execute_batch("CREATE TABLE IF NOT EXISTS transfer_policy (
            id INTEGER PRIMARY KEY CHECK(id=1), capacity INTEGER NOT NULL CHECK(capacity BETWEEN 1 AND 4294967295))")?;
        tx.execute(
            "INSERT OR IGNORE INTO transfer_policy VALUES(1,?)",
            [DEFAULT],
        )?;
        let limit = tx.query_row(
            "SELECT capacity FROM transfer_policy WHERE id=1",
            [],
            |row| row.get(0),
        )?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS block_policy (
            id INTEGER PRIMARY KEY CHECK(id=1), tests INTEGER NOT NULL, bytes INTEGER NOT NULL,
            target_ms INTEGER NOT NULL, prefetch INTEGER NOT NULL, ram INTEGER NOT NULL);
            INSERT OR IGNORE INTO block_policy VALUES(1,32,8388608,0,1,33554432);
            CREATE TABLE IF NOT EXISTS block_revision(id INTEGER PRIMARY KEY CHECK(id=1), revision INTEGER NOT NULL);
            INSERT OR IGNORE INTO block_revision VALUES(1,1);
            CREATE TABLE IF NOT EXISTS block_plan(id INTEGER PRIMARY KEY CHECK(id=1), plan_gen INTEGER NOT NULL);
            INSERT OR IGNORE INTO block_plan VALUES(1,1);
            CREATE TABLE IF NOT EXISTS block_session_policy(id INTEGER PRIMARY KEY CHECK(id=1), share INTEGER NOT NULL);
            INSERT OR IGNORE INTO block_session_policy VALUES(1,1);
            CREATE TABLE IF NOT EXISTS bundle_policy(id INTEGER PRIMARY KEY CHECK(id=1),
                max_tests INTEGER NOT NULL CHECK(max_tests BETWEEN 1 AND 1000),
                target_seconds INTEGER NOT NULL CHECK(target_seconds>0));
            INSERT OR IGNORE INTO bundle_policy VALUES(1,1000,30);
            CREATE TABLE IF NOT EXISTS first_run_policy(id INTEGER PRIMARY KEY CHECK(id=1),
                parameters_enabled INTEGER NOT NULL CHECK(parameters_enabled IN(0,1)));
            INSERT OR IGNORE INTO first_run_policy VALUES(1,0);",
        )?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS transfer_buffers(
                id INTEGER PRIMARY KEY CHECK(id=1), budget INTEGER NOT NULL CHECK(budget>0));
             INSERT OR IGNORE INTO transfer_buffers VALUES(1,8388608);",
        )?;
        let budget_bytes: u64 = tx.query_row(
            "SELECT budget FROM transfer_buffers WHERE id=1",
            [],
            |row| row.get(0),
        )?;
        if budget_bytes < buffers::PER_STREAM {
            return Err(Error::Invalid(
                "invalid stored transfer buffer budget".into(),
            ));
        }
        let limits = tx.query_row(
            "SELECT tests,bytes,target_ms,prefetch,ram,revision,plan_gen,share,max_tests,target_seconds,parameters_enabled FROM block_policy JOIN block_revision USING(id) JOIN block_plan USING(id) JOIN block_session_policy USING(id) JOIN bundle_policy USING(id) JOIN first_run_policy USING(id) WHERE id=1",
            [],
            |row| {
                Ok(BlockLimits {
                    bundle_tests:row.get(8)?,bundle_seconds:row.get(9)?,bundle_unmeasured:row.get(10)?,
                    revision: row.get(5)?, plan_generation:row.get(6)?, shared:row.get(7)?, max_tests: row.get(0)?,
                    max_bytes: row.get(1)?,
                    target_ms: row.get(2)?,
                    prefetch: row.get(3)?,
                    ram_bytes: row.get(4)?,
                })
            },
        )?;
        Ok(Self {
            blocks: Mutex::new(limits),
            counters: Default::default(),
            stream_available: Condvar::new(),
            state: Mutex::new(State {
                buffers: BufferStatus {
                    budget_bytes,
                    ..Default::default()
                },
                limit,
                active: 0,
                waiting: 0,
                optional_waiting: 0,
            }),
            available: Condvar::new(),
            optional_available: Condvar::new(),
        })
    }

    pub(crate) fn block_limits(&self) -> BlockLimits {
        *self.blocks.lock().unwrap()
    }

    pub(crate) fn acquire(&self) -> Permit<'_> {
        let mut state = self.state.lock().unwrap();
        state.waiting += 1;
        state = self
            .available
            .wait_while(state, |s| s.active >= s.limit)
            .unwrap();
        state.waiting -= 1;
        state.active += 1;
        if state.waiting == 0 && state.optional_waiting > 0 && state.active < state.limit {
            self.optional_available.notify_one();
        }
        Permit(self)
    }
    pub(crate) fn acquire_optional(&self) -> Permit<'_> {
        let mut state = self.state.lock().unwrap();
        state.optional_waiting += 1;
        state = self
            .optional_available
            .wait_while(state, |s| s.active >= s.limit || s.waiting > 0)
            .unwrap();
        state.optional_waiting -= 1;
        state.active += 1;
        Permit(self)
    }
    pub(crate) fn status(&self) -> TransferStatus {
        let state = self.state.lock().unwrap();
        TransferStatus {
            limit: state.limit,
            active: state.active,
            waiting: state.waiting + state.optional_waiting,
        }
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TransferStatus {
    pub limit: u32,
    pub active: u32,
    pub waiting: u32,
}

pub(crate) struct Permit<'a>(&'a Transfers);

impl Drop for Permit<'_> {
    fn drop(&mut self) {
        let mut state = self.0.state.lock().unwrap();
        state.active -= 1;
        if state.waiting > 0 {
            self.0.available.notify_one();
        } else if state.optional_waiting > 0 {
            self.0.optional_available.notify_one();
        }
    }
}

impl Store {
    pub(crate) fn transfer_settings(
        &self,
        key: Option<&str>,
        value: Option<&str>,
    ) -> Result<BTreeMap<String, u64>> {
        if key == Some(buffers::KEY) {
            if let Some(raw) = value {
                let budget = raw
                    .parse::<u64>()
                    .ok()
                    .filter(|n| (buffers::PER_STREAM..=i64::MAX as u64).contains(n))
                    .ok_or_else(|| {
                        Error::Invalid(format!(
                            "{} needs at least {} bytes",
                            buffers::KEY,
                            buffers::PER_STREAM
                        ))
                    })?;
                let transfers = self.transfers.clone();
                self.write(move |db| {
                    let mut state = transfers.state.lock().unwrap();
                    let usage = &mut state.buffers;
                    if budget < usage.reserved_bytes {
                        return Err(Error::Conflict(
                            "active transfers exceed the requested budget".into(),
                        ));
                    }
                    db.execute("UPDATE transfer_buffers SET budget=? WHERE id=1", [budget])?;
                    if usage.budget_bytes != budget {
                        usage.budget_bytes = budget;
                        usage.peak_bytes = usage.reserved_bytes;
                        transfers.stream_available.notify_all();
                    }
                    Ok(())
                })?;
            }
            return Ok(BTreeMap::from([(
                buffers::KEY.to_owned(),
                self.transfers.buffer_status().budget_bytes,
            )]));
        }
        if key == Some(crate::flow::planning::BUDGET) {
            return Ok(BTreeMap::from([(
                crate::flow::planning::BUDGET.to_owned(),
                self.optimizer_budget(value)?,
            )]));
        }
        if key == Some(crate::learning::stops::SETTING) {
            return Ok(BTreeMap::from([(
                crate::learning::stops::SETTING.to_owned(),
                self.learning_tolerance(value)?,
            )]));
        }
        if matches!(key, Some("profiling_enabled" | "profiling_run_id")) {
            return self.profiling_setting(key, value);
        }
        if let Some(key) = key.filter(|k| *k != KEY) {
            if let Some(value) = value {
                let transfers = self.transfers.clone();
                let (key, value) = (key.to_owned(), value.to_owned());
                self.write(move |db| {
                    let mut guard = transfers.blocks.lock().unwrap();
                    let mut next = *guard;
                    next.set(&key, &value)?;
                    let tx = db.transaction()?;
                    tx.execute("UPDATE block_revision SET revision=revision+1 WHERE id=1",[])?;
                    next.revision += 1;
                    if next.bundle_unmeasured!=guard.bundle_unmeasured || next.shared!=guard.shared || next.max_tests!=guard.max_tests || next.max_bytes!=guard.max_bytes || next.target_ms!=guard.target_ms {
                        tx.execute("UPDATE block_plan SET plan_gen=plan_gen+1 WHERE id=1",[])?;
                        next.plan_generation+=1;
                    }
                    tx.execute("UPDATE block_policy SET tests=?,bytes=?,target_ms=?,prefetch=?,ram=? WHERE id=1",
                        params![next.max_tests,next.max_bytes,next.target_ms,next.prefetch,next.ram_bytes])?;
                    tx.execute("UPDATE block_session_policy SET share=? WHERE id=1",[next.shared])?;
                    tx.execute("UPDATE first_run_policy SET parameters_enabled=? WHERE id=1",[next.bundle_unmeasured])?;
                    tx.execute("UPDATE bundle_policy SET max_tests=?,target_seconds=? WHERE id=1",params![next.bundle_tests,next.bundle_seconds])?;
                    tx.commit()?;
                    *guard = next;
                    Ok(())
                })?;
            }
            let v = self
                .transfers
                .block_limits()
                .settings()
                .remove(key)
                .ok_or_else(|| Error::Invalid("unknown service setting".into()))?;
            return Ok(BTreeMap::from([(key.to_owned(), v)]));
        }
        if value.is_some() && key.is_none() {
            return Err(Error::Invalid("setting requires a key".into()));
        }
        let limit = if let Some(value) = value {
            let limit = value
                .parse::<u32>()
                .ok()
                .filter(|n| *n > 0)
                .ok_or_else(|| Error::Invalid(format!("{KEY} needs a positive integer")))?;
            let transfers = self.transfers.clone();
            self.write(move |db| {
                db.execute("UPDATE transfer_policy SET capacity=? WHERE id=1", [limit])?;
                transfers.state.lock().unwrap().limit = limit;
                transfers.available.notify_all();
                transfers.stream_available.notify_all();
                transfers.optional_available.notify_all();
                Ok(())
            })?;
            limit
        } else {
            self.transfers.state.lock().unwrap().limit
        };
        let mut settings = if key.is_none() {
            self.transfers.block_limits().settings()
        } else {
            BTreeMap::new()
        };
        if key.is_none() {
            settings.insert(
                buffers::KEY.to_owned(),
                self.transfers.buffer_status().budget_bytes,
            );
            settings.extend(self.profiling_setting(None, None)?);
            settings.insert(
                crate::flow::planning::BUDGET.to_owned(),
                self.optimizer_budget(None)?,
            );
            settings.insert(
                crate::learning::stops::SETTING.to_owned(),
                self.learning_tolerance(None)?,
            );
        }
        settings.insert(KEY.to_owned(), limit.into());
        Ok(settings)
    }
}
