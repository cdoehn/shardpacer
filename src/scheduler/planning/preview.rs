//! A RAM offer changes transfer costs on one host. It never grants permission to start.
use super::{Engine, Program, greedy};
use crate::Result;
use crate::domain::{BatchId, BlockId, HostId};
use crate::runner::{prefetch::Binding, transport};
use rusqlite::Connection;
use std::collections::BTreeMap;
use std::ops::Range;

struct Host {
    lanes: Vec<usize>,
    direct: u64,
    lookup: u64,
    buffered: Option<usize>,
}

pub(super) struct Prices {
    pub generation: u64,
    source: String,
    hosts: BTreeMap<HostId, Host>,
    // The initial plan indexes selections that already have a comparable price.
    targets: BTreeMap<BlockId, (usize, String)>,
}

impl Prices {
    pub fn new(generation: u64) -> Self {
        Self {
            generation,
            source: String::new(),
            hosts: BTreeMap::new(),
            targets: BTreeMap::new(),
        }
    }

    pub fn host(&mut self, host: &HostId, lanes: Range<usize>, direct: u64, lookup: u64) {
        self.hosts.insert(
            host.clone(),
            Host {
                lanes: lanes.collect(),
                direct,
                lookup,
                buffered: None,
            },
        );
    }

    pub fn index(&mut self, block: BlockId, digest: String, row: usize) {
        self.targets.insert(block, (row, digest));
    }

    fn matches(
        &self,
        engine: &Engine,
        batch: &BatchId,
        focus: u64,
        program: &Program,
    ) -> Result<BTreeMap<HostId, usize>> {
        let limits = engine.store.transfers.block_limits();
        let mut matches = BTreeMap::new();
        if self.targets.is_empty()
            || !limits.prefetch
            || limits.ram_bytes == 0
            || limits.plan_generation != self.generation
        {
            return Ok(matches);
        }
        for (host, offer) in engine.runners.ready_previews() {
            if let Some(row) = self.matching_row(&host, &offer, batch, focus, program)? {
                matches.insert(host, row);
            }
        }
        Ok(matches)
    }

    pub(super) fn matching_row(
        &self,
        host: &HostId,
        offer: &Binding,
        batch: &BatchId,
        focus: u64,
        program: &Program,
    ) -> Result<Option<usize>> {
        let Some((row, digest)) = self.targets.get(&offer.block) else {
            return Ok(None);
        };
        if !self.hosts.contains_key(host) {
            return Ok(None);
        }
        let needed = transport::expected_preview(
            host,
            batch,
            program,
            &self.source,
            focus,
            self.generation,
            (&offer.block, digest),
        )?;
        Ok((offer == &needed).then_some(*row))
    }

    pub fn initialize(
        &mut self,
        rows: &mut [greedy::Row],
        engine: &Engine,
        db: &Connection,
        batch: &BatchId,
        focus: u64,
        program: &Program,
    ) -> Result<()> {
        if self.targets.is_empty() {
            return Ok(());
        }
        self.source = db.query_row(
            "SELECT source FROM batches WHERE batch_id=?",
            [batch.as_str()],
            |r| r.get(0),
        )?;
        let active = self.matches(engine, batch, focus, program)?;
        self.prepare(rows, &active);
        Ok(())
    }

    pub(super) fn prepare(&mut self, rows: &mut [greedy::Row], active: &BTreeMap<HostId, usize>) {
        for (host, h) in &mut self.hosts {
            h.buffered = active.get(host).copied();
            for (i, row) in rows.iter_mut().enumerate() {
                let setup = if h.buffered == Some(i) {
                    h.lookup
                } else {
                    h.direct
                };
                for &lane in &h.lanes {
                    if let Some(cost) = &mut row.cost[lane] {
                        *cost = cost.saturating_add(setup);
                    }
                }
            }
        }
    }

    pub(super) fn setup(&self, row: usize, costs: &mut [Option<u64>]) {
        for h in self.hosts.values() {
            let extra = if h.buffered == Some(row) {
                h.lookup
            } else {
                h.direct
            };
            for &lane in &h.lanes {
                if let Some(value) = &mut costs[lane] {
                    *value = value.saturating_add(extra);
                }
            }
        }
    }

    pub fn refresh(
        &mut self,
        plan: &mut greedy::Plan,
        engine: &Engine,
        batch: &BatchId,
        focus: u64,
        program: &Program,
    ) -> Result<bool> {
        if self.targets.is_empty() {
            return Ok(false);
        }
        let active = self.matches(engine, batch, focus, program)?;
        Ok(self.apply(plan, &active, u128::from(engine.clock.now().nanos)))
    }

    pub(super) fn apply(
        &mut self,
        plan: &mut greedy::Plan,
        active: &BTreeMap<HostId, usize>,
        now: u128,
    ) -> bool {
        let mut changed = false;
        for (host, h) in &mut self.hosts {
            let next = active.get(host).copied();
            if h.buffered == next {
                continue;
            }
            // A replacement may withdraw one discount and grant another in the same event.
            // Plan::reprice skips rows already taken, including those now running.
            if let Some(row) = h.buffered {
                changed |= plan.reprice(row, &h.lanes, h.lookup, h.direct, now);
            }
            if let Some(row) = next {
                changed |= plan.reprice(row, &h.lanes, h.direct, h.lookup, now);
            }
            h.buffered = next;
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use greedy::{Lane, Plan, Row};

    #[test]
    fn replace_or_revoke_an_offer_only_reprices_waiting_work_on_its_host() {
        let a: HostId = "alpha".to_owned().try_into().unwrap();
        let b: HostId = "beta".to_owned().try_into().unwrap();
        let mut prices = Prices::new(1);
        prices.host(&a, 0..2, 40, 5);
        prices.host(&b, 2..3, 10, 1);
        let lanes = [0, 0, 1].map(|host| Lane {
            host,
            free_at: 0,
            warm: false,
        });
        let mut rows = vec![
            Row {
                cost: vec![Some(90), Some(90), Some(900)],
                module: None,
            },
            Row {
                cost: vec![Some(80), Some(80), Some(800)],
                module: None,
            },
            Row {
                cost: vec![Some(700), Some(700), Some(60)],
                module: None,
            },
            Row {
                cost: vec![None; 3],
                module: None,
            },
        ];
        prices.prepare(&mut rows, &BTreeMap::new());
        let mut plan = Plan::build(rows, &lanes);
        let load = |p: &Plan| [0, 1, 2].map(|lane| p.queued_costs(lane).map_or(0, |pair| pair.0));
        assert_eq!(load(&plan), [130, 120, 70]);
        let mut active = BTreeMap::from([(a.clone(), 0)]);
        assert!(prices.apply(&mut plan, &active, 0));
        assert_eq!(load(&plan), [95, 120, 70]);
        active.insert(a.clone(), 1);
        assert!(prices.apply(&mut plan, &active, 0));
        assert_eq!(load(&plan), [130, 85, 70]);
        assert!(!prices.apply(&mut plan, &active, 0));
        plan.take(1, 1, 0);
        active.clear();
        assert!(!prices.apply(&mut plan, &active, 1));
        assert_eq!(load(&plan), [130, 0, 70]);
        active.insert(a, 3);
        active.insert(b, 2);
        assert!(prices.apply(&mut plan, &active, 1));
        assert_eq!(load(&plan), [130, 0, 61]);
        assert!(prices.apply(&mut plan, &BTreeMap::new(), 1));
        assert_eq!(load(&plan), [130, 0, 70]);
    }
}
