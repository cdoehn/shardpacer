pub(crate) mod compact;
pub mod health;
pub(crate) mod maintenance;
pub mod ssh;
pub(crate) mod timing;
pub(crate) mod wal;
use crate::artifacts::Objects;
use crate::clock::{Clock, Stamp};
use crate::domain::*;
use crate::{Error, Result};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;

mod delivery;
pub(crate) use delivery::PendingReceipt;

enum Job {
    Ssh,
    Write(Box<dyn FnOnce(&mut Connection) + Send>),
    Ready(Box<delivery::Delivery>),
}
#[derive(Default)]
pub(crate) struct BatchChanges {
    pub(crate) generation: u64,
    pub(crate) closed: bool,
    // At most one group on the sole writer. Never reconstructed after a crash.
    pub(crate) observing: Vec<BatchId>,
}
#[derive(Clone)]
pub struct Store {
    pub(crate) scheduler: std::sync::Arc<std::sync::OnceLock<std::sync::Weak<crate::flow::Engine>>>,
    pub(crate) batch_changes: std::sync::Arc<(std::sync::Mutex<BatchChanges>, std::sync::Condvar)>,
    pub(crate) status_publisher: std::sync::Arc<std::sync::OnceLock<()>>,
    db: PathBuf,
    writer: mpsc::SyncSender<Job>,
    pub(crate) ssh: ssh::Recorder,
    metrics: std::sync::Arc<health::Metrics>,
    objects: Objects,
    pub(crate) clock: Clock,
    pub(crate) profile: std::sync::Arc<crate::profile::Recording>,
    ingress: std::sync::Arc<std::sync::atomic::AtomicI64>,
    pub(crate) receipt_latency: std::sync::Arc<crate::progress::Latency>,
    pub(crate) transfers: std::sync::Arc<crate::transfer::Transfers>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AttemptRecord {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cleaned: bool,
    pub start: Start,
    pub result: Option<Finish>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_delivery: Option<Finish>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_reason: Option<String>,
    pub ack: Option<Ack>,
    pub received: Stamp,
    pub ready: Stamp,
    pub grant_sent: Option<Stamp>,
    pub result_durable: Option<Stamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_durable_missing_reason: Option<String>,
}
/// Everything the runner needs to confirm an already durable delivery and its own occupancy.
pub(crate) struct RunnerReceipt {
    pub ack: Ack,
    pub host: HostId,
    pub occupancy: OccupancyId,
    pub has_optional: bool,
}
struct CheckedDelivery {
    finish: Finish,
    start: Start,
    previous: Option<Ack>,
    raw: String,
    binding: String,
    needs_bytes: bool,
}
const SCHEMA:&str="
CREATE TABLE IF NOT EXISTS test_proofs(test_id TEXT PRIMARY KEY,identity TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS attempts(
    attempt_id TEXT PRIMARY KEY,batch_id TEXT NOT NULL,test_id TEXT NOT NULL REFERENCES test_proofs,
    start TEXT NOT NULL,received TEXT NOT NULL,ready TEXT NOT NULL,grant_sent TEXT
);
CREATE INDEX IF NOT EXISTS attempt_batch ON attempts(batch_id,test_id);
CREATE TABLE IF NOT EXISTS results(
    attempt_id TEXT PRIMARY KEY REFERENCES attempts,delivery TEXT NOT NULL,binding TEXT NOT NULL,durable TEXT,
    observed_at_ms INTEGER
);
CREATE TABLE IF NOT EXISTS artifact_refs(
    attempt_id TEXT NOT NULL REFERENCES results,name TEXT NOT NULL,sha256 TEXT NOT NULL,length INTEGER NOT NULL,
    PRIMARY KEY(attempt_id,name)
);
CREATE TABLE IF NOT EXISTS timings(attempt_id TEXT PRIMARY KEY REFERENCES results,runtime TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS pending_deliveries(attempt_id TEXT PRIMARY KEY REFERENCES attempts,delivery TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS winners(batch_id TEXT NOT NULL,test_id TEXT NOT NULL,attempt_id TEXT NOT NULL REFERENCES results,PRIMARY KEY(batch_id,test_id));
CREATE INDEX IF NOT EXISTS winners_attempt ON winners(attempt_id);
";
pub(crate) fn json<T: Serialize>(v: &T) -> Result<String> {
    Ok(serde_json::to_string(v)?)
}
impl Store {
    pub fn open(root: &Path) -> Result<Self> {
        let db = root.join("shardpacer.sqlite3");
        let mut conn = Connection::open(&db)?;
        health::configure(&mut conn)?;
        // The three-slot delivery workload uses about 60 different statements.
        // Keep the hot statements resident on the single controller writer.
        conn.set_prepared_statement_cache_capacity(64);
        conn.execute_batch("PRAGMA foreign_keys=ON;")?;
        // The previous controller can still be finishing a SQLite commit when the
        // new process takes the service lock. Acquire the writer before reading schema.
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        tx.execute_batch(SCHEMA)?;
        compact::install(&tx, false)?;
        timing::install(&tx)?;
        let has_observation_time: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('results') WHERE name='observed_at_ms')",
            [],
            |row| row.get(0),
        )?;
        if !has_observation_time {
            tx.execute_batch("ALTER TABLE results ADD COLUMN observed_at_ms INTEGER")?;
        }
        tx.execute_batch(crate::optional::SCHEMA)?;
        tx.execute_batch(crate::progress::SCHEMA)?;
        let upgrade_ids:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='prepared_batches') AND NOT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='batch_identities')",[],|r|r.get(0))?;
        tx.execute_batch(crate::batch::SCHEMA)?;
        tx.execute_batch(crate::calibration::SCHEMA)?;
        tx.execute_batch(crate::monitor::SCHEMA)?;
        tx.execute_batch(crate::monitor::invocations::SCHEMA)?;
        tx.execute_batch(crate::failfast::SCHEMA)?;
        tx.execute_batch(crate::flow::SCHEMA)?;
        if upgrade_ids {
            crate::batch::upgrade_identities(&tx, &root.join("snapshots"))?;
        }
        tx.execute_batch(crate::flow::copies::SCHEMA)?;
        let upgrade_cutoffs: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='learning_stops')
             AND NOT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='learning_issued')",
            [],
            |row| row.get(0),
        )?;
        tx.execute_batch(crate::learning::SCHEMA)?;
        crate::learning::identity::upgrade(&tx)?;
        tx.execute_batch(crate::clean::SCHEMA)?;
        tx.execute_batch(crate::flow::planning::SCHEMA)?;
        if upgrade_cutoffs {
            // Previous servers persisted this proof immediately before sending a stop.
            tx.execute("INSERT INTO learning_issued SELECT attempt FROM learning_stops WHERE reason='durable_batch_result'", [])?;
        }
        tx.execute_batch(crate::runner::transport::SCHEMA)?;
        let rejections = ssh::Ledger::load(&tx)?;
        let transfers = crate::transfer::Transfers::load(&tx)?;
        let clock = Clock::linux()?;
        let profile = crate::profile::load(&tx, &clock)?.into();
        let last_sequence = crate::batch::upgrade(&tx)?;
        tx.commit()?;
        let objects = Objects::open(root)?;
        let (writer, jobs) = mpsc::sync_channel::<Job>(4096);
        let metrics = std::sync::Arc::new(health::Metrics::default());
        let observer = metrics.clone();
        let ssh = ssh::Recorder::new(rejections.clone(), writer.clone());
        let mut idle = wal::Idle::watch(&mut conn, &db, &observer)?;
        thread::Builder::new()
            .name("sqlite-writer".into())
            .spawn(move || {
                health::activate(&observer);
                idle.poll(&conn, &observer);
                let mut deferred = None;
                let mut deadline = None;
                while let Some(job) = deferred
                    .take()
                    .or_else(|| rejections.next(&mut conn, &jobs, &mut deadline))
                {
                    if matches!(job, Job::Ssh) {
                        continue;
                    }
                    let now = observer.start();
                    match job {
                        Job::Ssh => unreachable!(),
                        Job::Write(write) => write(&mut conn),
                        Job::Ready(first) => {
                            deferred = delivery::drain(&mut conn, *first, &jobs);
                        }
                    }
                    observer.completed(now);
                    idle.poll(&conn, &observer);
                }
            })?;
        Ok(Self {
            status_publisher: Default::default(),
            batch_changes: Default::default(),
            scheduler: Default::default(),
            db,
            writer,
            ssh,
            metrics,
            objects,
            clock,
            profile,
            ingress: std::sync::Arc::new(std::sync::atomic::AtomicI64::new(last_sequence)),
            receipt_latency: Default::default(),
            transfers: std::sync::Arc::new(transfers),
        })
    }
    pub(crate) fn next_sequence(&self) -> i64 {
        self.ingress
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            + 1
    }
    pub(crate) fn flush_ssh(&self) -> Result<()> {
        let recorder = self.ssh.clone();
        self.write(move |db| recorder.finish(db))
    }
    pub fn database_stats(&self) -> health::DatabaseStats {
        self.metrics.snapshot(&self.db)
    }
    pub fn objects(&self) -> &Objects {
        &self.objects
    }
    pub(crate) fn read(&self) -> Result<Connection> {
        Ok(Connection::open_with_flags(
            &self.db,
            OpenFlags::SQLITE_OPEN_READ_ONLY,
        )?)
    }
    pub(crate) fn background(
        &self,
        op: impl FnOnce(&mut Connection) -> Result<()> + Send + 'static,
    ) {
        self.metrics.enqueue();
        if self
            .writer
            .send(Job::Write(Box::new(move |db| {
                if let Err(e) = op(db) {
                    eprintln!("optional profiling write: {e}");
                }
            })))
            .is_err()
        {
            eprintln!("optional profiling writer stopped");
        }
    }
    pub(crate) fn write<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Connection) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let (reply, rx) = mpsc::sync_channel(1);
        self.metrics.enqueue();
        self.writer
            .send(Job::Write(Box::new(move |db| {
                let _ = reply.send(f(db));
            })))
            .map_err(|_| Error::Closed)?;
        rx.recv().map_err(|_| Error::Closed)?
    }
    pub fn start(&self, start: Start, received: Stamp, ready: Stamp) -> Result<()> {
        self.record_grants(vec![start], received, ready, None, None)
    }
    pub(crate) fn record_grants(
        &self,
        grants: Vec<Start>,
        received: Stamp,
        ready: Stamp,
        job: Option<String>,
        unit: Option<i64>,
    ) -> Result<()> {
        let first = grants
            .first()
            .ok_or_else(|| Error::Invalid("empty start unit".into()))?;
        for start in &grants {
            if start.key.test_id != start.identity.id()?
                || start.environment.trim().is_empty()
                || start.key.batch_id != first.key.batch_id
                || start.host_id != first.host_id
                || start.worker_id != first.worker_id
                || start.occupancy_id != first.occupancy_id
                || (start.purpose == Purpose::Calibration)
                    != (first.purpose == Purpose::Calibration)
                || start.generation != first.generation
                || start.snapshot_id != first.snapshot_id
                || start.environment != first.environment
                || (unit.is_none() && start.block_id != first.block_id)
            {
                return Err(Error::Invalid(
                    "unverified identity or inconsistent session grant".into(),
                ));
            }
            let required: BTreeSet<_> = start.required.iter().collect();
            if required.len() != start.required.len() || required.iter().any(|name| name.is_empty())
            {
                return Err(Error::Invalid(
                    "empty or duplicate required artifact name".into(),
                ));
            }
        }
        let manifest = compact::Manifest::new(first)?;
        if grants
            .iter()
            .any(|g| g.identity.manifest != first.identity.manifest)
        {
            return Err(Error::Conflict("session snapshot differs".into()));
        }
        let clock = self.clock.clone();
        let scheduler = self.scheduler.get().and_then(std::sync::Weak::upgrade);
        self.write(move |db|{
            let tx=db.transaction()?;
            let first=&grants[0];
            if tx.query_row("SELECT EXISTS(SELECT 1 FROM clean_retired_batches WHERE id=?)",[first.key.batch_id.as_str()],|r|r.get::<_,bool>(0))? {
                return Err(Error::Conflict("batch belongs to a reset generation".into()));
            }
            let candidate = crate::calibration::grant_limit(&tx,first)?;
            if candidate.is_some() && (unit.is_none() || job.is_none()) {return Err(Error::Conflict("calibration requires a managed unit".into()));}
            if candidate.is_none() && unit.is_some() && let Some(engine)=&scheduler && engine.higher_copy(&tx,first,&clock.now())? {
                return Err(Error::Conflict("higher_priority_copy".into()));
            }
            if grants.iter().any(|g| g.purpose == Purpose::Copy) {
                if grants.len()!=1 || job.is_none() {
                    return Err(Error::Conflict("parallel copy requires a managed individual grant".into()));
                }
                crate::flow::copies::book(&tx,first,unit.ok_or_else(||Error::Conflict("missing bound copy unit".into()))?,&clock.now())?;
            }
            if let Some(unit)=unit {
                let (items, is_retry): (String, bool) = tx.query_row("SELECT u.items, t.unit_no IS NOT NULL FROM prepared_units u LEFT JOIN pytest_retries t USING(batch_id,unit_no) WHERE u.batch_id=? AND u.unit_no=? AND u.state='dispatching'",params![first.key.batch_id.as_str(),unit],|r|Ok((r.get(0)?,r.get(1)?)))?;
                if grants.iter().any(|grant| (grant.purpose == Purpose::Retry) != is_retry) {
                    return Err(Error::Conflict("unexpected purpose for execution unit".into()));
                }
                if is_retry {
                    let mut settled = tx.prepare_cached("SELECT EXISTS(SELECT 1 FROM winners WHERE batch_id=?1 AND test_id=?2) OR EXISTS(SELECT 1 FROM batch_omissions WHERE batch_id=?1 AND selector=?3)")?;
                    for grant in &grants {
                        if settled.query_row(params![grant.key.batch_id.as_str(),grant.key.test_id.as_str(),grant.selector],|r|r.get::<_,bool>(0))? {
                            return Err(Error::Conflict("replacement already settled".into()));
                        }
                    }
                }
                let expected:Vec<crate::pytest::Item>=serde_json::from_str(&items)?;
                if !expected.iter().map(|i|Some(i.nodeid.as_str())).eq(grants.iter().map(|g|g.selector.as_deref())) {
                    return Err(Error::Conflict("start differs from bound execution unit".into()));
                }
            }
            if let Some(job)=job {
                if candidate.is_none() { crate::learning::replacement::consume(&tx,first,unit)?; }
                tx.execute("INSERT INTO runner_bookings(attempt,host,slot,occupancy,job,active) VALUES(?,?,?,?,?,1)",params![first.key.attempt_id.as_str(),first.host_id.as_str(),first.worker_id.as_str(),first.occupancy_id.as_str(),job])?;
            }else if tx.query_row("SELECT EXISTS(SELECT 1 FROM runner_hosts WHERE host=?)",[first.host_id.as_str()],|r|r.get::<_,bool>(0))? {
                return Err(Error::Conflict("registered runner requires a managed start".into()));
            }
            let environment = if unit.is_some() {
                let program:String = tx.query_row("SELECT program FROM prepared_batches WHERE batch_id=?", [first.key.batch_id.as_str()], |r|r.get(0))?;
                Some(crate::learning::environment(&serde_json::from_str::<crate::flow::Program>(&program)?.fingerprint)?)
            } else {None};
            crate::batch::reserve(&tx,&grants,unit.is_some())?;
            let manifest=manifest.store(&tx)?;
            for start in &grants {
                Self::record_bound(&tx,start,&received,&ready,manifest)?;
                if let Some(unit)=unit{
                    crate::learning::bind(&tx,start,unit,environment.as_deref().expect("prepared batch"))?;
                    tx.execute("INSERT INTO runner_parts(attempt,leader,batch_id,unit_no) VALUES(?,?,?,?)",params![start.key.attempt_id.as_str(),first.key.attempt_id.as_str(),first.key.batch_id.as_str(),unit])?;
                }
            }
            tx.commit()?;Ok(())
        })
    }
    #[cfg(test)]
    pub(crate) fn record_attempt(
        tx: &Connection,
        start: &Start,
        received: &Stamp,
        ready: &Stamp,
    ) -> Result<()> {
        Self::record_bound(
            tx,
            start,
            received,
            ready,
            compact::Manifest::new(start)?.store(tx)?,
        )
    }
    fn record_bound(
        tx: &Connection,
        start: &Start,
        received: &Stamp,
        ready: &Stamp,
        manifest: i64,
    ) -> Result<()> {
        let id = start.key.test_id.as_str();
        let raw = compact::store(tx, start, manifest)?;
        let attempt = start.key.attempt_id.as_str();
        let insert = "INSERT INTO attempts(attempt_id,batch_id,test_id,start,received,ready)
                          VALUES(?,?,?,?,?,?) ON CONFLICT DO NOTHING";
        let changed = tx.prepare_cached(insert)?.execute(params![
            attempt,
            start.key.batch_id.as_str(),
            id,
            raw,
            json(received)?,
            json(ready)?
        ])?;
        if changed == 0 {
            let prior: String = tx
                .prepare_cached("SELECT start FROM attempts WHERE attempt_id=?")?
                .query_row([attempt], |r| r.get(0))?;
            if prior != raw {
                return Err(Error::Conflict("start differs from original grant".into()));
            }
        }
        Ok(())
    }
    pub fn sent(&self, id: AttemptId, time: Stamp) -> Result<()> {
        self.sent_group(vec![id], time)
    }
    /// One accepted transmission has one send instant, also on reconciliation.
    pub(crate) fn sent_group(&self, ids: Vec<AttemptId>, time: Stamp) -> Result<()> {
        self.write(move |db| {
            let tx = db.transaction()?;
            {
                let stamp = json(&time)?;
                let mut update = tx.prepare_cached(
                    "UPDATE attempts SET grant_sent=? WHERE attempt_id=? AND grant_sent IS NULL",
                )?;
                for id in ids {
                    update.execute(params![stamp, id.as_str()])?;
                }
            }
            tx.commit()?;
            Ok(())
        })
    }
    pub fn attempt(&self, id: &AttemptId) -> Result<AttemptRecord> {
        self.attempt_view(id, true)
    }
    fn attempt_view(&self, id: &AttemptId, full: bool) -> Result<AttemptRecord> {
        let conn = self.read()?;
        let select =
            "SELECT a.original, a.received, a.ready, a.grant_sent, r.delivery, r.binding, r.durable, p.delivery, EXISTS(SELECT 1 FROM cleaned_attempts z WHERE z.attempt=a.attempt_id)
             FROM full_attempts a LEFT JOIN results r USING(attempt_id)
             LEFT JOIN pending_deliveries p USING(attempt_id) WHERE a.attempt_id=?";
        let sql;
        let select = if full {
            select
        } else {
            sql = select
                .replace("a.original", "a.start")
                .replace("full_attempts", "attempts");
            &sql
        };
        let row = conn
            .query_row(select, [id.as_str()], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, Option<String>>(6)?,
                    row.get::<_, Option<String>>(7)?,
                    row.get::<_, bool>(8)?,
                ))
            })
            .optional()?
            .ok_or_else(|| Error::Missing("attempt".into()))?;
        let (start, received, ready, sent, delivery, binding, durable, pending, cleaned) = row;
        let mut start: Start = serde_json::from_str(&start)?;
        if !full && start.identity.adapter == crate::adapter::Kind::Go.id() {
            // The compact row intentionally omits parameters. A Go receipt
            // also binds the package directory. Read only those parameters,
            // without expanding the manifest or duplicating it per attempt.
            let parameters: String = conn
                .prepare_cached(
                    "SELECT json_extract(identity,'$.parameters') FROM test_proofs WHERE test_id=?",
                )?
                .query_row([start.key.test_id.as_str()], |r| r.get(0))?;
            start.identity.parameters = serde_json::from_str(&parameters)?;
        }
        let ack = binding.map(|binding_sha256| Ack {
            key: start.key.clone(),
            binding_sha256,
        });
        let pending_reason = if pending.is_some() {
            Some("required_artifacts".into())
        } else if delivery.is_none()
            && conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM fixture_waits WHERE attempt_id=?)",
                [id.as_str()],
                |r| r.get::<_, bool>(0),
            )?
        {
            Some("shared_fixture_teardown".into())
        } else {
            None
        };
        Ok(AttemptRecord {
            cleaned,
            pending_reason,
            start,
            ack,
            received: serde_json::from_str(&received)?,
            ready: serde_json::from_str(&ready)?,
            grant_sent: sent.as_deref().map(serde_json::from_str).transpose()?,
            result: if cleaned {
                None
            } else {
                delivery.as_deref().map(serde_json::from_str).transpose()?
            },
            pending_delivery: pending.as_deref().map(serde_json::from_str).transpose()?,
            result_durable_missing_reason: (delivery.is_some() && durable.is_none())
                .then(|| "commit_timestamp_unobserved".to_owned()),
            result_durable: durable.as_deref().map(serde_json::from_str).transpose()?,
        })
    }
    pub fn finish(&self, finish: Finish) -> Result<Ack> {
        self.finish_after(finish, |_, _, _| Ok(()))
    }

    pub(crate) fn finish_after<P>(
        &self,
        finish: Finish,
        prepare: impl FnOnce(&Finish, &Start, bool) -> Result<P>,
    ) -> Result<Ack> {
        let checked = self.check_delivery(finish)?;
        let _permit = prepare(&checked.finish, &checked.start, checked.previous.is_some())?;
        Ok(self.submit_delivery(checked)?.wait(self)?.ack)
    }

    /// Missing bytes take their own transfer path. Only complete deliveries enter the writer.
    pub(crate) fn announce_member(&self, finish: Finish) -> Result<Option<PendingReceipt>> {
        let checked = self.check_delivery(finish)?;
        if checked.needs_bytes {
            return Ok(None);
        }
        self.submit_delivery(checked).map(Some)
    }

    fn check_delivery(&self, finish: Finish) -> Result<CheckedDelivery> {
        let record = self.attempt_view(&finish.key.attempt_id, false)?;
        let raw = json(&finish)?;
        let binding = digest(raw.as_bytes());
        if let Some(ack) = &record.ack
            && ack.binding_sha256 != binding
        {
            return Err(Error::Conflict(
                "different content for completed attempt".into(),
            ));
        }
        let start = record.start;
        finish.validate_for(&start)?;
        let needs_bytes = !record.cleaned
            && finish
                .artifacts
                .values()
                .any(|object| self.objects.require(object).is_err());
        if record.ack.is_none() && record.pending_delivery.as_ref() != Some(&finish) && needs_bytes
        {
            let attempt = finish.key.attempt_id.clone();
            let pending = raw.clone();
            self.write(move |db| {
                db.execute(
                    "INSERT INTO pending_deliveries(attempt_id,delivery)
                     SELECT ?1,?2 WHERE NOT EXISTS (SELECT 1 FROM results WHERE attempt_id=?1)
                     ON CONFLICT(attempt_id) DO UPDATE SET delivery=excluded.delivery",
                    params![attempt.as_str(), pending],
                )?;
                Ok(())
            })?;
        }
        Ok(CheckedDelivery {
            finish,
            start,
            previous: record.ack,
            raw,
            binding,
            needs_bytes,
        })
    }
}

pub mod artifacts;
#[cfg(test)]
pub(crate) mod crash_test;
pub mod history;
pub(crate) mod optional;
