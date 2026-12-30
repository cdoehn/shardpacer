//! Prepare a batch's comparable host costs once and consume its assigned queues on slot events.
use super::optimization as greedy;
pub(super) mod bundle;
mod preview;
mod sparse;
use super::{Engine, Program, Queue, Slot};
use crate::domain::{BatchId, HostId, TestId};
use crate::learning;
use crate::pytest::Item;
use crate::runner::HostStatus;
use crate::{Error, Result};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

pub(crate) const BUDGET: &str = "optimizer_time_budget";
pub(crate) const SCHEMA:&str="
CREATE TABLE IF NOT EXISTS optimizer_policy(id INTEGER PRIMARY KEY CHECK(id=1),budget_ms INTEGER NOT NULL);
INSERT OR IGNORE INTO optimizer_policy VALUES(1,10);
CREATE INDEX IF NOT EXISTS measured_intervals ON learning_context(test,host,profile,environment);
CREATE TABLE IF NOT EXISTS execution_starts(attempt TEXT PRIMARY KEY REFERENCES attempts);
";

pub(super) type Available = BTreeMap<HostId, BTreeSet<String>>;
pub(super) struct Entry {
    collection_rank: i64,
    automatic: Option<bundle::Scope>,
    cold_function: Option<String>,
    unit: i64,
    pub ids: Vec<TestId>,
    cold: bool,
    learning: bool,
}
impl Entry {
    fn automatic_duration(&self, history: &BTreeMap<String, Measured>) -> Option<bundle::Work> {
        if self.cold {
            return None;
        }
        let [id] = self.ids.as_slice() else {
            return None;
        };
        Some((self.automatic?, history.get(id.as_str())?.nanos))
    }
}
pub(super) struct Agenda {
    batch: BatchId,
    generation: u64,
    topology: Vec<(HostId, u32, bool)>,
    previews: preview::Prices,
    pub(super) slots: Vec<(Slot, Option<String>)>,
    pub(super) entries: Vec<Entry>,
    remaining: BTreeMap<i64, usize>,
    pub(super) cold: BTreeSet<i64>,
    environment: String,
    histories: sparse::Histories,
    dirty: BTreeSet<usize>,
    rows_by_test: BTreeMap<String, (TestId, Vec<usize>)>,
    lanes_by_series: BTreeMap<(HostId, String), Vec<usize>>,
    lane_index: BTreeMap<Slot, usize>,
    pub(super) schedule: greedy::Plan,
}
pub(super) struct Pick {
    additional: Vec<i64>,
    pub unit: i64,
    pub ids: Vec<TestId>,
    pub known: Option<learning::Choice>,
    pub estimates: Option<BTreeMap<String, u64>>,
}

pub(super) struct Measured {
    pub(super) nanos: u64,
    order: (i64, i64),
    series: String,
    pub(super) overhead: Option<u64>,
    requested: bool,
    source: sparse::Source,
    learn: bool,
}

pub(super) fn history(
    db: &Connection,
    ids: &str,
    host: &HostId,
    profile: &str,
    env: &str,
) -> Result<BTreeMap<String, Measured>> {
    let mut query=db.prepare_cached(learning::identity::inputs!(
        "SELECT i.id,m.duration_ns,coalesce(k.requested,0),m.measured_ns,m.grant_seq,m.test FROM inputs i
        JOIN learning_latest m ON m.test=i.series AND m.host=?2 AND m.profile=?3 AND m.environment=?4
        LEFT JOIN learning_marks k ON k.test=m.test AND k.host=m.host AND k.profile=m.profile AND k.environment=m.environment"
    ))?;
    let mut result = BTreeMap::new();
    for row in query.query_map(params![ids, host.as_str(), profile, env], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, u64>(1)?,
            r.get::<_, bool>(2)?,
            (r.get(3)?, r.get(4)?),
            r.get(5)?,
        ))
    })? {
        let (id, nanos, requested, order, series) = row?;
        result.insert(
            id,
            Measured {
                nanos,
                order,
                series,
                overhead: None,
                requested,
                source: sparse::Source::Local,
                learn: requested,
            },
        );
    }
    // Members of one session share startup and delivery. A later member's
    // grant-to-result interval also contains its predecessors' runtimes.
    // Subtract the complete session's measured work exactly once.
    let mut elapsed=db.prepare_cached(learning::identity::inputs!(
      ", matched(test,leader) AS MATERIALIZED (
        SELECT i.id,coalesce(p.leader,c.attempt) FROM inputs i
        JOIN learning_latest m ON m.test=i.series AND m.host=?2 AND m.profile=?3 AND m.environment=?4
        JOIN learning_context c ON c.rowid=m.grant_seq AND c.test=m.test AND c.runtime_version=1
        LEFT JOIN runner_parts p ON p.attempt=c.attempt),
      leaders AS MATERIALIZED (SELECT DISTINCT leader FROM matched),
      members(leader,attempt) AS (
        SELECT l.leader,p.attempt FROM leaders l JOIN runner_parts p ON p.leader=l.leader
        UNION ALL SELECT l.leader,l.leader FROM leaders l WHERE NOT EXISTS(SELECT 1 FROM runner_parts p WHERE p.leader=l.leader)),
      spans AS (
        SELECT u.leader,max(0,max(json_extract(r.durable,'$.nanos'))-min(json_extract(a.ready,'$.nanos'))-total(json_extract(t.runtime,'$.nanos'))) AS overhead
        FROM members u JOIN attempts a ON a.attempt_id=u.attempt LEFT JOIN results r ON r.attempt_id=u.attempt LEFT JOIN timings t ON t.attempt_id=u.attempt
        GROUP BY u.leader HAVING count(*)=count(CASE WHEN json_extract(t.runtime,'$.quality')='measured'
          AND json_extract(r.delivery,'$.outcome') IN ('passed','failed') AND json_extract(r.durable,'$.domain')=json_extract(a.ready,'$.domain')
          AND json_extract(r.durable,'$.nanos')>=json_extract(a.ready,'$.nanos') THEN 1 END)
          AND count(DISTINCT json_extract(r.durable,'$.domain'))=1)
      SELECT m.test,s.overhead FROM matched m JOIN spans s USING(leader)"))?;
    for row in elapsed.query_map(params![ids, host.as_str(), profile, env], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?))
    })? {
        let (id, n) = row?;
        if let Some(value) = result.get_mut(&id) {
            value.overhead = Some(n.round() as u64);
        }
    }
    Ok(result)
}

type Series = (HostId, String, String);
type LiveCosts = BTreeMap<Series, BTreeMap<String, Measured>>;

/// A running attempt on a new runner still has a forecast. Query other
/// classes only for the missing IDs, once per environment and observation.
/// Never feed these in-memory prices to evidence, cutoffs or tail copies.
pub(super) fn live_costs(
    db: &Connection,
    series: BTreeMap<Series, BTreeSet<String>>,
) -> Result<LiveCosts> {
    let mut result = LiveCosts::new();
    let mut gaps = BTreeMap::<String, BTreeMap<sparse::Class, BTreeSet<String>>>::new();
    for (key, ids) in series {
        let samples = history(db, &serde_json::to_string(&ids)?, &key.0, &key.1, &key.2)?;
        if samples.len() < ids.len() {
            let missing = ids
                .into_iter()
                .filter(|id| !samples.contains_key(id))
                .collect();
            gaps.entry(key.2.clone())
                .or_default()
                .insert((key.0.clone(), key.1.clone()), missing);
        }
        result.insert(key, samples);
    }
    for (env, missing) in gaps {
        let ids = missing.values().flatten().collect::<BTreeSet<_>>();
        let mut prices = sparse::references(db, &env, &serde_json::to_string(&ids)?)?;
        for key in missing.keys() {
            prices.entry(key.clone()).or_default();
        }
        sparse::estimate(db, &env, &mut prices)?;
        for ((host, profile), ids) in missing {
            let items = prices.get_mut(&(host.clone(), profile.clone())).unwrap();
            let target = result.get_mut(&(host, profile, env.clone())).unwrap();
            for id in ids {
                if let Some(value) = items.remove(&id) {
                    target.insert(id, value);
                }
            }
        }
    }
    Ok(result)
}

/// Estimate the whole interval from a bound grant through its durable result.
pub(super) fn durable_cost(
    db: &Connection,
    test: &TestId,
    host: &HostId,
    class: &str,
    env: &str,
) -> Result<Option<u64>> {
    let ids = serde_json::to_string(&[test])?;
    Ok(history(db, &ids, host, class, env)?
        .get(test.as_str())
        .and_then(|sample| {
            sample
                .overhead
                .map(|overhead| sample.nanos.saturating_add(overhead))
        }))
}

fn topology(hosts: &[HostStatus]) -> Vec<(HostId, u32, bool)> {
    hosts
        .iter()
        .filter(|h| matches!(h.status.as_str(), "ready" | "disk_reserve"))
        .map(|h| (h.host.clone(), h.slots, h.status == "disk_reserve"))
        .collect()
}

fn fixed(db: &Connection, slot: &Slot, clock: &crate::clock::Stamp) -> Result<u64> {
    let running: Option<(Option<f64>, String)> = db
        .prepare_cached(
            "SELECT sum(m.duration_ns),a.ready FROM runner_bookings b
        JOIN runner_parts p ON p.leader=b.attempt JOIN attempts a ON a.attempt_id=p.attempt
        LEFT JOIN learning_context c ON c.attempt=p.attempt LEFT JOIN learning_latest m
        ON c.runtime_version=1 AND m.test=c.test AND m.host=c.host AND m.profile=c.profile AND m.environment=c.environment
        WHERE b.active AND b.host=?1 AND b.slot=?2 GROUP BY b.attempt",
        )?
        .query_row(params![slot.0.as_str(), slot.1], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .optional()?;
    let Some((Some(estimate), raw)) = running else {
        return Ok(0);
    };
    let start: crate::clock::Stamp = serde_json::from_str(&raw)?;
    let elapsed = if start.domain == clock.domain {
        clock.nanos.saturating_sub(start.nanos)
    } else {
        0
    };
    Ok((estimate.ceil() as u64).saturating_sub(elapsed))
}

impl Agenda {
    pub fn load(
        engine: &Engine,
        db: &Connection,
        batch: &BatchId,
        generation: u64,
        program: &Program,
        hosts: &[HostStatus],
        available: &Available,
    ) -> Result<Self> {
        let source = engine.verified_source(&program.snapshot)?;
        let prefix = crate::domain::IdentityPrefix::new(
            &source.snapshot.manifest.source,
            &source.identity,
            program.fingerprint.adapter().id(),
        )?;
        let env = learning::environment(&program.fingerprint)?;
        let mut query=db.prepare_cached("SELECT u.unit_no,u.items,t.unit_no IS NOT NULL,
            NOT c.single_session AND NOT EXISTS(SELECT 1 FROM grouped_members g
            WHERE g.batch_id=u.batch_id AND g.selector=json_extract(u.items,'$[0].nodeid')),
            (SELECT m.collection_rank FROM batch_members m WHERE m.batch_id=u.batch_id AND m.selector=json_extract(u.items,'$[0].nodeid'))
            FROM prepared_units u JOIN batch_contexts c USING(batch_id)
            LEFT JOIN pytest_retries t USING(batch_id,unit_no) WHERE u.batch_id=? AND u.state='ready'
            AND (t.available_ms IS NULL OR t.available_ms<=unixepoch('subsec')*1000)
            AND NOT EXISTS(SELECT 1 FROM learning_replacements x JOIN runner_parts p ON p.attempt=x.attempt WHERE p.leader=t.previous_leader)
            ORDER BY u.unit_no")?;
        let limits = engine.store.transfers.block_limits();
        let mut members = Vec::new();
        let mut unique = BTreeSet::new();
        for row in query.query_map([batch.as_str()], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, bool>(2)?,
                r.get::<_, bool>(3)?,
                r.get::<_, Option<i64>>(4)?,
            ))
        })? {
            let (unit, raw, retry, independent, rank) = row?;
            let items: Vec<Item> = serde_json::from_str(&raw)?;
            let module = items
                .first()
                .and_then(|i| i.compatible_module.clone())
                .filter(|m| {
                    items
                        .iter()
                        .all(|i| i.compatible_module.as_ref() == Some(m))
                });
            let ids = items
                .iter()
                .map(|i| prefix.id(&i.logical_path, &i.identity_parameters(&program.occurrence)))
                .collect::<Result<Vec<_>>>()?;
            unique.extend(ids.iter().map(|id| id.as_str().to_owned()));
            let automatic = match (&program.fingerprint, items.as_slice()) {
                (_, _) if retry || !independent || module.is_none() => None,
                (crate::adapter::Environment::Pytest(_), [_]) if rank.is_some() => {
                    Some(bundle::Scope::Pytest)
                }
                (crate::adapter::Environment::AndroidJvm(build), [item]) => {
                    build.task_index(item).map(bundle::Scope::Gradle)
                }
                _ => None,
            };
            members.push((unit, ids, module, retry, items, automatic, rank));
        }
        let all = serde_json::to_string(&unique)?;
        let topology = topology(hosts);
        let ready = topology.iter().any(|(_, _, disk)| !*disk);
        let now = engine.clock.now();
        let mut slots = Vec::new();
        let mut lanes = Vec::new();
        let mut previews = preview::Prices::new(limits.plan_generation);
        let mut histories = BTreeMap::new();
        let mut lanes_by_series = BTreeMap::<_, Vec<_>>::new();

        for (host_index, (host, limit, disk)) in topology.iter().enumerate() {
            if *disk && ready {
                continue;
            }
            let mut configured = db.prepare_cached(
                "SELECT worker FROM learning_classes WHERE host=? AND worker<>''",
            )?;
            let special = configured
                .query_map([host.as_str()], |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<BTreeSet<_>>>()?;
            let mut workers = BTreeSet::new();
            for w in &special {
                if w.strip_prefix("worker-")
                    .and_then(|s| s.parse::<u32>().ok())
                    .is_some_and(|n| n > 0 && n <= *limit)
                {
                    workers.insert(w.clone());
                }
            }
            // Even a very high configured limit needs at most one generic slot per unit, plus incumbents.
            // A full host is absent from the free-capacity map. Keep each
            // occupied lane so a later high-numbered release can take work.
            let used = available.get(host).map_or(*limit as usize, BTreeSet::len);
            for w in (1..=*limit)
                .map(|i| format!("worker-{i}"))
                .filter(|w| !special.contains(w))
                .take(members.len().max(1).saturating_add(used))
            {
                workers.insert(w);
            }
            let (warm, setup, lookup) =
                engine
                    .runners
                    .source_hint(host, &program.snapshot, source.distinct_bytes);
            previews.host(
                host,
                slots.len()..slots.len() + workers.len(),
                setup,
                lookup,
            );
            for worker in workers {
                let slot = (host.clone(), worker);
                let profile = learning::profile(db, &slot)?;
                if let Some(key) = &profile {
                    let k = (host.clone(), key.clone());
                    lanes_by_series
                        .entry(k.clone())
                        .or_default()
                        .push(slots.len());
                    if let std::collections::btree_map::Entry::Vacant(entry) = histories.entry(k) {
                        entry.insert(history(db, &all, host, key, &env)?);
                    }
                }
                let busy = available
                    .get(host)
                    .is_none_or(|used| used.contains(&slot.1));
                let delay = if busy { fixed(db, &slot, &now)? } else { 0 };
                lanes.push(greedy::Lane {
                    host: host_index,
                    free_at: u128::from(now.nanos) + u128::from(delay),
                    warm,
                });

                slots.push((slot, profile));
            }
        }
        if histories
            .values()
            .any(|samples| samples.len() < unique.len())
        {
            sparse::estimate(db, &env, &mut histories)?;
        }
        sparse::targets(db, &env, &all, &mut histories)?;
        let mut cold = BTreeSet::new();
        let mut remaining = BTreeMap::new();
        let mut rows_by_test = BTreeMap::<_, (TestId, Vec<_>)>::new();
        let mut pending = BTreeMap::<TestId, Vec<usize>>::new();
        let mut entries = Vec::with_capacity(members.len());
        let mut rows = Vec::with_capacity(members.len());
        for (unit, ids, module, retry, items, automatic, rank) in members {
            let (costs, learning) = sparse::costs(&slots, &histories, &ids);
            let missing = retry || costs.iter().all(Option::is_none);
            if missing {
                cold.insert(unit);
                if !retry {
                    for id in &ids {
                        pending.entry(id.clone()).or_default().push(entries.len());
                    }
                }
            } else {
                let (block, selection) =
                    crate::runner::transport::preview_selection(batch, unit, limits, &items)?;
                previews.index(block, crate::domain::digest(&selection), entries.len());
                for id in &ids {
                    let measured = histories
                        .values()
                        .find_map(|h| h.get(id.as_str()))
                        .expect("priced test");
                    rows_by_test
                        .entry(measured.series.clone())
                        .or_insert_with(|| (id.clone(), Vec::new()))
                        .1
                        .push(entries.len());
                }
            }
            remaining.insert(unit, entries.len());
            rows.push(greedy::Row {
                cost: if missing {
                    vec![None; lanes.len()]
                } else {
                    costs
                },
                module,
            });
            let cold_function = (limits.bundle_unmeasured
                && missing
                && automatic == Some(bundle::Scope::Pytest)
                && items[0]
                    .parameters
                    .values()
                    .any(|p| p.kind != "pytest_indices"))
            .then(|| items[0].logical_path.clone());
            entries.push(Entry {
                collection_rank: rank.unwrap_or(unit),
                automatic,
                cold_function,
                unit,
                ids,
                cold: missing,
                learning,
            });
        }
        if !pending.is_empty() {
            let ids = serde_json::to_string(&pending.keys().collect::<Vec<_>>())?;
            let mut query = db.prepare_cached(learning::identity::inputs!(
                "SELECT id,series FROM inputs WHERE series IS NOT NULL"
            ))?;
            let mut keys = query.query([ids])?;
            while let Some(row) = keys.next()? {
                let test = TestId::try_from(row.get::<_, String>(0)?)?;
                let rows = pending.remove(&test).unwrap();
                rows_by_test
                    .entry(row.get(1)?)
                    .or_insert_with(|| (test, Vec::new()))
                    .1
                    .extend(rows);
            }
        }
        previews.initialize(&mut rows, engine, db, batch, generation, program)?;
        Ok(Self {
            batch: batch.clone(),
            generation,
            topology,
            previews,
            lane_index: slots
                .iter()
                .enumerate()
                .map(|(i, (slot, _))| (slot.clone(), i))
                .collect(),
            slots,
            histories,
            dirty: BTreeSet::new(),
            environment: env,
            rows_by_test,
            lanes_by_series,
            entries,
            remaining,
            cold,
            schedule: greedy::Plan::build(rows, &lanes),
        })
    }

    pub fn current(
        &self,
        batch: &BatchId,
        generation: u64,
        hosts: &[HostStatus],
        first: i64,
        plan_generation: u64,
    ) -> bool {
        &self.batch == batch
            && self.generation == generation
            && self.topology == topology(hosts)
            && self.remaining.contains_key(&first)
            && self.previews.generation == plan_generation
    }

    pub fn refresh(&mut self, engine: &Engine, program: &Program, db: &Connection) -> Result<bool> {
        let repriced = self.refresh_measurements(db, engine.clock.now().nanos)?;
        Ok(self.previews.refresh(
            &mut self.schedule,
            engine,
            &self.batch,
            self.generation,
            program,
        )? || repriced)
    }

    /// Keep the greedy row. Only the required first run can fill a learning
    /// gap, and only on a free lane with prices for the entire execution unit.
    fn prefer_learning_slot(&self, row: usize, planned: usize, free: &[usize], now: u128) -> usize {
        let ids = &self.entries[row].ids;
        let mut deadline = None;
        let score_for = |lane: usize| {
            let (slot, profile) = &self.slots[lane];
            let history = self.histories.get(&(slot.0.clone(), profile.clone()?))?;
            ids.iter()
                .try_fold((0, 0, true), |(requests, gaps, priced), id| {
                    let m = history.get(id.as_str())?;
                    Some((
                        requests + usize::from(m.requested),
                        gaps + usize::from(m.learn),
                        priced && m.source != sparse::Source::Provisional,
                    ))
                })
        };
        // Rank the original lane first so equal scores preserve the plan.
        let (requests, gaps, reference_known) = score_for(planned).unwrap_or_default();
        let mut best = (requests, gaps);
        let mut choice = planned;
        for &lane in free {
            if lane == planned {
                continue;
            }
            let Some((requests, gaps, priced)) = score_for(lane) else {
                continue;
            };
            let score = (requests, gaps);
            if score > best {
                if requests == 0 && reference_known && priced {
                    let end = *deadline
                        .get_or_insert_with(|| self.schedule.learning_deadline(row, planned, now));
                    if !self.schedule.fits_learning_deadline(row, lane, now, end) {
                        continue;
                    }
                }
                best = score;
                choice = lane;
            }
        }
        choice
    }

    fn session_rows(
        &self,
        row: usize,
        slot: usize,
        limits: crate::transfer::BundleLimits,
    ) -> Vec<usize> {
        let (worker, series) = &self.slots[slot];
        let Some(profile) = series else {
            return vec![row];
        };
        let history = &self.histories[&(worker.0.clone(), profile.clone())];
        let assigned =
            std::iter::once(row).chain(self.schedule.assigned(slot).filter(|&i| i != row));
        let mut rows = bundle::prefix(assigned, limits, |i| {
            self.entries[i].automatic_duration(history)
        });
        bundle::execution_order(&mut rows, &self.entries);
        rows
    }

    /// The monitor walks the assigned lane once, using the same execution
    /// boundaries as dispatch. It never consumes or rearranges a live row.
    pub(super) fn queued_costs(
        &self,
        slot: usize,
        limits: crate::transfer::BundleLimits,
    ) -> Option<(u64, u64)> {
        let (worker, series) = &self.slots[slot];
        let history = self.histories.get(&(worker.0.clone(), series.clone()?))?;
        let rows = self.schedule.assigned(slot).map(|row| {
            (
                self.schedule.assigned_cost(row, slot),
                self.entries[row].automatic_duration(history),
            )
        });
        bundle::forecast(rows, limits)
    }

    /// A preview never reserves work. Dispatch rechecks the plan and the
    /// transfer layer compares the exact ordered selectors before handoff.
    pub(super) fn preview_units(
        &self,
        batch: &str,
        unit: i64,
        host: &str,
        limits: crate::transfer::BlockLimits,
    ) -> Vec<i64> {
        if self.batch.as_str() != batch {
            return vec![];
        }
        let Some(&row) = self.remaining.get(&unit) else {
            return vec![];
        };
        let Some(slot) = self
            .slots
            .iter()
            .enumerate()
            .find_map(|(lane, ((h, _), _))| {
                (h.as_str() == host && self.schedule.assigned(lane).next() == Some(row))
                    .then_some(lane)
            })
        else {
            return vec![];
        };
        self.session_rows(row, slot, limits.session())
            .into_iter()
            .take(limits.max_tests as usize)
            .map(|i| self.entries[i].unit)
            .collect()
    }

    pub fn pick(
        &mut self,
        available: &Available,
        now: u64,
        limits: crate::transfer::BundleLimits,
    ) -> Option<Pick> {
        let free: Vec<_> = self
            .slots
            .iter()
            .enumerate()
            .filter_map(|(i, (slot, _))| {
                available
                    .get(&slot.0)
                    .is_some_and(|used| !used.contains(&slot.1))
                    .then_some(i)
            })
            .collect();
        let selected = self.schedule.next(&free, u128::from(now)).or_else(|| {
            self.schedule.available_alternative(&free, |row, lane| {
                let (slot, Some(profile)) = &self.slots[lane] else {
                    return false;
                };
                let costs = &self.histories[&(slot.0.clone(), profile.clone())];
                self.entries[row]
                    .ids
                    .iter()
                    .any(|id| costs[id.as_str()].source != sparse::Source::Local)
            })
        });
        if let Some((row, slot)) = selected {
            let slot = if self.entries[row].learning {
                self.prefer_learning_slot(row, slot, &free, u128::from(now))
            } else {
                slot
            };
            let (worker, series) = &self.slots[slot];
            let profile = series.as_ref().expect("comparable series");
            let history = &self.histories[&(worker.0.clone(), profile.clone())];
            let rows = self.session_rows(row, slot, limits);
            let head = rows[0];
            let unit = self.entries[head].unit;
            let mut ids = Vec::new();
            let mut additional = Vec::new();
            for index in rows {
                let entry = &self.entries[index];
                if index == head {
                    self.schedule.take(head, slot, u128::from(now));
                } else {
                    self.schedule
                        .append(index, slot, history[entry.ids[0].as_str()].nanos);
                    additional.push(entry.unit);
                }
                self.remaining.remove(&entry.unit);
                ids.extend(entry.ids.iter().cloned());
            }
            let learners = ids
                .iter()
                .filter(|id| history[id.as_str()].learn)
                .cloned()
                .collect();
            let estimates = (ids.len() > 1).then(|| {
                ids.iter()
                    .map(|id| (id.as_str().to_owned(), history[id.as_str()].nanos))
                    .collect()
            });
            return Some(Pick {
                unit,
                additional,
                ids,
                known: Some(learning::Choice::planned(
                    worker.clone(),
                    profile.clone(),
                    learners,
                )),
                estimates,
            });
        }
        self.first_run(limits, free.len())
    }

    pub fn update_timing(&mut self, changed: &learning::UpdatedTiming, now: u64) -> bool {
        if self.environment != changed.environment {
            return false;
        }
        let Some((test, rows)) = self.rows_by_test.get(&changed.series) else {
            return false;
        };
        let key = (changed.host.clone(), changed.profile.clone());
        // The usual case is completion of an already dispatched unit. A
        // different batch may also finish the same test while it is queued.
        if !rows
            .iter()
            .any(|&i| self.remaining.contains_key(&self.entries[i].unit))
            || !self.histories.contains_key(&key)
        {
            return false;
        }
        if rows.iter().any(|&i| self.entries[i].cold)
            || self.histories.values().any(|h| {
                h.get(test.as_str())
                    .is_some_and(|m| m.source != sparse::Source::Local || m.learn)
            })
        {
            self.dirty.extend(
                rows.iter()
                    .copied()
                    .filter(|&i| self.remaining.contains_key(&self.entries[i].unit)),
            );
            return true;
        }
        let Some(value) = self
            .histories
            .get_mut(&key)
            .and_then(|h| h.get_mut(test.as_str()))
        else {
            return false;
        };
        if value.source == sparse::Source::Local && value.order >= changed.order {
            return false;
        }
        let old = std::mem::replace(&mut value.nanos, changed.nanos);
        value.order = changed.order;
        value.source = sparse::Source::Local;
        value.learn = false;
        value.requested = false;
        let mut updated = false;
        for &row in rows {
            updated |= self.schedule.reprice(
                row,
                &self.lanes_by_series[&key],
                old,
                changed.nanos,
                u128::from(now),
            );
        }
        updated
    }
    pub fn released(&mut self, slot: &Slot, now: u64) {
        if let Some(&lane) = self.lane_index.get(slot) {
            self.schedule.release(lane, u128::from(now));
        }
    }
}

impl Queue {
    fn publish(
        &mut self,
        change: greedy::Change,
        version: u64,
        now: u64,
        deadline: Instant,
    ) -> bool {
        !self.stopped
            && self.agenda.as_mut().is_some_and(|a| {
                a.schedule.apply_current(
                    change,
                    (version, self.plan_version),
                    u128::from(now),
                    deadline,
                )
            })
    }
}
impl Engine {
    pub(super) fn improve(self: &Arc<Self>, q: &mut Queue) {
        let budget = self.budget_ms.load(Ordering::Acquire);
        if budget == 0
            || q.searched_version == Some(q.plan_version)
            || self.searching.swap(true, Ordering::AcqRel)
        {
            return;
        }
        q.searched_version = Some(q.plan_version);
        let search = self.store.span();
        let Some(deadline) = Instant::now().checked_add(Duration::from_millis(budget)) else {
            self.searching.store(false, Ordering::Release);
            return;
        };
        let Some(round) = q.agenda.as_ref().and_then(|a| {
            a.schedule
                .sample(u128::from(self.clock.now().nanos), deadline)
        }) else {
            self.searching.store(false, Ordering::Release);
            return;
        };
        let batch = q.agenda.as_ref().unwrap().batch.clone();
        let version = q.plan_version;
        let engine = Arc::clone(self);
        std::thread::spawn(move || {
            if let Some(change) = round.improve(deadline)
                && let Ok(mut q) = engine.queue.try_lock()
                && q.publish(change, version, engine.clock.now().nanos, deadline)
            {
                q.epoch = q.epoch.wrapping_add(1);
                engine.wake.notify_one();
            }
            search.record(
                &engine.store,
                crate::profile::Target {
                    batch: batch.as_str(),
                    ..Default::default()
                },
                "scheduler_search",
                crate::profile::Detail {
                    plan: Some(version),
                    ..Default::default()
                },
            );
            engine.searching.store(false, Ordering::Release);
            let mut queue = engine.queue.lock().unwrap();
            if !queue.stopped && queue.searched_version != Some(queue.plan_version) {
                queue.epoch = queue.epoch.wrapping_add(1);
                engine.wake.notify_one();
            }
        });
    }

    pub(crate) fn inventory_changed(&self) {
        let mut q = self.queue.lock().unwrap();
        q.agenda = None;
        q.worker_classes.clear();
        q.checks.invalidate();
        q.plan_version = q.plan_version.wrapping_add(1);
        q.epoch = q.epoch.wrapping_add(1);
        self.wake.notify_one();
    }
}

impl crate::store::Store {
    pub(crate) fn optimizer_budget(&self, value: Option<&str>) -> Result<u64> {
        if let Some(raw) = value {
            let ms = raw
                .parse::<u64>()
                .ok()
                .filter(|n| {
                    *n <= i64::MAX as u64
                        && Instant::now()
                            .checked_add(Duration::from_millis(*n))
                            .is_some()
                })
                .ok_or_else(|| {
                    Error::Invalid("optimizer_time_budget requires nonnegative milliseconds".into())
                })?;
            self.write(move |db| {
                db.execute("UPDATE optimizer_policy SET budget_ms=? WHERE id=1", [ms])?;
                Ok(())
            })?;
            if let Some(engine) = self.scheduler.get().and_then(std::sync::Weak::upgrade) {
                engine.budget_ms.store(ms, Ordering::Release);
                engine.inventory_changed();
            }
            Ok(ms)
        } else {
            Ok(self.read()?.query_row(
                "SELECT budget_ms FROM optimizer_policy WHERE id=1",
                [],
                |row| row.get(0),
            )?)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn forecast_restores_transfer_time_for_each_crossed_or_discarded_buffer() {
        use crate::domain::digest;
        use crate::runner::prefetch::Binding;
        let program = Program {
            git_revision: None,
            snapshot: digest(b"code").try_into().unwrap(),
            python: "python".into(),
            occurrence: "first".into(),
            fingerprint: crate::pytest::Environment {
                hash_seed: None,
                python: (3, 12, 0),
                pytest: "9.0.0".into(),
                abi: "abi".into(),
                platform: "linux".into(),
                executable: "python".into(),
                profile_sha256: None,
                comparison_sha256: None,
                maxfail: 0,
                configuration: None,
            }
            .into(),
        };
        let batch: BatchId = "a".to_owned().try_into().unwrap();
        let host: HostId = "h".to_owned().try_into().unwrap();
        let block = "block-a-1".to_owned().try_into().unwrap();
        let hash = digest(b"same selected test");
        let needed = crate::runner::transport::expected_preview(
            &host,
            &batch,
            &program,
            "",
            2,
            3,
            (&block, &hash),
        )
        .unwrap();
        let projected = |offered: Option<&Binding>| {
            let mut prices = preview::Prices::new(3);
            prices.host(&host, 0..1, 30, 3);
            prices.index(block.clone(), hash.clone(), 0);
            let active: BTreeMap<_, _> = offered
                .and_then(|b| prices.matching_row(&host, b, &batch, 2, &program).unwrap())
                .map(|i| (host.clone(), i))
                .into_iter()
                .collect();
            let mut rows = vec![greedy::Row {
                cost: vec![Some(120)],
                module: None,
            }];
            prices.prepare(&mut rows, &active);
            let mut plan = greedy::Plan::build(
                rows,
                &[greedy::Lane {
                    host: 0,
                    free_at: 0,
                    warm: false,
                }],
            );
            let cost = plan.queued_costs(0).unwrap().0;
            assert!(!prices.apply(&mut plan, &active, 0));
            assert_eq!(
                prices.apply(&mut plan, &BTreeMap::new(), 0),
                offered == Some(&needed)
            );
            assert_eq!(plan.queued_costs(0), Some((150, 150)));
            prices.apply(&mut plan, &active, 0);
            assert_eq!(plan.queued_costs(0), Some((cost, cost)));
            cost
        };
        assert_eq!(projected(Some(&needed)), 123);
        assert_eq!(projected(None), 150);
        for field in 0..10 {
            let mut foreign = needed.clone();
            match field {
                0 => foreign.batch = "b".to_owned().try_into().unwrap(),
                1 => foreign.host = "other".to_owned().try_into().unwrap(),
                2 => foreign.block = "a-2".to_owned().try_into().unwrap(),
                3 => foreign.snapshot = digest(b"changed").try_into().unwrap(),
                4 => foreign.focus_generation += 1,
                5 => foreign.plan_generation += 1,
                6 => foreign.adapter.push('x'),
                7 => foreign.environment.push('x'),
                8 => foreign.repository.push('x'),
                _ => foreign.selection_sha256 = digest(b"other selection"),
            }
            assert_eq!(projected(Some(&foreign)), 150);
        }
    }

    #[test]
    fn cumulative_session_receipts_charge_shared_overhead_once() {
        let temp = tempfile::tempdir().unwrap();
        let _store = crate::store::Store::open(temp.path()).unwrap();
        let db = Connection::open(temp.path().join("shardpacer.sqlite3")).unwrap();
        for (key, nanos, finished) in [("a", 10, 115), ("b", 20, 145)] {
            db.execute("INSERT INTO test_proofs VALUES(?,'{}')", [key])
                .unwrap();
            db.execute("INSERT INTO attempts VALUES(?1,'batch',?1,'{}','{}',json_object('domain','boot','nanos',100),NULL)",[key]).unwrap();
            db.execute(
                "INSERT INTO learning_latest(test,host,profile,environment,duration_ns,samples) VALUES(?,'runner','class','env',?,1)",
                params![key, nanos],
            )
            .unwrap();
            db.execute(
                "INSERT INTO learning_context VALUES(?1,?1,'runner','class','env',NULL,1)",
                [key],
            )
            .unwrap();
            db.execute("UPDATE learning_latest SET grant_seq=(SELECT rowid FROM learning_context WHERE attempt=?1) WHERE test=?1",[key]).unwrap();
            db.execute("INSERT INTO runner_parts VALUES(?,'a','batch',0)", [key])
                .unwrap();
            db.execute("INSERT INTO results(attempt_id,delivery,binding,durable) VALUES(?,'{\"outcome\":\"passed\"}','hash',json_object('domain','boot','nanos',?))",params![key,finished]).unwrap();
            db.execute(
                "INSERT INTO timings VALUES(?,json_object('quality','measured','nanos',?))",
                params![key, nanos],
            )
            .unwrap();
        }
        let host = HostId::try_from("runner".to_string()).unwrap();
        let costs = || history(&db, r#"["a","b"]"#, &host, "class", "env").unwrap();
        let sample = costs();
        assert_eq!(
            (sample["a"].overhead, sample["b"].overhead),
            (Some(15), Some(15))
        );
        db.execute("DELETE FROM timings WHERE attempt_id='b'", [])
            .unwrap();
        assert_eq!(costs()["a"].overhead, None);
    }
}
