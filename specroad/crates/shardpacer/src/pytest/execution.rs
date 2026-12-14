//! Only the pytest adapter turns its collected items into bound attempts.
use super::Item;
use crate::adapter::{ExecutionUnit, SelectedTest, TestAdapter};
use crate::batch::Batch;
use crate::clock::Clock;
use crate::domain::*;
use crate::flow::Program;
use crate::runner::{AgentReply, Job, transport::Runners};
use crate::{Error, Result};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::BTreeMap;
use std::path::PathBuf;
pub struct AssignedPytest<'a> {
    pub ready: crate::clock::Stamp,
    pub items: &'a [Item],
    pub estimates: Option<&'a BTreeMap<String, u64>>,
    pub batch: Batch,
    pub program: &'a Program,
    pub unit: i64,
    pub purpose: Purpose,
    pub slot: &'a (HostId, String),
    pub generation: u64,
    pub clock: &'a Clock,
    pub checkout: PathBuf,
    pub runners: &'a std::sync::Arc<Runners>,
    pub after_start: &'a dyn Fn(&[Start]),
    pub claimed: Option<(String, String)>,
    pub manifest: &'a BTreeMap<String, String>,
}
impl TestAdapter for AssignedPytest<'_> {
    fn resolve(&self, selectors: &[String]) -> Result<Vec<ExecutionUnit>> {
        if selectors.is_empty() || !self.items.iter().map(|i| &i.nodeid).eq(selectors.iter()) {
            return Err(Error::Conflict("bound pytest selection changed".into()));
        }
        let tests = self
            .items
            .iter()
            .map(|item| SelectedTest {
                selector: item.nodeid.clone(),
                identity: item.identity(
                    &self.batch.submission.source,
                    self.manifest,
                    &self.program.occurrence,
                ),
            })
            .collect();
        Ok(vec![ExecutionUnit {
            tests,
            eligible_hosts: vec![self.slot.0.clone()],
            repeat_safe: selectors
                .iter()
                .all(|id| self.batch.submission.pytest_retry.allows(id)),
            parallel_safe: selectors.len() == 1
                && !self.batch.submission.single_session
                && !self
                    .batch
                    .submission
                    .groups
                    .iter()
                    .flatten()
                    .any(|id| id == &selectors[0])
                && self.batch.submission.pytest_parallel.allows(&selectors[0]),
        }])
    }
    fn execute(
        &self,
        unit: &ExecutionUnit,
        report: &mut dyn FnMut(Finish) -> Result<()>,
    ) -> Result<()> {
        if !unit.eligible_hosts.contains(&self.slot.0) {
            return Err(Error::Conflict("ineligible runner".into()));
        }
        if self.purpose == Purpose::Copy && !unit.parallel_safe {
            return Err(Error::Conflict("parallel execution not permitted".into()));
        }
        if self.purpose == Purpose::Retry && !unit.repeat_safe {
            return Err(Error::Conflict("pytest_retry_excluded".into()));
        }
        let b = &self.batch.batch_id;
        let occupancy = OccupancyId::try_from(format!(
            "occ-{}-{}-{}",
            b.as_str(),
            self.unit,
            self.clock.now().nanos
        ))?;
        let mut grants = Vec::with_capacity(unit.tests.len());
        for (number, selected) in unit.tests.iter().enumerate() {
            grants.push(Start {
                key: AttemptKey {
                    batch_id: b.clone(),
                    test_id: selected.identity.id()?,
                    attempt_id: format!("{}-{number}", occupancy.as_str()).try_into()?,
                },
                snapshot_id: self.program.snapshot.clone(),
                identity: selected.identity.clone(),
                environment: self.batch.submission.environment.clone(),
                host_id: self.slot.0.clone(),
                worker_id: self.slot.1.clone().try_into()?,
                block_id: format!("block-{}-{}", b.as_str(), self.unit).try_into()?,
                occupancy_id: occupancy.clone(),
                purpose: self.purpose,
                generation: Some(self.generation),
                selector: Some(selected.selector.clone()),
                required: vec!["stdout".into(), "stderr".into()],
            })
        }
        self.runners.bind_blocks(
            &mut grants,
            self.unit,
            &self.program.fingerprint,
            self.estimates,
        )?;
        let job = Job {
            checkout: self.checkout.clone(),
            python: self.program.python.clone(),
        };
        self.runners.start_deliveries(
            grants.clone(),
            job,
            self.ready.clone(),
            self.clock,
            Some((
                self.unit,
                self.program.fingerprint.clone(),
                self.claimed.as_ref().and_then(|(token, hash)| {
                    let first = grants.chunk_by(|a, b| a.block_id == b.block_id).next()?;
                    let selectors = first
                        .iter()
                        .map(|g| g.selector.as_deref())
                        .collect::<Option<Vec<_>>>()?;
                    (digest(&serde_json::to_vec(&selectors).ok()?) == *hash).then(|| token.clone())
                }),
            )),
        )?;
        (self.after_start)(&grants);
        collect_results(
            self.runners,
            &grants,
            crate::learning::needs_boundaries(&grants, self.program.fingerprint.maxfail),
            report,
        )
    }
}
pub fn collect_results(
    runners: &std::sync::Arc<Runners>,
    grants: &[Start],
    boundaries: bool,
    report: &mut dyn FnMut(Finish) -> Result<()>,
) -> Result<()> {
    let mut early = std::collections::BTreeMap::new();
    if boundaries {
        let members: std::collections::BTreeMap<_, _> =
            grants.iter().map(|g| (&g.key.attempt_id, g)).collect();
        runners.drive_boundaries(grants, |finish| {
            let grant = members
                .get(&finish.key.attempt_id)
                .ok_or_else(|| Error::Conflict("unknown completed session member".into()))?;
            finish.validate_for(grant)?;
            let signature = crate::domain::digest(&serde_json::to_vec(&finish)?);
            if let Some(old) = early.insert(finish.key.attempt_id.clone(), signature.clone()) {
                return if old == signature {
                    Ok(())
                } else {
                    Err(Error::Conflict("conflicting early member outcome".into()))
                };
            }
            report(finish)
        })?;
    }
    runners.unit_results(grants, |grant, observation| {
        match observation {
            AgentReply::Attempt {
                result: Some(result),
                ..
            } if result.key == grant.key => {
                if let Some(expected) = early.remove(&grant.key.attempt_id) {
                    if expected != crate::domain::digest(&serde_json::to_vec(&result)?) {
                        return Err(Error::Conflict(
                            "completed member changed at session end".into(),
                        ));
                    }
                } else {
                    report(*result)?;
                }
            }
            AgentReply::Omitted(ref omission) if omission.key == grant.key => {
                runners.complete_observation(grant, observation)?;
            }
            AgentReply::Attempt {
                ref state,
                result: None,
            } if matches!(
                state.as_str(),
                "start_uncertain" | "process_outcome_unknown"
            ) =>
            {
                let reason = state.clone();
                runners.complete_observation(grant, observation)?;
                return Err(Error::Conflict(reason));
            }
            other => {
                return Err(Error::Conflict(format!(
                    "unresolved runner state: {other:?}"
                )));
            }
        }
        Ok(())
    })
}

/// Evaluate the submitted retry policy for the current pytest selection before reserving a replacement.
pub(crate) fn can_repeat_active_unit(db: &Connection, start: &Start) -> Result<bool> {
    let Some(selector) = start.selector.as_deref() else {
        return Ok(false);
    };
    if start.identity.adapter != "pytest/v1" {
        return Ok(false);
    }
    let batch = start.key.batch_id.as_str();
    let policy: Option<Option<String>>=db.prepare_cached(
        "SELECT json_extract(b.requested,'$.header.pytest_retry') FROM batches b
         JOIN queue_focus q ON q.batch_id=b.batch_id JOIN reservations r ON r.batch_id=b.batch_id
         JOIN runner_parts p ON p.attempt=r.attempt_id JOIN prepared_units u ON u.batch_id=p.batch_id AND u.unit_no=p.unit_no
         WHERE b.open AND b.batch_id=? AND r.attempt_id=? AND r.selector=?
           AND (json_array_length(u.items)=1 OR EXISTS(SELECT 1 FROM optional_sessions o WHERE o.batch_id=p.batch_id AND o.unit_no=p.unit_no))
           AND NOT EXISTS(SELECT 1 FROM collection_queue WHERE priority>b.priority)")?
        .query_row(params![batch,start.key.attempt_id.as_str(),selector],|r|r.get(0)).optional()?;
    let Some(raw) = policy else {
        return Ok(false);
    };
    let policy: crate::pytest::RetryPolicy = raw
        .as_deref()
        .map(serde_json::from_str)
        .transpose()?
        .unwrap_or_default();
    Ok(policy.allows(selector) && !crate::failfast::stopped(db, batch)?)
}

/// Run targeted collection on the reserved runner. The test body starts only after
/// the previous occupancy has acknowledged cleanup and a new grant has been issued.
pub(crate) fn check_replacement(
    runners: &Runners,
    host: &HostId,
    checkout: &std::path::Path,
    program: &Program,
    manifest: &BTreeMap<String, String>,
    original: &Start,
) -> Result<()> {
    let selector = original
        .selector
        .as_ref()
        .ok_or_else(|| Error::Conflict("missing bound selector".into()))?;
    let result = runners.collect(
        host,
        Job {
            checkout: checkout.into(),
            python: program.python.clone(),
        },
        format!("replacement-{}", original.key.attempt_id.as_str()),
        original.snapshot_id.clone(),
        vec![selector.clone()],
    )?;
    if let super::Collected::Ready(c) = result
        && c.environment == program.fingerprint
        && let [item] = c.items.as_slice()
        && item.nodeid == *selector
        && item.identity(&original.identity.source, manifest, &program.occurrence)
            == original.identity
    {
        return Ok(());
    }
    Err(Error::Conflict(
        "reserved runner cannot collect this test with the bound environment".into(),
    ))
}
