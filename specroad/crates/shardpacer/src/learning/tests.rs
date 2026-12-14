use super::*;
use crate::{domain::*, store::Store};
use serde_json::json;

fn candidate(host: &str, worker: &str) -> Candidate {
    Candidate {
        slot: (host.to_owned().try_into().unwrap(), worker.into()),
        disk_wait: false,
    }
}
fn add_host(db: &Connection, name: &str) {
    db.execute(
        "INSERT INTO runner_hosts VALUES(?, ' {\"slots\":2}','pins','ready',NULL)",
        [name],
    )
    .unwrap();
    db.execute("INSERT INTO learning_hosts VALUES(?, 'cpu1')", [name])
        .unwrap();
}
fn memory() -> Connection {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE runner_hosts(host TEXT PRIMARY KEY,registration TEXT,pins TEXT,mode TEXT,reason TEXT);
                      CREATE TABLE attempts(attempt_id TEXT PRIMARY KEY);").unwrap();
    db.execute_batch(SCHEMA).unwrap();
    db
}

#[test]
fn five_free_hosts_cover_five_submissions_and_share_reservations_between_concurrent_batches() {
    let db = memory();
    for h in ["a", "b", "c", "d", "e"] {
        add_host(&db, h);
    }
    let slots = || {
        ["a", "b", "c", "d", "e"]
            .into_iter()
            .map(|h| candidate(h, "worker-1"))
            .collect()
    };
    let tests = vec![TestId::try_from("t".to_owned()).unwrap()];
    for (i, h) in ["a", "b", "c", "d", "e"].into_iter().enumerate() {
        let batch = format!("batch-{i}");
        let choice = choose(&db, slots(), &tests, "env").unwrap();
        assert_eq!(choice.slot.0.as_str(), h);
        assert!(choice.learners.contains(&tests[0]));
        choice.claim(&db, &batch, 0, &tests, "env").unwrap();
        if i == 0 {
            let competing = choose(
                &db,
                vec![candidate("a", "worker-2"), candidate("b", "worker-1")],
                &tests,
                "env",
            )
            .unwrap();
            assert_eq!(competing.slot.0.as_str(), "b");
        }
        db.execute(
            "INSERT INTO learning_means VALUES('t',?,'cpu1/','env',?,1)",
            params![h, (5 - i) as u64],
        )
        .unwrap();
        db.execute("DELETE FROM learning_claims WHERE batch=?", [&batch])
            .unwrap();
    }
    let choice = choose(&db, slots(), &tests, "env").unwrap();
    assert!(choice.learners.is_empty());
    assert_eq!(choice.slot.0.as_str(), "e");
    assert_eq!(
        choose(&db, slots(), &tests, "other-env")
            .unwrap()
            .learners
            .len(),
        1
    );
    db.execute(
        "UPDATE learning_hosts SET hardware='cpu2' WHERE host='b'",
        [],
    )
    .unwrap();
    assert_eq!(
        choose(&db, slots(), &tests, "env").unwrap().slot.0.as_str(),
        "b"
    );
    db.execute(
        "INSERT INTO learning_classes VALUES('d','worker-2','slow-core')",
        [],
    )
    .unwrap();
    let new_class = choose(
        &db,
        vec![candidate("d", "worker-1"), candidate("d", "worker-2")],
        &tests,
        "env",
    )
    .unwrap();
    assert_eq!(new_class.slot.1, "worker-2");
}

#[test]
fn host_factor_weights_each_other_paired_test_once_and_accepts_a_zero_numerator() {
    let db = memory();
    let insert = |test: &str, host: &str, profile: &str, env: &str, mean: f64, samples: u64| {
        db.execute(
            "INSERT INTO learning_means VALUES(?,?,?,?,?,?)",
            params![test, host, profile, env, mean, samples],
        )
        .unwrap();
    };
    let reference = stops::Reference {
        runner: "fast".to_owned().try_into().unwrap(),
        performance: "f".into(),
        nanos: 120,
    };
    let factor = || stops::factor(&db, "current", ("slow", "s"), "env", &reference).unwrap();
    assert_eq!(factor(), (None, 0));
    insert("a", "fast", "f", "env", 10., 1);
    insert("a", "slow", "s", "env", 10., 2);
    insert("b", "fast", "f", "env", 10., 5);
    insert("b", "slow", "s", "env", 20., 1);
    insert("c", "fast", "f", "env", 10., 1);
    insert("c", "slow", "s", "env", 90., 10);
    for (host, profile) in [("fast", "f"), ("slow", "s")] {
        insert("current", host, profile, "env", 100., 2);
        insert("unrelated-env", host, profile, "different", 2., 1);
    }
    insert("zerodiv", "fast", "f", "env", 0., 1);
    insert("zerodiv", "slow", "s", "env", 14., 1);
    insert("wrong-machine", "fast", "old", "env", 2., 1);
    insert("wrong-machine", "slow", "s", "env", 12., 1);
    assert_eq!(factor(), (Some(4.), 3));
    db.execute("UPDATE learning_means SET mean_ns=0 WHERE host='slow'", [])
        .unwrap();
    assert_eq!(factor(), (Some(0.), 3));
    assert!(
        Runtime::Estimated {
            nanos: 150,
            reference_host: reference.runner,
            reference_nanos: 120,
            host_factor: 0.,
            sample_size: 3,
            lower_bound_nanos: 150
        }
        .validate()
        .is_ok()
    );
}

#[test]
fn cutoff_uses_only_this_batch_and_suspends_only_after_the_runner_confirms() {
    for factor in [None, Some(0), Some(2)] {
        check_confirmed_cutoff(factor);
    }
}

fn check_confirmed_cutoff(factor: Option<u64>) {
    const MIN: u64 = 60_000_000_000;
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let start:Start=serde_json::from_value(json!({"batch_id":"active","attempt_id":"slow-a","test_id":"t","snapshot_id":"snap",
        "identity":{"source":"repo","manifest":{"test.py":digest(b"test")},"adapter":"pytest/v1","logical_path":"test.py::test","parameters":{}},
        "environment":"env","host_id":"slow","worker_id":"worker-1","block_id":"q","occupancy_id":"o","purpose":"learning","required":[]})).unwrap();
    store.write(move |db|{
        add_host(db,"fast");add_host(db,"slow");
        db.execute_batch("INSERT INTO test_proofs VALUES('t','{}');
            INSERT INTO attempts(attempt_id,batch_id,test_id,start,received,ready) VALUES('slow-a','active','t','{}','{}','{}'),('fast-old','prior','t','{}','{}','{}'),('copy','active','t','{}','{}','{}');
            INSERT INTO results(attempt_id,delivery,binding) VALUES('fast-old','{}','old');
            INSERT INTO winners VALUES('prior','t','fast-old');
            INSERT INTO learning_context VALUES('slow-a','t','slow','cpu1/','env','{\"domain\":\"clock\",\"nanos\":0}');")?;
        db.execute("INSERT INTO learning_means VALUES('t','fast','cpu1/','env',?,1)",[120*MIN])?;
        if let Some(value) = factor {
            db.execute("INSERT INTO learning_means VALUES('other','fast','cpu1/','env',10,1),('other','slow','cpu1/','env',?,2)",[value*10])?;
        }
        Ok(())
    }).unwrap();
    let stamp = |nanos| Stamp {
        domain: "clock".into(),
        nanos,
    };
    assert_eq!(store.learning_tolerance(None).unwrap(), 30);
    assert!(
        store
            .permit_learning_stop(&start, stamp(150 * MIN))
            .is_err()
    );
    store.write(|db|{db.execute_batch("INSERT INTO results(attempt_id,delivery,binding) VALUES('copy','{}','copy'); INSERT INTO winners VALUES('active','t','copy')")?;Ok(())}).unwrap();
    assert!(
        store
            .permit_learning_stop(&start, stamp(150 * MIN - 1))
            .is_err()
    );
    store.write(|db| {
        db.execute_batch("INSERT INTO attempts(attempt_id,batch_id,test_id,start,received,ready) VALUES('sibling','active','t','{}','{}','{}');
            INSERT INTO runner_parts VALUES('slow-a','slow-a','active',0),('sibling','slow-a','active',0)")?;
        Ok(())
    }).unwrap();
    assert!(
        matches!(store.permit_learning_stop(&start, stamp(150 * MIN)),Err(crate::Error::Conflict(reason)) if reason.contains("shared execution"))
    );
    store
        .write(|db| {
            db.execute(
                "INSERT INTO results(attempt_id,delivery,binding) VALUES('sibling','{}','sibling')",
                [],
            )?;
            Ok(())
        })
        .unwrap();
    store
        .permit_learning_stop(&start, stamp(150 * MIN))
        .unwrap();
    let finish = Finish {
        key: start.key.clone(),
        outcome: Outcome::Aborted,
        reason: Some(stops::TIMEOUT.into()),
        runtime: Runtime::Incomplete {
            lower_bound_nanos: 150 * MIN + 2,
        },
        artifacts: Default::default(),
        optional_artifacts: Default::default(),
        phases: vec![],
        phase: None,
        adapter_report: None,
    };
    store
        .write(move |db| {
            assert_eq!(
                db.query_row("SELECT count(*) FROM learning_marks", [], |r| r
                    .get::<_, usize>(0))?,
                0
            );
            let wire = crate::store::json(&finish)?;
            let tx = db.transaction()?;
            tx.execute(
                "INSERT INTO results(attempt_id,delivery,binding) VALUES('slow-a',?,'immutable')",
                [&wire],
            )?;
            tx.execute(
                "INSERT INTO timings VALUES('slow-a',?)",
                [crate::store::json(&finish.runtime)?],
            )?;
            for _ in 0..2 {
                stops::confirm(&tx, &finish)?;
            }
            assert_eq!(
                tx.query_row("SELECT requested FROM learning_marks", [], |r| r
                    .get::<_, usize>(0))?,
                0
            );
            let stored: String = tx.query_row(
                "SELECT runtime FROM timings WHERE attempt_id='slow-a'",
                [],
                |r| r.get(0),
            )?;
            let actual: Runtime = serde_json::from_str(&stored)?;
            let bound = 150 * MIN + 2;
            let expected = match factor {
                None => Runtime::Incomplete {
                    lower_bound_nanos: bound,
                },
                Some(k) => Runtime::Estimated {
                    nanos: bound.max(120 * MIN * k),
                    reference_host: "fast".to_owned().try_into()?,
                    reference_nanos: 120 * MIN,
                    host_factor: k as f64,
                    sample_size: 1,
                    lower_bound_nanos: bound,
                },
            };
            assert_eq!(actual, expected);
            assert_eq!(
                tx.query_row(
                    "SELECT delivery FROM results WHERE attempt_id='slow-a'",
                    [],
                    |r| r.get::<_, String>(0)
                )?,
                wire
            );
            tx.commit()?;
            Ok(())
        })
        .unwrap();
    drop(store);
    let reopened = Store::open(root.path()).unwrap();
    assert_eq!(
        reopened
            .read()
            .unwrap()
            .query_row("SELECT confirmed FROM learning_stops", [], |r| r
                .get::<_, usize>(0))
            .unwrap(),
        1
    );
    assert_eq!(reopened.learning_tolerance(Some("10")).unwrap(), 10);
    assert!(stops::due(120 * MIN, 10, 130 * MIN));
    assert!(!stops::due(120 * MIN, 10, 130 * MIN - 1));
}
