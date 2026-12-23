//! Preflight is scheduler work, never a test attempt. Re-enter normal priority
//! and capacity selection after each reply, including a rejected profile.
use super::{Program, Queue, Slot, Task};
use crate::adapter::{Environment, Kind};
use crate::domain::{BatchId, HostId};
use crate::learning::Candidate;
use crate::runner::HostStatus;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Scope {
    Inquiry(i64),
    Batch(BatchId),
}

type Key = (Scope, HostId);
enum State {
    Checking,
    Checked(Option<String>, Instant),
}
#[derive(Default)]
pub(super) struct Checks {
    generation: u64,
    hosts: BTreeMap<Key, State>,
}
pub(super) struct Check {
    key: Key,
    generation: u64,
    pub adapter: Kind,
    pub environment: PathBuf,
    pub expected: Option<Box<Environment>>,
}
pub(super) enum Choice {
    Check(Slot, Box<Check>),
    Ready(BTreeSet<HostId>),
    Wait,
    Rejected(String),
}
impl Checks {
    pub fn invalidate(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.hosts.clear();
    }
    pub fn finish(&mut self, check: Check, reason: Option<String>) {
        if self.generation != check.generation {
            return;
        }
        let seconds = if reason.is_some() { 5 } else { 60 };
        self.hosts.insert(
            check.key,
            State::Checked(reason, Instant::now() + Duration::from_secs(seconds)),
        );
    }
    pub fn accepted(&self, batch: &BatchId, host: &HostId) -> bool {
        matches!(self.hosts.get(&(Scope::Batch(batch.clone()),host.clone())),Some(State::Checked(None,until)) if *until>Instant::now())
    }
    fn choose(
        &mut self,
        scope: Scope,
        adapter: Kind,
        env: &Path,
        bound: Option<&Environment>,
        candidates: &[Candidate],
        hosts: &[HostStatus],
    ) -> Choice {
        let now = Instant::now();
        self.hosts
            .retain(|_, s| !matches!(s,State::Checked(_,until) if *until<=now));
        let mut good = BTreeSet::new();
        let mut next = None;
        for c in candidates {
            let key = (scope.clone(), c.slot.0.clone());
            match self.hosts.get(&key) {
                Some(State::Checked(None, _)) => {
                    good.insert(key.1);
                }
                None if next.is_none() => next = Some((key, c.slot.clone())),
                _ => (),
            }
        }
        if !good.is_empty() {
            return Choice::Ready(good);
        }
        if let Some((key, slot)) = next {
            self.hosts.insert(key.clone(), State::Checking);
            return Choice::Check(
                slot,
                Box::new(Check {
                    key,
                    generation: self.generation,
                    adapter,
                    environment: env.into(),
                    expected: bound.cloned().map(Box::new),
                }),
            );
        }
        let mut reasons = Vec::new();
        for host in hosts
            .iter()
            .filter(|h| matches!(h.status.as_str(), "ready" | "disk_reserve"))
        {
            let Some(State::Checked(Some(reason), _)) =
                self.hosts.get(&(scope.clone(), host.host.clone()))
            else {
                // An unchecked, busy or currently inspected runner can still be suitable.
                return Choice::Wait;
            };
            reasons.push(format!("{}: {reason}", host.host.as_str()));
        }
        if reasons.is_empty() {
            Choice::Wait
        } else {
            Choice::Rejected(format!(
                "No compatible runner for {}: {}",
                adapter.id(),
                reasons.join(" | ")
            ))
        }
    }
}
pub(super) fn required(adapter: Kind) -> bool {
    matches!(adapter, Kind::Ctest)
}
impl Queue {
    pub(super) fn profile_task(&mut self, slot: Slot, check: Box<Check>) -> Option<(Slot, Task)> {
        self.busy.insert(slot.clone());
        Some((slot, Task::Check(check)))
    }
    pub(super) fn check_batch(
        &mut self,
        batch: &BatchId,
        program: &Program,
        candidates: &[Candidate],
        hosts: &[HostStatus],
    ) -> Choice {
        self.checks.choose(
            Scope::Batch(batch.clone()),
            program.fingerprint.adapter(),
            &program.python,
            Some(&program.fingerprint),
            candidates,
            hosts,
        )
    }
    pub(super) fn check_inquiry(
        &mut self,
        id: i64,
        candidates: &[Candidate],
        hosts: &[HostStatus],
    ) -> Option<Choice> {
        let query = &self.waiting.get(&id)?.query;
        required(query.adapter).then(|| {
            self.checks.choose(
                Scope::Inquiry(id),
                query.adapter,
                Path::new(&query.environment),
                None,
                candidates,
                hosts,
            )
        })
    }
}
