use super::*;
use crate::{
    flow::Engine,
    runner::{AgentReply, Operation},
    storage::maintenance::{compact_controller, controller_idle},
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, RwLock};

struct Location {
    name: String,
    items: Items,
    discovered: bool,
    protected: usize,
    detail: Option<String>,
}
pub(crate) struct Worker {
    root: PathBuf,
    store: Store,
    engine: Arc<Engine>,
    orders: Mutex<()>,
    pub gate: RwLock<()>,
    pub resetting: AtomicBool,
    signal: Mutex<(bool, bool)>,
    wake: Condvar,
}
impl Worker {
    pub fn new(root: &Path, store: Store, engine: Arc<Engine>) -> Result<Self> {
        Ok(Self {
            root: root.into(),
            resetting: AtomicBool::new(store.reset_active()?),
            store,
            engine,
            orders: Mutex::new(()),
            gate: RwLock::new(()),
            signal: Mutex::new((true, false)),
            wake: Condvar::new(),
        })
    }
    fn notify(&self) {
        self.signal.lock().unwrap().0 = true;
        self.wake.notify_one();
    }
    pub fn stop(&self) {
        self.signal.lock().unwrap().1 = true;
        self.wake.notify_one();
    }
    fn remote_candidates(&self, s: &Scope, host: &HostId) -> Result<Items> {
        let db = self.store.read()?;
        let mut own = s.clone();
        own.runner = Some(host.clone());
        let mut items = central::select(&db, &self.root, &own)?;
        if s.kind == Kind::Cache {
            items.attempts=text_rows(&db,"SELECT a.attempt_id FROM attempts a LEFT JOIN results r USING(attempt_id)
                WHERE json_extract(a.start,'$.host_id')=?1 AND (?2 IS NULL OR json_extract(a.start,'$.identity.source')=?2)
                AND (?3 IS NULL OR r.observed_at_ms<CAST(?3 AS INTEGER))",
                [Some(host.as_str()),s.source.as_deref(),s.before_ms.map(|v|v.to_string()).as_deref()])?;
        }
        // Older databases already record the snapshot and runner on each grant.
        if matches!(s.kind, Kind::Cache | Kind::Reset) {
            items.snapshots=db.prepare("SELECT snapshot,token FROM clean_snapshot_use WHERE host=?1 AND (?2 IS NULL OR source=?2)
                UNION ALL SELECT DISTINCT json_extract(start,'$.snapshot_id'),'legacy' FROM attempts
                WHERE json_extract(start,'$.host_id')=?1 AND (?2 IS NULL OR json_extract(start,'$.identity.source')=?2)
                  AND NOT EXISTS(SELECT 1 FROM clean_snapshot_use u WHERE u.host=?1 AND u.snapshot=json_extract(start,'$.snapshot_id'))")?
                .query_map(params![host.as_str(),s.source.as_deref()],|r|Ok(FileItem{id:r.get(0)?,token:r.get(1)?}))?.collect::<rusqlite::Result<_>>()?;
        }
        if s.kind == Kind::Cache {
            for a in &items.attempts {
                if central::tests_protected(&db, a)? {
                    items.blocked.push(a.clone());
                }
            }
        }
        items.marks.clear();
        Ok(items)
    }
    fn discover(
        &self,
        host: &HostId,
        scope: &Scope,
        mut candidates: Items,
    ) -> Result<(Items, usize)> {
        // Reconnecting after an offline interval must not target a replacement copy with the same digest.
        let db = self.store.read()?;
        let mut selected = Vec::new();
        for candidate in candidates.snapshots {
            let current: Option<String> = db
                .query_row(
                    "SELECT token FROM clean_snapshot_use WHERE host=? AND snapshot=?",
                    params![host.as_str(), candidate.id],
                    |r| r.get(0),
                )
                .optional()?;
            if current.as_deref().unwrap_or("legacy") == candidate.token {
                selected.push(candidate);
            }
        }
        candidates.snapshots = selected;
        match self.engine.runners.clean_call(
            host,
            &Operation::CleanInventory {
                scope: scope.clone(),
                candidates,
            },
        )? {
            AgentReply::CleanInventory { items, protected } => Ok((items, protected)),
            AgentReply::Failure { message } => Err(Error::Conflict(message)),
            _ => Err(Error::Conflict("runner did not confirm inventory".into())),
        }
    }

    pub fn order(&self, scope: Scope, apply: bool, request: Option<String>) -> Result<Report> {
        scope.validate()?;
        if request
            .as_ref()
            .is_some_and(|s| s.is_empty() || s.len() > 256)
            || (!apply && request.is_some())
        {
            return Err(Error::Invalid(
                "request-id requires --apply and 1 to 256 bytes".into(),
            ));
        }
        let _orders = self.orders.lock().unwrap();
        if let Some(id) = self.store.prior_order(request.as_deref(), &scope)? {
            return self.store.clean_status(&id);
        }
        let _exclusive = if scope.kind == Kind::Reset && apply {
            Some(
                self.gate
                    .try_write()
                    .map_err(|_| Error::Conflict("active work prevents reset".into()))?,
            )
        } else {
            None
        };
        let db = self.store.read()?;
        if active_reset(&db)? {
            return Err(Error::Conflict("reset in progress".into()));
        }
        if scope.kind == Kind::Reset && apply && !controller_idle(&db)? {
            return Err(Error::Conflict("active work prevents reset".into()));
        }
        let cut = now_ms()?;
        let central = central::select(&db, &self.root, &scope)?;
        let n = central::apply(&db, &self.root, scope.kind, &central, true)?;
        let mut locations = vec![Location {
            name: "controller".into(),
            items: central,
            discovered: true,
            protected: n.protected,
            detail: None,
        }];
        let hosts = text_rows(
            &db,
            "SELECT host FROM runner_hosts WHERE (?1 IS NULL OR host=?1) ORDER BY host",
            [scope.runner.as_ref().map(HostId::as_str)],
        )?;
        if scope.runner.is_some() && hosts.is_empty() {
            return Err(Error::Missing("runner".into()));
        }
        if scope.kind != Kind::Timings {
            for id in hosts {
                let host: HostId = id.clone().try_into()?;
                let candidates = self.remote_candidates(&scope, &host)?;
                let (items, discovered, protected, detail) =
                    match self.discover(&host, &scope, candidates.clone()) {
                        Ok((items, n)) => (items, true, n, None),
                        Err(e) => (candidates, false, 0, Some(e.to_string())),
                    };
                locations.push(Location {
                    name: format!("runner:{id}"),
                    items,
                    discovered,
                    protected,
                    detail,
                });
            }
        }
        let database = scope.kind == Kind::Database;
        if database && scope.runner.is_some() {
            locations.retain(|l| l.name != "controller");
        }
        if !apply {
            return Ok(Report {
                id: None,
                scope,
                state: "preview".into(),
                sites: locations
                    .into_iter()
                    .map(|l| Site {
                        location: l.name,
                        state: if l.discovered {
                            "preview"
                        } else {
                            "unreachable"
                        }
                        .into(),
                        matched: l.items.len() + usize::from(database),
                        removed: 0,
                        protected: l.protected,
                        detail: l.detail,
                    })
                    .collect(),
            });
        }
        let kind = scope.kind;
        let id=self.store.write(move|db|{
            let tx=db.transaction()?;
            if kind==Kind::Reset && !controller_idle(&tx)?{return Err(Error::Conflict("active work prevents reset".into()));}
            let id:String=tx.query_row("SELECT lower(hex(randomblob(16)))",[],|r|r.get(0))?;
            tx.execute("INSERT INTO clean_jobs(id,request,scope,cut) VALUES(?,?,?,?)",params![id,request,serde_json::to_string(&scope)?,cut])?;
            for l in locations{
                tx.execute("INSERT INTO clean_sites(job,location,items,discovered,matched,state,protected,detail) VALUES(?,?,?,?,?,'pending',?,?)",
                    params![id,l.name,serde_json::to_string(&l.items)?,l.discovered,l.items.len()+usize::from(database),l.protected,l.detail])?;
            }
            tx.commit()?;Ok(id)
        })?;
        if kind == Kind::Reset {
            self.resetting.store(true, Ordering::Release);
        }
        self.notify();
        self.store.clean_status(&id)
    }

    fn perform(
        &self,
        job: &str,
        site: &str,
        scope: &Scope,
        mut items: Items,
        discovered: bool,
        cut: i64,
    ) -> Result<bool> {
        if site == "controller" {
            if scope.kind == Kind::Reset {
                let awaiting:bool=self.store.read()?.query_row("SELECT EXISTS(SELECT 1 FROM clean_sites WHERE job=? AND location!='controller' AND state!='done')",[job],|r|r.get(0))?;
                if awaiting {
                    return Ok(false);
                }
            }
            // An inquiry can wait for a new runner. Never queue a writer ahead of its registration.
            let _gate = if matches!(scope.kind, Kind::Cache | Kind::Reset | Kind::Database) {
                match self.gate.try_write() {
                    Ok(guard) => Some(guard),
                    Err(std::sync::TryLockError::WouldBlock) => {
                        return Err(Error::Conflict(
                            "active request temporarily protects cache".into(),
                        ));
                    }
                    Err(_) => return Err(Error::Closed),
                }
            } else {
                None
            };
            let root = self.root.clone();
            let kind = scope.kind;
            if kind == Kind::Database && scope.all {
                let order = job.to_owned();
                self.store.write(move |db| compact_controller(db, &order))?;
            }
            let id = job.to_owned();
            let n=self.store.write(move |db| {
                let tx = db.transaction()?;
                if let Some(previous)=tx.query_row("SELECT removed,protected FROM clean_sites WHERE job=? AND location='controller' AND state='files_pending'",[&id],|r|Ok(Counts{removed:r.get(0)?,protected:r.get(1)?})).optional()? {
                    return Ok(previous);
                }
                let n = central::apply(&tx, &root, kind, &items, false)?;
                if kind == Kind::Reset {
                    if n.protected != 0 {
                        return Err(Error::Conflict("central reset still protected".into()));
                    }
                    super::reset::controller(&tx, &root, &id)?;
                }
                tx.execute("UPDATE clean_sites SET state='files_pending',removed=?,protected=? WHERE job=? AND location='controller'",
                    params![n.removed,n.protected,id])?;
                tx.commit()?;Ok(n)
            })?;
            if kind != Kind::Database {
                central::sweep_objects(&self.store)?;
            }
            let id = job.to_owned();
            self.store.write(move |db| {
                let tx = db.transaction()?;
                finish(&tx, &id, "controller", &n)?;
                Ok(tx.commit()?)
            })?;
            self.engine.invalidate_cleaned_sources();
            self.engine.inventory_changed();
            return Ok(scope.kind == Kind::Reset);
        }
        let host: HostId = site
            .strip_prefix("runner:")
            .ok_or_else(|| Error::Invalid("invalid cleanup location".into()))?
            .to_owned()
            .try_into()?;
        if !discovered {
            let mut frozen = scope.clone();
            if frozen.kind != Kind::Reset {
                frozen.all = false;
                if frozen.before_ms.is_none_or(|limit| limit > cut) {
                    frozen.before_ms = Some(cut);
                    frozen.before_roundup_ns = 0;
                }
            }
            let (found, _) = self.discover(&host, &frozen, items)?;
            items = found;
            let (id, loc, encoded, matched) = (
                job.to_owned(),
                site.to_owned(),
                serde_json::to_string(&items)?,
                items.len(),
            );
            self.store.write(move |db|{
                db.execute("UPDATE clean_sites SET items=?,matched=?,discovered=1 WHERE job=? AND location=?",params![encoded,matched,id,loc])?;
                Ok(())
            })?;
        }
        let db = self.store.read()?;
        let mut blocked = Vec::new();
        for id in &items.attempts {
            if scope.kind != Kind::Reset && central::tests_protected(&db, id)? {
                blocked.push(id.clone());
            }
        }
        let op = Operation::CleanLocation {
            order: job.into(),
            kind: scope.kind,
            items,
            blocked,
        };
        let res = self.engine.runners.clean_call(&host, &op)?;
        let counts = match res {
            AgentReply::Cleaned { order, counts } if order == job => counts,
            AgentReply::Failure { message } => return Err(Error::Invalid(message)),
            _ => return Err(Error::Invalid("runner cleanup receipt mismatch".into())),
        };
        let (id, loc) = (job.to_owned(), site.to_owned());
        self.store.write(move |db| {
            let tx = db.transaction()?;
            finish(&tx, &id, &loc, &counts)?;
            Ok(tx.commit()?)
        })?;
        Ok(false)
    }

    fn drain(&self) -> Result<(bool, bool)> {
        let db = self.store.read()?;
        let mut stmt=db.prepare("SELECT j.id,s.location,j.scope,s.items,s.discovered,j.cut FROM clean_jobs j
            JOIN clean_sites s ON s.job=j.id WHERE NOT j.done AND s.state IN ('pending','files_pending') ORDER BY j.rowid,(s.location='controller'),s.location")?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, bool>(4)?,
                    r.get::<_, i64>(5)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut retry = false;
        for (job, site, raw, inventory, discovered, cut) in rows {
            if self.signal.lock().unwrap().1 {
                break;
            }
            let scope = serde_json::from_str(&raw)?;
            let items = serde_json::from_str(&inventory)?;
            match self.perform(&job, &site, &scope, items, discovered, cut) {
                Ok(true) => return Ok((false, true)),
                Ok(false) => (),
                Err(error) => {
                    let network = (site != "controller" && !matches!(error, Error::Invalid(_)))
                        || matches!(&error,Error::Conflict(reason) if reason=="active request temporarily protects cache");
                    let state = if network { "pending" } else { "failed" };
                    retry |= network;
                    let message = error.to_string();
                    self.store.write(move |db| {
                        db.execute(
                            "UPDATE clean_sites SET state=?,detail=? WHERE job=? AND location=?",
                            params![state, message, job, site],
                        )?;
                        Ok(())
                    })?;
                }
            }
        }
        Ok((retry, false))
    }
    pub fn run(&self, restart: impl FnOnce()) {
        if let Err(e) = central::sweep_objects(&self.store) {
            eprintln!("cleanup orphan recovery: {e}");
        }
        loop {
            {
                let mut signal = self.signal.lock().unwrap();
                if signal.1 {
                    return;
                }
                signal.0 = false;
            }
            let retry = match self.drain() {
                Ok((_, true)) => {
                    restart();
                    return;
                }
                Ok((retry, false)) => retry,
                Err(e) => {
                    eprintln!("cleanup worker: {e}");
                    true
                }
            };
            let signal = self.signal.lock().unwrap();
            if retry {
                drop(
                    self.wake
                        .wait_timeout_while(signal, std::time::Duration::from_secs(5), |s| {
                            !s.0 && !s.1
                        })
                        .unwrap(),
                );
            } else {
                drop(self.wake.wait_while(signal, |s| !s.0 && !s.1).unwrap());
            }
        }
    }
}
fn finish(db: &Connection, id: &str, site: &str, n: &Counts) -> Result<()> {
    db.execute("UPDATE clean_sites SET state='done',removed=?,protected=?,detail=NULL WHERE job=? AND location=?",params![n.removed,n.protected,id,site])?;
    db.execute("UPDATE clean_jobs SET done=1 WHERE id=?1 AND NOT EXISTS(SELECT 1 FROM clean_sites WHERE job=?1 AND state!='done')",[id])?;
    Ok(())
}
