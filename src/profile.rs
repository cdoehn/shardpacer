//! Optional operational trace. One local monotonic clock per measured interval.
use crate::clock::{Clock, Stamp};
use crate::domain::Start;
use crate::runner::prefetch::Binding;
use crate::store::Store;
use crate::{Error, Result};
use rusqlite::Connection;
use std::collections::BTreeMap;
use std::sync::RwLock;

mod windows;

pub(crate) struct Recording {
    controller: String,
    epoch: RwLock<u64>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Policy {
    pub controller: String,
    pub epoch: u64,
}

impl Recording {
    pub(crate) fn policy(&self) -> Policy {
        Policy {
            controller: self.controller.clone(),
            epoch: *self.epoch.read().unwrap(),
        }
    }
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS profiling(id INTEGER PRIMARY KEY CHECK(id=1), enabled INTEGER NOT NULL, run INTEGER NOT NULL);
INSERT OR IGNORE INTO profiling VALUES(1,0,0);
CREATE TABLE IF NOT EXISTS profile_owner(id INTEGER PRIMARY KEY CHECK(id=1), controller TEXT NOT NULL);
INSERT OR IGNORE INTO profile_owner VALUES(1,lower(hex(randomblob(16))));
CREATE TABLE IF NOT EXISTS profile_events(
 id INTEGER PRIMARY KEY, run INTEGER NOT NULL, batch TEXT NOT NULL, snapshot TEXT, host TEXT, worker TEXT,
 block TEXT, test TEXT, attempt TEXT, occupancy TEXT, phase TEXT NOT NULL, domain TEXT NOT NULL,
 started INTEGER NOT NULL, ended INTEGER NOT NULL, payload_bytes INTEGER, buffer_bytes INTEGER,
 priority INTEGER, focus_generation INTEGER, plan_generation INTEGER, correlation TEXT);
CREATE INDEX IF NOT EXISTS profile_batch ON profile_events(run,batch,block,attempt);
CREATE UNIQUE INDEX IF NOT EXISTS profile_buffer_sample ON profile_events(correlation,run,phase,domain,started,ended)
    WHERE phase IN ('prefetch_receive','prefetch_resident','prefetch_handoff','prefetch_discarded');";

#[derive(Clone, Copy, Default)]
pub(crate) struct Target<'a> {
    pub batch: &'a str,
    pub snapshot: Option<&'a str>,
    pub host: Option<&'a str>,
    pub worker: Option<&'a str>,
    pub block: Option<&'a str>,
    pub test: Option<&'a str>,
    pub attempt: Option<&'a str>,
    pub occupancy: Option<&'a str>,
}

impl<'a> From<&'a Start> for Target<'a> {
    fn from(g: &'a Start) -> Self {
        Self {
            batch: g.key.batch_id.as_str(),
            snapshot: Some(g.snapshot_id.as_str()),
            host: Some(g.host_id.as_str()),
            worker: Some(g.worker_id.as_str()),
            block: Some(g.block_id.as_str()),
            test: Some(g.key.test_id.as_str()),
            attempt: Some(g.key.attempt_id.as_str()),
            occupancy: Some(g.occupancy_id.as_str()),
        }
    }
}

impl<'a> From<&'a Binding> for Target<'a> {
    fn from(b: &'a Binding) -> Self {
        Self {
            batch: b.batch.as_str(),
            snapshot: Some(b.snapshot.as_str()),
            host: Some(b.host.as_str()),
            block: Some(b.block.as_str()),
            ..Self::default()
        }
    }
}

#[derive(Default)]
pub(crate) struct Detail<'a> {
    pub bytes: Option<u64>,
    pub buffer: Option<u64>,
    pub priority: Option<i64>,
    pub focus: Option<u64>,
    pub plan: Option<u64>,
    pub correlation: Option<&'a str>,
}

pub(crate) struct Span {
    epoch: u64,
    start: u64,
}

impl Span {
    pub(crate) fn start_nanos(&self) -> u64 {
        self.start
    }

    pub(crate) fn observed(&self, store: &Store) -> bool {
        self.epoch % 2 == 1 || *store.profile.epoch.read().unwrap() != self.epoch
    }

    pub(crate) fn record(
        &self,
        store: &Store,
        target: Target<'_>,
        phase: &'static str,
        detail: Detail<'_>,
    ) {
        if self.observed(store) {
            self.record_until(store, target, phase, detail, store.clock.now());
        }
    }

    pub(crate) fn mark(
        &self,
        store: &Store,
        target: Target<'_>,
        phase: &'static str,
        detail: Detail<'_>,
    ) {
        if self.epoch % 2 == 1 {
            self.record_until(store, target, phase, detail, store.clock.at(self.start));
        }
    }

    pub(crate) fn record_until(
        &self,
        store: &Store,
        target: Target<'_>,
        phase: &'static str,
        detail: Detail<'_>,
        end: Stamp,
    ) {
        use rusqlite::types::Value;
        if !self.observed(store) || end.domain != store.clock.domain() || end.nanos < self.start {
            return;
        }
        // Only these typed fields may reach the trace. Arbitrary command text and
        // test output are never part of a trace row.
        let values = [
            Value::from(target.batch.to_owned()),
            string(target.snapshot),
            string(target.host),
            string(target.worker),
            string(target.block),
            string(target.test),
            string(target.attempt),
            string(target.occupancy),
            Value::from(phase.to_owned()),
            Value::from(end.domain),
            Value::from(self.start as i64),
            Value::from(end.nanos as i64),
            number(detail.bytes),
            number(detail.buffer),
            Value::from(detail.priority),
            number(detail.focus),
            number(detail.plan),
            string(detail.correlation),
        ];
        store.background(move |db| {
            db.prepare_cached(windows::INSERT_SLICES)?
                .execute(rusqlite::params_from_iter(values))?;
            Ok(())
        });
    }
}
fn number(n: Option<u64>) -> rusqlite::types::Value {
    n.and_then(|n| i64::try_from(n).ok()).into()
}
fn string(s: Option<&str>) -> rusqlite::types::Value {
    s.map(String::from).into()
}

impl Store {
    pub(crate) fn buffer_trace(
        &self,
        binding: &Binding,
        token: &str,
        samples: Vec<crate::runner::BufferSample>,
    ) -> Result<()> {
        if samples.is_empty() {
            return Ok(());
        }
        let binding = binding.clone();
        let token = token.to_owned();
        self.write(move |db|{
            let tx=db.transaction()?;
            for sample in samples {
                let part=sample.part;
                let p=part.interval;
                p.validate()?;
                if !matches!(p.phase.as_str(),"prefetch_receive"|"prefetch_resident"|"prefetch_handoff"|"prefetch_discarded")
                    || !p.start.domain.starts_with("linux-monotonic/") {return Err(Error::Invalid("invalid prefetch trace sample".into()));}
                tx.prepare_cached("INSERT OR IGNORE INTO profile_events(run,batch,snapshot,host,block,phase,domain,started,ended,payload_bytes,buffer_bytes,focus_generation,plan_generation,correlation,partial_start,partial_end)
                   SELECT ?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16 FROM profiling WHERE ?1 BETWEEN 1 AND run")?
                    .execute(rusqlite::params![part.run,binding.batch.as_str(),binding.snapshot.as_str(),binding.host.as_str(),binding.block.as_str(),
                        p.phase,p.start.domain,p.start.nanos,p.end.nanos,sample.payload_bytes,sample.buffer_bytes,binding.focus_generation,binding.plan_generation,token,part.partial_start,part.partial_end])?;
            }
            tx.commit()?;Ok(())
        })
    }

    pub(crate) fn span(&self) -> Span {
        let epoch = self.profile.epoch.read().unwrap();
        Span {
            epoch: *epoch,
            start: crate::clock::monotonic_nanos(),
        }
    }

    pub(crate) fn durable_ack(&self, grant: &Start, stamp: Stamp) {
        // Called by the SQLite writer after commit, ordered with policy switches.
        let epoch = *self.profile.epoch.read().unwrap();
        if epoch % 2 == 1 {
            Span {
                epoch,
                start: stamp.nanos,
            }
            .record_until(
                self,
                grant.into(),
                "result_durable_ack",
                Detail::default(),
                stamp,
            );
        }
    }

    pub(crate) fn profiling_setting(
        &self,
        key: Option<&str>,
        value: Option<&str>,
    ) -> Result<BTreeMap<String, u64>> {
        if let Some(value) = value {
            if key != Some("profiling_enabled") {
                return Err(Error::Invalid(
                    "profiling_run_id is assigned when recording starts".into(),
                ));
            }
            let enabled = match value {
                "1" | "true" => true,
                "0" | "false" => false,
                _ => return Err(Error::Invalid("invalid value for profiling_enabled".into())),
            };
            let state = self.profile.clone();
            let clock = self.clock.clone();
            self.write(move |db| {
                let mut epoch = state.epoch.write().unwrap();
                if (*epoch % 2 == 1) != enabled {
                    let next = *epoch + 1;
                    let stamp = clock.now();
                    let tx = db.transaction()?;
                    windows::transition(&tx, next.div_ceil(2), enabled, &stamp)?;
                    tx.execute(
                        "UPDATE profiling SET enabled=?, run=? WHERE id=1",
                        rusqlite::params![enabled, next.div_ceil(2)],
                    )?;
                    tx.commit()?;
                    *epoch = next;
                }
                Ok(())
            })?;
        }
        let (enabled, run): (u64, u64) =
            self.read()?
                .query_row("SELECT enabled,run FROM profiling WHERE id=1", [], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })?;
        let mut values = BTreeMap::from([
            ("profiling_enabled".to_owned(), enabled),
            ("profiling_run_id".to_owned(), run),
        ]);
        if let Some(key) = key {
            values.retain(|k, _| k == key);
        }
        Ok(values)
    }
}
/// Sample priority and both generations in the same writer transaction as the decision.
pub(crate) fn decision(
    db: &Connection,
    batch: &str,
    attempt: Option<&str>,
    phase: &'static str,
) -> Result<()> {
    let run: u64 = db
        .prepare_cached("SELECT CASE WHEN enabled THEN run ELSE 0 END FROM profiling WHERE id=1")?
        .query_row([], |r| r.get(0))?;
    if run == 0 {
        return Ok(());
    }
    let stamp = Clock::linux()?.now();
    db.prepare_cached("INSERT INTO profile_events(run,batch,snapshot,host,worker,block,test,attempt,occupancy,phase,domain,started,ended,priority,focus_generation,plan_generation)
        SELECT ?1,b.batch_id,b.snapshot,json_extract(a.start,'$.host_id'),json_extract(a.start,'$.worker_id'),json_extract(a.start,'$.block_id'),a.test_id,
        a.attempt_id,json_extract(a.start,'$.occupancy_id'),?2,?3,?4,?4,b.priority,q.generation,p.plan_gen
        FROM batches b CROSS JOIN queue_focus q CROSS JOIN block_plan p LEFT JOIN attempts a ON a.attempt_id=?5 WHERE b.batch_id=?6")?
        .execute(rusqlite::params![run,phase,stamp.domain,stamp.nanos,attempt,batch])?;
    Ok(())
}

pub(crate) fn load(db: &Connection, clock: &Clock) -> Result<Recording> {
    db.execute_batch(SCHEMA)?;
    windows::install(db)?;
    let (active, run): (bool, u64) =
        db.query_row("SELECT enabled,run FROM profiling WHERE id=1", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?;
    if active {
        windows::transition(db, run, true, &clock.now())?;
    }
    let controller = db.query_row("SELECT controller FROM profile_owner WHERE id=1", [], |r| {
        r.get(0)
    })?;
    Ok(Recording {
        controller,
        epoch: RwLock::new(run * 2 - u64::from(active)),
    })
}
