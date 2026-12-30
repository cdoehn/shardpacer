//! Test-only comparison for a reciprocal learning opportunity. The two
//! additional observations cost more elapsed time in the paired SSH runs.
//! Keep normal dispatch and the single-move overload guard unchanged.
use super::{Agenda, Measured, sparse::Source};

impl Agenda {
    fn comparable_sample(&self, row: usize, lane: usize) -> Option<&Measured> {
        let entry = self.entries.get(row)?;
        let [id] = entry.ids.as_slice() else {
            return None;
        };
        if !entry.learning || entry.cold || entry.automatic.is_none() {
            return None;
        }
        let ((host, _), profile) = &self.slots[lane];
        let value = self
            .histories
            .get(&(host.clone(), profile.clone()?))?
            .get(id.as_str())?;
        (!value.requested && value.nanos > 0 && value.nanos < u64::MAX).then_some(value)
    }

    fn fills_gap(&self, row: usize, from: usize, to: usize) -> bool {
        let (Some(current), Some(other)) = (
            self.comparable_sample(row, from),
            self.comparable_sample(row, to),
        ) else {
            return false;
        };
        current.source == Source::Local
            && !current.learn
            && other.learn
            && matches!(other.source, Source::Scaled(f) if f.is_finite() && f > 0.)
    }

    /// Try a single pair only when neither ordinary learning decision would
    /// already move its row. The next grant still uses normal dispatch.
    fn learning_exchange(
        &mut self,
        row: usize,
        lane: usize,
        free: &[usize],
        now: u128,
    ) -> Option<usize> {
        if free.len() < 2
            || !free.contains(&lane)
            || self.schedule.sole_ready(lane, now) != Some(row)
        {
            return None;
        }
        let (target, peer) = free.iter().find_map(|&candidate| {
            if self.slots[lane].0.0 == self.slots[candidate].0.0 {
                return None;
            }
            let peer = self.schedule.sole_ready(candidate, now)?;
            (self.fills_gap(row, lane, candidate) && self.fills_gap(peer, candidate, lane))
                .then_some((candidate, peer))
        })?;
        if self.prefer_learning_slot(peer, target, free, now) != target {
            return None;
        }
        self.schedule
            .exchange_ready(lane, target, now)
            .then_some(target)
    }
}

mod tests {
    use super::*;
    use crate::scheduler::planning::{Entry, bundle::Scope, greedy, preview};
    use crate::transfer::BundleLimits;
    const SECOND: u64 = 1_000_000_000;

    fn pair() -> Agenda {
        let host = |name: &str| name.to_owned().try_into().unwrap();
        let prices = |local: &str| {
            ["one", "two"]
                .map(|id| {
                    (
                        id.to_owned(),
                        Measured {
                            nanos: 4 * SECOND,
                            order: (1, 1),
                            series: id.into(),
                            overhead: None,
                            requested: false,
                            learn: id != local,
                            source: if id == local {
                                Source::Local
                            } else {
                                Source::Scaled(1.)
                            },
                        },
                    )
                })
                .into()
        };
        Agenda {
            batch: "batch".to_owned().try_into().unwrap(),
            generation: 1,
            topology: vec![],
            previews: preview::Prices::new(0),
            slots: ["a", "b"]
                .map(|id| ((host(id), "w".into()), Some("cpu".into())))
                .into(),
            entries: [(1, "one"), (2, "two")]
                .map(|(unit, id)| Entry {
                    unit,
                    collection_rank: unit,
                    automatic: Some(Scope::Pytest),
                    cold_function: None,
                    ids: vec![id.to_owned().try_into().unwrap()],
                    cold: false,
                    learning: true,
                })
                .into(),
            remaining: [(1, 0), (2, 1)].into(),
            cold: Default::default(),
            environment: "env".into(),
            histories: [
                ((host("a"), "cpu".into()), prices("one")),
                ((host("b"), "cpu".into()), prices("two")),
            ]
            .into(),
            dirty: Default::default(),
            rows_by_test: Default::default(),
            lanes_by_series: Default::default(),
            lane_index: Default::default(),
            schedule: greedy::Plan::build(
                (0..2)
                    .map(|_| greedy::Row {
                        cost: vec![Some(4 * SECOND); 2],
                        module: None,
                    })
                    .collect(),
                &[0, 1].map(|host| greedy::Lane {
                    host,
                    free_at: 0,
                    warm: false,
                }),
            ),
        }
    }

    #[test]
    fn reciprocal_prices_can_fill_two_gaps_without_a_longer_plan() {
        let mut agenda = pair();
        let (first, lane) = agenda.schedule.next(&[0, 1], 0).unwrap();
        assert_eq!((first, lane), (0, 0));
        // A single reassignment would put eight seconds on the other lane.
        assert_eq!(agenda.prefer_learning_slot(first, lane, &[0, 1], 0), lane);
        assert_eq!(agenda.learning_exchange(first, lane, &[0, 1], 0), Some(1));
        for (row, target) in [(0, 1), (1, 0)] {
            assert_eq!(agenda.schedule.assigned_slot(row), Some(target));
            assert_eq!(
                agenda.schedule.queued_costs(target),
                Some((4 * SECOND, 4 * SECOND))
            );
        }
        let mut available = agenda
            .slots
            .iter()
            .map(|(slot, _)| (slot.0.clone(), Default::default()))
            .collect::<super::super::Available>();
        let limits = BundleLimits {
            tests: 1000,
            nanos: 30 * u128::from(SECOND),
        };
        for (unit, runner) in [(1, "b"), (2, "a")] {
            let pick = agenda.pick(&available, 0, limits).unwrap();
            let choice = pick.known.unwrap();
            assert_eq!(
                (pick.unit, choice.slot.0.as_str(), pick.ids.len()),
                (unit, runner, 1)
            );
            available.remove(&choice.slot.0);
        }
        assert!(agenda.remaining.is_empty());
    }

    fn untouched(mut p: Agenda, free: &[usize]) {
        assert_eq!(p.learning_exchange(0, 0, free, 0), None);
        assert_eq!(p.schedule.assigned_slot(0), Some(0));
        assert_eq!(p.schedule.assigned_slot(1), Some(1));
        assert_eq!(p.remaining.len(), 2);
    }

    #[test]
    fn unavailable_or_uncertain_pairs_never_replace_a_plan() {
        let both = &[0, 1];
        untouched(pair(), &[0]);
        untouched(pair(), &[1]);
        let mut p = pair();
        p.slots[1].1 = None;
        untouched(p, both);
        let mut p = pair();
        p.slots[1].1 = Some("unknown-class".into());
        untouched(p, both);
        let mut p = pair();
        p.slots[1].0.0 = p.slots[0].0.0.clone();
        untouched(p, both);
        let mut p = pair();
        p.entries[0].automatic = None;
        untouched(p, both);
        let mut p = pair();
        p.entries[1]
            .ids
            .push("grouped".to_owned().try_into().unwrap());
        untouched(p, both);
        let mut p = pair();
        p.entries[1].cold = true;
        untouched(p, both);
        let mut p = pair();
        p.histories.values_mut().next().unwrap().remove("two");
        untouched(p, both);
        for source in [
            Source::Provisional,
            Source::Scaled(0.),
            Source::Scaled(f64::NAN),
            Source::Local,
        ] {
            let mut p = pair();
            p.histories
                .values_mut()
                .next()
                .unwrap()
                .get_mut("two")
                .unwrap()
                .source = source;
            untouched(p, both);
        }
        for change in ["requested", "suspended", "no duration"] {
            let mut p = pair();
            let missing = p
                .histories
                .values_mut()
                .last()
                .unwrap()
                .get_mut("one")
                .unwrap();
            match change {
                "requested" => missing.requested = true,
                "suspended" => missing.learn = false,
                _ => missing.nanos = 0,
            }
            untouched(p, both);
        }
    }

    #[test]
    fn exchange_requires_both_destinations_and_never_uses_the_single_move_tolerance() {
        let t = 4 * SECOND;
        for (price, delay, tail) in [
            (None, 0, false),
            (Some(t + 1), 0, false),
            (Some(t), 1, false),
            (Some(t), 0, true),
        ] {
            let mut plan = pair();
            let mut rows = vec![
                greedy::Row {
                    cost: vec![Some(t), price],
                    module: None,
                },
                greedy::Row {
                    cost: vec![Some(t), Some(t)],
                    module: None,
                },
            ];
            if tail {
                rows.push(greedy::Row {
                    cost: vec![Some(1), Some(1)],
                    module: None,
                });
            }
            plan.schedule = greedy::Plan::build(
                rows,
                &[0, 1].map(|host| greedy::Lane {
                    host,
                    free_at: if host == 1 { delay } else { 0 },
                    warm: false,
                }),
            );
            untouched(plan, &[0, 1]);
        }
    }
}
