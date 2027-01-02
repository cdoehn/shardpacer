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
impl Check {
    pub(super) fn batch(&self) -> Option<&BatchId> {
        match &self.key.0 {
            Scope::Batch(batch) => Some(batch),
            Scope::Inquiry(_) => None,
        }
    }
}

pub(super) enum Choice {
    Check(Slot, Box<Check>),
    Ready(BTreeSet<HostId>),
    Wait,
    Rejected(String),
}
impl Checks {
    // A real, successful discovery checked the exact toolchain that defined
    // this batch. Only carry its own host forward while its probe is current.
    pub fn admitted(&mut self, id: i64, host: &HostId, batch: &BatchId) {
        if let Some(State::Checked(None, until)) =
            self.hosts.remove(&(Scope::Inquiry(id), host.clone()))
            && until > Instant::now()
        {
            self.hosts
                .entry((Scope::Batch(batch.clone()), host.clone()))
                .or_insert(State::Checked(None, until));
        }
    }

    pub fn invalidate(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.hosts.clear();
    }
    pub fn finish(&mut self, check: Check, reason: Option<String>) {
        if self.generation != check.generation {
            return;
        }
        let seconds = 60;
        self.hosts.insert(
            check.key,
            State::Checked(reason, Instant::now() + Duration::from_secs(seconds)),
        );
    }
    pub fn accepted(&self, batch: &BatchId, host: &HostId) -> bool {
        matches!(self.hosts.get(&(Scope::Batch(batch.clone()),host.clone())),Some(State::Checked(None,until)) if *until>Instant::now())
    }
    pub fn transport_failed(&mut self, check: Check) {
        if self.generation == check.generation {
            self.hosts.remove(&check.key);
        }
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
        // Preserve the deterministic discovery order even if the second
        // host could finish a competing probe faster.
        if matches!(scope, Scope::Inquiry(_))
            && hosts.iter().any(|h| {
                matches!(
                    self.hosts.get(&(scope.clone(), h.host.clone())),
                    Some(State::Checking)
                )
            })
        {
            return Choice::Wait;
        }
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
        // The inquiry host is only one possible placement. Keep every free
        // Python runner in the comparison so learning can fill other hosts
        // and the scheduler can use their measured times. Check each host
        // once, in parallel, before committing to a placement.
        let compare = adapter.is_pytest() && matches!(scope, Scope::Batch(_));
        if !good.is_empty() && (!compare || next.is_none()) {
            if compare
                && self
                    .hosts
                    .iter()
                    .any(|((owner, _), v)| owner == &scope && matches!(v, State::Checking))
            {
                return Choice::Wait;
            }
            if compare {
                // A busy runner still contributes its measured costs and queue
                // to the plan. Only free candidates may receive an attempt.
                good.extend(hosts.iter().filter_map(|host| {
                    let key = (scope.clone(), host.host.clone());
                    matches!(self.hosts.get(&key), Some(State::Checked(None, _)))
                        .then(|| host.host.clone())
                }));
            }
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
    matches!(
        adapter,
        Kind::Ctest
            | Kind::Flutter
            | Kind::Go
            | Kind::Vitest
            | Kind::Jest
            | Kind::AndroidJvm
            | Kind::GradleJvm
            | Kind::Cargo
    )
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
        (required(query.adapter) || (query.adapter.is_pytest() && hosts.len() > 1)).then(|| {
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

#[cfg(test)]
mod tests {
    use super::*;
    fn candidate(name: &str) -> Candidate {
        Candidate {
            slot: (name.to_owned().try_into().unwrap(), "worker-1".into()),
            disk_wait: false,
        }
    }
    #[test]
    fn reuses_only_the_current_successful_discovery_for_its_host_and_batch() {
        let mut checks = Checks::default();
        let host = candidate("selected").slot.0;
        let other = candidate("another").slot.0;
        let batch: BatchId = "batch".to_owned().try_into().unwrap();
        let later: BatchId = "next".to_owned().try_into().unwrap();
        let deadline = Instant::now() + Duration::from_secs(60);
        let source = (Scope::Inquiry(9), host.clone());
        checks
            .hosts
            .insert(source.clone(), State::Checked(None, deadline));
        checks.admitted(9, &host, &batch);
        assert!(checks.accepted(&batch, &host));
        assert!(!checks.accepted(&batch, &other));
        assert!(!checks.accepted(&later, &host));
        assert!(!checks.hosts.contains_key(&source));
        for state in [
            State::Checked(Some("missing".into()), deadline),
            State::Checked(None, Instant::now()),
            State::Checking,
        ] {
            checks.hosts.insert(source.clone(), state);
            checks.admitted(9, &host, &later);
            assert!(!checks.accepted(&later, &host));
        }
        checks.invalidate();
        assert!(!checks.accepted(&batch, &host));
    }

    #[test]
    fn first_success_does_not_hide_other_free_learning_hosts() {
        let mut checks = Checks::default();
        let candidates = [candidate("first"), candidate("second"), candidate("third")];
        let scope = Scope::Batch("b-profile".to_owned().try_into().unwrap());
        let choose = |state: &mut Checks| {
            state.choose(
                scope.clone(),
                Kind::Pytest,
                Path::new("tools"),
                None,
                &candidates,
                &[],
            )
        };
        let Choice::Check(_, first) = choose(&mut checks) else {
            panic!()
        };
        checks.finish(*first, None);
        let Choice::Check(_, second) = choose(&mut checks) else {
            panic!()
        };
        let Choice::Check(_, third) = choose(&mut checks) else {
            panic!()
        };
        checks.finish(*third, Some("missing".into()));
        assert!(matches!(choose(&mut checks), Choice::Wait));
        checks.finish(*second, None);
        let Choice::Ready(selected) = choose(&mut checks) else {
            panic!()
        };
        assert_eq!(
            selected,
            [candidates[0].slot.0.clone(), candidates[1].slot.0.clone()].into()
        );
    }
    #[test]
    fn busy_compatible_runner_stays_in_the_plan_without_becoming_a_free_candidate() {
        let mut checks = Checks::default();
        let batch: BatchId = "active".to_owned().try_into().unwrap();
        let scope = Scope::Batch(batch);
        let free = candidate("free");
        let busy = candidate("busy");
        let incompatible = candidate("different");
        let hosts = [&free, &busy, &incompatible].map(|c| {
            let occupied = u32::from(c.slot != free.slot);
            HostStatus {
                host: c.slot.0.clone(),
                status: "ready".into(),
                slots: 1,
                occupied,
                free_slots: 1 - occupied,
                ssh_capacity: None,
                ssh_rejections: Default::default(),
                selected_calibration: None,
                calibration: None,
                reason: None,
            }
        });
        let until = Instant::now() + Duration::from_secs(60);
        for c in [&free, &busy, &incompatible] {
            let reason = (c.slot == incompatible.slot).then(|| "different profile".to_string());
            checks.hosts.insert(
                (scope.clone(), c.slot.0.clone()),
                State::Checked(reason, until),
            );
        }
        let choose = |checks: &mut Checks, candidates: &[Candidate]| {
            checks.choose(
                scope.clone(),
                Kind::Pytest,
                Path::new("tools"),
                None,
                candidates,
                &hosts,
            )
        };
        let Choice::Ready(group) = choose(&mut checks, std::slice::from_ref(&free)) else {
            panic!("the free runner can start");
        };
        assert_eq!(group, [free.slot.0.clone(), busy.slot.0.clone()].into());
        assert!(matches!(choose(&mut checks, &[]), Choice::Wait));
        checks.hosts.remove(&(scope.clone(), busy.slot.0.clone()));
        let Choice::Ready(group) = choose(&mut checks, std::slice::from_ref(&free)) else {
            panic!("the free runner is still eligible");
        };
        assert_eq!(group, [free.slot.0].into());
    }

    #[test]
    fn registration_change_discards_in_flight_tool_reply_and_old_matches() {
        let mut checks = Checks::default();
        let first = candidate("first");
        let choose = |state: &mut Checks| {
            state.choose(
                Scope::Inquiry(1),
                Kind::Ctest,
                Path::new("tools"),
                None,
                std::slice::from_ref(&first),
                &[],
            )
        };
        let Choice::Check(_, old) = choose(&mut checks) else {
            panic!()
        };
        checks.invalidate();
        let Choice::Check(_, new) = choose(&mut checks) else {
            panic!()
        };
        checks.finish(*old, None);
        assert!(matches!(choose(&mut checks), Choice::Wait));
        checks.finish(*new, None);
        assert!(matches!(choose(&mut checks), Choice::Ready(_)));
        checks.invalidate();
        assert!(matches!(choose(&mut checks), Choice::Check(..)));
    }
}
