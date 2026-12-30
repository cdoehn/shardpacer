//! Automatic sessions are decided on the selected worker, after assigning
//! each test separately. One batch has exactly one snapshot and program.
use super::{Item, OptionalExtension, Pick, Result, params};
use crate::transfer::BundleLimits;

/// Pytest retains its usual file affinity as a tie breaker. Gradle filters
/// are scoped to one exact task in the batch's verified, ordered build.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Scope {
    Pytest,
    Gradle(usize),
}
pub(super) type Work = (Scope, u64);

/// The worker, prefetch and completion forecast consume the same ordered
/// stream. None demands its own invocation, including the following boundary.
#[derive(Default)]
struct Window {
    scope: Option<Scope>,
    seats: u32,
    budget: u128,
}

impl Window {
    fn starts_invocation(&mut self, limits: BundleLimits, duration: Option<Work>) -> bool {
        let Some((scope, nanos)) = duration else {
            self.seats = 0;
            return true;
        };
        let nanos = u128::from(nanos);
        let first = self.seats == 0 || nanos > self.budget || self.scope != Some(scope);
        self.scope = Some(scope);
        if first {
            self.seats = limits.tests;
            self.budget = limits.nanos;
        }
        if nanos > self.budget {
            // An overlong head starts immediately and runs on its own.
            self.seats = 0;
        } else {
            self.seats -= 1;
            self.budget -= nanos;
        }
        first
    }
}

pub(super) fn prefix(
    rows: impl Iterator<Item = usize>,
    limits: BundleLimits,
    duration: impl Fn(usize) -> Option<Work>,
) -> Vec<usize> {
    let mut window = Window::default();
    let mut selected = Vec::new();
    for row in rows.take(limits.tests as usize) {
        if window.starts_invocation(limits, duration(row)) && !selected.is_empty() {
            break;
        }
        selected.push(row);
        if window.seats == 0 {
            break;
        }
    }
    selected
}

/// Cost determines membership, discovery determines order within Pytest.
/// Keep explicit sessions (a single row) and native task filters untouched.
pub(super) fn execution_order(rows: &mut [usize], entries: &[super::Entry]) {
    if rows.len() > 1 && entries[rows[0]].automatic == Some(Scope::Pytest) {
        rows.sort_unstable_by_key(|&i| entries[i].collection_rank);
    }
}

/// Return total queued time and the cost of the last independently
/// startable item. A mandatory group is always one indivisible row.
pub(super) fn forecast(
    rows: impl Iterator<Item = (u64, Option<Work>)>,
    limits: BundleLimits,
) -> Option<(u64, u64)> {
    let mut window = Window::default();
    let mut total = 0_u64;
    let mut last = None;
    for (with_setup, duration) in rows {
        let cost = if window.starts_invocation(limits, duration) {
            with_setup
        } else {
            duration
                .expect("only measured independent items can share an invocation")
                .1
        };
        total = total.saturating_add(cost);
        last = Some(cost);
    }
    Some((total, last?))
}

impl super::Agenda {
    /// One source of truth for the persisted leader, the remaining units
    /// and the ordered learning claims, including after requeueing.
    pub(super) fn session_pick(&self, rows: &[usize]) -> Pick {
        Pick {
            unit: self.entries[rows[0]].unit,
            additional: rows[1..].iter().map(|&i| self.entries[i].unit).collect(),
            ids: rows
                .iter()
                .flat_map(|&i| self.entries[i].ids.iter().cloned())
                .collect(),
            known: None,
            estimates: None,
        }
    }

    // A cold parameter has no estimated duration. Keep the existing grant,
    // boundary and ACK protocol, including the actual time limit.
    pub(super) fn first_run(&mut self, limits: BundleLimits, free: usize) -> Option<Pick> {
        let cap = self
            .cold
            .len()
            .div_ceil(free.max(1))
            .min(limits.tests as usize);
        let unit = self.cold.pop_first()?;
        let i = self.remaining.remove(&unit)?;
        let head = &self.entries[i];
        debug_assert!(head.cold);
        let mut rows = vec![i];
        if let Some(function) = &head.cold_function {
            while rows.len() < cap {
                let Some(&next) = self.cold.first() else {
                    break;
                };
                let entry = &self.entries[self.remaining[&next]];
                if entry.cold_function.as_ref() != Some(function) {
                    break;
                }
                self.cold.pop_first();
                rows.push(self.remaining.remove(&next).expect("pending cold row"));
            }
        }
        execution_order(&mut rows, &self.entries);
        Some(self.session_pick(&rows))
    }
}

impl Pick {
    /// The caller commits this with the slot's learning claims. If a member
    /// changed, dropping the transaction restores the entire original queue.
    pub(in crate::scheduler) fn reserve(
        &self,
        db: &rusqlite::Transaction<'_>,
        batch: &str,
    ) -> Result<Option<(Vec<Item>, bool)>> {
        let Some((raw, retry)) = db
            .prepare_cached(
                "SELECT u.items,t.unit_no IS NOT NULL FROM prepared_units u
            LEFT JOIN pytest_retries t USING(batch_id,unit_no)
            WHERE u.batch_id=? AND u.unit_no=? AND u.state='ready'",
            )?
            .query_row(params![batch, self.unit], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?))
            })
            .optional()?
        else {
            return Ok(None);
        };
        let mut items: Vec<Item> = serde_json::from_str(&raw)?;
        if self.additional.is_empty() {
            db.prepare_cached("UPDATE prepared_units SET state='dispatching' WHERE batch_id=? AND unit_no=? AND state='ready'")?
                .execute(params![batch,self.unit])?;
        } else {
            if retry || items.len() != 1 {
                return Ok(None);
            }
            let mut take = db.prepare_cached(
                "DELETE FROM prepared_units WHERE batch_id=?1 AND unit_no=?2 AND state='ready'
                AND NOT EXISTS(SELECT 1 FROM pytest_retries WHERE batch_id=?1 AND unit_no=?2)
                RETURNING items",
            )?;
            for &unit in &self.additional {
                let Some(raw) = take
                    .query_row(params![batch, unit], |r| r.get::<_, String>(0))
                    .optional()?
                else {
                    return Ok(None);
                };
                let [item] = serde_json::from_str::<[Item; 1]>(&raw)?;
                items.push(item);
            }
            db.prepare_cached("UPDATE prepared_units SET items=?,state='dispatching' WHERE batch_id=? AND unit_no=?")?
                .execute(params![serde_json::to_string(&items)?,batch,self.unit])?;
            db.prepare_cached("INSERT INTO optional_sessions VALUES(?,?)")?
                .execute(params![batch, self.unit])?;
        }
        Ok(Some((items, retry)))
    }
}

/// A start refused before a reservation has no execution boundary to keep.
/// Restore those members individually, including after a controller crash.
/// Existing attempts and retry groups follow normal acknowledgement recovery.
pub(in crate::scheduler) fn restore_unstarted(
    db: &rusqlite::Transaction<'_>,
    only: Option<(&str, i64)>,
) -> Result<()> {
    let drafts = {
        let mut query=db.prepare_cached("SELECT u.batch_id,u.unit_no,u.items FROM optional_sessions o JOIN prepared_units u USING(batch_id,unit_no)
            WHERE u.state='ready' AND (?1 IS NULL OR (u.batch_id=?1 AND u.unit_no=?2))
            AND NOT EXISTS(SELECT 1 FROM pytest_retries t WHERE t.batch_id=u.batch_id AND t.unit_no=u.unit_no)
            AND NOT EXISTS(SELECT 1 FROM runner_parts p WHERE p.batch_id=u.batch_id AND p.unit_no=u.unit_no)")?;
        query
            .query_map(params![only.map(|o| o.0), only.map(|o| o.1)], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
    };
    for (batch, unit, json) in drafts {
        let items: Vec<Item> = serde_json::from_str(&json)?;
        let Some((first, rest)) = items.split_first() else {
            return Err(crate::Error::Conflict("empty pending bundle".into()));
        };
        db.execute(
            "UPDATE prepared_units SET items=? WHERE batch_id=? AND unit_no=?",
            params![serde_json::to_string(&[first])?, batch, unit],
        )?;
        db.execute(
            "DELETE FROM optional_sessions WHERE batch_id=? AND unit_no=?",
            params![batch, unit],
        )?;
        let last: i64 = db.query_row(
            "SELECT max(unit_no) FROM prepared_units WHERE batch_id=?",
            [&batch],
            |r| r.get(0),
        )?;
        let mut insert =
            db.prepare_cached("INSERT INTO prepared_units(batch_id,unit_no,items) VALUES(?,?,?)")?;
        for (i, item) in rest.iter().enumerate() {
            insert.execute(params![
                batch,
                last + i as i64 + 1,
                serde_json::to_string(&[item])?
            ])?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pytest_reorders_only_the_selected_prefix_by_collection_rank() {
        let limits = BundleLimits {
            tests: 3,
            nanos: 30,
        };
        let mut entries = [2, 0, 1, 3].map(|rank| super::super::Entry {
            collection_rank: rank,
            automatic: Some(Scope::Pytest),
            unit: 100 - rank,
            cold_function: None,
            ids: vec![],
            cold: false,
            learning: false,
        });
        let mut rows = prefix([3, 0, 1, 2].into_iter(), limits, |i| {
            Some((Scope::Pytest, [8, 7, 5, 12][i]))
        });
        assert_eq!(rows, [3, 0, 1]);
        execution_order(&mut rows, &entries);
        assert_eq!(rows, [1, 0, 3]);
        for e in &mut entries {
            e.automatic = Some(Scope::Gradle(0));
        }
        let mut native = [3, 0, 1];
        execution_order(&mut native, &entries);
        assert_eq!(native, [3, 0, 1]);
    }

    #[test]
    fn gradle_task_boundaries_match_dispatch_and_forecast() {
        let limits = BundleLimits {
            tests: 8,
            nanos: 30,
        };
        let times = [
            Some((Scope::Gradle(0), 9)),
            Some((Scope::Gradle(0), 11)),
            Some((Scope::Gradle(1), 2)),
            Some((Scope::Gradle(1), 1)),
        ];
        assert_eq!(prefix(0..4, limits, |i| times[i]), [0, 1]);
        assert_eq!(prefix(2..4, limits, |i| times[i]), [2, 3]);
        let rows = times.into_iter().map(|d| (100 + d.unwrap().1, d));
        assert_eq!(forecast(rows, limits), Some((223, 1)));
        assert_eq!(
            prefix(0..4, limits, |i| if i == 1 { None } else { times[i] }),
            [0]
        );
    }

    #[test]
    fn exact_target_and_disable() {
        for (tests, n) in [(1000, 300), (1, 1)] {
            let result = prefix(
                0..1000,
                BundleLimits {
                    tests,
                    nanos: 30_000_000_000,
                },
                |_| Some((Scope::Pytest, 100_000_000)),
            );
            assert_eq!(result, (0..n).collect::<Vec<_>>());
        }
    }
    #[test]
    fn exact_boundaries_and_host_specific_costs() {
        let second = 1_000_000_000;
        for (secs, cap, nanos, count) in [
            (30, 1000, 10 * second, 3),
            (30, 1000, 100_000_000, 300),
            (30, 1000, 20_000_000, 1000),
            (30, 175, 100_000_000, 175),
            (60, 1000, 100_000_000, 600),
            (30, 1, 1, 1),
        ] {
            let result = prefix(
                0..1000,
                BundleLimits {
                    tests: cap,
                    nanos: secs * 1_000_000_000,
                },
                |_| Some((Scope::Pytest, nanos)),
            );
            assert_eq!(result, (0..count).collect::<Vec<_>>());
        }
        let limits = BundleLimits {
            tests: 1000,
            nanos: 30_000_000_000,
        };
        let lengths = |times: &[Option<u64>]| {
            prefix(0..times.len(), limits, |i| {
                times[i].map(|n| (Scope::Pytest, n))
            })
        };
        assert!(lengths(&[]).is_empty());
        assert_eq!(lengths(&[None, Some(1)]), [0]);
        assert_eq!(lengths(&[Some(0), None, Some(0)]), [0]);
        assert_eq!(lengths(&[Some(u64::MAX), Some(0)]), [0]);
        assert_eq!(
            lengths(&[Some(25 * second), Some(6 * second), Some(1)]),
            [0]
        );
        assert_eq!(
            lengths(&[Some(25 * second), Some(5 * second), Some(1)]),
            [0, 1]
        );
        // Same order but different predictions on the two target hosts.
        let hosts = [
            [10 * second, 10 * second, 10 * second],
            [20 * second, 20 * second, 20 * second],
        ];
        assert_eq!(
            hosts.map(|h| prefix([2, 0, 1].into_iter(), limits, |i| Some((
                Scope::Pytest,
                h[i]
            )))),
            [vec![2, 0, 1], vec![2]]
        );
    }

    #[test]
    fn stale_member_rolls_back_and_unstarted_bundle_splits_after_recovery() -> Result<()> {
        let mut db = rusqlite::Connection::open_in_memory()?;
        db.execute_batch(crate::scheduler::SCHEMA)?;
        db.execute_batch("CREATE TABLE optional_sessions(batch_id TEXT,unit_no INTEGER,PRIMARY KEY(batch_id,unit_no));")?;
        let pick = Pick {
            unit: 2,
            additional: vec![0, 1],
            ids: vec![],
            known: None,
            estimates: None,
        };
        for batch in ["one", "other"] {
            for i in 0..3 {
                let raw=serde_json::json!([{"nodeid":format!("test_{i}"),"logical_path":"f","parameters":{}}]).to_string();
                db.execute(
                    "INSERT INTO prepared_units(batch_id,unit_no,items) VALUES(?,?,?)",
                    params![batch, i, raw],
                )?;
            }
        }
        db.execute(
            "UPDATE prepared_units SET state='blocked' WHERE batch_id='one' AND unit_no=1",
            [],
        )?;
        assert!(pick.reserve(&db.transaction()?, "one")?.is_none());
        let count = |db: &rusqlite::Connection, b: &str| {
            db.query_row(
                "SELECT count(*) FROM prepared_units WHERE batch_id=?",
                [b],
                |r| r.get::<_, usize>(0),
            )
        };
        assert_eq!(count(&db, "one")?, 3);
        db.execute("UPDATE prepared_units SET state='ready'", [])?;
        let tx = db.transaction()?;
        let (items, retry) = pick.reserve(&tx, "one")?.unwrap();
        assert!(!retry);
        assert_eq!(
            items.iter().map(|i| i.nodeid.as_str()).collect::<Vec<_>>(),
            ["test_2", "test_0", "test_1"]
        );
        assert_eq!(count(&tx, "one")?, 1);
        assert_eq!(count(&tx, "other")?, 3);
        tx.execute(
            "UPDATE prepared_units SET state='ready' WHERE batch_id='one'",
            [],
        )?;
        restore_unstarted(&tx, None)?;
        assert_eq!(count(&tx, "one")?, 3);
        assert_eq!(
            tx.query_row("SELECT count(*) FROM optional_sessions", [], |r| r
                .get::<_, u32>(0))?,
            0
        );
        tx.commit()?;
        Ok(())
    }
    #[test]
    fn forecast_matches_dispatch_for_every_allowed_cap_without_charging_setup_per_member() {
        for n in 1..=1000 {
            let limits = BundleLimits {
                tests: n,
                nanos: 30_000_000_000,
            };
            let count = 1001;
            let order = prefix(0..count, limits, |_| Some((Scope::Pytest, 1)));
            assert_eq!(order.len(), n as usize);
            let expected = count as u64 + 10 * (count as u64).div_ceil(n.into());
            let (total, last) =
                forecast((0..count).map(|_| (11, Some((Scope::Pytest, 1)))), limits).unwrap();
            assert_eq!(total, expected);
            assert_eq!(last, if 1000 % n == 0 { 11 } else { 1 });
        }
        let limits = BundleLimits {
            tests: 1000,
            nanos: 30,
        };
        // First two fit exactly, the third starts a new invocation. A
        // mandatory group is followed by a fresh process, even at zero time.
        let rows = [
            (110, Some((Scope::Pytest, 10))),
            (120, Some((Scope::Pytest, 20))),
            (101, Some((Scope::Pytest, 1))),
            (200, None),
            (100, Some((Scope::Pytest, 0))),
            (100, Some((Scope::Pytest, 0))),
        ];
        assert_eq!(forecast(rows.into_iter(), limits), Some((531, 0)));
        assert_eq!(forecast(std::iter::empty(), limits), None);
        assert_eq!(
            forecast(
                [(u64::MAX, None), (2, Some((Scope::Pytest, 1)))].into_iter(),
                limits
            ),
            Some((u64::MAX, 2))
        );
    }
}
