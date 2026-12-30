//! Dispatch an adapter selection through the common grant and delivery protocol.
use super::Item;
use crate::adapter::{ExecutionUnit, SelectedTest, TestAdapter};
use crate::batch::UnitContext;
use crate::clock::Clock;
use crate::domain::*;
use crate::flow::Program;
use crate::runner::{AgentReply, Job, transport::Runners};
use crate::{Error, Result};

use std::collections::BTreeMap;
use std::path::PathBuf;
pub struct AssignedUnit<'a> {
    pub ready: crate::clock::Stamp,
    pub items: &'a [Item],
    pub estimates: Option<&'a BTreeMap<String, u64>>,
    pub batch: UnitContext,
    pub program: &'a Program,
    pub unit: i64,
    pub purpose: Purpose,
    pub slot: &'a (HostId, String),
    pub clock: &'a Clock,
    pub checkout: PathBuf,
    pub runners: &'a std::sync::Arc<Runners>,
    pub after_start: &'a dyn Fn(&[Start]),
    pub claimed: Option<(String, String)>,
    pub manifest: &'a IdentityManifest,
}
impl TestAdapter for AssignedUnit<'_> {
    fn resolve(&self, selectors: &[String]) -> Result<Vec<ExecutionUnit>> {
        if selectors.is_empty() || !self.items.iter().map(|i| &i.nodeid).eq(selectors.iter()) {
            return Err(Error::Conflict("bound adapter selection changed".into()));
        }
        let tests = self
            .items
            .iter()
            .map(|item| SelectedTest {
                selector: item.nodeid.clone(),
                identity: item.identity_for(
                    self.program.fingerprint.adapter(),
                    &self.batch.source,
                    self.manifest,
                    &self.program.occurrence,
                ),
            })
            .collect();
        let permits_replacement = matches!(
            self.program.fingerprint.adapter(),
            super::Kind::Pytest | super::Kind::Script
        );
        Ok(vec![ExecutionUnit {
            tests,
            eligible_hosts: vec![self.slot.0.clone()],
            repeat_safe: permits_replacement && self.batch.repeat_safe,
            parallel_safe: permits_replacement && self.batch.parallel_safe,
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
                environment: self.batch.environment.clone(),
                host_id: self.slot.0.clone(),
                worker_id: self.slot.1.clone().try_into()?,
                block_id: format!("block-{}-{}", b.as_str(), self.unit).try_into()?,
                occupancy_id: occupancy.clone(),
                purpose: self.purpose,
                generation: Some(self.batch.generation),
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
            gradle_selection: self.program.gradle_selection.clone(),
            git_revision: self.program.git_revision.clone(),
            adapter: self.program.fingerprint.adapter(),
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
            crate::learning::needs_boundaries(&grants, self.program.fingerprint.maxfail()),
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
            AgentReply::MemberReceipt { ref ack, .. } => {
                if early
                    .remove(&grant.key.attempt_id)
                    .is_some_and(|expected| expected != ack.binding_sha256)
                {
                    return Err(Error::Conflict(
                        "completed member changed at session end".into(),
                    ));
                }
                runners.complete_observation(grant, observation)?;
            }
            AgentReply::Attempt {
                ref state,
                result: None,
            } if state == "released" => {
                // A restart can lose the last confirmation after cleanup. The
                // controller replays only the matching committed ACK.
                runners.complete_observation(grant, observation)?;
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
