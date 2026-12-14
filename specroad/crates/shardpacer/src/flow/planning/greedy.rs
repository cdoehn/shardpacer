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
    rows: Arc<[Row]>,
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
            rows: rows.into(),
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

    fn finish(&self, slot: usize, now: u128) -> u128 {
        self.free_at[slot].max(now) + self.queued[slot]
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

    pub fn take(&mut self, row: usize, slot: usize, now: u128) {
        let source = self.owner[row];
        let key = (self.rank[row], row);
        assert!(self.lanes[source].remove(&key));
        self.queued[source] -= u128::from(self.rows[row].cost[source].unwrap());
        self.free_at[slot] = now + u128::from(self.rows[row].cost[slot].unwrap());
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
                jobs.push((row, slot));
            }
        }
        (loads.len() > 1 && !jobs.is_empty()).then(|| Round {
            rows: self.rows.clone(),
            loads,
            jobs,
        })
    }

    pub fn apply(&mut self, change: Change, now: u128, deadline: Instant) -> bool {
        let mut loads = Vec::with_capacity(self.lanes.len());
        for slot in 0..self.lanes.len() {
            if Instant::now() >= deadline {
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
        if loads.iter().all(|&v| v < before) && Instant::now() < deadline {
            for (row, from, to) in change.moves {
                let k = (self.rank[row], row);
                self.lanes[from].remove(&k);
                self.lanes[to].insert(k);
                self.queued[from] -= u128::from(self.rows[row].cost[from].unwrap());
                self.queued[to] += u128::from(self.rows[row].cost[to].unwrap());
                self.owner[row] = to;
            }
            return true;
        }
        false
    }
}

pub(super) struct Round {
    rows: Arc<[Row]>,
    loads: Vec<u128>,
    jobs: Vec<(usize, usize)>,
}
pub(super) struct Change {
    moves: Vec<(usize, usize, usize)>,
}

impl Round {
    pub fn improve(&self, deadline: Instant) -> Option<Change> {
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
            if Instant::now() >= deadline {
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
        for (index, &(row, a)) in self.jobs.iter().enumerate() {
            let work = &self.rows[row].cost;
            let source = self.loads[a] - u128::from(work[a]?);
            for (b, cost) in work.iter().enumerate() {
                if Instant::now() >= deadline {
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
            for &(other, b) in &self.jobs[index + 1..] {
                if Instant::now() >= deadline {
                    return None;
                }
                if a == b {
                    continue;
                }
                let peer = &self.rows[other].cost;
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
}
