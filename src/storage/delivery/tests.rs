use super::*;
use crate::domain::{Artifact, Finish, Outcome, Runtime, Start, TestIdentity, digest};
use serde_json::json;

fn member(store: &Store, id: &str) -> Finish {
    let identity: TestIdentity = serde_json::from_value(json!({
        "source":"work", "manifest":{"cases.py":digest(b"source")},
        "adapter":"pytest/v1", "logical_path":format!("cases.py::{id}"),"parameters":{}
    }))
    .unwrap();
    let start: Start = serde_json::from_value(json!({
        "batch_id":"b","test_id":identity.id().unwrap(),"attempt_id":id,"snapshot_id":"s",
        "identity":identity,"environment":"linux","host_id":"host","worker_id":"slot",
        "block_id":"block","occupancy_id":"group","purpose":"regular","required":[]
    }))
    .unwrap();
    let stamp = store.clock.now();
    let key = start.key.clone();
    store
        .write(move |db| Store::record_attempt(db, &start, &stamp, &stamp))
        .unwrap();
    Finish {
        key,
        outcome: Outcome::Passed,
        runtime: Runtime::Measured { nanos: 3 },
        artifacts: Default::default(),
        optional_artifacts: Default::default(),
        adapter_report: None,
        phases: vec![],
        reason: None,
        phase: None,
    }
}

// Hold the single writer before dequeueing. This proves coalescing and FIFO
// ordering without sleeps or assumptions about thread scheduling.
fn hold(store: &Store) -> mpsc::Sender<()> {
    let (release, latch) = mpsc::channel();
    store.background(move |_| latch.recv().map_err(|_| Error::Closed));
    release
}

#[test]
fn ready_prefix_shares_commit_without_waiting_for_bytes_or_crossing_a_barrier() {
    let temp = tempfile::tempdir().unwrap();
    let store = Store::open(temp.path()).unwrap();
    let mut missing = member(&store, "missing");
    missing.artifacts.insert(
        "report".into(),
        Artifact {
            sha256: digest(b"x"),
            length: 1,
        },
    );
    assert!(store.announce_member(missing.clone()).unwrap().is_none());
    let a = member(&store, "a");
    let b = member(&store, "b");
    let c = member(&store, "c");
    let first = hold(&store);
    let send = |m: &Finish| store.announce_member(m.clone()).unwrap().unwrap();
    let left = send(&a);
    let replay = send(&a);
    let mut conflict = a.clone();
    conflict.outcome = Outcome::Failed;
    let rejected = send(&conflict);
    let right = send(&b);
    let second = hold(&store);
    let next = send(&c);
    assert!(matches!(left.0.try_recv(), Err(mpsc::TryRecvError::Empty)));
    first.send(()).unwrap();
    let receipt = left.wait(&store).unwrap();
    assert_eq!(receipt.ack, replay.wait(&store).unwrap().ack);
    assert!(matches!(rejected.wait(&store), Err(Error::Conflict(_))));
    assert_eq!(right.wait(&store).unwrap().ack.key, b.key);
    let stamp = |m: &Finish| store.attempt(&m.key.attempt_id).unwrap().result_durable;
    assert!(stamp(&a).is_some());
    assert_eq!(stamp(&a), stamp(&b));
    assert!(stamp(&c).is_none());
    assert!(
        store
            .attempt(&missing.key.attempt_id)
            .unwrap()
            .ack
            .is_none()
    );
    assert!(matches!(next.0.try_recv(), Err(mpsc::TryRecvError::Empty)));
    second.send(()).unwrap();
    next.wait(&store).unwrap();
    assert_ne!(stamp(&a), stamp(&c));
    assert_eq!(
        store
            .read()
            .unwrap()
            .query_row("SELECT count(*) FROM winners", [], |r| r.get::<_, usize>(0))
            .unwrap(),
        3
    );
}

#[test]
fn error_after_insert_rolls_back_only_the_rejected_member() {
    let temp = tempfile::tempdir().unwrap();
    let store = Store::open(temp.path()).unwrap();
    let members = ["a", "bad", "c"].map(|name| member(&store, name));
    store
        .write(|db| {
            db.execute_batch(
                "CREATE TRIGGER reject BEFORE INSERT ON timing_values WHEN NEW.attempt_id='bad'
        BEGIN SELECT RAISE(ABORT,'timing rejected'); END;",
            )?;
            Ok(())
        })
        .unwrap();
    let release = hold(&store);
    let [a, b, c] = members
        .clone()
        .map(|m| store.announce_member(m).unwrap().unwrap());
    release.send(()).unwrap();
    a.wait(&store).unwrap();
    assert!(b.wait(&store).is_err());
    c.wait(&store).unwrap();
    assert!(
        store
            .attempt(&members[1].key.attempt_id)
            .unwrap()
            .result
            .is_none()
    );
    store
        .write(|db| {
            db.execute_batch("DROP TRIGGER reject")?;
            Ok(())
        })
        .unwrap();
    assert_eq!(
        store.finish(members[1].clone()).unwrap().key,
        members[1].key
    );
}

#[test]
fn failed_stamp_transaction_replays_durable_results_without_inventing_timestamps() {
    let temp = tempfile::tempdir().unwrap();
    let store = Store::open(temp.path()).unwrap();
    let members = ["a", "b"].map(|name| member(&store, name));
    store
        .write(|db| {
            db.execute_batch(
                "CREATE TRIGGER reject BEFORE UPDATE OF durable ON results WHEN NEW.attempt_id='b'
        BEGIN SELECT RAISE(ABORT,'stamp rejected'); END;",
            )?;
            Ok(())
        })
        .unwrap();
    let release = hold(&store);
    let tickets = members
        .clone()
        .map(|m| store.announce_member(m).unwrap().unwrap());
    release.send(()).unwrap();
    for ticket in tickets {
        assert!(ticket.wait(&store).is_err());
    }
    drop(store);
    let reopened = Store::open(temp.path()).unwrap();
    for m in members {
        let ack = reopened.finish(m.clone()).unwrap();
        let record = reopened.attempt(&m.key.attempt_id).unwrap();
        assert_eq!(record.ack, Some(ack));
        assert_eq!(
            record.result_durable_missing_reason.as_deref(),
            Some("commit_timestamp_unobserved")
        );
    }
    assert_eq!(
        reopened
            .read()
            .unwrap()
            .query_row("SELECT count(*) FROM timings", [], |r| r.get::<_, usize>(0))
            .unwrap(),
        2
    );
}

#[test]
fn group_send_is_atomic_and_preserves_a_known_send_instant() {
    let temp = tempfile::tempdir().unwrap();
    let store = Store::open(temp.path()).unwrap();
    let ids = ["a", "b", "c"].map(|id| member(&store, id).key.attempt_id);
    let original = store.clock.now();
    store.sent(ids[0].clone(), original.clone()).unwrap();
    store.write(|db| {
        db.execute_batch("CREATE TRIGGER halt BEFORE UPDATE OF grant_sent ON attempts WHEN NEW.attempt_id='c'
        BEGIN SELECT RAISE(ABORT,'send failed'); END;")?;
        Ok(())
    }).unwrap();
    assert!(store.sent_group(ids.to_vec(), store.clock.now()).is_err());
    assert!(store.attempt(&ids[1]).unwrap().grant_sent.is_none());
    store
        .write(|db| {
            db.execute_batch("DROP TRIGGER halt")?;
            Ok(())
        })
        .unwrap();
    let recovered = store.clock.now();
    store.sent_group(ids.to_vec(), recovered.clone()).unwrap();
    assert_eq!(store.attempt(&ids[0]).unwrap().grant_sent, Some(original));
    for id in &ids[1..] {
        assert_eq!(
            store.attempt(id).unwrap().grant_sent.as_ref(),
            Some(&recovered)
        );
    }
}

#[test]
fn one_and_thirty_two_ready_results_survive_restart_with_the_same_receipts() {
    for size in [1, 32] {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let batch: Vec<_> = (0..size)
            .map(|i| member(&store, &format!("test{i}")))
            .collect();
        let release = hold(&store);
        let waiting: Vec<_> = batch
            .iter()
            .map(|m| store.announce_member(m.clone()).unwrap().unwrap())
            .collect();
        assert!(
            waiting
                .iter()
                .all(|w| matches!(w.0.try_recv(), Err(mpsc::TryRecvError::Empty)))
        );
        let now = Instant::now();
        release.send(()).unwrap();
        let receipts: Vec<_> = waiting
            .into_iter()
            .map(|w| w.wait(&store).unwrap().ack)
            .collect();
        println!("FULL {size} ready receipts {:?}", now.elapsed());
        let observed = store
            .attempt(&batch[0].key.attempt_id)
            .unwrap()
            .result_durable;
        assert!(observed.is_some());
        drop(store);
        let reopened = Store::open(dir.path()).unwrap();
        for (m, receipt) in batch.into_iter().zip(receipts) {
            assert_eq!(
                reopened.attempt(&m.key.attempt_id).unwrap().result_durable,
                observed
            );
            assert_eq!(
                reopened
                    .announce_member(m)
                    .unwrap()
                    .unwrap()
                    .wait(&reopened)
                    .unwrap()
                    .ack,
                receipt
            );
        }
        assert_eq!(
            reopened
                .read()
                .unwrap()
                .query_row("SELECT count(*) FROM results", [], |row| row
                    .get::<_, usize>(0))
                .unwrap(),
            size
        );
    }
}

#[test]
fn runner_measurement_order_survives_late_replay_early_failure_and_restart() {
    use crate::clock::{Interval, Stamp};
    let temp = tempfile::tempdir().unwrap();
    let store = Store::open(temp.path()).unwrap();
    let timed = |name: &str, tick: u64, nanos: u64| {
        let mut f = member(&store, name);
        let id = name.to_owned();
        store
            .write(move |db| {
                db.execute(
                    "INSERT INTO learning_context VALUES(?,'series','host','cpu','python',NULL,1)",
                    [id],
                )?;
                Ok(())
            })
            .unwrap();
        let at = |nanos| Stamp {
            domain: "runner-boot".into(),
            nanos,
        };
        f.phases.push(Interval {
            phase: "pytest_teardown".into(),
            start: at(tick - 1),
            end: at(tick),
        });
        // The wall clock jumps backwards. Monotonic order still wins.
        f.adapter_report = Some(json!({"measured_end_unix_ns": 10_000 - tick}));
        f.runtime = Runtime::Measured { nanos };
        f
    };
    let deliver = |s: &Store, f: &Finish| {
        s.announce_member(f.clone())
            .unwrap()
            .unwrap()
            .wait(s)
            .unwrap()
            .ack
    };
    let read = |s: &Store| {
        s.read()
            .unwrap()
            .query_row(
                "SELECT duration_ns,samples FROM learning_latest WHERE test='series'",
                [],
                |r| Ok((r.get::<_, u64>(0)?, r.get::<_, u64>(1)?)),
            )
            .unwrap()
    };
    // Grant order, end order and delivery order are all different.
    let latest = timed("latest", 30, 4_000_000_000);
    let old = timed("old", 10, 1_000_000_000);
    let delayed = timed("delayed", 20, 61_000_000_000);
    deliver(&store, &old);
    deliver(&store, &latest);
    let receipt = deliver(&store, &delayed);
    assert_eq!(receipt, deliver(&store, &delayed));
    assert_eq!(read(&store), (4_000_000_000, 3));
    let mut fail = timed("early", 40, 3);
    fail.outcome = Outcome::Failed;
    fail.reason = Some("assertion failed before slow work".into());
    deliver(&store, &fail);
    let mut cutoff = timed("bound", 50, 6);
    cutoff.outcome = Outcome::Aborted;
    cutoff.reason = Some("cancelled".into());
    cutoff.phase = Some("execution".into());
    cutoff.runtime = Runtime::Incomplete {
        lower_bound_nanos: 6,
    };
    deliver(&store, &cutoff);
    let mut estimate = timed("estimated", 60, 7);
    estimate.runtime = Runtime::Estimated {
        nanos: 7,
        reference_host: "ref".to_string().try_into().unwrap(),
        reference_nanos: 7,
        host_factor: 1.,
        sample_size: 1,
        lower_bound_nanos: 6,
    };
    deliver(&store, &estimate);
    assert_eq!(read(&store), (4_000_000_000, 3));
    let results=store.read().unwrap().query_row(
        "SELECT count(*),sum(json_extract(delivery,'$.outcome')='failed') FROM results JOIN timings USING(attempt_id)",[],
        |r|Ok((r.get::<_,usize>(0)?,r.get::<_,usize>(1)?))).unwrap();
    assert_eq!(results, (6, 1));
    use crate::learning::evidence::{Evidence, Sample};
    let samples = |s: &Store| {
        let db = s.read().unwrap();
        let mut stmt = db
            .prepare("SELECT attempt_id,evidence FROM timing_values ORDER BY attempt_id")
            .unwrap();
        stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                Evidence::decode(row.get(1)?).unwrap().sample,
            ))
        })
        .unwrap()
        .collect::<rusqlite::Result<std::collections::BTreeMap<_, _>>>()
        .unwrap()
    };
    let before = samples(&store);
    assert_eq!(before["old"], Sample::First);
    assert_eq!(before["latest"], Sample::Repeat);
    assert_eq!(before["delayed"], Sample::Repeat);
    assert_eq!(before["early"], Sample::Failed);
    assert_eq!(before["bound"], Sample::Incomplete);
    assert_eq!(before["estimated"], Sample::Estimated);
    let zero = timed("zero", 70, 0);
    deliver(&store, &zero);
    assert_eq!(read(&store), (0, 4));
    let after = samples(&store);
    assert_eq!(after["zero"], Sample::Repeat);
    assert_eq!(after.len(), 7);
    for (name, kind) in &before {
        assert_eq!(after[name], *kind);
    }
    drop(store);
    let reopened = Store::open(temp.path()).unwrap();
    assert_eq!(receipt, deliver(&reopened, &delayed));
    assert_eq!(read(&reopened), (0, 4));
    assert_eq!(samples(&reopened), after);
}
