//! Price missing hosts in memory. Estimates never enter the measurement table,
//! count towards a host factor or authorize a learning timeout.
use super::{BTreeMap, Connection, HostId, Measured, Result, params};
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
        "SELECT i.id, m.requested FROM inputs i JOIN learning_marks m ON m.test=i.series
           AND m.host=?2 AND m.profile=?3 AND m.environment=?4
         UNION ALL
         SELECT i.id,0 FROM inputs i JOIN learning_claims c ON c.test=i.id
           AND c.host=?2 AND c.profile=?3 AND c.environment=?4
         UNION ALL
         SELECT i.id,0 FROM inputs i JOIN runtime_aliases alias ON alias.runtime_key=i.series
           JOIN learning_claims c ON c.test=alias.test_id
           AND c.host=?2 AND c.profile=?3 AND c.environment=?4"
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
}
