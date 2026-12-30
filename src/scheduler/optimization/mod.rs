//! Host-dependent list scheduling. A row is one indivisible execution unit.
use std::cmp::Reverse;
use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Instant;

#[derive(Clone, Debug)]
pub(super) struct Row {
    pub cost: Vec<Option<u64>>,
    pub module: Option<String>,
}

/// The predicted release of a slot includes previously granted work and its transfers.
pub(super) struct Lane {
    pub host: usize,
    pub free_at: u128,
    pub warm: bool,
}

pub(super) struct Plan {
    rows: Vec<Arc<Row>>,
    owner: Vec<usize>,
    rank: Vec<usize>,
    lanes: Vec<BTreeSet<(usize, usize)>>,
    queued: Vec<u128>,
    free_at: Vec<u128>,
}

impl Plan {
    pub fn build(rows: Vec<Row>, lanes: &[Lane]) -> Self {
        let mut order = Vec::with_capacity(rows.len());
        for (index, row) in rows.iter().enumerate() {
            // Several slots on one runner do not constitute a second host choice.
            let first = row
                .cost
                .iter()
                .enumerate()
                .filter_map(|(i, c)| c.map(|n| (n, i)))
                .min();
            let Some((best, slot)) = first else { continue };
            let second = row
                .cost
                .iter()
                .enumerate()
                .filter_map(|(i, c)| (lanes[i].host != lanes[slot].host).then_some(*c).flatten())
                .min();
            order.push((
                Reverse(second.is_none()),
                Reverse(second.unwrap_or(best) - best),
                Reverse(best),
                index,
            ));
        }
        // With one execution slot the sum is independent of order. Preserving
        // collection order also preserves the useful next prefetched block.
        if lanes.len() > 1 {
            order.sort_unstable();
        }
        let mut plan = Self {
            owner: vec![usize::MAX; rows.len()],
            rank: vec![0; rows.len()],
            lanes: vec![BTreeSet::new(); lanes.len()],
            queued: vec![0; lanes.len()],
            free_at: lanes.iter().map(|s| s.free_at).collect(),
            rows: rows.into_iter().map(Arc::new).collect(),
        };
        let mut last_module = vec![None; lanes.len()];
        for (rank, (_, _, _, row)) in order.into_iter().enumerate() {
            let item = &plan.rows[row];
            let slot = item
                .cost
                .iter()
                .enumerate()
                .filter_map(|(slot, n)| {
                    let cost = (*n)?;
                    let common =
                        item.module.is_some() && last_module[slot] == item.module.as_deref();
                    Some((
                        plan.free_at[slot] + plan.queued[slot] + u128::from(cost),
                        Reverse(common),
                        Reverse(lanes[slot].warm),
                        slot,
                    ))
                })
                .min()
                .expect("ranked unit has an eligible slot")
                .3;
            last_module[slot] = item.module.as_deref();
            plan.owner[row] = slot;
            plan.rank[row] = rank;
            plan.queued[slot] += u128::from(item.cost[slot].unwrap());
            plan.lanes[slot].insert((rank, row));
        }
        plan
    }

    pub fn assigned_cost(&self, row: usize, lane: usize) -> u64 {
        self.rows[row].cost[lane].expect("assigned row requires a target estimate")
    }

    #[cfg(test)]
    pub fn queued_costs(&self, lane: usize) -> Option<(u64, u64)> {
        let (_, row) = self.lanes[lane].last()?;
        Some((
            self.queued[lane].min(u128::from(u64::MAX)) as u64,
            self.rows[*row].cost[lane]?,
        ))
    }

    fn finish(&self, slot: usize, now: u128) -> u128 {
        self.free_at[slot].max(now) + self.queued[slot]
    }

    // Keep the normal dispatch as the reference even if it is stealing a
    // queued job. Remove that job from its old lane exactly once.
    pub fn learning_deadline(&self, row: usize, planned: usize, now: u128) -> u128 {
        let finish = (0..self.lanes.len())
            .map(|slot| {
                let other = self.without_row(row, slot, now);
                if slot == planned {
                    other + u128::from(self.assigned_cost(row, slot))
                } else {
                    other
                }
            })
            .max()
            .unwrap_or(now);
        finish + ((finish - now) / 10).max(1_000_000_000)
    }

    fn without_row(&self, row: usize, slot: usize, now: u128) -> u128 {
        let end = self.finish(slot, now);
        if self.owner[row] == slot {
            end - u128::from(self.assigned_cost(row, slot))
        } else {
            end
        }
    }

    pub fn fits_learning_deadline(
        &self,
        row: usize,
        slot: usize,
        now: u128,
        deadline: u128,
    ) -> bool {
        self.without_row(row, slot, now) + u128::from(self.assigned_cost(row, slot)) <= deadline
    }

    pub fn release(&mut self, slot: usize, now: u128) {
        self.free_at[slot] = now;
    }

    /// Take the highest-ranked assigned unit. An idle slot may take the last job
    /// on a busier lane when this reduces that job's predicted finish.
    pub fn next(&self, free: &[usize], now: u128) -> Option<(usize, usize)> {
        if let Some((_, row, slot)) = free
            .iter()
            .filter_map(|&slot| {
                self.lanes[slot]
                    .first()
                    .map(|&(rank, row)| (rank, row, slot))
            })
            .min()
        {
            return Some((row, slot));
        }
        let mut best = None;
        for (source, queue) in self.lanes.iter().enumerate() {
            let Some(&(_, row)) = queue.last() else {
                continue;
            };
            for &slot in free {
                let Some(cost) = self.rows[row].cost[slot] else {
                    continue;
                };
                let finish = now + u128::from(cost);
                // A still occupied lane with an expired release prediction
                // cannot beat an equally fast slot available right now.
                if let Some(gain) = self.finish(source, now).checked_sub(finish) {
                    let choice = (Reverse(gain), self.rank[row], row, slot);
                    if best.is_none_or(|old| choice < old) {
                        best = Some(choice);
                    }
                }
            }
        }
        best.map(|(_, _, row, slot)| (row, slot))
    }

    /// If normal dispatch would idle, a projection on an occupied lane
    /// must not hold back a runnable unit indefinitely. Keep measured plans
    /// intact and consider at most the head of each assigned queue.
    pub fn available_alternative(
        &self,
        free: &[usize],
        projected: impl Fn(usize, usize) -> bool,
    ) -> Option<(usize, usize)> {
        self.lanes
            .iter()
            .enumerate()
            .filter_map(|(source, queue)| {
                let &(rank, row) = queue.first()?;
                if !projected(row, source) {
                    return None;
                }
                let (time, slot) = free
                    .iter()
                    .filter_map(|&i| Some((self.rows[row].cost[i]?, i)))
                    .min()?;
                Some((rank, time, row, slot))
            })
            .min()
            .map(|(_, _, row, slot)| (row, slot))
    }

    pub fn assigned_slot(&self, row: usize) -> Option<usize> {
        let slot = self.owner[row];
        self.lanes
            .get(slot)?
            .contains(&(self.rank[row], row))
            .then_some(slot)
    }

    pub fn assigned(&self, slot: usize) -> impl Iterator<Item = usize> + '_ {
        self.lanes[slot].iter().map(|&(_, row)| row)
    }

    pub fn take(&mut self, row: usize, slot: usize, now: u128) {
        self.remove(row);
        self.free_at[slot] = now + u128::from(self.rows[row].cost[slot].unwrap());
    }

    /// The first item already paid the cost of starting the process.
    pub fn append(&mut self, row: usize, slot: usize, nanos: u64) {
        self.remove(row);
        self.free_at[slot] += u128::from(nanos);
    }

    fn remove(&mut self, row: usize) {
        let source = self.owner[row];
        let key = (self.rank[row], row);
        assert!(self.lanes[source].remove(&key));
        self.queued[source] -= u128::from(self.rows[row].cost[source].unwrap());
    }

    pub fn sample(&self, now: u128, deadline: Instant) -> Option<Round> {
        let mut loads = Vec::with_capacity(self.lanes.len());
        let mut jobs = Vec::new();
        // Keep preparation bounded even for very large batches.
        for (slot, queue) in self.lanes.iter().enumerate() {
            if Instant::now() >= deadline {
                return None;
            }
            loads.push(self.finish(slot, now));
            for &(_, row) in queue.iter().take(6) {
                jobs.push((row, slot, Arc::clone(&self.rows[row])));
            }
        }
        (loads.len() > 1 && !jobs.is_empty()).then_some(Round { loads, jobs })
    }

    /// Update one waiting unit when a comparable measurement arrives. Running
    /// work and unrelated entries retain their estimates and queue positions.
    pub fn reprice(&mut self, row: usize, slots: &[usize], old: u64, new: u64, now: u128) -> bool {
        let from = self.owner[row];
        let key = (self.rank[row], row);
        if old == new || from == usize::MAX || !self.lanes[from].remove(&key) {
            return false;
        }
        let work = Arc::make_mut(&mut self.rows[row]);
        self.queued[from] -= u128::from(work.cost[from].unwrap());
        for &slot in slots {
            if let Some(cost) = &mut work.cost[slot] {
                *cost = cost.saturating_sub(old).saturating_add(new);
            }
        }
        self.assign(row, from, now);
        true
    }

    /// The caller has verified the row is still pending. Unpriced work is
    /// absent from all queues until it receives its first comparable sample.
    pub fn measured(&mut self, row: usize, costs: Vec<Option<u64>>, now: u128) {
        let from = self.owner[row];
        if from != usize::MAX {
            assert!(self.lanes[from].remove(&(self.rank[row], row)));
            self.queued[from] -= u128::from(self.rows[row].cost[from].unwrap());
        }
        Arc::make_mut(&mut self.rows[row]).cost = costs;
        self.assign(row, from, now);
    }

    fn assign(&mut self, row: usize, from: usize, now: u128) {
        let work = &self.rows[row];
        let key = (self.rank[row], row);
        let target = work
            .cost
            .iter()
            .enumerate()
            .filter_map(|(slot, cost)| {
                Some((
                    self.free_at[slot].max(now) + self.queued[slot] + u128::from((*cost)?),
                    slot != from,
                    slot,
                ))
            })
            .min()
            .expect("waiting unit retains its eligible lanes")
            .2;
        self.queued[target] += u128::from(work.cost[target].unwrap());
        self.lanes[target].insert(key);
        self.owner[row] = target;
    }

    fn relocate(&mut self, row: usize, from: usize, to: usize) {
        let key = (self.rank[row], row);
        self.lanes[from].remove(&key);
        self.lanes[to].insert(key);
        self.queued[from] -= u128::from(self.rows[row].cost[from].unwrap());
        self.queued[to] += u128::from(self.rows[row].cost[to].unwrap());
        self.owner[row] = to;
    }

    pub fn apply_current(
        &mut self,
        change: Change,
        versions: (u64, u64),
        now: u128,
        deadline: Instant,
    ) -> bool {
        versions.0 == versions.1 && self.apply(change, now, deadline)
    }
    pub fn apply(&mut self, change: Change, now: u128, deadline: Instant) -> bool {
        self.apply_while(change, now, || Instant::now() < deadline)
    }

    fn apply_while(&mut self, change: Change, now: u128, in_time: impl Fn() -> bool) -> bool {
        let mut loads = Vec::with_capacity(self.lanes.len());
        for slot in 0..self.lanes.len() {
            if !in_time() {
                return false;
            }
            loads.push(self.finish(slot, now));
        }
        let before = loads.iter().max().copied().unwrap_or(0);
        for &(row, from, to) in &change.moves {
            if self.owner[row] != from || !self.lanes[from].contains(&(self.rank[row], row)) {
                return false;
            }
            let Some(cost) = self.rows[row].cost[to] else {
                return false;
            };
            loads[from] -= u128::from(self.rows[row].cost[from].unwrap());
            loads[to] += u128::from(cost);
        }
        if loads.iter().any(|&v| v >= before) || !in_time() {
            return false;
        }
        for &(row, from, to) in &change.moves {
            self.relocate(row, from, to);
        }
        // The queue is still exclusively held. Nothing can observe even a
        // partial swap if applying it crossed the budget.
        if !in_time() {
            for &(row, from, to) in change.moves.iter().rev() {
                self.relocate(row, to, from);
            }
            return false;
        }
        true
    }
}

// This comparison is deliberately excluded from production dispatch.
#[cfg(test)]
impl Plan {
    /// Only consider lanes with no other queued work. In particular neither
    /// row can change the membership or setup charge of a following bundle.
    pub fn sole_ready(&self, lane: usize, now: u128) -> Option<usize> {
        let queue = &self.lanes[lane];
        if queue.len() == 1 && self.free_at[lane] <= now {
            return Some(queue.first()?.1);
        }
        None
    }

    /// The caller holds the queue. Check both new costs before changing
    /// either assignment. Other lanes keep their original finish times.
    pub fn exchange_ready(&mut self, a: usize, b: usize, now: u128) -> bool {
        let (Some(x), Some(y)) = (self.sole_ready(a, now), self.sole_ready(b, now)) else {
            return false;
        };
        let (Some(xb), Some(ya)) = (self.rows[x].cost[b], self.rows[y].cost[a]) else {
            return false;
        };
        if a == b || xb.max(ya) > self.assigned_cost(x, a).max(self.assigned_cost(y, b)) {
            return false;
        }
        self.relocate(x, a, b);
        self.relocate(y, b, a);
        true
    }
}

pub(super) struct Round {
    loads: Vec<u128>,
    jobs: Vec<(usize, usize, Arc<Row>)>,
}

pub(super) struct Change {
    moves: Vec<(usize, usize, usize)>,
}

impl Round {
    pub fn improve(&self, deadline: Instant) -> Option<Change> {
        self.improve_while(|| Instant::now() < deadline)
    }

    fn improve_while(&self, in_time: impl Fn() -> bool) -> Option<Change> {
        let baseline = *self.loads.iter().max()?;
        // The unaffected maximum is the highest of at most the three busiest lanes.
        let mut top = [(0u128, usize::MAX); 3];
        for (slot, &load) in self.loads.iter().enumerate() {
            let mut entry = (load, slot);
            for v in &mut top {
                if entry > *v {
                    std::mem::swap(&mut entry, v);
                }
            }
            if !in_time() {
                return None;
            }
        }
        let better = |a: usize, b: usize, x: u128, y: u128| {
            x.max(y).max(
                top.iter()
                    .find(|(_, s)| *s != a && *s != b)
                    .map_or(0, |(n, _)| *n),
            ) < baseline
        };
        for (index, &(row, a, ref sampled)) in self.jobs.iter().enumerate() {
            let work = &sampled.cost;
            let source = self.loads[a] - u128::from(work[a]?);
            for (b, cost) in work.iter().enumerate() {
                if !in_time() {
                    return None;
                }
                if let Some(cost) = cost
                    && a != b
                    && better(a, b, source, self.loads[b] + u128::from(*cost))
                {
                    return Some(Change {
                        moves: vec![(row, a, b)],
                    });
                }
            }
            for &(other, b, ref paired) in &self.jobs[index + 1..] {
                if !in_time() {
                    return None;
                }
                if a == b {
                    continue;
                }
                let peer = &paired.cost;
                if let (Some(ab), Some(ba)) = (work[b], peer[a])
                    && better(
                        a,
                        b,
                        source + u128::from(ba),
                        self.loads[b] - u128::from(peer[b]?) + u128::from(ab),
                    )
                {
                    return Some(Change {
                        moves: vec![(row, a, b), (other, b, a)],
                    });
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn lanes(loads: &[u128]) -> Vec<Lane> {
        loads
            .iter()
            .enumerate()
            .map(|(host, &free_at)| Lane {
                host,
                free_at,
                warm: false,
            })
            .collect()
    }
    fn row(cost: &[Option<u64>]) -> Row {
        Row {
            cost: cost.to_vec(),
            module: None,
        }
    }
    #[test]
    fn only_a_projected_advantage_yields_to_an_idle_eligible_lane() {
        let mut plan = Plan::build(vec![row(&[Some(3), Some(8), None])], &lanes(&[0, 0, 0]));
        assert_eq!(plan.next(&[1, 2], 0), None);
        assert_eq!(plan.available_alternative(&[1, 2], |_, _| false), None);
        assert_eq!(plan.available_alternative(&[2], |_, _| true), None);
        let pick = plan.available_alternative(&[1, 2], |row, source| row == 0 && source == 0);
        assert_eq!(pick, Some((0, 1)));
        plan.take(0, 1, 0);
        assert_eq!(plan.next(&[0, 1, 2], 0), None);
        assert_eq!(plan.available_alternative(&[0, 1, 2], |_, _| true), None);
    }

    #[test]
    fn learning_counts_queued_work_without_charging_the_moved_row_twice() {
        let s = 1_000_000_000;
        let mut plan = Plan::build(
            vec![row(&[Some(8 * s), Some(9 * s)]), row(&[None, Some(7 * s)])],
            &lanes(&[0, 0]),
        );
        let limit = plan.learning_deadline(0, 0, 0);
        assert!(plan.fits_learning_deadline(0, 0, 0, limit));
        assert!(!plan.fits_learning_deadline(0, 1, 0, limit));
        plan.take(1, 1, 0);
        assert!(!plan.fits_learning_deadline(0, 1, 0, plan.learning_deadline(0, 0, 0)));
        plan.release(1, 0);
        assert!(plan.fits_learning_deadline(0, 1, 0, plan.learning_deadline(0, 0, 0)));
    }

    #[test]
    fn learning_tolerance_uses_the_remaining_time_at_dispatch() {
        let s = 1_000_000_000;
        let now = 100_000_000_000;
        for (baseline, allowed) in [(8 * s, 9 * s), (30 * s, 33 * s)] {
            let plan = Plan::build(
                vec![row(&[Some(baseline), Some(allowed), Some(allowed + 1)])],
                &lanes(&[0, 0, 0]),
            );
            let limit = plan.learning_deadline(0, 0, now);
            assert_eq!(limit, now + u128::from(allowed));
            assert!(plan.fits_learning_deadline(0, 1, now, limit));
            assert!(!plan.fits_learning_deadline(0, 2, now, limit));
        }
    }

    #[test]
    fn regret_reaches_the_exhaustive_two_host_reference() {
        let rows = [[8, 9], [7, 100], [7, 100]];
        let plan = Plan::build(
            rows.iter()
                .map(|n| row(&[Some(n[0]), Some(n[1])]))
                .collect(),
            &lanes(&[0, 0]),
        );
        let oracle = (0..1 << rows.len())
            .map(|mask| {
                let mut work = [0; 2];
                for (i, cost) in rows.iter().enumerate() {
                    let host = (mask >> i) & 1;
                    work[host] += cost[host];
                }
                work.into_iter().max().unwrap()
            })
            .min()
            .unwrap();
        assert_eq!(oracle, 14);
        assert_eq!(plan.owner, [1, 0, 0]);
        assert_eq!(plan.finish(0, 0).max(plan.finish(1, 0)), u128::from(oracle));
    }
    #[test]
    fn fixed_load_and_sole_eligible_host() {
        let rows = vec![
            row(&[Some(6), None]),
            row(&[Some(3), Some(14)]),
            row(&[Some(8), Some(4)]),
        ];
        let mut plan = Plan::build(rows, &lanes(&[0, 3]));
        assert_eq!(plan.owner, [0, 0, 1]);
        assert_eq!((plan.finish(0, 0), plan.finish(1, 0)), (9, 7));
        assert_eq!(plan.next(&[0], 0), Some((0, 0)));
        plan.take(0, 0, 0);
        assert_eq!(plan.next(&[1], 3), Some((2, 1)));
        plan.take(2, 1, 3);
        assert_eq!(plan.next(&[1], 7), None);
    }
    #[test]
    fn only_a_current_and_timely_swap_can_improve_the_rest_plan() {
        let make = || {
            Plan::build(
                [[1, 1], [1, 2], [2, 2], [2, 3]]
                    .map(|r| row(&[Some(r[0]), Some(r[1])]))
                    .to_vec(),
                &lanes(&[0, 0]),
            )
        };
        let deadline = Instant::now() + std::time::Duration::from_secs(2);
        let mut plan = make();
        let suggestion = || {
            make()
                .sample(0, deadline)
                .unwrap()
                .improve(deadline)
                .unwrap()
        };
        assert_eq!(plan.queued, [4, 3]);
        assert!(!plan.apply(suggestion(), 0, Instant::now()));
        let change = suggestion();
        let (taken, from, _) = change.moves[0];
        plan.take(taken, from, 0);
        assert!(!plan.apply(change, 0, deadline));
        let mut plan = make();
        let round = plan.sample(0, deadline).unwrap();
        assert!(round.improve(Instant::now()).is_none());
        assert!(plan.apply(round.improve(deadline).unwrap(), 0, deadline));
        assert_eq!(plan.queued, [3, 3]);
    }
    #[test]
    fn idle_peer_can_take_work_from_an_equally_fast_overdue_slot() {
        let plan = Plan::build(vec![row(&[Some(8), Some(8)])], &lanes(&[0, 0]));
        assert_eq!(plan.owner, [0]);
        assert_eq!(plan.next(&[1], 20), Some((0, 1)));
    }
    #[test]
    fn one_slot_preserves_collection_order_for_the_next_buffered_block() {
        let mut plan = Plan::build([1, 100, 5].map(|n| row(&[Some(n)])).into(), &lanes(&[0]));
        for expected in 0..3 {
            assert_eq!(plan.next(&[0], 0), Some((expected, 0)));
            plan.take(expected, 0, 0);
        }
    }
    #[test]
    fn cache_and_module_break_ties_only() {
        let mut slots = lanes(&[0, 0]);
        slots[1].warm = true;
        let mut plan = Plan::build(
            vec![row(&[Some(1), Some(1)]), row(&[Some(1), Some(8)])],
            &slots,
        );
        assert_eq!(plan.owner, [1, 0]);
        plan.release(0, 0);
        assert!(plan.sample(0, Instant::now()).is_none());
    }
    #[test]
    fn published_assignment_respects_generation_budget_and_the_last_clock_read() {
        let make = || {
            let plan = Plan::build(
                [[2, 4], [3, 6], [4, 5]]
                    .map(|r| row(&[Some(r[0]), Some(r[1])]))
                    .into(),
                &lanes(&[0, 0]),
            );
            assert_eq!(plan.owner, [1, 0, 0]);
            assert_eq!(plan.queued, [7, 4]);
            plan
        };
        let proposal = || Change {
            moves: vec![(0, 1, 0), (2, 0, 1)],
        };
        let now = Instant::now();
        for (budget, age, expected) in [(10, 11, false), (100, 11, true), (10, 9, true)] {
            let mut plan = make();
            assert_eq!(plan.apply_while(proposal(), 0, || age < budget), expected);
            assert_eq!(plan.queued, if expected { [5, 5] } else { [7, 4] });
        }
        let mut plan = make();
        let limit = now + std::time::Duration::from_secs(3);
        assert!(!plan.apply_current(proposal(), (3, 4), 0, limit));
        assert!(!plan.apply(
            Change {
                moves: vec![(1, 0, 1)]
            },
            0,
            limit
        ));
        let checks = std::cell::Cell::new(0);
        let before = (plan.owner.clone(), plan.lanes.clone(), plan.queued.clone());
        assert!(!plan.apply_while(proposal(), 0, || {
            checks.set(checks.get() + 1);
            checks.get() < 4
        }));
        assert_eq!(
            (plan.owner.clone(), plan.lanes.clone(), plan.queued.clone()),
            before
        );
        assert!(plan.apply_current(proposal(), (4, 4), 0, limit));
        assert_eq!(plan.queued, [5, 5]);
    }

    #[test]
    fn queued_cost_change_is_local_and_preserves_a_running_assignment() {
        let mut plan = Plan::build(
            vec![row(&[Some(3), Some(4)]), row(&[None, Some(12)])],
            &lanes(&[6, 0]),
        );
        let snapshot = plan
            .sample(0, Instant::now() + std::time::Duration::from_secs(1))
            .unwrap();
        let (first, host) = plan.next(&[1], 0).unwrap();
        assert_eq!((first, host), (1, 1));
        plan.take(first, host, 0);
        // H1 has six units left. H2 is actually ready early and can finish
        // the waiting unit in four, reducing the batch from nine to six.
        plan.release(1, 0);
        assert_eq!(plan.finish(0, 0), 9);
        let choice = plan.next(&[1], 0).unwrap();
        assert_eq!(choice, (0, 1));
        assert!(plan.reprice(0, &[0], 3, 24, 0));
        assert_eq!(plan.owner[0], 1);
        assert!(!plan.reprice(first, &[1], 12, 1, 0));
        let cold = &snapshot.jobs.iter().find(|j| j.0 == 0).unwrap().2;
        assert_eq!(cold.cost[0], Some(3));
        plan.take(choice.0, choice.1, 0);
        assert_eq!(plan.finish(0, 0).max(plan.finish(1, 0)), 6);
        assert!(plan.next(&[0, 1], 6).is_none());
    }

    #[test]
    fn ready_event_can_consume_the_live_plan_inside_each_background_budget() {
        use std::{sync::mpsc, time::Duration};
        for budget in [10, 100] {
            for available_last in [false, true] {
                let mut plan = Plan::build(
                    (0..400).map(|_| row(&[Some(5), Some(5)])).collect(),
                    &lanes(&[0, 0]),
                );
                let round = plan
                    .sample(0, Instant::now() + Duration::from_secs(1))
                    .unwrap();
                let (entered, working) = mpsc::sync_channel(0);
                let (dispatch, observed) = mpsc::sync_channel(0);
                std::thread::scope(|scope| {
                    let bg = scope.spawn(move || {
                        let count = std::cell::Cell::new(0);
                        round.improve_while(|| {
                            count.set(count.get() + 1);
                            if count.get() == 3 {
                                entered.send(()).unwrap();
                                observed.recv().unwrap();
                            }
                            // The controlled clock advances only as the actual search evaluates candidates.
                            count.get() < budget
                        })
                    });
                    working.recv().unwrap();
                    let free: &[usize] = if available_last { &[1] } else { &[0] };
                    let (row, slot) = plan.next(free, 0).unwrap();
                    plan.take(row, slot, 0);
                    dispatch.send(()).unwrap();
                    assert!(bg.join().unwrap().is_none());
                });
            }
        }
    }

    proptest::proptest! {
        #[test]
        fn dispatch_sequences_preserve_capacity_identity_and_generation(
            costs in proptest::collection::vec((1u64..100,1u64..100),1..60),
            events in proptest::collection::vec((0usize..2,proptest::bool::ANY),1..100)
        ) {
            let mut plan=Plan::build(costs.iter().map(|(a,b)|row(&[Some(*a),Some(*b)])).collect(),&lanes(&[0,0]));
            let mut occupied=[None;2];
            let mut seen=std::collections::BTreeSet::new();
            let mut version=0u64;
            for (slot,release) in events {
                let deadline=Instant::now()+std::time::Duration::from_secs(1);
                let sampled=version;
                let proposal=plan.sample(0,deadline).and_then(|r|r.improve(deadline));
                if release {occupied[slot]=None;plan.release(slot,0);version+=1;}
                if occupied[slot].is_none() && let Some((id,dest))=plan.next(&[slot],0) {
                    proptest::prop_assert_eq!(dest,slot);
                    proptest::prop_assert!(seen.insert(id) && occupied[dest].replace(id).is_none());
                    plan.take(id,dest,0);version+=1;
                }
                if let Some(change)=proposal {
                    let applied=plan.apply_current(change,(sampled,version),0,deadline);
                    proptest::prop_assert!(!applied || sampled==version);
                }
            }
            proptest::prop_assert_eq!(plan.lanes.iter().map(|l|l.len()).sum::<usize>()+seen.len(),costs.len());
        }
    }
}
