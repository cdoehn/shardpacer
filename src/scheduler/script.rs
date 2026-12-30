//! A script already has one selector at admission. Its runtime and test ID
//! become durable together, only after an eligible runner supplied the profile.
use super::{Engine, Program, Queue};
use crate::adapter::{
    Environment, Kind,
    script::{self, Profile},
};
use crate::batch::Upload;
use crate::domain::{HostId, SnapshotId};
use crate::learning::Candidate;
use crate::{Error, Result, protocol::Reply};
use rusqlite::{Connection, params};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub(super) use crate::adapter::script::MISSING_PROFILE as MISSING;

pub(super) enum Probe {
    Checking,
    Checked(Option<Profile>, Instant),
}
pub(super) type Probes = BTreeMap<(String, HostId), Probe>;

impl Engine {
    pub(super) fn admit_script(
        &self,
        query: super::Inquiry,
        received: crate::clock::Stamp,
    ) -> Result<Reply> {
        let selectors = query.selection.as_deref().unwrap_or_default();
        let task = script::task(selectors)?;
        let sequence = self.store.next_sequence();
        let source = self.remember_source(crate::snapshot::capture_script(
            &self.root,
            &query.repo,
            &query.revision,
            &task.inputs,
            self.store.objects(),
        )?)?;
        let mut header = super::header(&query);
        header.source = source.snapshot.manifest.source.clone();
        let upload = Upload {
            sequence,
            header,
            requested: selectors.to_vec(),
            resolved: selectors.to_vec(),
            received,
        };
        let batch_id = self.store.accept(upload, source.snapshot.id.clone())?;
        self.notify();
        Ok(Reply::Accepted { batch_id })
    }

    /// Probe outside the scheduler and SQLite locks. Unavailable hosts never
    /// take an execution slot, and adding a runner wakes the queue immediately.
    pub(super) fn script_hosts(
        self: &Arc<Self>,
        q: &mut Queue,
        batch: &str,
        env: &Path,
        candidates: &[Candidate],
        expected: Option<&Profile>,
    ) -> BTreeMap<HostId, Profile> {
        let now = Instant::now();
        let mut matches = BTreeMap::new();
        let mut cache = self.script_probes.lock().unwrap();
        cache.retain(|_, check| !matches!(check, Probe::Checked(_,until) if *until<=now));
        for candidate in candidates {
            let host = &candidate.slot.0;
            let key = (batch.to_owned(), host.clone());
            match cache.get(&key) {
                Some(Probe::Checking) => continue,
                Some(Probe::Checked(profile, until)) => {
                    if let Some(p) = profile
                        && expected.is_none_or(|bound| bound == p)
                    {
                        matches.insert(host.clone(), p.clone());
                    } else {
                        q.retry_deadline =
                            Some(q.retry_deadline.map_or(*until, |at| at.min(*until)));
                    }
                }
                None => {
                    cache.insert(key.clone(), Probe::Checking);
                    let engine = self.clone();
                    let env = env.to_owned();
                    std::thread::spawn(move || {
                        let profile =
                            engine
                                .runners
                                .script_profile(&key.1, &env)
                                .unwrap_or_else(|e| {
                                    eprintln!("script profile on {}: {e}", key.1.as_str());
                                    None
                                });
                        let expiry = Instant::now()
                            + Duration::from_secs(if profile.is_some() { 20 } else { 3 });
                        engine
                            .script_probes
                            .lock()
                            .unwrap()
                            .insert(key, Probe::Checked(profile, expiry));
                        engine.notify();
                    });
                }
            }
        }
        matches
    }

    pub(super) fn script_eligible(&self, batch: &str, host: &HostId, profile: &Profile) -> bool {
        matches!(self.script_probes.lock().unwrap().get(&(batch.to_owned(),host.clone())),
            Some(Probe::Checked(Some(p),until)) if *until>Instant::now() && p==profile)
    }

    pub(super) fn bind_script(
        self: &Arc<Self>,
        db: &Connection,
        q: &mut Queue,
        batch: &str,
        candidates: &[Candidate],
    ) -> Result<()> {
        let (snapshot, environment, selector): (String, String, String) = db.query_row(
            "SELECT b.snapshot,c.environment,m.selector FROM batches b
             JOIN batch_contexts c USING(batch_id) JOIN batch_members m USING(batch_id)
             WHERE b.batch_id=?",
            [batch],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let env = Path::new(&environment);
        let matches = self.script_hosts(q, batch, env, candidates, None);
        let Some(profile) = candidates.iter().find_map(|s| matches.get(&s.slot.0)) else {
            return Ok(());
        };
        let snapshot = SnapshotId::try_from(snapshot)?;
        let source = self.verified_source(&snapshot)?;
        let task = script::task(std::slice::from_ref(&selector))?;
        let item = task.item(selector, &snapshot, profile)?;
        let id = batch.to_owned();
        let test = item
            .identity_for(
                Kind::Script,
                &source.snapshot.manifest.source,
                &source.identity,
                &id,
            )
            .id()?;
        let program = Program {
            gradle_selection: None,
            git_revision: None,
            snapshot,
            python: env.to_owned(),
            fingerprint: Environment::Script(profile.clone()),
            occurrence: id.as_str().into(),
        };
        let items = serde_json::to_string(&[&item])?;
        let program = serde_json::to_string(&program)?;
        self.store.write(move |db| {
            let tx = db.transaction()?;
            let first_binding = tx.execute(
                "UPDATE prepared_units SET items=?2, reason=NULL
                 WHERE batch_id=?1 AND unit_no=0 AND state='ready'
                 AND NOT EXISTS(SELECT 1 FROM prepared_batches WHERE batch_id=?1)
                 AND EXISTS(SELECT 1 FROM batches WHERE batch_id=?1 AND open)",
                params![id, items],
            )? == 1;
            if first_binding {
                tx.execute(
                    "INSERT INTO prepared_batches VALUES(?,?)",
                    params![id, program],
                )?;
                tx.execute(
                    "INSERT INTO batch_identities VALUES(?,?,?)",
                    params![id, item.nodeid, test.as_str()],
                )?;
            }
            Ok(tx.commit()?)
        })?;
        q.agenda = None;
        q.epoch = q.epoch.wrapping_add(1);
        Ok(())
    }

    pub(super) fn eligible_hosts(
        self: &Arc<Self>,
        q: &mut Queue,
        batch: &str,
        program: &Program,
        candidates: &[Candidate],
    ) -> Option<BTreeSet<HostId>> {
        let Environment::Script(profile) = &program.fingerprint else {
            return None;
        };
        Some(
            self.script_hosts(q, batch, &program.python, candidates, Some(profile))
                .into_keys()
                .collect(),
        )
    }

    pub(super) fn mark_profile_reason(
        &self,
        db: &Connection,
        batch: &str,
        unit: i64,
        reason: &str,
    ) -> Result<()> {
        let needed = db
            .prepare_cached(
                "SELECT EXISTS(SELECT 1 FROM prepared_units
            WHERE batch_id=?1 AND unit_no=?2 AND state='ready' AND reason IS NOT ?3)",
            )?
            .query_row(params![batch, unit, reason], |r| r.get::<_, bool>(0))?;
        if needed {
            let id = batch.to_owned();
            let reason = reason.to_owned();
            self.store.write(move |db| {
                db.execute(
                    "UPDATE prepared_units SET reason=?1
                    WHERE batch_id=?2 AND unit_no=?3 AND state='ready' AND reason IS NOT ?1",
                    params![reason, id, unit],
                )?;
                Ok(())
            })?;
        }
        Ok(())
    }

    pub(super) fn recheck_script(
        &self,
        program: &Program,
        batch: &str,
        host: &HostId,
    ) -> Result<()> {
        if let Environment::Script(bound) = &program.fingerprint
            && !matches!(self.runners.script_profile(host, &program.python), Ok(Some(ref current)) if current == bound)
        {
            self.script_probes
                .lock()
                .unwrap()
                .remove(&(batch.to_owned(), host.clone()));
            return Err(Error::Conflict(MISSING.into()));
        }
        Ok(())
    }
}
