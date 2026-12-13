use crate::{Error, Result, store::Store};
use std::collections::BTreeMap;
use std::sync::{Condvar, Mutex};

const KEY: &str = "transfer_concurrency_limit";
const DEFAULT: u32 = 4;

pub(crate) struct Transfers {
    state: Mutex<State>,
    available: Condvar,
    optional_available: Condvar,
}

struct State {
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
        Ok(Self {
            state: Mutex::new(State {
                limit,
                active: 0,
                waiting: 0,
                optional_waiting: 0,
            }),
            available: Condvar::new(),
            optional_available: Condvar::new(),
        })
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
    ) -> Result<BTreeMap<String, u32>> {
        if key.is_some_and(|key| key != KEY) || (value.is_some() && key.is_none()) {
            return Err(Error::Invalid("unknown service setting".into()));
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
                transfers.optional_available.notify_all();
                Ok(())
            })?;
            limit
        } else {
            self.transfers.state.lock().unwrap().limit
        };
        Ok(BTreeMap::from([(KEY.to_owned(), limit)]))
    }
}
