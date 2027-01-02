//! Admission and execution share the runner limit. Work is reconsidered on events.
mod calibration;
pub(crate) mod copies;
pub(crate) mod frontier;
mod learning;
mod optimization;
pub(crate) mod planning;
pub(crate) mod prediction;
mod profiles;
mod results;
pub(crate) mod retry;
mod script;
use crate::adapter::{Collected, Item};
use crate::batch::{Submission, Upload};
use crate::clock::{Clock, Stamp};
use crate::domain::*;
use crate::runner::{
    AgentReply, Job,
    transport::{Confirmations, Runners},
};
use crate::snapshot::{self, Snapshot};
use crate::store::Store;
use crate::{Error, Result, protocol::Reply};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::time::{Duration, Instant};
pub(crate) const SCHEMA:&str="
CREATE TABLE IF NOT EXISTS prepared_batches(batch_id TEXT PRIMARY KEY,program TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS prepared_units(batch_id TEXT,unit_no INTEGER,items TEXT NOT NULL,state TEXT NOT NULL DEFAULT 'ready',reason TEXT,PRIMARY KEY(batch_id,unit_no));
CREATE TABLE IF NOT EXISTS runner_parts(attempt TEXT PRIMARY KEY,leader TEXT NOT NULL,batch_id TEXT NOT NULL,unit_no INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS runner_parts_leader ON runner_parts(leader);
CREATE INDEX IF NOT EXISTS unit_attempts ON runner_parts(batch_id,unit_no);
CREATE INDEX IF NOT EXISTS next_unit ON prepared_units(batch_id,state,unit_no);
CREATE INDEX IF NOT EXISTS resume_units ON prepared_units(batch_id,unit_no) WHERE state='resume';
CREATE TABLE IF NOT EXISTS pytest_retries(batch_id TEXT NOT NULL,unit_no INTEGER NOT NULL,
    previous_leader TEXT NOT NULL UNIQUE,depth INTEGER NOT NULL,available_ms INTEGER NOT NULL,PRIMARY KEY(batch_id,unit_no));
CREATE TABLE IF NOT EXISTS batch_infrastructure_failures(batch_id TEXT PRIMARY KEY,attempt_id TEXT NOT NULL REFERENCES results(attempt_id),retry_block TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS collection_queue(sequence INTEGER PRIMARY KEY, priority INTEGER);
CREATE INDEX IF NOT EXISTS collection_order ON collection_queue(priority DESC, sequence);
CREATE TABLE IF NOT EXISTS collection_slots(id TEXT PRIMARY KEY,host TEXT NOT NULL,slot TEXT NOT NULL,UNIQUE(host,slot));";
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Inquiry {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub git_revision: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub git_commit_object: bool,
    #[serde(default, skip_serializing_if = "crate::adapter::Kind::is_pytest")]
    pub adapter: crate::adapter::Kind,
    pub repo: PathBuf,
    pub revision: String,
    pub environment: String,
    pub selection: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<crate::adapter::script::Submission>,
    pub priority: Option<i64>,
    pub groups: Vec<Vec<String>>,
    pub single_session: bool,
    pub request_id: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "crate::pytest::RetryPolicy::is_default"
    )]
    pub pytest_retry: crate::pytest::RetryPolicy,
    #[serde(
        default,
        skip_serializing_if = "crate::pytest::ParallelPolicy::is_default"
    )]
    pub pytest_parallel: crate::pytest::ParallelPolicy,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Program {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_revision: Option<Box<str>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gradle_selection: Option<Box<crate::adapter::android::FullSelection>>,
    pub snapshot: SnapshotId,
    pub python: PathBuf,
    pub fingerprint: crate::adapter::Environment,
    pub occurrence: Box<str>,
}
pub struct Prepared {
    pub(crate) discovery: Option<crate::monitor::InvocationTiming>,
    pub(crate) calibration: Option<crate::calibration::Binding>,
    pub program: Program,
    pub units: Vec<Vec<Item>>,
    pub(crate) identities: Vec<(String, crate::domain::TestId)>,
    pub optional_sessions: BTreeSet<usize>,
}
struct Waiting {
    rerun: Option<Box<crate::batch::Rerun>>,
    query: Inquiry,
    submitted: Stamp,
    reply: mpsc::SyncSender<Result<Reply>>,
}
mod availability;

#[derive(Default)]
struct Queue {
    checks: profiles::Checks,
    availability: availability::Availability,
    epoch: u64,
    stopped: bool,
    waiting: BTreeMap<i64, Waiting>,
    busy: BTreeSet<(HostId, String)>,
    units: BTreeSet<(BatchId, i64)>,
    delays: BTreeMap<HostId, Instant>,
    retry_deadline: Option<Instant>,
    learning: learning::Watch,
    agenda: Option<planning::Agenda>,
    worker_classes: BTreeMap<HostId, BTreeMap<String, String>>,
    plan_version: u64,
    searched_version: Option<u64>,
    observing: BTreeMap<(BatchId, i64, AttemptId), Option<Instant>>,
}
struct VerifiedSource {
    snapshot: Arc<Snapshot>,
    distinct_bytes: u64,
    identity: crate::domain::IdentityManifest,
}
pub struct Engine {
    pub runners: Arc<Runners>,
    store: Store,
    root: PathBuf,
    sources: Mutex<VecDeque<Arc<VerifiedSource>>>,
    clock: Clock,
    learning_updates: std::sync::atomic::AtomicBool,
    budget_ms: std::sync::atomic::AtomicU64,
    searching: std::sync::atomic::AtomicBool,
    script_probes: Mutex<script::Probes>,
    queue: Mutex<Queue>,
    wake: Condvar,
}
#[derive(Default)]
struct RunItems {
    ready: Option<Stamp>,
    items: Vec<Item>,
    estimates: Option<BTreeMap<String, u64>>,
}
enum Task {
    PrepareCalibration(crate::calibration::Candidate),
    RecoverCalibration(crate::calibration::Candidate),
    DrainCalibration,
    Check(Box<profiles::Check>),
    Discover(i64, Waiting, Option<String>),
    Run {
        batch: BatchId,
        unit: i64,
        data: RunItems,
        program: Program,
        saved: Option<Vec<Start>>,
        purpose: Purpose,
    },
}
type Slot = (HostId, String);
impl Engine {
    pub fn new(
        state: &Path,
        store: Store,
        runners: Arc<Runners>,
        clock: Clock,
    ) -> Result<Arc<Self>> {
        let root = state.join("snapshots");
        std::fs::create_dir_all(&root)?;
        store.write(|db| {
            let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            tx.execute_batch(SCHEMA)?;
            tx.execute_batch("DELETE FROM collection_slots; DELETE FROM collection_queue;
                UPDATE calibration_candidates SET state='interrupted',reason='controller restarted during collection' WHERE state='preparing' AND batch_id IS NULL;
                UPDATE prepared_units SET state=CASE WHEN EXISTS(SELECT 1 FROM runner_parts p WHERE p.batch_id=prepared_units.batch_id AND p.unit_no=prepared_units.unit_no) THEN 'resume' ELSE 'ready' END WHERE state='dispatching';
                UPDATE prepared_units SET state='resume' WHERE state='blocked' AND EXISTS(SELECT 1 FROM runner_parts p JOIN runner_bookings b ON b.attempt=p.leader WHERE p.batch_id=prepared_units.batch_id AND p.unit_no=prepared_units.unit_no AND b.active);")?;
            tx.execute_batch("DELETE FROM learning_claims WHERE NOT EXISTS(
                SELECT 1 FROM runner_parts p JOIN runner_bookings b ON b.attempt=p.leader JOIN attempts a ON a.attempt_id=p.attempt
                WHERE p.batch_id=learning_claims.batch AND p.unit_no=learning_claims.unit AND a.test_id=learning_claims.test
                AND b.active AND NOT EXISTS(SELECT 1 FROM results r WHERE r.attempt_id=p.attempt))")?;
            tx.execute_batch("INSERT OR IGNORE INTO learning_active SELECT c.attempt FROM runner_bookings k
                JOIN runner_parts p ON p.leader=k.attempt JOIN learning_context c ON c.attempt=p.attempt
                WHERE k.active AND c.started IS NOT NULL AND NOT EXISTS(SELECT 1 FROM results r WHERE r.attempt_id=c.attempt)")?;
            planning::bundle::restore_unstarted(&tx,None)?;
            copies::discard_drafts(&tx,None)?;
            retry::restore(&tx)?;
            Ok(tx.commit()?)
        })?;
        let budget = store.optimizer_budget(None)?;
        let engine = Arc::new(Self {
            budget_ms: std::sync::atomic::AtomicU64::new(budget),
            searching: Default::default(),
            runners,
            store,
            root,
            sources: Mutex::default(),
            clock,
            learning_updates: std::sync::atomic::AtomicBool::new(true),
            script_probes: Default::default(),
            queue: Mutex::new(Queue {
                learning: learning::Watch::restored(),
                ..Default::default()
            }),
            wake: Condvar::new(),
        });
        engine
            .store
            .scheduler
            .set(Arc::downgrade(&engine))
            .map_err(|_| Error::Conflict("scheduler already registered".into()))?;
        Ok(engine)
    }
    pub(crate) fn invalidate_cleaned_sources(&self) {
        self.sources.lock().unwrap().clear();
    }
    fn cached_source(&self, id: &SnapshotId) -> Option<Arc<VerifiedSource>> {
        let mut recent = self.sources.lock().unwrap();
        let pos = recent.iter().position(|v| &v.snapshot.id == id)?;
        let hit = recent.remove(pos)?;
        recent.push_front(Arc::clone(&hit));
        Some(hit)
    }
    fn remember_source(&self, snapshot: Snapshot) -> Result<Arc<VerifiedSource>> {
        if let Some(hit) = self.cached_source(&snapshot.id) {
            return Ok(hit);
        }
        let source = Arc::new(VerifiedSource {
            distinct_bytes: snapshot.distinct_source_bytes()?,
            identity: snapshot.identity_manifest(),
            snapshot: Arc::new(snapshot),
        });
        let mut recent = self.sources.lock().unwrap();
        recent.retain(|v| v.snapshot.id != source.snapshot.id);
        recent.push_front(Arc::clone(&source));
        // Bound only resident metadata. Other verified revisions remain available on disk.
        recent.truncate(64);
        Ok(source)
    }
    fn verified_source(&self, id: &SnapshotId) -> Result<Arc<VerifiedSource>> {
        if let Some(hit) = self.cached_source(id) {
            return Ok(hit);
        }
        self.remember_source(Snapshot::load(&self.root, id)?)
    }
    pub fn notify(&self) {
        let mut q = self.queue.lock().unwrap();
        q.epoch = q.epoch.wrapping_add(1);
        self.wake.notify_all()
    }
    pub fn stop(&self) {
        let mut q = self.queue.lock().unwrap();
        q.stopped = true;
        self.store.stop_waiters();
        q.waiting.clear();
        self.wake.notify_all()
    }
    pub(crate) fn rerun_failed(
        &self,
        batch_id: BatchId,
        repo: PathBuf,
        request_id: Option<String>,
        received: Stamp,
    ) -> Result<Reply> {
        let mut plan = self.store.rerun_plan(&batch_id)?;
        if plan.preview.blocked.is_none() {
            let s = &plan.submission;
            if snapshot::source(&repo)? != s.source {
                plan.preview.blocked = Some("The repository is not the original source.".into());
            } else if request_id.is_none() {
                // A preview never publishes objects to the controller cache.
                let scratch = tempfile::tempdir_in(&self.root)?;
                let current = snapshot::capture_build(
                    scratch.path(),
                    &repo,
                    &s.snapshot,
                    s.git_commit_object,
                )?;
                if current.id != plan.preview.snapshot {
                    plan.preview.blocked =
                        Some("The requested source snapshot has changed.".into());
                }
            }
        }
        let Some(key) = request_id else {
            return Ok(Reply::RerunPreview {
                preview: plan.preview,
            });
        };
        if key.trim().is_empty() {
            return Err(Error::Invalid("empty request ID".into()));
        }
        if let Some(reason) = plan.preview.blocked {
            return Err(Error::Conflict(reason));
        }
        let query = plan.inquiry(repo, key)?;
        self.inquire_from(query, received, Some(Box::new(plan)))
    }
    pub fn inquire(&self, query: Inquiry, received: Stamp) -> Result<Reply> {
        self.inquire_from(query, received, None)
    }
    fn inquire_from(
        &self,
        mut query: Inquiry,
        received: Stamp,
        rerun: Option<Box<crate::batch::Rerun>>,
    ) -> Result<Reply> {
        if query.git_commit_object && !query.git_revision {
            return Err(Error::Invalid(
                "--git-commit-object requires --git-revision".into(),
            ));
        }
        if query.git_revision && !profiles::required(query.adapter) {
            return Err(Error::Invalid(
                "--git-revision requires a Cargo, CTest, Flutter, Gradle JVM or Android JVM build"
                    .into(),
            ));
        }
        if query.single_session
            && !matches!(
                query.adapter,
                crate::adapter::Kind::Pytest
                    | crate::adapter::Kind::AndroidJvm
                    | crate::adapter::Kind::GradleJvm
            )
        {
            return Err(Error::Invalid(
                "--single-session requires pytest, a Gradle JVM or an Android JVM build".into(),
            ));
        }
        if !query.adapter.is_pytest()
            && (!query.groups.is_empty()
                || !query.pytest_parallel.is_default()
                || !query.pytest_retry.excluded.is_empty())
        {
            return Err(Error::Invalid(
                "Groups, copy and per-test retry settings require pytest".into(),
            ));
        }
        if query.adapter == crate::adapter::Kind::Script {
            let job = query
                .script
                .take()
                .filter(|_| query.priority.is_some() && query.selection.is_none())
                .ok_or_else(|| Error::Invalid("script requires batch submit --job-from".into()))?;
            crate::adapter::script::check_name(Path::new(&query.environment))?;
            query.selection = Some(vec![job.bind(self.store.objects())?]);
        } else if query.script.is_some() {
            return Err(Error::Invalid(
                "--job-from requires --adapter script".into(),
            ));
        }
        if query.priority.is_some() && query.request_id.is_some() {
            let mut original = header(&query);
            original.source = snapshot::source(&query.repo)?;
            if let Some(batch_id) = self.store.original_for(
                &original,
                &requested(&query),
                rerun.as_ref().map(|plan| &plan.preview.batch_id),
            )? {
                return Ok(Reply::Accepted { batch_id });
            }
        }
        if query.adapter == crate::adapter::Kind::Script {
            return self.admit_script(query, received);
        }
        let id = self.store.next_sequence();
        let (tx, rx) = mpsc::sync_channel(1);
        {
            let mut q = self.queue.lock().unwrap();
            if q.stopped {
                return Err(Error::Closed);
            }
            let priority = query.priority;
            self.store.write(move |db| {
                db.execute(
                    "INSERT INTO collection_queue VALUES(?,?)",
                    params![id, priority],
                )?;
                Ok(())
            })?;
            q.waiting.insert(
                id,
                Waiting {
                    rerun,
                    query,
                    submitted: received,
                    reply: tx,
                },
            );
            q.epoch = q.epoch.wrapping_add(1);
            self.wake.notify_all();
        }
        rx.recv().map_err(|_| Error::Closed)?
    }
    pub fn run(self: Arc<Self>) {
        let mut observed = None;
        loop {
            let mut q = self.queue.lock().unwrap();
            while !q.stopped && observed == Some(q.epoch) {
                let deadline = q
                    .delays
                    .values()
                    .copied()
                    .chain(q.retry_deadline)
                    .chain(q.learning.deadline)
                    .min();
                if let Some(at) = deadline {
                    let left = at.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        q.delays.retain(|_, t| *t > Instant::now());
                        break;
                    }
                    q = self.wake.wait_timeout(q, left).unwrap().0;
                } else {
                    q = self.wake.wait(q).unwrap();
                }
            }
            if q.stopped {
                return;
            }
            observed = Some(q.epoch);
            let decision = self.next(&mut q);
            if matches!(decision, Ok(None)) {
                self.improve(&mut q);
            }
            drop(q);
            match decision {
                Ok(Some((slot, mut task))) => {
                    if let Task::Run { data, .. } = &mut task {
                        data.ready.get_or_insert_with(|| self.clock.now());
                    }
                    let engine = self.clone();
                    std::thread::spawn(move || engine.work(slot, task));
                    observed = None;
                }
                Ok(None) => {
                    if let Err(e) = self.offer_previews() {
                        eprintln!("prefetch: {e}");
                    }
                }
                Err(e) => eprintln!("dispatch: {e}"),
            }
        }
    }
    fn offer_previews(&self) -> Result<()> {
        let limits = self.store.transfers.block_limits();
        let generation = self.store.focus()?.generation;
        self.runners
            .discard_stale_previews(generation, limits.plan_generation);
        if !limits.prefetch || limits.ram_bytes == 0 {
            return Ok(());
        }
        let db = self.store.read()?;
        let mut hosts=db.prepare("SELECT DISTINCT h.host FROM runner_hosts h JOIN runner_bookings b ON b.host=h.host AND b.active WHERE h.mode='ready' AND NOT EXISTS(SELECT 1 FROM calibrations s WHERE s.host=h.host AND s.active) ORDER BY h.host")?;
        let busy = hosts
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if busy.is_empty() {
            return Ok(());
        }
        let mut next=db.prepare("SELECT b.batch_id,u.unit_no,u.items,p.program,b.source,q.generation FROM queue_focus q
            JOIN batches b ON b.batch_id=q.batch_id JOIN prepared_batches p USING(batch_id) JOIN prepared_units u USING(batch_id)
            WHERE u.state='ready' ORDER BY u.unit_no LIMIT ?")?;
        let rows = next.query_map([busy.len()], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, u64>(5)?,
            ))
        })?;
        'offers: for (host, row) in busy.into_iter().zip(rows) {
            let (id, unit, raw, program, repo, generation) = row?;
            let mut units = self
                .queue
                .lock()
                .unwrap()
                .agenda
                .as_ref()
                .map(|agenda| agenda.preview_units(&id, unit, &host, limits))
                .unwrap_or_default();
            if units.is_empty() {
                units.push(unit);
            }
            let head = units[0];
            let mut items = Vec::new();
            for next in units {
                if next == unit {
                    items.extend(serde_json::from_str::<Vec<Item>>(&raw)?);
                } else {
                    let Some(json) = db.prepare_cached("SELECT items FROM prepared_units WHERE batch_id=? AND unit_no=? AND state='ready'")?
                        .query_row(params![id, next], |r| r.get::<_, String>(0))
                        .optional()?
                    else {
                        continue 'offers;
                    };
                    items.extend(serde_json::from_str::<Vec<Item>>(&json)?);
                }
            }
            let program: Program = serde_json::from_str(&program)?;
            let (binding, names) = crate::runner::transport::preview_binding(
                &host.try_into()?,
                (&id.try_into()?, head),
                &program,
                &repo,
                generation,
                limits,
                &items,
            )?;
            let source = self.verified_source(&program.snapshot)?;
            self.runners.offer_preview(
                binding,
                names,
                Some(source.snapshot.clone()),
                self.root.clone(),
            );
        }
        Ok(())
    }
    fn next(self: &Arc<Self>, q: &mut Queue) -> Result<Option<(Slot, Task)>> {
        q.retry_deadline = None;
        let db = self.store.read()?;
        // A live booking keeps its slot across a controller restart. Reattach to the same
        // supervisor even when all physical slots are occupied.
        let mut resume=db.prepare("SELECT u.batch_id,u.unit_no,p.program,b.host,b.slot,b.attempt FROM prepared_units u JOIN prepared_batches p USING(batch_id) JOIN runner_parts m ON m.batch_id=u.batch_id AND m.unit_no=u.unit_no AND m.attempt=m.leader JOIN runner_bookings b ON b.attempt=m.leader WHERE u.state='resume' ORDER BY b.active DESC,b.rowid DESC")?;
        let rows = resume.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
            ))
        })?;
        for row in rows {
            let (id, unit, raw, host, worker, leader) = row?;
            let batch = BatchId::try_from(id.clone())?;
            let slot = (HostId::try_from(host)?, worker);
            if q.delays.contains_key(&slot.0)
                || q.busy.contains(&slot)
                || q.units.contains(&(batch.clone(), unit))
            {
                continue;
            }
            let saved = crate::storage::compact::session(
                &db,
                &leader,
                crate::storage::compact::Session::Controller,
            )?;
            let program = serde_json::from_str(&raw)?;
            self.store.write(move|db|{db.execute("UPDATE prepared_units SET state='dispatching' WHERE batch_id=? AND unit_no=? AND state='resume'",params![id,unit])?;Ok(())})?;
            q.busy.insert(slot.clone());
            q.units.insert((batch.clone(), unit));
            return Ok(Some((
                slot,
                Task::Run {
                    batch,
                    unit,
                    data: RunItems::default(),
                    program,
                    purpose: saved
                        .first()
                        .ok_or_else(|| Error::Conflict("missing stored grants".into()))?
                        .purpose,
                    saved: Some(saved),
                },
            )));
        }
        if let Some(task) = self.calibration_task(&db, q)? {
            return Ok(Some(task));
        }
        if let Some(task) = self.held_retry(&db, q)? {
            return Ok(Some(task));
        }
        let mut hosts = Runners::inventory(&db, None)?;
        let mut candidates = Vec::new();
        let mut available = planning::Available::new();
        for host in &hosts {
            let disk_wait = host.status == "disk_reserve";
            if (!disk_wait && host.status != "ready")
                || host.occupied >= host.slots
                || q.delays.contains_key(&host.host)
            {
                continue;
            }
            let mut used = db
                .prepare_cached(
                    "SELECT slot FROM runner_bookings WHERE host=? AND active=1
                UNION SELECT slot FROM collection_slots WHERE host=?1 UNION SELECT slot FROM learning_replacements WHERE host=?1",
                )?
                .query_map([host.host.as_str()], |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<BTreeSet<_>>>()?;
            used.extend(
                q.busy
                    .iter()
                    .filter(|(h, _)| h == &host.host)
                    .map(|(_, w)| w.clone()),
            );
            if used.len() >= host.slots as usize {
                continue;
            }
            // One free representative per configured performance class suffices.
            let configured = match q.worker_classes.entry(host.host.clone()) {
                std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::btree_map::Entry::Vacant(e) => {
                    let classes = db.prepare_cached("SELECT worker,class FROM learning_classes WHERE host=? AND worker<>'' ORDER BY worker")?
                        .query_map([host.host.as_str()], |r| Ok((r.get(0)?, r.get(1)?)))?
                        .collect::<rusqlite::Result<_>>()?;
                    e.insert(classes)
                }
            };
            let mut representatives = BTreeMap::new();
            if let Some(worker) = (1..=host.slots)
                .map(|i| format!("worker-{i}"))
                .find(|w| !used.contains(w) && !configured.contains_key(w))
            {
                representatives.insert(String::new(), worker);
            }
            for (worker, class) in configured.iter() {
                if worker
                    .strip_prefix("worker-")
                    .and_then(|i| i.parse::<u32>().ok())
                    .is_some_and(|i| i > 0 && i <= host.slots)
                    && !used.contains(worker)
                {
                    representatives
                        .entry(class.clone())
                        .or_insert_with(|| worker.clone());
                }
            }
            available.insert(host.host.clone(), used);
            for worker in representatives.into_values() {
                candidates.push(crate::learning::Candidate {
                    slot: (host.host.clone(), worker),
                    disk_wait,
                });
            }
        }
        if self.check_learning(&db, q, &candidates)? {
            return Ok(None);
        }
        candidates.sort_by_key(|s| s.disk_wait);
        let Some(mut slot) = candidates.first().map(|s| s.slot.clone()) else {
            // No free representative. The next return starts a new interval.
            q.availability.no_slot();
            return Ok(None);
        };
        let pending=db.prepare_cached("SELECT sequence,priority FROM collection_queue ORDER BY priority DESC,sequence LIMIT 1")?.query_row([],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,Option<i64>>(1)?))).optional()?;
        let next = match self.ready_batch(
            &db,
            q,
            pending.and_then(|(_, priority)| priority),
            &candidates,
        )? {
            Some(frontier::Work::Copy(slot, task)) => {
                q.availability = Default::default();
                q.busy.insert(slot.clone());
                if let Task::Run { batch, unit, .. } = task.as_ref() {
                    q.units.insert((batch.clone(), *unit));
                }
                return Ok(Some((slot, *task)));
            }
            Some(frontier::Work::AwaitProfile) => return Ok(None),
            Some(frontier::Work::Ready(ready)) => Some(ready),
            None => {
                q.availability = Default::default();
                None
            }
        };
        let task = if let Some(frontier::Ready {
            batch,
            first,
            generation,
            program,
        }) = next
        {
            let kind = program.fingerprint.adapter();
            let eligible = if profiles::required(kind) || (kind.is_pytest() && hosts.len() > 1) {
                match q.check_batch(&batch, &program, &candidates, &hosts) {
                    profiles::Choice::Check(target, check) => {
                        return Ok(q.profile_task(target, check));
                    }
                    profiles::Choice::Ready(eligible) => Some(eligible),
                    profiles::Choice::Wait => return Ok(None),
                    profiles::Choice::Rejected(reason) => {
                        self.mark_profile_reason(&db, batch.as_str(), first, &reason)?;
                        // A new registration invalidates the verdict and wakes
                        // the queue. Do not retry an incompatible toolchain in a loop.
                        return Ok(None);
                    }
                }
            } else {
                self.eligible_hosts(q, batch.as_str(), &program, &candidates)
            };
            if let Some(eligible) = eligible {
                if eligible.is_empty() {
                    self.mark_profile_reason(&db, batch.as_str(), first, script::MISSING)?;
                    return Ok(None);
                }
                hosts.retain(|h| eligible.contains(&h.host));
                candidates.retain(|s| eligible.contains(&s.slot.0));
                available.retain(|host, _| eligible.contains(host));
                slot = candidates[0].slot.clone();
            }
            hosts.retain(|h| !q.delays.contains_key(&h.host));
            let known = crate::clock::monotonic_nanos();
            q.availability
                .observe(&batch, generation, &candidates, known);
            let id = batch.as_str().to_owned();
            if q.agenda.as_ref().is_none_or(|a| {
                !a.current(
                    &batch,
                    generation,
                    &hosts,
                    first,
                    self.store.transfers.block_limits().plan_generation,
                )
            }) {
                let building = self.store.span();
                q.agenda = Some(planning::Agenda::load(
                    self, &db, &batch, generation, &program, &hosts, &available,
                )?);
                building.record(
                    &self.store,
                    crate::profile::Target {
                        batch: batch.as_str(),
                        ..Default::default()
                    },
                    "scheduler_plan_build",
                    Default::default(),
                );
                q.plan_version = q.plan_version.wrapping_add(1);
            } else if q.agenda.as_mut().unwrap().refresh(self, &program, &db)? {
                // Invalidate improvements sampled before the affected rows moved.
                q.plan_version = q.plan_version.wrapping_add(1);
            }
            let selection = self.store.span();
            let limits = self.store.transfers.block_limits().session();
            let Some(pick) =
                q.agenda
                    .as_mut()
                    .unwrap()
                    .pick(&available, self.clock.now().nanos, limits)
            else {
                return Ok(None);
            };
            selection.record(
                &self.store,
                crate::profile::Target {
                    batch: batch.as_str(),
                    ..Default::default()
                },
                "scheduler_queue_take",
                crate::profile::Detail {
                    plan: Some(q.plan_version),
                    ..Default::default()
                },
            );
            let unit = pick.unit;
            let env = crate::learning::environment(&program.fingerprint)?;
            let fallback = slot.clone();
            let choice = self.store.write(move |db| {
                let tx = db.transaction()?;
                let Some((items, retry)) = pick.reserve(&tx, &id)? else {
                    return Ok(None);
                };
                let chosen = if retry {
                    fallback
                } else {
                    let choice = match pick.known {
                        Some(choice) => choice,
                        None => crate::learning::choose(&tx, candidates, &pick.ids, &env)?,
                    };
                    choice.claim(&tx, &id, unit, &pick.ids, &env)?
                };
                tx.commit()?;
                Ok(Some((chosen, items, retry, pick.estimates)))
            })?;
            let Some((chosen, data, is_retry, estimates)) = choice else {
                q.agenda = None;
                q.epoch = q.epoch.wrapping_add(1);
                return Ok(None);
            };
            slot = chosen;
            let eligible = q.availability.take(&slot, known);
            q.plan_version = q.plan_version.wrapping_add(1);
            q.units.insert((batch.clone(), unit));
            Task::Run {
                batch,
                unit,
                data: RunItems {
                    ready: Some(self.clock.at(if is_retry { known } else { eligible })),
                    items: data,
                    estimates,
                },
                program,
                saved: None,
                purpose: if is_retry {
                    Purpose::Retry
                } else {
                    Purpose::Regular
                },
            }
        } else if let Some((id, _)) = pending {
            let mut reason = None;
            if let Some(choice) = q.check_inquiry(id, &candidates, &hosts) {
                match choice {
                    profiles::Choice::Check(target, check) => {
                        return Ok(q.profile_task(target, check));
                    }
                    profiles::Choice::Ready(eligible) => {
                        slot = candidates
                            .iter()
                            .find(|c| eligible.contains(&c.slot.0))
                            .ok_or(Error::Closed)?
                            .slot
                            .clone();
                    }
                    profiles::Choice::Wait => return Ok(None),
                    profiles::Choice::Rejected(message) => reason = Some(message),
                }
            }
            self.store.write(move |db| {
                db.execute("DELETE FROM collection_queue WHERE sequence=?", [id])?;
                Ok(())
            })?;
            Task::Discover(id, q.waiting.remove(&id).ok_or(Error::Closed)?, reason)
        } else {
            return Ok(None);
        };
        q.busy.insert(slot.clone());
        Ok(Some((slot, task)))
    }
    fn work(self: Arc<Self>, slot: Slot, task: Task) {
        let mut retry = false;
        let mut slot_return = match &task {
            Task::Run { batch, .. } => Some((batch.clone(), "scheduler_slot_returned")),
            _ => None,
        };
        match task {
            Task::DrainCalibration => match self.runners.remove(&slot.0) {
                Ok(host) => retry = host.status != "removed",
                Err(e) => {
                    retry = true;
                    eprintln!("calibration runner drain: {e}");
                }
            },
            Task::RecoverCalibration(candidate) => {
                if let Err(error) = self.recover_candidate(&candidate) {
                    retry = true;
                    eprintln!("calibration collection recovery: {error}");
                }
            }
            Task::PrepareCalibration(candidate) => {
                if let Err(e) = self.prepare_candidate(&candidate)
                    && let Err(record) = self.invalidate_candidate(candidate, e)
                {
                    eprintln!("calibration: {record}");
                }
            }
            Task::Check(check) => {
                let mut check = *check;
                let result = self.runners.check_tools(
                    &slot.0,
                    check.adapter,
                    std::mem::take(&mut check.environment),
                    check.expected.take(),
                );
                match result {
                    Ok(reason) => {
                        // A batch probe occupies the slot just like discovery, but
                        // it is not an attempt and must never count as a test.
                        slot_return = check
                            .batch()
                            .map(|id| (id.clone(), "scheduler_profile_slot_returned"));
                        self.queue.lock().unwrap().checks.finish(check, reason);
                    }
                    Err(e) => {
                        eprintln!("tool profile transport on {}: {e}", slot.0.as_str());
                        self.queue.lock().unwrap().checks.transport_failed(check);
                        retry = true;
                    }
                }
            }
            Task::Discover(id, w, reason) => {
                let response = self.discover(&slot, id, &w, reason);
                if matches!(&response, Err(Error::SshRetry(_)))
                    || matches!(&response, Err(Error::Conflict(reason))
                        if reason == "disk_reserve" || reason == "conflict: disk_reserve"
                            || reason.starts_with("calibration_reserved"))
                {
                    let mut q = self.queue.lock().unwrap();
                    if !q.stopped {
                        let priority = w.query.priority;
                        match self.store.write(move |db| {
                            db.execute(
                                "INSERT INTO collection_queue VALUES(?,?)",
                                params![id, priority],
                            )?;
                            Ok(())
                        }) {
                            Ok(()) => {
                                q.waiting.insert(id, w);
                                retry = true;
                            }
                            Err(e) => {
                                let _ = w.reply.send(Err(e));
                            }
                        }
                    }
                } else {
                    if let Ok(Reply::Accepted { batch_id }) = &response {
                        slot_return =
                            Some((batch_id.clone(), "scheduler_collection_slot_returned"));
                    }
                    let _ = w.reply.send(response);
                }
            }
            Task::Run {
                batch,
                unit,
                data,
                program,
                saved,
                purpose,
            } => {
                let result = match saved {
                    Some(grants) => self
                        .runners
                        .resume_unit(&grants, &self.clock)
                        .and_then(|()| {
                            self.after_grant(&grants, unit);
                            self.collect_results(
                                &grants,
                                crate::learning::needs_boundaries(
                                    &grants,
                                    program.fingerprint.maxfail(),
                                ),
                            )
                        }),
                    None => self.execute(&slot, &batch, unit, &data, &program, purpose),
                };
                let mut status = if result.is_ok() { "done" } else { "blocked" };
                let reason = result.err().map(|e| e.to_string());
                if let Some(reason) = reason.as_deref() {
                    // A change of focus is an immediate queue event. Backoff
                    // belongs only to a runner which actually needs to retry.
                    retry = [
                        "disk_reserve",
                        "ssh_retry_pending",
                        "runner_capacity_or_draining",
                        "unused_start_revoked",
                    ]
                    .iter()
                    .any(|key| reason.contains(key));
                    if retry
                        || [
                            script::MISSING,
                            "calibration_reserved",
                            "stale_generation",
                            "learning_context_changed",
                            "not_in_focus",
                            "higher_priority_collection",
                            "higher_priority_copy",
                            "slot_limit",
                            "runner_draining",
                        ]
                        .iter()
                        .any(|key| reason.contains(key))
                    {
                        status = "ready";
                    }
                }
                if purpose == Purpose::Calibration && reason.is_some() {
                    // Reconcile any outstanding booking below before releasing its slot.
                    status = "blocked";
                    retry = false;
                }
                if reason.is_some() && self.store.read().and_then(|db|Ok(db.query_row("SELECT EXISTS(SELECT 1 FROM runner_parts p JOIN runner_bookings b ON b.attempt=p.leader WHERE p.batch_id=? AND p.unit_no=? AND b.active=1)",params![batch.as_str(),unit],|r|r.get::<_,bool>(0))?)).unwrap_or(false){
                    status="resume";retry=true;
                }
                let b = batch.as_str().to_owned();
                if let Err(e) = self.store.write(move |db| {
                    let tx=db.transaction()?;
                    if status!="resume" {
                        tx.execute("DELETE FROM learning_claims WHERE batch=? AND unit=?",params![b,unit])?;
                    }
                    tx.execute(
                        "UPDATE prepared_units SET state=?,reason=? WHERE batch_id=? AND unit_no=? AND state='dispatching'",
                        params![status, reason, b, unit],
                    )?;
                    if status=="ready" && purpose==Purpose::Regular {
                        planning::bundle::restore_unstarted(&tx,Some((&b,unit)))?;
                    }
                    if purpose == Purpose::Copy && status != "resume" {
                        copies::discard_drafts(&tx,Some((&b,unit)))?;
                    }
                    tx.commit()?;
                    Ok(())
                }) {
                    eprintln!("unit state: {e}")
                };
                let mut q = self.queue.lock().unwrap();
                if status == "ready" {
                    q.agenda = None;
                }
                q.observing.retain(|(b, u, _), _| b != &batch || *u != unit);
                q.units.remove(&(batch, unit));
            }
        }
        let mut q = self.queue.lock().unwrap();
        q.busy.remove(&slot);
        let returned = self.store.span();
        if !retry {
            q.availability.released(&slot, returned.start_nanos());
        }
        if let Some((batch, phase)) = slot_return {
            returned.mark(
                &self.store,
                crate::profile::Target {
                    batch: batch.as_str(),
                    host: Some(slot.0.as_str()),
                    worker: Some(&slot.1),
                    ..Default::default()
                },
                phase,
                Default::default(),
            );
        }
        if let Some(agenda) = &mut q.agenda {
            agenda.released(&slot, self.clock.now().nanos);
        }
        q.plan_version = q.plan_version.wrapping_add(1);
        if retry {
            q.delays
                .insert(slot.0, Instant::now() + Duration::from_secs(1));
        }
        q.epoch = q.epoch.wrapping_add(1);
        self.wake.notify_all();
    }
    fn discover(
        &self,
        slot: &Slot,
        seq: i64,
        w: &Waiting,
        rejection: Option<String>,
    ) -> Result<Reply> {
        let q = &w.query;
        let id = format!("c-{seq}-{}", w.submitted.nanos);
        let mut b = header(q);
        b.source = snapshot::source(&q.repo)?;
        if q.priority.is_some()
            && let Some(id) = self.store.original_for(
                &b,
                &requested(q),
                w.rerun.as_ref().map(|plan| &plan.preview.batch_id),
            )?
        {
            return Ok(Reply::Accepted { batch_id: id });
        }
        let (key, host, worker) = (id.clone(), slot.0.as_str().to_owned(), slot.1.clone());
        self.store.write(move |db| {
            crate::calibration::ensure_free(db, &host)?;
            db.execute(
                "INSERT INTO collection_slots VALUES(?,?,?)",
                params![key, host, worker],
            )?;
            Ok(())
        })?;
        let result = (|| -> Result<Reply> {
            let captured =
                snapshot::capture_build(&self.root, &q.repo, &q.revision, q.git_commit_object)?;
            if let Some(plan) = &w.rerun
                && (captured.id != plan.preview.snapshot || b.source != plan.submission.source)
            {
                return Err(Error::Conflict("rerun source snapshot has changed".into()));
            }
            let source = self.remember_source(captured)?;
            let snapshot = &source.snapshot;
            let git_revision = if q.git_revision {
                Some(Box::<str>::from(snapshot.commit()?))
            } else {
                None
            };
            if let Some(diagnosis) = rejection {
                return Ok(Reply::CollectionFailed {
                    code: 2,
                    collection_id: id.clone(),
                    timing: Default::default(),
                    snapshot: snapshot.id.clone(),
                    origin: match q.adapter {
                        crate::adapter::Kind::AndroidJvm => "android",
                        crate::adapter::Kind::Pytest => "interpreter",
                        other => other.id().split('/').next().unwrap(),
                    }
                    .into(),
                    diagnosis,
                });
            }
            let reserved = self.runners.reserve_source(
                &slot.0,
                snapshot,
                &self.root,
                source.distinct_bytes,
                None,
            )?;
            let python = PathBuf::from(&q.environment);
            let job = Job {
                gradle_selection: None,
                git_revision: git_revision.clone(),
                adapter: q.adapter,
                checkout: reserved.path.clone(),
                python: python.clone(),
            };
            let collecting = self.store.span();
            let result = self.runners.collect(
                &slot.0,
                job,
                id.clone(),
                snapshot.id.clone(),
                q.selection.clone().unwrap_or_default(),
            )?;
            let collected = self.clock.now();
            drop(reserved);
            let mut col = match result {
                Collected::Failed(mut e) => {
                    if let Some(native) = &mut e.timing.native {
                        native.runner = Some(slot.0.as_str().to_owned());
                    }
                    return Ok(Reply::CollectionFailed {
                        code: 2,
                        collection_id: e.collection_id,
                        timing: e.timing,
                        snapshot: e.snapshot_id,
                        origin: e.origin,
                        diagnosis: e.diagnostic,
                    });
                }
                Collected::Ready(c) => c,
            };
            if col.environment.adapter() != q.adapter {
                return Err(Error::Conflict("runner returned another adapter".into()));
            }
            if let Some(native) = &mut col.timing.native {
                native.runner = Some(slot.0.as_str().to_owned());
            }
            let empty = col.empty_diagnosis();
            let Some(_) = q.priority else {
                return Ok(Reply::Listed {
                    diagnosis: empty.map(|(_, reason)| reason.to_owned()),
                    timing: col.timing,
                    selectors: col.items.into_iter().map(|i| i.nodeid).collect(),
                });
            };
            if let Some((origin, diagnosis)) = empty {
                return Ok(Reply::CollectionFailed {
                    code: 2,
                    collection_id: id.clone(),
                    timing: col.timing,
                    snapshot: snapshot.id.clone(),
                    origin: origin.into(),
                    diagnosis: diagnosis.into(),
                });
            }
            let discovery = Some(std::mem::take(&mut col.timing));
            let selection = col.bind(q.selection.as_deref(), &q.groups, q.single_session)?;
            let upload = Upload {
                sequence: seq,
                header: b,
                requested: requested(q),
                resolved: selection.selectors,
                received: w.submitted.clone(),
            };
            let program = Program {
                gradle_selection: selection.gradle_selection,
                git_revision,
                snapshot: snapshot.id.clone(),
                python,
                fingerprint: selection.environment,
                occurrence: id.as_str().into(),
            };
            let prefix = crate::domain::IdentityPrefix::new(
                &snapshot.manifest.source,
                &source.identity,
                program.fingerprint.adapter().id(),
            )?;
            let identities = selection
                .units
                .iter()
                .flatten()
                .map(|item| {
                    Ok((
                        item.nodeid.clone(),
                        prefix.id(
                            &item.logical_path,
                            &item.identity_parameters(&program.occurrence),
                        )?,
                    ))
                })
                .collect::<Result<Vec<_>>>()?;
            if let Some(plan) = &w.rerun {
                plan.verify(&program, &upload.resolved)?;
            }
            let batch = self.store.accept_origin(
                upload,
                snapshot.id.clone(),
                Some(Prepared {
                    discovery,
                    calibration: None,
                    identities,
                    program,
                    units: selection.units,
                    optional_sessions: Default::default(),
                }),
                w.rerun.as_ref().map(|plan| plan.preview.batch_id.clone()),
            )?;
            let admitted = self.store.span();
            {
                let mut queue = self.queue.lock().unwrap();
                queue.checks.admitted(seq, &slot.0, &batch);
                queue.availability.admitted(&batch, admitted.start_nanos());
            }
            admitted.mark(
                &self.store,
                crate::profile::Target {
                    batch: batch.as_str(),
                    ..Default::default()
                },
                "scheduler_work_admitted",
                Default::default(),
            );
            if collecting.observed(&self.store) {
                collecting.record_until(
                    &self.store,
                    crate::profile::Target {
                        batch: batch.as_str(),
                        snapshot: Some(snapshot.id.as_str()),
                        host: Some(slot.0.as_str()),
                        worker: Some(&slot.1),
                        ..Default::default()
                    },
                    "collect",
                    Default::default(),
                    collected,
                );
            }
            Ok(Reply::Accepted { batch_id: batch })
        })();
        self.store.write(move |db| {
            db.execute("DELETE FROM collection_slots WHERE id=?", [id])?;
            Ok(())
        })?;
        result
    }
    fn execute(
        self: &Arc<Self>,
        slot: &Slot,
        batch: &BatchId,
        unit: i64,
        selection: &RunItems,
        program: &Program,
        purpose: Purpose,
    ) -> Result<()> {
        let source = self.verified_source(&program.snapshot)?;
        let data = &selection.items;
        let db = self.store.read()?;
        let info = crate::batch::unit_context(&db, batch, data)?;
        let (binding, _) = crate::runner::transport::preview_binding(
            &slot.0,
            (batch, unit),
            program,
            &info.source,
            info.generation,
            self.store.transfers.block_limits(),
            data,
        )?;
        // Autocommit observes priority changes made during preview preparation.
        // Release the reader before SSH or any other blocking operation.
        let can_claim = info.can_claim_preview(&db)?;
        drop(db);
        let claimed = if can_claim {
            self.runners
                .claim_preview(&binding)
                .unwrap_or(None)
                .map(|token| (token, binding.selection_sha256.clone()))
        } else {
            None
        };
        let reserved = self.runners.reserve_source(
            &slot.0,
            &source.snapshot,
            &self.root,
            source.distinct_bytes,
            Some(crate::profile::Target {
                worker: Some(&slot.1),
                ..(&binding).into()
            }),
        )?;
        self.recheck_script(program, batch.as_str(), &slot.0)?;
        if purpose == Purpose::Copy {
            self.confirm_copy_origin(batch, unit)?;
        }
        let adapter = crate::adapter::execution::AssignedUnit {
            ready: selection.ready.clone().unwrap_or_else(|| self.clock.now()),
            items: data,
            estimates: selection.estimates.as_ref(),
            batch: info,
            program,
            unit,
            purpose,
            slot,
            clock: &self.clock,
            after_start: &|grants| self.after_grant(grants, unit),
            claimed,
            checkout: reserved.path.clone(),
            runners: &self.runners,
            manifest: &source.identity,
        };
        use crate::adapter::TestAdapter;
        let selectors = data
            .iter()
            .map(|item| item.nodeid.clone())
            .collect::<Vec<_>>();
        self.with_reports(selectors.len(), |report| {
            adapter.execute_on(&slot.0, &selectors, report)
        })
    }
    fn report(&self, finish: Finish) -> Result<()> {
        let start = self.store.attempt(&finish.key.attempt_id)?.start;
        self.deliver_report(&start, finish, &mut Confirmations::default())
    }
    fn deliver_report(
        &self,
        start: &Start,
        finish: Finish,
        confirmations: &mut Confirmations,
    ) -> Result<()> {
        self.runners.complete_member(
            start,
            AgentReply::Attempt {
                state: "finished".into(),
                result: Some(Box::new(finish)),
            },
            confirmations,
        )?;
        Ok(())
    }
    fn collect_results(&self, grants: &[Start], boundaries: bool) -> Result<()> {
        self.with_reports(grants.len(), |report| {
            crate::adapter::execution::collect_results(&self.runners, grants, boundaries, report)
        })
    }
}
fn header(q: &Inquiry) -> Submission {
    Submission {
        git_revision: q.git_revision,
        git_commit_object: q.git_commit_object,
        adapter: q.adapter,
        source: q.repo.to_string_lossy().to_string(),
        snapshot: q.revision.clone(),
        environment: q.environment.clone(),
        priority: q.priority.unwrap_or(0),
        request_id: q.request_id.clone(),
        groups: q.groups.clone(),
        single_session: q.single_session,
        pytest_retry: q.pytest_retry.clone(),
        pytest_parallel: q.pytest_parallel.clone(),
    }
}
fn requested(q: &Inquiry) -> Vec<String> {
    q.selection.clone().unwrap_or_else(|| vec!["--all".into()])
}
