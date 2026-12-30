//! Candidate batches use the existing snapshot, SSH execution and durable result path.
//! Only the reserved runner participates. Other runners keep their regular queue.
use super::{Engine, Prepared, Program, Queue, RunItems, Slot, Task};
use crate::batch::{Submission, Upload};
use crate::calibration::{Binding, Candidate, Inputs, ensure_free};
use crate::clock::Stamp;
use crate::domain::{BatchId, HostId, IdentityPrefix, Purpose, SnapshotId};
use crate::pytest::{Collected, Item};
use crate::runner::Job;
use crate::store::json;
use crate::{Error, Result, snapshot};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::BTreeSet;

impl Engine {
    pub fn start_calibration(&self, inputs: Inputs) -> Result<String> {
        ensure_free(&self.store.read()?, inputs.host.as_str())?;
        inputs.validate()?;
        let source = self.remember_source(snapshot::capture(
            &self.root,
            &inputs.repo,
            &inputs.revision,
        )?)?;
        self.store
            .reserve_calibration(inputs, source.snapshot.id.clone())
    }
    pub(super) fn calibration_task(
        &self,
        db: &Connection,
        q: &mut Queue,
    ) -> Result<Option<(Slot, Task)>> {
        let mut active = db.prepare_cached(
            "SELECT id,host,snapshot,state FROM calibrations WHERE active=1 ORDER BY rowid",
        )?;
        let mut rows = active.query([])?;
        while let Some(row) = rows.next()? {
            let series: String = row.get(0)?;
            let host: HostId = row.get::<_, String>(1)?.try_into()?;
            let snapshot: SnapshotId = row.get::<_, String>(2)?.try_into()?;
            let state: String = row.get(3)?;
            let mut used=db.prepare_cached("SELECT slot FROM runner_bookings WHERE host=?1 AND active=1 UNION SELECT slot FROM collection_slots WHERE host=?1")?
                .query_map([host.as_str()],|r|r.get::<_,String>(0))?.collect::<rusqlite::Result<BTreeSet<_>>>()?;
            used.extend(
                q.busy
                    .iter()
                    .filter(|(h, _)| h == &host)
                    .map(|(_, s)| s.clone()),
            );
            let next=db.prepare_cached("SELECT position,workers,state,batch_id FROM calibration_candidates
                WHERE series=? AND state IN ('queued','preparing','running','interrupted') ORDER BY position LIMIT 1")?
                .query_row([&series],|r|Ok((r.get::<_,usize>(0)?,r.get::<_,u32>(1)?,r.get::<_,String>(2)?,r.get::<_,Option<String>>(3)?))).optional()?;
            let Some((position, workers, phase, batch)) = next else {
                if used.is_empty() {
                    let (draining,previous): (bool,u32) = db.query_row(
                        "SELECT mode='draining',json_extract(registration,'$.slots') FROM runner_hosts WHERE host=?",
                        [host.as_str()],
                        |r| Ok((r.get(0)?,r.get(1)?)),
                    )?;
                    if draining {
                        if !q.delays.contains_key(&host) {
                            let slot = (host, "worker-1".into());
                            q.busy.insert(slot.clone());
                            return Ok(Some((slot, Task::DrainCalibration)));
                        }
                        continue;
                    }
                    self.store.write(move |db| {
                        let tx = db.transaction()?;
                        crate::calibration::finish_series(&tx, &series)?;
                        Ok(tx.commit()?)
                    })?;
                    if let Err(e) = self.runners.refresh_capacity(&host, Some(previous)) {
                        eprintln!("SSH capacity after calibration: {e}");
                    }
                    q.epoch = q.epoch.wrapping_add(1);
                }
                continue;
            };
            let candidate = Candidate {
                series,
                position,
                host: host.clone(),
                snapshot,
            };
            if phase == "interrupted" && used.is_empty() && !q.delays.contains_key(&host) {
                let slot = (host, "worker-1".into());
                q.busy.insert(slot.clone());
                return Ok(Some((slot, Task::RecoverCalibration(candidate))));
            }
            if state == "cancelling" {
                continue;
            }
            if phase == "queued" && used.is_empty() {
                let key = candidate.clone();
                let claimed=self.store.write(move|db|Ok(db.execute("UPDATE calibration_candidates SET state='preparing' WHERE series=? AND position=? AND state='queued'",params![key.series,key.position])?==1))?;
                if claimed {
                    let slot = (host, "worker-1".into());
                    q.busy.insert(slot.clone());
                    return Ok(Some((slot, Task::PrepareCalibration(candidate))));
                }
            } else if let Some(batch) = batch {
                if used.is_empty() && self.finish_candidate(db, &candidate, &batch)? {
                    q.epoch = q.epoch.wrapping_add(1);
                    continue;
                }
                if q.delays.contains_key(&host) {
                    continue;
                }
                let Some(worker) = (1..=workers)
                    .map(|n| format!("worker-{n}"))
                    .find(|w| !used.contains(w))
                else {
                    continue;
                };
                let unit=db.prepare_cached("SELECT u.unit_no,u.items,p.program FROM prepared_units u JOIN prepared_batches p USING(batch_id)
                    JOIN batches b USING(batch_id) WHERE u.batch_id=? AND b.open=1 AND u.state='ready' ORDER BY u.unit_no LIMIT 1")?
                    .query_row([&batch],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?))).optional()?;
                if let Some((unit, items, program)) = unit {
                    let items = serde_json::from_str(&items)?;
                    let program = serde_json::from_str(&program)?;
                    let id = BatchId::try_from(batch.clone())?;
                    let claimed=self.store.write(move|db|Ok(db.execute("UPDATE prepared_units SET state='dispatching' WHERE batch_id=? AND unit_no=? AND state='ready'
                        AND EXISTS(SELECT 1 FROM calibration_candidates WHERE batch_id=?1 AND state='running')",params![batch,unit])?==1))?;
                    if claimed {
                        let slot = (host, worker);
                        q.busy.insert(slot.clone());
                        q.units.insert((id.clone(), unit));
                        return Ok(Some((
                            slot,
                            Task::Run {
                                batch: id,
                                unit,
                                data: RunItems {
                                    ready: None,
                                    items,
                                    estimates: None,
                                },
                                program,
                                saved: None,
                                purpose: Purpose::Calibration,
                            },
                        )));
                    }
                }
            }
        }
        Ok(None)
    }
    pub(super) fn prepare_candidate(&self, c: &Candidate) -> Result<()> {
        let db = self.store.read()?;
        let raw: String = db.query_row(
            "SELECT inputs FROM calibrations WHERE id=? AND active=1 AND state<>'cancelling'",
            [&c.series],
            |r| r.get(0),
        )?;
        let inputs: Inputs = serde_json::from_str(&raw)?;
        let source = self.verified_source(&c.snapshot)?;
        let reserved = self.runners.reserve_source(
            &c.host,
            &source.snapshot,
            &self.root,
            source.distinct_bytes,
            None,
        )?;
        let python = std::path::PathBuf::from(&inputs.environment);
        let occurrence = format!("{}-{}", c.series, c.position);
        let started = self.clock.now();
        let col = match self.runners.collect_on(
            &c.host,
            Job {
                gradle_selection: None,
                git_revision: None,
                adapter: Default::default(),
                checkout: reserved.path.clone(),
                python: python.clone(),
            },
            occurrence.clone(),
            c.snapshot.clone(),
            inputs.tests.clone(),
            crate::transport::Discovery::Calibration(&c.series),
        )? {
            Collected::Ready(c) => c,
            Collected::Failed(e) => {
                return Err(Error::Conflict(format!("{}: {}", e.origin, e.diagnostic)));
            }
        };
        let items = fixed_selection(col.items, &inputs.tests)?;
        let identities = test_identities(&source, &items, &occurrence)?;
        let hardware: Option<String> = db
            .query_row(
                "SELECT hardware FROM learning_hosts WHERE host=?",
                [c.host.as_str()],
                |r| r.get(0),
            )
            .optional()?;
        let reserve: u64 = db.query_row(
            "SELECT json_extract(registration,'$.min_free_bytes') FROM runner_hosts WHERE host=?",
            [c.host.as_str()],
            |r| r.get(0),
        )?;
        let conditions = json(&(
            &identities,
            &col.environment,
            hardware,
            reserve,
            "verified-source/private-bytecode",
        ))?;
        let resolved: Vec<_> = items.iter().map(|i| i.nodeid.clone()).collect();
        let identities = resolved.iter().cloned().zip(identities).collect();
        let units = crate::adapter::execution_units(items, &[], false)?;
        let upload = Upload {
            sequence: self.store.next_sequence(),
            received: started.clone(),
            requested: inputs.tests,
            resolved,
            header: Submission {
                git_revision: false,
                git_commit_object: false,
                adapter: Default::default(),
                source: source.snapshot.manifest.source.clone(),
                snapshot: inputs.revision,
                environment: inputs.environment,
                priority: 0,
                request_id: None,
                groups: Vec::new(),
                single_session: false,
                pytest_retry: crate::pytest::RetryPolicy {
                    disabled: true,
                    ..Default::default()
                },
                pytest_parallel: Default::default(),
            },
        };
        self.store.accept_prepared(
            upload,
            c.snapshot.clone(),
            Some(Prepared {
                identities,
                calibration: Some(Binding {
                    candidate: c.clone(),
                    conditions,
                    started,
                }),
                discovery: Some(col.timing),
                program: Program {
                    gradle_selection: None,
                    git_revision: None,
                    snapshot: c.snapshot.clone(),
                    python,
                    fingerprint: col.environment,
                    occurrence: occurrence.into(),
                },
                units,
                optional_sessions: Default::default(),
            }),
        )?;
        Ok(())
    }
    pub(super) fn invalidate_candidate(&self, c: Candidate, error: Error) -> Result<()> {
        let uncertain = matches!(&error, Error::Io(_) | Error::Closed);
        let reason = error.to_string();
        self.store.write(move |db| {
            db.execute(
                "UPDATE calibration_candidates SET state=CASE
                WHEN ?1 THEN 'interrupted'
                WHEN (SELECT state FROM calibrations WHERE id=?3)='cancelling' THEN 'cancelled'
                ELSE 'invalid' END,reason=?2 WHERE series=?3 AND position=?4 AND state='preparing'",
                params![uncertain, reason, c.series, c.position],
            )?;
            Ok(())
        })
    }
    pub(super) fn recover_candidate(&self, c: &Candidate) -> Result<()> {
        self.runners
            .fence_collection(&c.host, format!("{}-{}", c.series, c.position))?;
        let key = c.clone();
        self.store.write(move|db|{
            db.execute("UPDATE calibration_candidates SET state=CASE WHEN (SELECT state FROM calibrations WHERE id=?1)='cancelling'
                THEN 'cancelled' ELSE 'invalid' END WHERE series=?1 AND position=?2 AND state='interrupted'",
                params![key.series,key.position])?;
            Ok(())
        })
    }
    fn finish_candidate(&self, db: &Connection, c: &Candidate, batch: &str) -> Result<bool> {
        let exit: Option<i32> = db
            .prepare_cached("SELECT exit_code FROM batch_terminal WHERE batch_id=?")?
            .query_row([batch], |r| r.get(0))
            .optional()?;
        let blocked:Option<String>=db.prepare_cached("SELECT coalesce(reason,'blocked unit') FROM prepared_units WHERE batch_id=? AND state='blocked' LIMIT 1")?.query_row([batch],|r|r.get(0)).optional()?;
        if exit.is_none() && blocked.is_none() {
            return Ok(false);
        }
        let id = batch.to_owned();
        let c = c.clone();
        self.store.write(move|db|{
            let tx=db.transaction()?;
            let start:Option<String>=tx.query_row("SELECT started FROM calibration_candidates WHERE series=? AND position=? AND state='running'",
                params![c.series,c.position],|r|r.get(0)).optional()?;
            let Some(raw)=start else{return Ok(false);};
            let start:Stamp=serde_json::from_str(&raw)?;
            let duration=crate::history::confirmed_batch_elapsed(&tx,&id,&start)?;
            let reason=blocked.or_else(||exit.filter(|&code|code!=0).map(|code|format!("batch exit {code}")))
                .or_else(||duration.is_none().then(||"missing or incomparable durable results".to_owned()));
            if exit.is_none() {crate::calibration::close_batch(&tx,&id,"calibration_candidate_blocked")?;}
            let state=if reason.is_some(){"invalid"}else{"measured"};
            tx.execute("UPDATE calibration_candidates SET state=?,duration_ns=?,reason=? WHERE series=? AND position=?",params![state,duration,reason,c.series,c.position])?;
            tx.commit()?;Ok(true)
        })
    }
}
/// Keep the submitted order across collections, even when a plugin changes
/// the order of its output. Each selected node must identify exactly one item.
fn fixed_selection(items: Vec<Item>, tests: &[String]) -> Result<Vec<Item>> {
    let mut collected = std::collections::HashMap::with_capacity(items.len());
    for item in items {
        let name = item.nodeid.clone();
        if collected.insert(name, item).is_some() {
            return Err(Error::Invalid("ambiguous pytest selection".into()));
        }
    }
    tests
        .iter()
        .map(|name| {
            collected
                .remove(name)
                .ok_or_else(|| Error::Invalid(format!("missing selected pytest node {name}")))
        })
        .collect()
}
fn test_identities(
    source: &super::VerifiedSource,
    items: &[Item],
    occurrence: &str,
) -> Result<Vec<crate::domain::TestId>> {
    let prefix = IdentityPrefix::new(
        &source.snapshot.manifest.source,
        &source.identity,
        "pytest/v1",
    )?;
    items
        .iter()
        .map(|item| {
            if item.parameters.values().any(|p| p.kind == "opaque") {
                return Err(Error::Conflict(format!(
                    "cannot verify parameter identity across runs: {}",
                    item.nodeid
                )));
            }
            prefix.id(&item.logical_path, &item.identity_parameters(occurrence))
        })
        .collect()
}
