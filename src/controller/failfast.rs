//! Pytest failure accounting and start permission are serialized on the controller's SQLite writer.
use crate::domain::{Ack, AttemptId, AttemptKey, BatchId, Start, digest};
use crate::runner::boundary::{Decision, Event, Notice};
use crate::{Error, Result, batch, store::Store};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
pub(crate) const BOUNDARY_START: &str = "SELECT a.start FROM runner_parts p JOIN attempts a ON a.attempt_id=p.attempt WHERE p.leader=? AND p.attempt=?";
pub const REASON: &str = "pytest_maxfail";
pub const SESSION_EXIT: &str = "pytest_exit";
pub const DEFERRED: &str = "scheduling_changed";
pub const SCHEMA:&str="
CREATE TABLE IF NOT EXISTS batch_failfast(batch_id TEXT PRIMARY KEY,maximum INTEGER NOT NULL,failed INTEGER NOT NULL DEFAULT 0,stopped INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS boundary_decisions(leader TEXT,number INTEGER,request TEXT NOT NULL,allow INTEGER NOT NULL,PRIMARY KEY(leader,number));
CREATE TABLE IF NOT EXISTS reported_failures(leader TEXT PRIMARY KEY,total INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS permitted_tests(attempt TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS batch_omissions(batch_id TEXT,selector TEXT,reason TEXT NOT NULL,PRIMARY KEY(batch_id,selector));
CREATE TABLE IF NOT EXISTS optional_sessions(batch_id TEXT,unit_no INTEGER,PRIMARY KEY(batch_id,unit_no));
CREATE TABLE IF NOT EXISTS deferred_boundaries(leader TEXT,number INTEGER,PRIMARY KEY(leader,number));
CREATE TABLE IF NOT EXISTS deferred_attempts(attempt TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS batch_pytest_exits(batch_id TEXT PRIMARY KEY,attempt TEXT NOT NULL,code INTEGER NOT NULL,reason TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS batch_terminal(batch_id TEXT PRIMARY KEY,exit_code INTEGER NOT NULL);";
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Omission {
    pub key: AttemptKey,
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_exit: Option<crate::pytest::SessionExit>,
}
impl Omission {
    pub fn binding(&self) -> Result<String> {
        Ok(digest(&serde_json::to_vec(self)?))
    }
}
pub fn stopped(db: &Connection, batch: &str) -> Result<bool> {
    Ok(db
        .prepare_cached(
            "SELECT EXISTS(SELECT 1 FROM batch_failfast WHERE batch_id=?1 AND stopped=1) OR EXISTS(SELECT 1 FROM batch_terminal WHERE batch_id=?1)",
        )?
        .query_row([batch], |r| r.get(0))?)
}
fn stop_pending(db: &Connection, id: &str) -> Result<()> {
    let count=db.execute("INSERT OR IGNORE INTO batch_omissions SELECT m.batch_id,m.selector,?2 FROM batch_members m WHERE m.batch_id=?1 AND NOT EXISTS(SELECT 1 FROM reservations r JOIN permitted_tests p ON p.attempt=r.attempt_id WHERE r.batch_id=m.batch_id AND r.selector=m.selector)",params![id,REASON])?;
    db.execute("UPDATE prepared_units SET state='not_run',reason=?2 WHERE batch_id=?1 AND (state='ready' OR (state='dispatching' AND NOT EXISTS(SELECT 1 FROM runner_parts p WHERE p.batch_id=?1 AND p.unit_no=prepared_units.unit_no)))",params![id,REASON])?;
    batch::complete_count(db, id, count)
}
fn yield_slot(db: &Connection, start: &Start, completed_ns: Option<u64>) -> Result<bool> {
    // The limit is a whole number of seconds. Divide once to preserve an
    // exact inclusive cut without multiplying a possibly large SQL integer.
    let seconds = completed_ns.unwrap_or_default() / 1_000_000_000;
    // A cut closes this session permanently, even if a changed target or
    // priority would now admit the withdrawn suffix on a fresh leader.
    let optional:Option<(bool,bool)>=db.prepare_cached("SELECT q.batch_id IS b.batch_id,(policy.target_seconds<=?2
        OR EXISTS(SELECT 1 FROM deferred_boundaries d WHERE d.leader=p.leader)
        OR EXISTS(SELECT 1 FROM collection_queue WHERE priority>b.priority)
        OR EXISTS(SELECT 1 FROM calibrations s JOIN runner_bookings k ON k.host=s.host WHERE k.attempt=p.leader AND s.active))
        FROM runner_parts p JOIN optional_sessions u USING(batch_id,unit_no) JOIN batches b ON b.batch_id=p.batch_id CROSS JOIN queue_focus q JOIN bundle_policy policy ON policy.id=1 WHERE p.attempt=?1")?
        .query_row(params![start.key.attempt_id.as_str(),seconds],|r|Ok((r.get(0)?,r.get(1)?))).optional()?;
    match optional {
        Some((_, true)) => Ok(true),
        Some((false, false)) => Ok(!crate::flow::frontier::reachable(
            db,
            start.key.batch_id.as_str(),
        )?),
        _ => Ok(false),
    }
}
fn account_failures(db: &Connection, leader: &AttemptId, start: &Start, total: u64) -> Result<()> {
    let began: bool = db
        .prepare_cached("SELECT EXISTS(SELECT 1 FROM permitted_tests WHERE attempt=?)")?
        .query_row([start.key.attempt_id.as_str()], |r| r.get(0))?;
    let previous: u64 = db
        .prepare_cached("SELECT coalesce((SELECT total FROM reported_failures WHERE leader=?),0)")?
        .query_row([leader.as_str()], |r| r.get(0))?;
    if !began || total < previous {
        return Err(Error::Conflict("invalid pytest failure count".into()));
    }
    db.execute("INSERT INTO reported_failures VALUES(?,?) ON CONFLICT(leader) DO UPDATE SET total=excluded.total",params![leader.as_str(),total])?;
    let id = start.key.batch_id.as_str();
    // In a race for the final logical outcome, even a genuine test failure
    // determines the batch only if its required delivery is the first durable one.
    if db
        .prepare_cached(
            "SELECT EXISTS(SELECT 1 FROM end_copy_orders c WHERE c.batch_id=? AND c.test_id=?
        AND c.attempt IS NOT NULL AND NOT c.revoked)",
        )?
        .query_row(params![id, start.key.test_id.as_str()], |r| {
            r.get::<_, bool>(0)
        })?
    {
        return Ok(());
    }
    db.execute(
        "UPDATE batch_failfast SET failed=failed+? WHERE batch_id=?",
        params![total - previous, id],
    )?;
    if db.execute("UPDATE batch_failfast SET stopped=1 WHERE batch_id=? AND maximum>0 AND failed>=maximum AND stopped=0 AND NOT EXISTS(SELECT 1 FROM batch_terminal WHERE batch_id=?1)",[id])?==1{
        stop_pending(db,id)?;
    }
    Ok(())
}
fn requeue_deferred(db: &Connection, start: &Start, selector: &str) -> Result<()> {
    let id = start.key.batch_id.as_str();
    let attempt = start.key.attempt_id.as_str();
    let items: Option<String> = db
        .prepare_cached(
            "SELECT u.items FROM runner_parts p JOIN prepared_units u USING(batch_id,unit_no)
         JOIN optional_sessions o USING(batch_id,unit_no) WHERE p.attempt=?
         AND EXISTS(SELECT 1 FROM deferred_boundaries d WHERE d.leader=p.leader)",
        )?
        .query_row([attempt], |r| r.get(0))
        .optional()?;
    let items = items
        .ok_or_else(|| Error::Conflict("missing scheduling decision for deferred item".into()))?;
    if db.execute(
        "INSERT OR IGNORE INTO deferred_attempts VALUES(?)",
        [attempt],
    )? == 0
    {
        return Ok(());
    }
    let affected = db.execute("DELETE FROM reservations WHERE attempt_id=?", [attempt])?;
    if affected != 1 {
        return Err(Error::Conflict("deferred test has no reservation".into()));
    }
    if !stopped(db, id)? {
        let item = serde_json::from_str::<Vec<crate::pytest::Item>>(&items)?
            .into_iter()
            .find(|i| i.nodeid == selector)
            .ok_or_else(|| Error::Conflict("deferred item outside original session".into()))?;
        db.execute(
            "INSERT INTO prepared_units(batch_id,unit_no,items)
            SELECT ?1,coalesce(max(unit_no),-1)+1,?2 FROM prepared_units WHERE batch_id=?1",
            params![id, serde_json::to_string(&[item])?],
        )?;
    }
    Ok(())
}
pub(crate) fn stop_after_terminal(db: &Connection, batch: &str, reason: &str) -> Result<()> {
    // Single-test sessions without a boundary journal can already be running.
    // Keep those reservations until their runner reports what happened.
    db.execute(
        "INSERT OR IGNORE INTO batch_omissions
        SELECT m.batch_id,m.selector,?2 FROM batch_members m
        LEFT JOIN reservations r ON r.batch_id=m.batch_id AND r.selector=m.selector
        WHERE m.batch_id=?1 AND (r.attempt_id IS NULL OR (
            NOT EXISTS(SELECT 1 FROM permitted_tests WHERE attempt=r.attempt_id)
            AND NOT EXISTS(SELECT 1 FROM results WHERE attempt_id=r.attempt_id)
            AND (EXISTS(SELECT 1 FROM batch_failfast WHERE batch_id=?1 AND maximum>0)
                 OR EXISTS(SELECT 1 FROM runner_parts a JOIN runner_parts b
                            ON b.batch_id=a.batch_id AND b.unit_no=a.unit_no AND b.leader=a.leader
                            WHERE a.attempt=r.attempt_id AND b.attempt<>a.attempt))))",
        params![batch, reason],
    )?;
    db.execute("UPDATE prepared_units SET state='not_run',reason=?2
        WHERE batch_id=?1 AND (state='ready' OR (state='dispatching' AND NOT EXISTS(SELECT 1 FROM runner_parts p WHERE p.batch_id=?1 AND p.unit_no=prepared_units.unit_no)))",params![batch, reason])?;
    batch::rerank(db, "batch_terminated")
}
pub(crate) fn record_pytest_exit(
    tx: &Connection,
    key: &AttemptKey,
    exit: &crate::pytest::SessionExit,
) -> Result<()> {
    debug_assert!(!tx.is_autocommit(), "pytest exit must be transactional");
    let batch = key.batch_id.as_str();
    let attempt = key.attempt_id.as_str();
    let bound: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM runner_parts p JOIN attempts a ON a.attempt_id=p.attempt WHERE p.attempt=? AND p.batch_id=? AND a.test_id=?)", params![attempt,batch,key.test_id.as_str()], |row| row.get(0))?;
    if !bound {
        return Err(Error::Conflict("pytest exit outside assigned batch".into()));
    }
    if let Some((code, reason)) = tx
        .query_row(
            "SELECT code,reason FROM batch_pytest_exits WHERE batch_id=? AND attempt=?",
            params![batch, attempt],
            |r| Ok((r.get::<_, i32>(0)?, r.get::<_, String>(1)?)),
        )
        .optional()?
        && (code != exit.code || reason != exit.reason)
    {
        return Err(Error::Conflict("conflicting replay of pytest exit".into()));
    }
    if tx.execute(
        "UPDATE batches SET open=0 WHERE batch_id=? AND open=1",
        [batch],
    )? == 1
    {
        tx.execute("INSERT INTO batch_terminal VALUES(?,4)", [batch])?;
        tx.execute(
            "INSERT INTO batch_pytest_exits VALUES(?,?,?,?)",
            params![batch, attempt, exit.code, exit.reason],
        )?;
        stop_after_terminal(tx, batch, SESSION_EXIT)?;
    }
    Ok(())
}
impl Store {
    pub fn observe_interrupted_test(
        &self,
        finish: &crate::domain::Finish,
        start: &Start,
        exit: crate::pytest::SessionExit,
    ) -> Result<()> {
        finish.validate_for(start)?;
        let key = finish.key.clone();
        let raw = serde_json::to_string(finish)?;
        self.write(move |db| {
            let tx = db.transaction()?;
            if tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM results WHERE attempt_id=? AND delivery<>?)",
                params![key.attempt_id.as_str(), raw],
                |r| r.get::<_, bool>(0),
            )? {
                return Err(Error::Conflict(
                    "different content for completed attempt".into(),
                ));
            }
            record_pytest_exit(&tx, &key, &exit)?;
            tx.commit()?;
            Ok(())
        })?;
        self.wake_waiters();
        Ok(())
    }
    pub fn boundary(&self, leader: AttemptId, event: Event) -> Result<Decision> {
        let session_ended = matches!(event.notice, Notice::SessionExit { .. });
        let mut origin_executing = true;
        if matches!(event.notice, Notice::Start { .. }) {
            let origin:Option<String>=self.read()?.prepare_cached("SELECT a.original FROM end_copy_orders c JOIN full_attempts a ON a.attempt_id=c.origin WHERE c.attempt=?1 AND
                NOT EXISTS(SELECT 1 FROM boundary_decisions WHERE leader=?1 AND number=?2)")?
                .query_row(params![event.key.attempt_id.as_str(),event.number],|r|r.get(0)).optional()?;
            if let Some(raw) = origin {
                let start: Start = serde_json::from_str(&raw)?;
                let engine = self
                    .scheduler
                    .get()
                    .and_then(std::sync::Weak::upgrade)
                    .ok_or(crate::Error::Closed)?;
                origin_executing = engine.runners.member_executing(&start)?;
            }
        }
        let clock = self.clock.clone();
        let (decision,learning_started) = self.write(move|db|{
            let tx=db.transaction()?;
            let id=event.key.batch_id.as_str();
            let raw=serde_json::to_string(&event)?;
            let previous:Option<(String,bool,bool)>=tx.prepare_cached(
                "SELECT request,allow,EXISTS(SELECT 1 FROM deferred_boundaries d WHERE d.leader=b.leader AND d.number=b.number)
                 FROM boundary_decisions b WHERE leader=? AND number=?")?
                .query_row(params![leader.as_str(),event.number],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?;
            if let Some((original,allow,deferred))=previous{
                if raw!=original{return Err(Error::Conflict("conflicting replay of pytest boundary".into()));}
                return Ok((Decision::BoundaryDecision{number:event.number,allow,deferred},false));
            }
            let expected:u64=tx.query_row("SELECT coalesce(max(number),0)+1 FROM boundary_decisions WHERE leader=?",[leader.as_str()],|r|r.get(0))?;
            if event.number!=expected{return Err(Error::Conflict("missing preceding pytest boundary".into()));}
            let binding:String=tx.prepare_cached(BOUNDARY_START)?.query_row(params![leader.as_str(),event.key.attempt_id.as_str()],|r|r.get(0))?;
            let start:Start=serde_json::from_str(&binding)?;
            if start.key!=event.key || start.selector.as_deref()!=Some(event.notice.selector()){
                return Err(Error::Conflict("boundary belongs to a different attempt".into()));
            }
            if event.number==1 { crate::monitor::invocations::invocation(&tx,leader.as_str(),false)?; }
            let mut deferred=false;
            let mut learning_started=false;
            let allow=match event.notice {
                Notice::SessionExit{code, reason,..} => {
                    record_pytest_exit(&tx,&event.key,&crate::pytest::SessionExit{code,reason})?;
                    true
                }
                Notice::BeforeTeardown{shared,..}=>{
                    if shared { crate::progress::await_teardown(&tx,&event.key)?; }
                    !stopped(&tx,id)?
                }
                Notice::SharedTeardown{..}=>{crate::progress::await_teardown(&tx,&event.key)?;true}

                Notice::Start{..}=>{
                    let stopped=stopped(&tx,id)?;
                    deferred=if start.purpose==crate::domain::Purpose::Copy {
                        stopped || !origin_executing || !crate::flow::copies::may_enter(&tx,&start,&clock.now())?
                    } else { !stopped && yield_slot(&tx,&start,event.completed_test_ns)? };
                    if deferred {
                        tx.execute("INSERT INTO deferred_boundaries VALUES(?,?)",params![leader.as_str(),event.number])?;
                    } else if !stopped && tx.execute("INSERT OR IGNORE INTO permitted_tests VALUES(?)",[start.key.attempt_id.as_str()])? != 0 {
                        learning_started=crate::learning::started(&tx,&start,&clock.now())?;
                        crate::profile::decision(&tx,id,Some(start.key.attempt_id.as_str()),"start_granted")?;
                    }
                    !stopped && !deferred
                }
                Notice::Failures{total,..}=>{account_failures(&tx,&leader,&start,total)?;true}
            };
            tx.execute("INSERT INTO boundary_decisions VALUES(?,?,?,?)",params![leader.as_str(),event.number,raw,allow])?;
            tx.commit()?;Ok((Decision::BoundaryDecision{number:event.number,allow,deferred},learning_started))
        })?;
        if learning_started
            && let Some(engine) = self.scheduler.get().and_then(std::sync::Weak::upgrade)
        {
            engine.learning_started();
        }
        if session_ended {
            self.wake_waiters();
        }
        Ok(decision)
    }
    pub fn confirm_omission(&self, omission: Omission) -> Result<Ack> {
        let start = self.attempt(&omission.key.attempt_id)?.start;
        if start.key != omission.key {
            return Err(Error::Conflict("invalid test omission".into()));
        }
        self.write(move |db| {
            let tx = db.transaction()?;
            let id = start.key.batch_id.as_str();
            let began: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM permitted_tests WHERE attempt=?)",
                [start.key.attempt_id.as_str()],
                |r| r.get(0),
            )?;
            if began {
                return Err(Error::Conflict("started test cannot be omitted".into()));
            }
            let selector = start
                .selector
                .as_deref()
                .ok_or_else(|| Error::Conflict("missing bound selector".into()))?;
            if let Some(exit) = &omission.session_exit {
                if omission.reason != SESSION_EXIT {
                    return Err(Error::Conflict(
                        "inconsistent pytest omission reason".into(),
                    ));
                }
                record_pytest_exit(&tx, &omission.key, exit)?;
            }
            match omission.reason.as_str() {
                REASON | SESSION_EXIT if stopped(&tx, id)? => {
                    let explicit: bool = tx.query_row(
                        "SELECT EXISTS(SELECT 1 FROM batch_pytest_exits WHERE batch_id=?)",
                        [id],
                        |r| r.get(0),
                    )?;
                    if omission.reason == SESSION_EXIT
                        && !explicit
                        && omission.session_exit.is_none()
                    {
                        return Err(Error::Conflict("unconfirmed pytest exit".into()));
                    }
                    let reason = if explicit {
                        SESSION_EXIT
                    } else {
                        &omission.reason
                    };
                    let count = tx.execute(
                        "INSERT OR IGNORE INTO batch_omissions VALUES(?,?,?)",
                        params![id, selector, reason],
                    )?;
                    batch::complete_count(&tx, id, count)?;
                }
                DEFERRED if start.purpose == crate::domain::Purpose::Copy => {
                    crate::flow::copies::omit(&tx, &omission)?
                }
                DEFERRED => requeue_deferred(&tx, &start, selector)?,
                _ => return Err(Error::Conflict("test omission has no matching stop".into())),
            }
            tx.commit()?;
            Ok(Ack {
                binding_sha256: omission.binding()?,
                key: omission.key,
            })
        })
    }
    pub(crate) fn wake_waiters(&self) {
        let (counter, change) = &*self.batch_changes;
        let mut seq = counter.lock().unwrap();
        seq.generation = seq.generation.wrapping_add(1);
        change.notify_all();
    }
    pub(crate) fn stop_waiters(&self) {
        let (counter, change) = &*self.batch_changes;
        counter.lock().unwrap().closed = true;
        change.notify_all();
    }
    pub fn wait_batch(&self, id: &BatchId) -> Result<i32> {
        let (counter, change) = &*self.batch_changes;
        let mut seq = counter.lock().unwrap();
        loop {
            let version = seq.generation;
            if seq.closed {
                return Err(Error::Closed);
            }
            drop(seq);
            let terminal = self.batch_exit(id)?;
            seq = counter.lock().unwrap();
            if let Some(code) = terminal {
                // A late waiter can see the terminal row after the result
                // commit but before the writer publishes its observed time.
                seq = change
                    .wait_while(seq, |s| !s.closed && s.observing.contains(id))
                    .unwrap();
                return if seq.closed {
                    Err(Error::Closed)
                } else {
                    Ok(code)
                };
            }
            seq = change
                .wait_while(seq, |s| !s.closed && s.generation == version)
                .unwrap();
        }
    }
    pub fn batch_exit(&self, id: &BatchId) -> Result<Option<i32>> {
        let db = self.read()?;
        db.query_row(
            "SELECT open FROM batches WHERE batch_id=?",
            [id.as_str()],
            |r| r.get::<_, bool>(0),
        )
        .optional()?
        .ok_or_else(|| Error::Missing("batch".into()))?;
        Ok(db
            .query_row(
                "SELECT exit_code FROM batch_terminal WHERE batch_id=?",
                [id.as_str()],
                |r| r.get(0),
            )
            .optional()?)
    }
    pub fn batch_tests(&self, id: &BatchId) -> Result<Vec<TestState>> {
        let db = self.read()?;
        self.batch_exit(id)?;
        let mut stmt=db.prepare(&format!("SELECT j.value,o.reason,a.attempt_id,{},(p.attempt IS NOT NULL),
            coalesce(f.retry_block,CASE WHEN json_extract(r.delivery,'$.outcome')='skipped'
                  OR json_extract(r.delivery,'$.adapter_report.outcome') IN ('xpass','xpass_strict','xfail','skipped','failed','setup_error','teardown_error')
                  THEN json_extract(r.delivery,'$.reason') END,
                CASE WHEN u.state='blocked' AND u.reason IN ('pytest_retry_excluded','required_group_cannot_retry_intact')
                  AND json_extract(r.delivery,'$.outcome') IN ('aborted','infrastructure_error') THEN u.reason END),coalesce(a.test_id,original.test_id,identity.test_id),EXISTS(SELECT 1 FROM cleaned_attempts z WHERE z.attempt=a.attempt_id),json_extract(r.delivery,'$.adapter_report.outcome')
            FROM batches b,json_each(b.selection) j LEFT JOIN batch_omissions o ON o.batch_id=b.batch_id AND o.selector=j.value LEFT JOIN reservations res ON res.batch_id=b.batch_id AND res.selector=j.value LEFT JOIN attempts original ON original.attempt_id=res.attempt_id
            LEFT JOIN batch_identities identity ON identity.batch_id=b.batch_id AND identity.selector=j.value
            LEFT JOIN winners w ON w.batch_id=b.batch_id AND w.test_id=original.test_id
            LEFT JOIN attempts a ON a.attempt_id=coalesce(w.attempt_id,res.attempt_id) LEFT JOIN results r ON r.attempt_id=a.attempt_id LEFT JOIN permitted_tests p ON p.attempt=a.attempt_id
            LEFT JOIN runner_parts part ON part.attempt=a.attempt_id LEFT JOIN prepared_units u ON u.batch_id=part.batch_id AND u.unit_no=part.unit_no
            LEFT JOIN batch_infrastructure_failures f ON f.batch_id=b.batch_id AND f.attempt_id=a.attempt_id
            WHERE b.batch_id=? ORDER BY j.key",crate::history::DISPLAY_OUTCOME))?;
        Ok(stmt
            .query_map([id.as_str()], |r| {
                let selector = r.get(0)?;
                let reason: Option<String> = r.get(1)?;
                let attempt: Option<String> = r.get(2)?;
                let result: Option<String> = r.get(3)?;
                let running = r.get(4)?;
                let status = if r.get::<_, bool>(7)? {
                    "cleaned".into()
                } else if reason.is_some() {
                    "not_run".into()
                } else if let Some(value) = result {
                    crate::pytest::public_status(&value, r.get::<_, Option<String>>(8)?.as_deref())
                        .into()
                } else if running {
                    "running".into()
                } else if attempt.is_some() {
                    "granted".into()
                } else {
                    "pending".into()
                };
                Ok(TestState {
                    test_id: r.get(6)?,
                    selector,
                    status,
                    attempt_id: if reason.is_some() { None } else { attempt },
                    reason: reason.or(r.get(5)?),
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }
}
#[derive(Debug, Serialize, Deserialize)]
pub struct TestState {
    #[serde(default)]
    pub test_id: Option<String>,
    pub selector: String,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attempt_id: Option<String>,
}
