//! Server timestamps for the first time a slot and work were jointly available.
//! Keep only the current frontier. Never carry waiting time across a change of focus.
use super::{BatchId, Slot};
use crate::learning::Candidate;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Availability {
    admitted: Option<(BatchId, u64)>,
    frontier: Option<(BatchId, u64)>,
    released: BTreeMap<Slot, u64>,
    free: BTreeMap<Slot, u64>,
}

impl Availability {
    pub fn no_slot(&mut self) {
        self.free.clear();
        self.released.clear();
    }

    pub fn admitted(&mut self, batch: &BatchId, at: u64) {
        self.admitted = Some((batch.clone(), at));
    }

    pub fn released(&mut self, slot: &Slot, at: u64) {
        self.free.remove(slot);
        self.released.insert(slot.clone(), at);
    }

    pub fn observe(
        &mut self,
        batch: &BatchId,
        generation: u64,
        candidates: &[Candidate],
        now: u64,
    ) {
        let continuing = self
            .frontier
            .as_ref()
            .is_some_and(|(id, g)| id == batch && *g == generation);
        let admitted = self
            .admitted
            .take()
            .filter(|(id, _)| id == batch)
            .map(|(_, at)| at);
        if !continuing {
            self.free.clear();
            self.frontier = Some((batch.clone(), generation));
        }
        let mut current = BTreeMap::new();
        for candidate in candidates.iter().filter(|c| !c.disk_wait) {
            let slot = &candidate.slot;
            let release = self.released.get(slot).copied();
            let at = match (admitted, release) {
                (Some(work), Some(free)) => work.max(free),
                (Some(work), None) => work,
                (None, Some(free)) if continuing => free,
                _ => self.free.get(slot).copied().unwrap_or(now),
            };
            current.insert(slot.clone(), at);
        }
        self.released.clear();
        self.free = current;
    }

    pub fn take(&mut self, slot: &Slot, fallback: u64) -> u64 {
        self.free.remove(slot).unwrap_or(fallback)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn later_condition_wins_and_new_generation_drops_prior_wait() {
        let batch: BatchId = "batch".to_owned().try_into().unwrap();
        let slot = ("host".to_owned().try_into().unwrap(), "worker".to_owned());
        let candidates = [Candidate {
            slot: slot.clone(),
            disk_wait: false,
        }];
        let mut times = Availability::default();
        for (admission, release) in [(100, 300), (300, 100)] {
            times.admitted(&batch, admission);
            times.released(&slot, release);
            times.observe(&batch, 1, &candidates, 400);
            times.observe(&batch, 1, &candidates, 500);
            assert_eq!(times.take(&slot, 600), 300);
        }
        times.released(&slot, 700);
        times.observe(&batch, 1, &candidates, 800);
        assert_eq!(times.take(&slot, 850), 700);
        times.released(&slot, 900);
        times.observe(&batch, 2, &candidates, 1000);
        assert_eq!(times.take(&slot, 1100), 1000);
        times.observe(&batch, 2, &candidates, 1200);
        times.observe(&batch, 2, &[], 1300);
        times.observe(&batch, 2, &candidates, 1400);
        assert_eq!(times.take(&slot, 1500), 1400);
    }
}
