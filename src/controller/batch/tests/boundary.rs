//! Compare the old full binding and the compact query on identical controller data.
use super::*;
use crate::{domain::Parameter, failfast::BOUNDARY_START};
use std::time::Instant;

const FULL: &str = "SELECT a.original FROM runner_parts p JOIN full_attempts a ON a.attempt_id=p.attempt WHERE p.leader=? AND p.attempt=?";

fn read_start(db: &Connection, sql: &str, leader: &str, attempt: &str) -> Result<Start> {
    let raw: String = db
        .prepare_cached(sql)?
        .query_row([leader, attempt], |r| r.get(0))?;
    Ok(serde_json::from_str(&raw)?)
}

fn leader(n: usize) -> usize {
    // The second required group member reports on the first member's stream.
    if n == 3 { 2 } else { n }
}

fn prepare(store: &Store, full: bool) -> Result<Vec<Start>> {
    let names =
        ["single", "parameter[42]", "group_a", "group_b", "learn"].map(|s| format!("test.py::{s}"));
    let batch = submit_with_groups(
        store,
        names.to_vec(),
        Default::default(),
        vec![names[2..4].to_vec()],
    )?;
    let manifest: BTreeMap<_, _> = (0..4096)
        .map(|i| {
            (
                format!("source/module_{i}.py"),
                digest(format!("file {i}").as_bytes()),
            )
        })
        .collect();
    let mut starts = Vec::new();
    for (n, name) in names.iter().chain([&names[0]]).enumerate() {
        let mut start = grant(store, &batch, &item(name), &format!("a{n}"))?;
        start.identity.manifest = manifest.clone().into();
        if n == 1 {
            start.identity.parameters.insert(
                "index".into(),
                Parameter {
                    kind: "int".into(),
                    value: 42.into(),
                },
            );
        }
        start.key.test_id = start.identity.id()?;
        start.purpose = match n {
            4 => Purpose::Learning,
            5 => Purpose::Copy,
            _ => Purpose::Regular,
        };
        starts.push(start);
    }
    let bindings = starts.clone();
    let now = store.clock.now();
    store.write(move |db| {
        let tx = db.transaction()?;
        tx.execute(
            "INSERT INTO batch_failfast(batch_id,maximum) VALUES(?,1)",
            [batch.as_str()],
        )?;
        reserve(&tx, &bindings, true)?;
        for (n, start) in bindings.iter().enumerate() {
            Store::record_attempt(&tx, start, &now, &now)?;
            tx.execute(
                "INSERT INTO runner_parts VALUES(?,?,?,?)",
                params![
                    start.key.attempt_id.as_str(),
                    bindings[leader(n)].key.attempt_id.as_str(),
                    batch.as_str(),
                    leader(n)
                ],
            )?;
        }
        if full {
            // Feed exactly the former query's payload to the same decision code.
            for (n, start) in bindings.iter().enumerate() {
                let raw: String = tx.prepare_cached(FULL)?.query_row(
                    [
                        bindings[leader(n)].key.attempt_id.as_str(),
                        start.key.attempt_id.as_str(),
                    ],
                    |r| r.get(0),
                )?;
                tx.execute(
                    "UPDATE attempts SET start=? WHERE attempt_id=?",
                    params![raw, start.key.attempt_id.as_str()],
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    })?;
    Ok(starts)
}

#[test]
fn large_manifest_keeps_every_binding_and_is_faster_to_read() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::open(dir.path())?;
    let starts = prepare(&store, false)?;
    let db = store.read()?;
    for (n, original) in starts.iter().enumerate() {
        let leader = starts[leader(n)].key.attempt_id.as_str();
        let id = original.key.attempt_id.as_str();
        let full = read_start(&db, FULL, leader, id)?;
        assert_eq!(&full, original);
        let compact = read_start(&db, BOUNDARY_START, leader, id)?;
        let mut expected = full.clone();
        expected.identity.manifest = Default::default();
        expected.identity.parameters.clear();
        assert_eq!(compact, expected);
        let mut times = [Vec::new(), Vec::new()];
        for i in 0..7 {
            for j in [i % 2, 1 - i % 2] {
                let start = Instant::now();
                let record = read_start(&db, [FULL, BOUNDARY_START][j], leader, id)?;
                times[j].push(start.elapsed());
                assert_eq!(record.key, original.key);
            }
        }
        for series in &mut times {
            series.sort();
        }
        eprintln!(
            "AK-128 {id} {:?} median of 7 full={:?} compact={:?}",
            original.purpose, times[0][3], times[1][3]
        );
        assert!(times[1][3] < times[0][3]);
        assert_eq!(store.attempt(&original.key.attempt_id)?.start, full);
    }
    Ok(())
}

fn exercise(full: bool, cancel: bool) -> Result<Vec<serde_json::Value>> {
    let dir = tempfile::tempdir()?;
    let store = Store::open(dir.path())?;
    let starts = prepare(&store, full)?;
    let batch = starts[0].key.batch_id.clone();
    let urgent = submit(&store, vec!["other".into()], Default::default())?;
    let event = |index: usize, number| {
        let s = &starts[index];
        Event {
            completed_test_ns: None,
            key: s.key.clone(),
            number,
            notice: Notice::Start {
                nodeid: s.selector.clone().unwrap(),
            },
        }
    };
    let id = |n: usize| starts[leader(n)].key.attempt_id.clone();
    let mut decisions = Vec::new();
    let mut bad = event(0, 1);
    bad.key.test_id = starts[1].key.test_id.clone();
    assert!(matches!(
        store.boundary(id(0), bad),
        Err(Error::Conflict(_))
    ));
    let mut wrong = event(0, 1);
    wrong.notice = event(1, 1).notice;
    assert!(matches!(
        store.boundary(id(0), wrong),
        Err(Error::Conflict(_))
    ));
    assert!(store.boundary(id(1), event(0, 1)).is_err());
    let mut record = |s: &Store, n: usize, e: Event, expected: bool| -> Result<()> {
        let decision = s.boundary(id(n), e.clone())?;
        assert_eq!(decision.allow(), expected);
        let value = serde_json::to_value(decision)?;
        assert_eq!(serde_json::to_value(s.boundary(id(n), e)?)?, value);
        decisions.push(value);
        Ok(())
    };
    record(&store, 0, event(0, 1), true)?;
    assert!(matches!(
        store.boundary(id(0), event(1, 1)),
        Err(Error::Conflict(_))
    ));
    record(&store, 2, event(2, 1), true)?;
    assert_eq!(
        store.set_priority(urgent.clone(), 20)?.batch_id,
        Some(urgent)
    );
    // The required group keeps its session. An outdated speculative copy cannot enter it.
    record(&store, 3, event(3, 2), true)?;
    record(&store, 5, event(5, 1), false)?;
    assert_eq!(
        store.set_priority(batch.clone(), 30)?.batch_id,
        Some(batch.clone())
    );
    record(&store, 4, event(4, 1), true)?;
    drop(store);
    let store = Store::open(dir.path())?;
    record(&store, 3, event(3, 2), true)?;
    if cancel {
        assert_eq!(store.cancel_batch(batch)?, 4);
    } else {
        let mut failure = event(0, 2);
        failure.notice = Notice::Failures {
            nodeid: failure.notice.selector().into(),
            total: 1,
        };
        record(&store, 0, failure, true)?;
        let failed: u64 = store.read()?.query_row(
            "SELECT failed FROM batch_failfast WHERE batch_id=?",
            [batch.as_str()],
            |r| r.get(0),
        )?;
        assert_eq!(failed, 1);
    }
    record(&store, 1, event(1, 1), false)?;
    record(&store, 0, event(0, 1), true)?;
    for s in starts {
        assert_eq!(store.attempt(&s.key.attempt_id)?.start, s);
    }
    Ok(decisions)
}

#[test]
fn full_and_compact_decisions_match_across_restart_failfast_and_cancellation() -> Result<()> {
    for cancel in [false, true] {
        assert_eq!(exercise(true, cancel)?, exercise(false, cancel)?);
    }
    Ok(())
}
#[test]
fn bundle_boundaries_are_inclusive_and_replay_stable_after_restart() -> Result<()> {
    for (elapsed, urgent, cancel, allow, deferred) in [
        (29_999_999_999, false, false, true, false),
        (30_000_000_000, false, false, false, true),
        (u64::MAX, false, false, false, true),
        (1, true, false, false, true),
        (30_000_000_000, false, true, false, false),
    ] {
        let dir = tempfile::tempdir()?;
        let store = Store::open(dir.path())?;
        let starts = prepare(&store, false)?;
        let leader = starts[0].key.attempt_id.clone();
        let batch = starts[0].key.batch_id.clone();
        store.write(|db| {
            db.execute("UPDATE runner_parts SET leader='a0',unit_no=0 WHERE attempt='a1'",[])?;
            db.execute("INSERT INTO optional_sessions SELECT batch_id,unit_no FROM runner_parts WHERE attempt='a0'",[])?;
            Ok(())
        })?;
        let event = |index: usize, number, completed_test_ns| Event {
            number,
            completed_test_ns,
            key: starts[index].key.clone(),
            notice: Notice::Start {
                nodeid: starts[index].selector.clone().unwrap(),
            },
        };
        let first = event(0, 1, None);
        assert!(
            serde_json::to_value(&first)?
                .get("completed_test_ns")
                .is_none()
        );
        assert!(store.boundary(leader.clone(), first.clone())?.allow());
        if urgent {
            let other = submit(&store, vec!["urgent".into()], Default::default())?;
            store.set_priority(other, 20)?;
        }
        if cancel {
            store.cancel_batch(batch)?;
        }
        let next = event(1, 2, Some(elapsed));
        let answer = store.boundary(leader.clone(), next.clone())?;
        assert_eq!(answer.allow(), allow, "{elapsed} {urgent} {cancel}");
        assert_eq!(
            serde_json::to_value(&answer)?["deferred"]
                .as_bool()
                .unwrap_or(false),
            deferred
        );
        drop(store);
        let store = Store::open(dir.path())?;
        store.transfer_settings(Some("bundle_target_seconds"), Some("60"))?;
        assert!(store.boundary(leader.clone(), first)?.allow());
        assert_eq!(
            serde_json::to_value(store.boundary(leader.clone(), next)?)?,
            serde_json::to_value(answer)?
        );
        assert!(matches!(
            store.boundary(leader, event(1, 2, Some(elapsed - 1))),
            Err(Error::Conflict(_))
        ));
        let counts: (usize, usize) = store.read()?.query_row(
            "SELECT (SELECT count(*) FROM permitted_tests),count(*) FROM boundary_decisions",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        assert_eq!(counts, (1 + usize::from(allow), 2));
        if deferred {
            let stale = store.boundary(starts[0].key.attempt_id.clone(), event(1, 3, Some(0)))?;
            assert!(!stale.allow());
        }
    }
    Ok(())
}
