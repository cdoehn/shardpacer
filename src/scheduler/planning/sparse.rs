//! Price missing hosts in memory. Estimates never enter the measurement table,
//! count towards a host factor or authorize a learning timeout.
use super::{Agenda, BTreeMap, Connection, HostId, Measured, Result, Slot, TestId, params};
use crate::learning::stops::{self, Reference};

pub(super) type Class = (HostId, String);
pub(super) type Histories = BTreeMap<Class, BTreeMap<String, Measured>>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Source {
    Local,
    Scaled(f64),
    Provisional,
}

impl Source {
    fn apply(self, nanos: u64) -> u64 {
        match self {
            Self::Scaled(factor) => (factor * nanos as f64).round() as u64,
            _ => nanos,
        }
    }
}

pub(super) fn references(db: &Connection, env: &str, ids: &str) -> Result<Histories> {
    let mut q = db.prepare_cached(crate::learning::identity::inputs!(
        "SELECT i.id,s.host,s.profile,s.duration_ns,s.measured_ns,s.grant_seq,s.test FROM inputs i
         JOIN learning_latest s ON s.test=i.series AND s.environment=?2
         JOIN learning_hosts h USING(host) JOIN runner_hosts r USING(host) WHERE ",
        stops::active_profile!()
    ))?;
    let mut refs = Histories::new();
    let mut rows = q.query(params![ids, env])?;
    while let Some(row) = rows.next()? {
        let key = (row.get::<_, String>(1)?.try_into()?, row.get(2)?);
        refs.entry(key).or_default().insert(
            row.get(0)?,
            Measured {
                nanos: row.get(3)?,
                order: (row.get(4)?, row.get(5)?),
                series: row.get(6)?,
                overhead: None,
                source: Source::Local,
                requested: false,
                learn: false,
            },
        );
    }
    Ok(refs)
}

pub(super) fn estimate(db: &Connection, env: &str, histories: &mut Histories) -> Result<()> {
    // Look up each host pair once per environment, not once per test.
    // A missing destination has no pair for this test, so every other
    // missing test for the same pair will obtain the same quotient set.
    if histories.len() < 2 {
        return Ok(());
    }
    let mut factors = BTreeMap::new();
    let mut references = BTreeMap::<&str, Vec<(&Class, &Measured)>>::new();
    for (class, items) in histories.iter() {
        for (id, m) in items {
            if m.source == Source::Local {
                references.entry(id).or_default().push((class, m));
            }
        }
    }
    let mut additions = Vec::new();
    for (id, rows) in references {
        if rows.len() == histories.len() {
            continue;
        }
        for (target, entries) in histories.iter() {
            if entries.contains_key(id) {
                continue;
            }
            let Some(&(from, sample)) = rows
                .iter()
                .filter(|(k, _)| k.0 != target.0)
                .max_by_key(|(_, m)| m.order)
            else {
                continue;
            };
            let price = match factors.entry((from, target)) {
                std::collections::btree_map::Entry::Occupied(e) => *e.get(),
                std::collections::btree_map::Entry::Vacant(e) => {
                    let reference = Reference {
                        runner: from.0.clone(),
                        performance: from.1.clone(),
                        nanos: sample.nanos,
                    };
                    let (factor, _) = stops::factor(
                        db,
                        &sample.series,
                        (target.0.as_str(), &target.1),
                        env,
                        &reference,
                    )?;
                    *e.insert(factor.map_or(Source::Provisional, Source::Scaled))
                }
            };
            additions.push((
                target.clone(),
                id.to_owned(),
                Measured {
                    nanos: price.apply(sample.nanos),
                    order: sample.order,
                    series: sample.series.clone(),
                    source: price,
                    overhead: None,
                    requested: false,
                    learn: true,
                },
            ));
        }
    }
    for (target, id, row) in additions {
        histories.get_mut(&target).unwrap().insert(id, row);
    }
    Ok(())
}

/// Load requests, suspensions and concurrent reservations once per plan.
/// Only a real grant consumes a learning target.
pub(super) fn targets(
    db: &Connection,
    env: &str,
    ids: &str,
    histories: &mut Histories,
) -> Result<()> {
    let mut q = db.prepare_cached(crate::learning::identity::inputs!(
        "SELECT id,min(requested) FROM (SELECT i.id, m.requested FROM inputs i JOIN learning_marks m ON m.test=i.series
           AND m.host=?2 AND m.profile=?3 AND m.environment=?4
         UNION ALL
         SELECT i.id,0 FROM inputs i JOIN learning_claims c ON c.test=i.id
           AND c.host=?2 AND c.profile=?3 AND c.environment=?4
         UNION ALL
         SELECT i.id,0 FROM inputs i JOIN runtime_aliases alias ON alias.runtime_key=i.series
           JOIN learning_claims c ON c.test=alias.test_id
           AND c.host=?2 AND c.profile=?3 AND c.environment=?4) GROUP BY id"
    ))?;
    for ((host, profile), entries) in histories.iter_mut() {
        if !entries.values().any(|m| m.learn) {
            continue;
        }
        let mut rows = q.query(params![ids, host.as_str(), profile, env])?;
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            if let Some(value) = entries.get_mut(&id) {
                value.requested = row.get(1)?;
                value.learn = value.requested;
            }
        }
    }
    Ok(())
}

pub(super) fn costs(
    slots: &[(Slot, Option<String>)],
    histories: &Histories,
    ids: &[TestId],
) -> (Vec<Option<u64>>, bool) {
    let mut learning = false;
    let costs = slots
        .iter()
        .map(|(slot, profile)| {
            let history = histories.get(&(slot.0.clone(), profile.clone()?))?;
            let (mut exec, mut overhead) = (0u64, 0u64);
            for id in ids {
                let m = history.get(id.as_str())?;
                learning |= m.learn;
                exec = exec.saturating_add(m.nanos);
                overhead = overhead.max(m.overhead.unwrap_or(0));
            }
            Some(exec.saturating_add(overhead))
        })
        .collect();
    (costs, learning)
}

impl Agenda {
    /// Coalesce cross-batch updates until the next selection. A delivery for
    /// a running row has no work here. Only affected unit members are read.
    pub(super) fn refresh_measurements(&mut self, db: &Connection, now: u64) -> Result<bool> {
        if self.dirty.is_empty() {
            return Ok(false);
        }
        let ids = self
            .dirty
            .iter()
            .flat_map(|&row| &self.entries[row].ids)
            .collect::<std::collections::BTreeSet<_>>();
        let query = serde_json::to_string(&ids)?;
        let mut current = Histories::new();
        for (host, profile) in self.histories.keys() {
            current.insert(
                (host.clone(), profile.clone()),
                super::history(db, &query, host, profile, &self.environment)?,
            );
        }
        estimate(db, &self.environment, &mut current)?;
        targets(db, &self.environment, &query, &mut current)?;
        for (class, items) in current {
            self.histories.get_mut(&class).unwrap().extend(items);
        }
        for row in std::mem::take(&mut self.dirty) {
            let entry = &mut self.entries[row];
            let (mut costs, learn) = costs(&self.slots, &self.histories, &entry.ids);
            if costs.iter().all(Option::is_none) {
                continue;
            }
            entry.learning = learn;
            entry.cold = false;
            self.cold.remove(&entry.unit);
            self.previews.setup(row, &mut costs);
            self.schedule.measured(row, costs, u128::from(now));
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn class(host: &str) -> Class {
        (host.to_owned().try_into().unwrap(), "cpu".to_owned())
    }
    fn prior(nanos: u64, t: i64) -> Measured {
        Measured {
            nanos,
            order: (t, t),
            series: "stable".into(),
            source: Source::Local,
            overhead: None,
            requested: false,
            learn: false,
        }
    }
    #[test]
    fn one_measurement_prices_four_hosts_but_keeps_three_learning_targets() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(crate::learning::SCHEMA).unwrap();
        let mut h: Histories = ["a", "b", "c", "d"]
            .map(|host| (class(host), BTreeMap::new()))
            .into();
        h.get_mut(&class("a"))
            .unwrap()
            .insert("test".into(), prior(60, 1));
        estimate(&db, "env", &mut h).unwrap();
        assert_eq!(h.values().filter(|row| row["test"].learn).count(), 3);
        assert!(h.values().all(|row| row["test"].nanos == 60));
        assert_eq!(h[&class("c")]["test"].source, Source::Provisional);
        assert_eq!(
            db.query_row("SELECT count(*) FROM learning_latest", [], |r| r
                .get::<_, usize>(0))
                .unwrap(),
            0
        );
    }

    fn matrix(db: &Connection, a: (u64, i64), b: Option<(u64, i64)>) -> Histories {
        let mut h: Histories = ["a", "b", "c", "d"]
            .map(|host| (class(host), BTreeMap::new()))
            .into();
        for (host, sample) in [("a", Some(a)), ("b", b)] {
            if let Some((n, t)) = sample {
                h.get_mut(&class(host))
                    .unwrap()
                    .insert("test".into(), prior(n * 1_000_000_000, t));
            }
        }
        estimate(db, "env", &mut h).unwrap();
        h
    }

    #[test]
    fn latest_reference_can_change_without_overwriting_local_costs() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(crate::learning::SCHEMA).unwrap();
        let second = matrix(&db, (60, 1), Some((40, 2)));
        assert_eq!(second[&class("c")]["test"].nanos, 40_000_000_000);
        let last = matrix(&db, (55, 3), Some((40, 2)));
        let costs = ["a", "b", "c", "d"].map(|host| {
            let m = &last[&class(host)]["test"];
            (m.nanos / 1_000_000_000, m.learn)
        });
        assert_eq!(costs, [(55, false), (40, false), (55, true), (55, true)]);
    }

    #[test]
    fn factor_and_provisional_prices_are_replaced_by_a_real_measurement() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(crate::learning::SCHEMA).unwrap();
        db.execute_batch(
            "INSERT INTO learning_latest(test,host,profile,environment,duration_ns,samples) VALUES
        ('other','a','cpu','env',10,1),('other','b','cpu','env',15,1),
        ('other','c','cpu','elsewhere',50,1),('other','d','different','env',30,1)",
        )
        .unwrap();
        let forecasts = matrix(&db, (60, 1), None);
        let b = &forecasts[&class("b")]["test"];
        assert_eq!(
            (b.nanos, b.source, b.learn),
            (90_000_000_000, Source::Scaled(1.5), true)
        );
        for host in ["c", "d"] {
            let f = &forecasts[&class(host)]["test"];
            assert_eq!(
                (f.nanos, f.source, f.learn),
                (60_000_000_000, Source::Provisional, true)
            );
        }
        let real = matrix(&db, (60, 1), Some((40, 2)));
        let b = &real[&class("b")]["test"];
        assert_eq!(
            (b.nanos, b.source, b.learn),
            (40_000_000_000, Source::Local, false)
        );
    }

    #[test]
    fn other_batches_and_suspensions_only_block_learning_not_planning() {
        let home = tempfile::tempdir().unwrap();
        let store = crate::store::Store::open(home.path()).unwrap();
        store.write(|db|Ok(db.execute_batch("INSERT INTO runtime_keys VALUES('stable','repo','pytest','test','args',0);
          INSERT INTO runtime_aliases VALUES('test','stable'),('previous','stable');
          INSERT INTO learning_latest VALUES('stable','a','cpu','env',60000000000,1,1,1);
          INSERT INTO learning_marks VALUES('stable','a','cpu','env',1),('stable','b','cpu','env',0),('stable','c','cpu','env',1);
          INSERT INTO learning_claims VALUES('first',0,'previous','c','cpu','env',1)")?)).unwrap();
        let db = store.read().unwrap();
        let mut h = Histories::new();
        for host in ["a", "b", "c", "d"] {
            let key = class(host);
            let samples = super::super::history(&db, r#"["test"]"#, &key.0, &key.1, "env").unwrap();
            h.insert(key, samples);
        }
        estimate(&db, "env", &mut h).unwrap();
        targets(&db, "env", r#"["test"]"#, &mut h).unwrap();
        assert_eq!(
            ["a", "b", "c", "d"].map(|host| {
                let m = &h[&class(host)]["test"];
                assert_eq!(m.nanos, 60_000_000_000);
                (m.requested, m.learn)
            }),
            [(true, true), (false, false), (false, false), (false, true)]
        );
    }

    #[test]
    fn learning_waits_for_a_free_lane_without_forgetting_the_gap_or_duplicating_work() {
        use super::super::{Entry, greedy, preview};
        let s = 1_000_000_000;
        let mut plan = Agenda {
            batch: "pending".to_owned().try_into().unwrap(),
            generation: 1,
            topology: vec![],
            previews: preview::Prices::new(0),
            slots: ["a", "b"]
                .map(|host| ((class(host).0, "w".into()), Some("cpu".into())))
                .into(),
            entries: vec![Entry {
                collection_rank: 0,
                automatic: None,
                cold_function: None,
                unit: 1,
                ids: vec!["test".to_owned().try_into().unwrap()],
                cold: false,
                learning: true,
            }],
            remaining: [(1, 0)].into(),
            cold: Default::default(),
            environment: "env".into(),
            histories: [
                (class("a"), [("test".into(), prior(8 * s, 1))].into()),
                (
                    class("b"),
                    [(
                        "test".into(),
                        Measured {
                            source: Source::Scaled(1.125),
                            learn: true,
                            ..prior(9 * s, 1)
                        },
                    )]
                    .into(),
                ),
            ]
            .into(),
            dirty: Default::default(),
            rows_by_test: Default::default(),
            lanes_by_series: Default::default(),
            lane_index: Default::default(),
            schedule: greedy::Plan::build(
                vec![
                    greedy::Row {
                        cost: vec![Some(8 * s), Some(9 * s)],
                        module: None,
                    },
                    greedy::Row {
                        cost: vec![None, Some(7 * s)],
                        module: None,
                    },
                ],
                &[0, 1].map(|host| greedy::Lane {
                    host,
                    free_at: 0,
                    warm: false,
                }),
            ),
        };
        let select = |a: &Agenda| a.prefer_learning_slot(0, 0, &[0, 1], 0);
        assert_eq!(select(&plan), 0);
        assert!(plan.histories[&class("b")]["test"].learn);
        assert_eq!(plan.prefer_learning_slot(0, 1, &[1], 0), 1);
        let at_b = |a: &mut Agenda, source, requested| {
            let item = a
                .histories
                .get_mut(&class("b"))
                .unwrap()
                .get_mut("test")
                .unwrap();
            item.source = source;
            item.requested = requested;
        };
        at_b(&mut plan, Source::Provisional, false);
        assert_eq!(select(&plan), 1);
        at_b(&mut plan, Source::Scaled(1.125), true);
        assert_eq!(select(&plan), 1);
        at_b(&mut plan, Source::Scaled(1.125), false);
        plan.schedule.take(1, 1, 0);
        assert_eq!(select(&plan), 0);
        plan.schedule.release(1, 0);
        assert_eq!(select(&plan), 1);
        let free = ["a", "b"]
            .map(|host| (class(host).0, Default::default()))
            .into();
        let limits = crate::transfer::BundleLimits {
            tests: 1000,
            nanos: 30_000_000_000,
        };
        let pick = plan.pick(&free, 0, limits).unwrap();
        assert_eq!(pick.known.unwrap().slot.0, class("b").0);
        assert_eq!(pick.ids.len(), 1);
        assert!(plan.pick(&free, 0, limits).is_none());
    }

    #[test]
    fn preview_and_pick_share_the_collected_leader_after_renumbering() {
        use super::super::{Entry, bundle::Scope, greedy, preview};
        let home = tempfile::tempdir().unwrap();
        let store = crate::store::Store::open(home.path()).unwrap();
        let limits = store.transfers.block_limits();
        let host = class("a").0;
        let mut plan = Agenda {
            batch: "batch".to_owned().try_into().unwrap(),
            generation: 1,
            topology: vec![],
            previews: preview::Prices::new(0),
            slots: vec![((host.clone(), "worker-1".into()), Some("cpu".into()))],
            entries: [(1, 1, "write"), (9, 0, "read")]
                .map(|(unit, rank, id)| Entry {
                    collection_rank: rank,
                    automatic: Some(Scope::Pytest),
                    cold_function: None,
                    unit,
                    ids: vec![id.to_owned().try_into().unwrap()],
                    cold: false,
                    learning: false,
                })
                .into(),
            remaining: [(1, 0), (9, 1)].into(),
            cold: Default::default(),
            environment: "env".into(),
            histories: [(
                class("a"),
                [
                    ("read".into(), prior(10, 1)),
                    ("write".into(), prior(100, 1)),
                ]
                .into(),
            )]
            .into(),
            dirty: Default::default(),
            rows_by_test: Default::default(),
            lanes_by_series: Default::default(),
            lane_index: Default::default(),
            schedule: greedy::Plan::build(
                [100, 10]
                    .map(|n| greedy::Row {
                        cost: vec![Some(n)],
                        module: None,
                    })
                    .into(),
                &[greedy::Lane {
                    host: 0,
                    free_at: 0,
                    warm: false,
                }],
            ),
        };
        for unit in [1, 9] {
            assert_eq!(plan.preview_units("batch", unit, "a", limits), [9, 1]);
        }
        assert!(plan.preview_units("batch", 9, "b", limits).is_empty());
        let pick = plan
            .pick(&[(host, Default::default())].into(), 0, limits.session())
            .unwrap();
        assert_eq!((pick.unit, pick.additional), (9, vec![1]));
        assert_eq!(
            pick.ids.iter().map(|id| id.as_str()).collect::<Vec<_>>(),
            ["read", "write"]
        );
        assert_eq!(
            pick.estimates.unwrap(),
            [("read".into(), 10), ("write".into(), 100)].into()
        );
        assert!(plan.preview_units("batch", 1, "a", limits).is_empty());
    }

    #[test]
    fn first_measurement_from_another_batch_activates_only_the_waiting_unit() {
        use super::super::{Entry, greedy, preview};
        let home = tempfile::tempdir().unwrap();
        let store = crate::store::Store::open(home.path()).unwrap();
        let id = TestId::try_from("test".to_owned()).unwrap();
        let lane = greedy::Lane {
            host: 0,
            free_at: 0,
            warm: false,
        };
        let host = class("a").0;
        let mut plan = Agenda {
            batch: "pending".to_owned().try_into().unwrap(),
            generation: 1,
            topology: vec![],
            previews: preview::Prices::new(0),
            slots: vec![((host.clone(), "worker-1".into()), Some("cpu".into()))],
            entries: vec![
                Entry {
                    collection_rank: 0,
                    automatic: Some(crate::scheduler::planning::bundle::Scope::Pytest),
                    cold_function: None,
                    unit: 1,
                    ids: vec!["unknown".to_owned().try_into().unwrap()],
                    cold: true,
                    learning: false,
                },
                Entry {
                    collection_rank: 0,
                    automatic: Some(crate::scheduler::planning::bundle::Scope::Pytest),
                    cold_function: None,
                    unit: 2,
                    ids: vec![id.clone()],
                    cold: true,
                    learning: false,
                },
            ],
            remaining: [(1, 0), (2, 1)].into(),
            cold: [1, 2].into(),
            environment: "env".into(),
            histories: [(class("a"), BTreeMap::new())].into(),
            dirty: Default::default(),
            rows_by_test: [("stable".to_owned(), (id, vec![1]))].into(),
            lanes_by_series: [(class("a"), vec![0])].into(),
            lane_index: Default::default(),
            schedule: greedy::Plan::build(
                vec![
                    greedy::Row {
                        cost: vec![None],
                        module: None
                    };
                    2
                ],
                &[lane],
            ),
        };
        store
            .write(|db| {
                Ok(db.execute_batch(
                    "INSERT INTO runtime_keys VALUES('stable','repo','pytest','test','args',0);
          INSERT INTO runtime_aliases VALUES('test','stable');
          INSERT INTO learning_latest VALUES('stable','a','cpu','env',60000000000,1,1,1)",
                )?)
            })
            .unwrap();
        let change = crate::learning::UpdatedTiming {
            first: false,
            host: host.clone(),
            profile: "cpu".into(),
            environment: "env".into(),
            nanos: 60_000_000_000,
            series: "stable".into(),
            order: (1, 1),
        };
        assert!(plan.update_timing(&change, 0));
        let db = store.read().unwrap();
        assert!(plan.refresh_measurements(&db, 0).unwrap());
        assert!(!plan.refresh_measurements(&db, 0).unwrap());
        assert_eq!(plan.cold, [1].into());
        assert_eq!(
            plan.schedule.queued_costs(0),
            Some((60_000_000_000, 60_000_000_000))
        );
        let free = [(host, Default::default())].into();
        assert_eq!(
            plan.pick(
                &free,
                0,
                crate::transfer::BundleLimits {
                    tests: 1000,
                    nanos: 30_000_000_000
                }
            )
            .unwrap()
            .unit,
            2
        );
        assert!(!plan.update_timing(&change, 0));
        assert_eq!(
            plan.pick(
                &free,
                0,
                crate::transfer::BundleLimits {
                    tests: 1000,
                    nanos: 30_000_000_000
                }
            )
            .unwrap()
            .unit,
            1
        );
        assert!(
            plan.pick(
                &free,
                0,
                crate::transfer::BundleLimits {
                    tests: 1000,
                    nanos: 30_000_000_000
                }
            )
            .is_none()
        );
    }
}
