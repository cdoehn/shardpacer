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
                      CREATE TABLE attempts(attempt_id TEXT PRIMARY KEY);
                      CREATE TABLE results(attempt_id TEXT PRIMARY KEY,delivery TEXT NOT NULL);").unwrap();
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
            "INSERT INTO learning_latest(test,host,profile,environment,duration_ns,samples) VALUES('t',?,'cpu1/','env',?,1)",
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
            "INSERT INTO learning_latest(test,host,profile,environment,duration_ns,samples) VALUES(?,?,?,?,?,?)",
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
    db.execute(
        "UPDATE learning_latest SET duration_ns=0 WHERE host='slow'",
        [],
    )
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
        let first = replay_confirmed_cutoff(factor);
        assert_eq!(first, replay_confirmed_cutoff(factor));
    }
}

fn replay_confirmed_cutoff(factor: Option<u64>) -> (Vec<String>, u128, Vec<Runtime>) {
    const MIN: u64 = 60_000_000_000;
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let start:Start=serde_json::from_value(json!({"batch_id":"active","attempt_id":"slow-a","test_id":"t","snapshot_id":"snap",
        "identity":{"source":"repo","manifest":{"test.py":digest(b"test")},"adapter":"pytest/v1","logical_path":"test.py::test","parameters":{}},
        "environment":"env","host_id":"slow","worker_id":"worker-1","block_id":"q","occupancy_id":"o","purpose":"learning","required":[]})).unwrap();
    let saved_start = crate::store::json(&start).unwrap();
    store.write(move |db|{
        db.execute("INSERT INTO batches(batch_id,source,requested,snapshot,selection,priority,received) VALUES('active','repo',json_object('header',json_object('environment','env','single_session',0,'groups',json_array())),'snap','[]',0,'{}')",[])?;
        add_host(db,"fast");add_host(db,"slow");
        db.execute_batch("INSERT INTO test_proofs VALUES('t','{}');
            INSERT INTO attempts(attempt_id,batch_id,test_id,start,received,ready) VALUES('slow-a','active','t','{}','{}','{}'),('fast-old','prior','t','{}','{}','{}'),('copy','active','t','{}','{}','{}');
            INSERT INTO results(attempt_id,delivery,binding) VALUES('fast-old','{}','old');
            INSERT INTO winners VALUES('prior','t','fast-old');
            INSERT INTO learning_context VALUES('slow-a','t','slow','cpu1/','env','{\"domain\":\"clock\",\"nanos\":0}',1);")?;
        db.execute("INSERT INTO learning_latest(test,host,profile,environment,duration_ns,samples) VALUES('t','fast','cpu1/','env',?,1)",[120*MIN])?;
        db.execute("UPDATE attempts SET start=? WHERE attempt_id='slow-a'",[saved_start])?;
        if let Some(value) = factor {
            db.execute("INSERT INTO learning_latest(test,host,profile,environment,duration_ns,samples) VALUES('other','fast','cpu1/','env',10,1),('other','slow','cpu1/','env',?,2)",[value*10])?;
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
    assert_eq!(
        store
            .reserve_learning_stop(&start, stamp(150 * MIN), vec![])
            .unwrap(),
        None
    );
    store.learning_tolerance(Some("31")).unwrap();
    assert!(
        store
            .permit_learning_stop(&start, stamp(150 * MIN))
            .is_err()
    );
    store.learning_tolerance(Some("30")).unwrap();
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
    let unconfirmed = finish.clone();
    store
        .write(move |db| {
            stops::confirm(db, &unconfirmed)?;
            assert_eq!(
                db.query_row("SELECT confirmed FROM learning_stops", [], |row| row
                    .get::<_, usize>(0))?,
                0
            );
            Ok(())
        })
        .unwrap();
    store
        .permit_learning_stop(&start, stamp(150 * MIN))
        .unwrap();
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
    let mut later = start.clone();
    later.key.attempt_id = "later".to_owned().try_into().unwrap();
    later.key.batch_id = "followup".to_owned().try_into().unwrap();
    later.purpose = Purpose::Regular;
    reopened.write(move |db| {
        let tx=db.transaction()?;
        tx.execute("INSERT INTO batches(batch_id,source,requested,snapshot,selection,priority,received) VALUES('followup','repo',json_object('header',json_object('environment','env','single_session',0,'groups',json_array())),'snap','[]',0,'{}')",[])?;
        tx.execute("INSERT INTO attempts(attempt_id,batch_id,test_id,start,received,ready) VALUES('later','followup','t',?,'{}','{}')",[crate::store::json(&later)?])?;
        tx.execute("INSERT INTO learning_context VALUES('later','t','slow','cpu1/','env',NULL,1)",[])?;
        let finish=Finish{key:later.key.clone(),outcome:Outcome::Passed,reason:None,
            runtime:Runtime::Measured{nanos:200*MIN},artifacts:Default::default(),optional_artifacts:Default::default(),phases:vec![],phase:None,adapter_report:None};
        tx.execute("INSERT INTO results(attempt_id,delivery,binding) VALUES('later',?,'complete')",[crate::store::json(&finish)?])?;
        tx.execute("INSERT INTO timings VALUES('later',?)",[crate::store::json(&finish.runtime)?])?;
        finished(&tx,&later,&finish)?;
        tx.commit()?;Ok(())
    }).unwrap();
    let history = reopened.timing_list("repo", Some("t"), None).unwrap();
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].measured_series_sample, Some(false));
    assert_eq!(history[1].measured_series_sample, Some(true));
    assert!(history[0].observed_at_unix_ms.is_none() && history[0].age_ms.is_none());
    let cutoff = history[0].learning_cutoff.as_ref().unwrap();
    assert_eq!(
        (
            cutoff.reference_runner.as_str(),
            cutoff.reference_performance.as_str()
        ),
        ("fast", "cpu1/")
    );
    assert_eq!(cutoff.reference_nanos, 120 * MIN);
    assert_eq!(cutoff.elapsed_nanos, 150 * MIN);
    assert_eq!(cutoff.host_factor, factor.map(|k| k as f64));
    assert_eq!(cutoff.sample_size, u64::from(factor.is_some()));
    assert_eq!(cutoff.protection, "durable_batch_result");
    assert_eq!(
        cutoff.runner_runtime,
        Runtime::Incomplete {
            lower_bound_nanos: 150 * MIN + 2
        }
    );
    assert!(history[1].learning_cutoff.is_none());
    assert_eq!(history[1].runtime, Runtime::Measured { nanos: 200 * MIN });
    assert_eq!(reopened.learning_tolerance(Some("10")).unwrap(), 10);
    assert!(stops::due(120 * MIN, 10, 130 * MIN));
    assert!(!stops::due(120 * MIN, 10, 130 * MIN - 1));
    let threshold = stops::limit_nanos(cutoff.reference_nanos, 30);
    reopened
        .write(|db| {
            add_host(db, "fresh");
            Ok(())
        })
        .unwrap();
    let db = reopened.read().unwrap();
    let test = TestId::try_from("t".to_owned()).unwrap();
    let gaps: Vec<_> = ["fast", "slow", "fresh"]
        .into_iter()
        .filter(|host| {
            choose(
                &db,
                vec![candidate(host, "worker-1")],
                std::slice::from_ref(&test),
                "env",
            )
            .unwrap()
            .learners
            .contains(&test)
        })
        .map(str::to_owned)
        .collect();
    assert_eq!(gaps, ["fresh"]);
    assert_eq!(threshold, u128::from(150 * MIN));
    (
        gaps,
        threshold,
        history.into_iter().map(|row| row.runtime).collect(),
    )
}

#[test]
fn arithmetic_host_factor_uses_full_observations_and_gives_each_test_one_vote() {
    let db = memory();
    db.execute_batch("CREATE TABLE runner_parts(attempt TEXT PRIMARY KEY, unit_no INTEGER)")
        .unwrap();
    let reference = stops::Reference {
        runner: "ref".to_owned().try_into().unwrap(),
        performance: "class".into(),
        nanos: 120,
    };
    let read = || stops::factor(&db, "waiting", ("target", "class"), "python", &reference).unwrap();
    let record = |id: &str, attempt: &str, host: &str, nanos: u64| {
        let start:Start=serde_json::from_value(json!({"batch_id":attempt,"attempt_id":attempt,"test_id":id,"snapshot_id":"s",
            "identity":{"source":"repo","manifest":{"tests.py":digest(b"test")},"adapter":"pytest/v1","logical_path":id,"parameters":{}},
            "environment":"env","host_id":host,"worker_id":"worker-1","block_id":"b","occupancy_id":"o","purpose":"regular","required":[]})).unwrap();
        db.execute("INSERT INTO attempts VALUES(?)", [attempt])
            .unwrap();
        db.execute(
            "INSERT INTO learning_context VALUES(?,?,?,'class','python',NULL,1)",
            params![attempt, id, host],
        )
        .unwrap();
        let finish = Finish {
            key: start.key.clone(),
            outcome: Outcome::Passed,
            reason: None,
            runtime: Runtime::Measured { nanos },
            artifacts: Default::default(),
            optional_artifacts: Default::default(),
            phases: vec![],
            phase: None,
            adapter_report: None,
        };
        finished(&db, &start, &finish).unwrap();
    };
    assert_eq!(read(), (None, 0));
    record("test_a", "ref-a", "ref", 10);
    for index in 0..9 {
        record("cold", &format!("old-{index}"), "target", 1_000_000_000);
    }
    record("cold", "new", "target", 61_000_000_000);
    let latest: (u64, u64) = db
        .query_row(
            "SELECT duration_ns,samples FROM learning_latest WHERE test='cold'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(latest, (61_000_000_000, 10));
    record("cold", "four", "target", 4_000_000_000);
    record("cold", "elsewhere", "other", 5_000_000_000);
    assert_eq!(
        db.query_row(
            "SELECT duration_ns FROM learning_latest WHERE test='cold' AND host='target'",
            [],
            |r| r.get::<_, u64>(0)
        )
        .unwrap(),
        4_000_000_000
    );
    record("test_a", "target-a1", "target", 8);
    assert_eq!(read(), (Some(0.8), 1));
    record("test_a", "target-a2", "target", 12);
    assert_eq!(read(), (Some(1.2), 1));
    record("test_b", "ref-b", "ref", 10);
    record("test_b", "target-b", "target", 20);
    record("test_c", "ref-c", "ref", 10);
    record("test_c", "target-c", "target", 90);
    let expected = (1.2 + 2. + 9.) / 3.;
    let check = |factor: f64, count: u64| {
        let (actual, n) = read();
        assert_eq!(n, count);
        assert!((actual.unwrap() - factor).abs() < 1e-12);
    };
    check(expected, 3);
    record("test_zero", "zero-r", "ref", 0);
    record("test_zero", "zero-t", "target", 17);
    check(expected, 3);
    record("test_zero", "positive", "ref", 11);
    record("test_zero", "zero", "target", 0);
    check(12.2 / 4., 4);
    record("test_zero", "zero-again", "ref", 0);
    check(expected, 3);
    db.execute(
        "DELETE FROM learning_latest WHERE host='target' AND test='test_c'",
        [],
    )
    .unwrap();
    check(1.6, 2);
    record("test_c", "again", "target", 90);
    check(expected, 3);
}

#[test]
fn the_reference_uses_a_performance_class_assigned_to_a_current_worker() {
    let db = memory();
    add_host(&db, "reference");
    db.execute_batch("INSERT INTO learning_latest(test,host,profile,environment,duration_ns,samples) VALUES('t','reference','cpu1/','env',10,1),('t','reference','cpu1/other','env',20,1);
        INSERT INTO learning_classes VALUES('reference','worker-1','other'),('reference','worker-3','retired')").unwrap();
    let reference = || {
        stops::reference(&db, "t", "target", "env")
            .unwrap()
            .unwrap()
    };
    assert_eq!(reference().nanos, 10);
    db.execute(
        "INSERT INTO learning_classes VALUES('reference','worker-2','other')",
        [],
    )
    .unwrap();
    assert_eq!(reference().nanos, 20);
    db.execute("DELETE FROM learning_classes WHERE worker='worker-1'", [])
        .unwrap();
    assert_eq!(reference().nanos, 10);
}

#[test]
fn existing_issued_stops_survive_the_upgrade_without_promoting_new_pending_intents() {
    let dir = tempfile::tempdir().unwrap();
    {
        let store = Store::open(dir.path()).unwrap();
        store.write(|db| {
            db.execute_batch("INSERT INTO test_proofs VALUES('t','{}');
                INSERT INTO attempts(attempt_id,batch_id,test_id,start,received,ready) VALUES('legacy','batch','t','{}','{}','{}');
                INSERT INTO learning_context VALUES('legacy','t','h','p','env','{}',1);
                INSERT INTO learning_stops(attempt,reference_host,reference_profile,reference_ns,samples,elapsed_ns,reason)
                    VALUES('legacy','other','p',5,0,10,'durable_batch_result');
                DROP TABLE learning_issued")?;
            Ok(())
        }).unwrap();
    }
    {
        let store = Store::open(dir.path()).unwrap();
        let db = store.read().unwrap();
        assert_eq!(
            db.query_row("SELECT attempt FROM learning_issued", [], |r| r
                .get::<_, String>(0))
                .unwrap(),
            "legacy"
        );
        store.write(|db|{
            db.execute_batch("INSERT INTO attempts(attempt_id,batch_id,test_id,start,received,ready) VALUES('pending','batch','t','{}','{}','{}');
                INSERT INTO learning_context VALUES('pending','t','h','p','env','{}',1);
                INSERT INTO learning_stops(attempt,reference_host,reference_profile,reference_ns,samples,elapsed_ns,reason)
                    VALUES('pending','other','p',5,0,10,'durable_batch_result')")?;
            Ok(())
        }).unwrap();
    }
    let store = Store::open(dir.path()).unwrap();
    assert_eq!(
        store
            .read()
            .unwrap()
            .query_row("SELECT count(*) FROM learning_issued", [], |r| r
                .get::<_, usize>(0))
            .unwrap(),
        1
    );
}

#[test]
fn suspended_series_yields_to_unmeasured_and_known_hosts_without_excluding_regular_work() {
    let db = memory();
    for host in ["fast", "slow", "third"] {
        add_host(&db, host);
    }
    db.execute_batch(
        "INSERT INTO learning_latest(test,host,profile,environment,duration_ns,samples) VALUES('t','fast','cpu1/','env',50,1);
        INSERT INTO learning_marks VALUES('t','slow','cpu1/','env',0)",
    )
    .unwrap();
    let test = TestId::try_from("t".to_owned()).unwrap();
    let select = |names: &[&str]| {
        choose(
            &db,
            names
                .iter()
                .map(|name| candidate(name, "worker-1"))
                .collect(),
            std::slice::from_ref(&test),
            "env",
        )
        .unwrap()
    };
    let third = select(&["slow", "fast", "third"]);
    assert_eq!(third.slot.0.as_str(), "third");
    assert!(third.learners.contains(&test));
    db.execute(
        "INSERT INTO learning_latest(test,host,profile,environment,duration_ns,samples) VALUES('t','third','cpu1/','env',75,1)",
        [],
    )
    .unwrap();
    let known = select(&["slow", "third", "fast"]);
    assert_eq!(known.slot.0.as_str(), "fast");
    assert!(known.learners.is_empty());
    let alone = select(&["slow"]);
    assert_eq!(alone.slot.0.as_str(), "slow");
    assert!(alone.learners.is_empty());
    db.execute(
        "INSERT INTO learning_classes VALUES('slow','worker-1','changed')",
        [],
    )
    .unwrap();
    let changed = select(&["third", "slow"]);
    assert_eq!(changed.slot.0.as_str(), "slow");
    assert!(changed.learners.contains(&test));
}

#[test]
fn runtime_key_frames_each_field_including_selector_and_adapter() {
    let name = "tests/test_parser.py::Parser::test_read[json]";
    let key = runtime_key("repo", "pytest/v1", name).unwrap();
    assert!(is_digest(key.strip_prefix("v1:").unwrap()));
    let mut keys = BTreeSet::from([key]);
    for (source, adapter, node) in [
        ("other", "pytest/v1", name),
        ("repo", "cargo/v1", name),
        (
            "repo",
            "pytest/v1",
            "test_parser.py::Parser::test_read[json]",
        ),
        (
            "repo",
            "pytest/v1",
            "tests/test_parser.py::Other::test_read[json]",
        ),
        (
            "repo",
            "pytest/v1",
            "tests/test_parser.py::Parser::test_write[json]",
        ),
        (
            "repo",
            "pytest/v1",
            "tests/test_parser.py::Parser::test_read[csv]",
        ),
        ("repop", "ytest/v1", name),
        ("repo", "pytest/v1t", &name[1..]),
    ] {
        assert!(keys.insert(runtime_key(source, adapter, node).unwrap()));
    }
    assert!(runtime_key("", "pytest/v1", name).is_err());
    assert!(runtime_key("repo", "pytest/v1", "").is_err());
}

#[test]
fn typed_parameter_conflicts_and_contradictory_digest_proofs_fail_closed() {
    use crate::adapter::{Item, Kind};
    for wrong_source in [false, true] {
        let db = memory();
        let name = "test_x.py::test_values[same]";
        let insert = |id: &str, parameter: &str| {
            let item = Item {
                nodeid: name.into(),
                logical_path: "test_x.py::test_values".into(),
                compatible_module: None,
                parameters: std::collections::BTreeMap::from([(
                    "p".into(),
                    Parameter {
                        kind: parameter.into(),
                        value: if parameter == "int" {
                            json!(1)
                        } else {
                            json!("1")
                        },
                    },
                )]),
            };
            identity::register(
                &db,
                "repo",
                Kind::Pytest,
                &[(name.into(), id.to_owned().try_into().unwrap())],
                &[vec![item]],
            )
            .unwrap()
        };
        assert!(!insert("exact1", "int"));
        let key = runtime_key("repo", "pytest/v1", name).unwrap();
        db.execute(
            "INSERT INTO learning_latest(test,host,profile,environment,duration_ns,samples) VALUES(?,'host','cpu','env',20,1)",
            [&key],
        )
        .unwrap();
        if wrong_source {
            // A conflicting preimage with the same digest, without requiring a hash collision.
            db.execute("UPDATE runtime_keys SET source='foreign'", [])
                .unwrap();
        }
        assert!(insert("exact2", if wrong_source { "int" } else { "str" }));
        insert("exact3", "int");
        insert("exact4", "opaque");
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM runtime_aliases WHERE runtime_key IS NULL",
                [],
                |r| r.get::<_, usize>(0)
            )
            .unwrap(),
            4
        );
        assert_eq!(
            db.query_row("SELECT count(*) FROM learning_latest", [], |r| r
                .get::<_, usize>(0))
                .unwrap(),
            0
        );
    }
}

#[test]
fn old_contexts_and_late_results_never_seed_the_new_index() {
    let db = memory();
    db.execute_batch("CREATE TABLE runner_parts(attempt TEXT PRIMARY KEY, unit_no INTEGER);
        DROP TABLE runtime_aliases; DROP TABLE runtime_keys;
        ALTER TABLE learning_context DROP COLUMN runtime_version;
        INSERT INTO attempts VALUES('old'),('new');
        INSERT INTO learning_context VALUES('old','t','target','hw','env',NULL);
        INSERT INTO learning_marks VALUES('t','target','hw','env',1);
        DROP TABLE learning_latest;
        CREATE TABLE learning_means(test TEXT,host TEXT,profile TEXT,environment TEXT,mean_ns REAL,samples INTEGER);
        CREATE INDEX learning_series ON learning_means(host,profile,environment,test);
        INSERT INTO learning_means VALUES('t','target','hw','env',9000,10),('t','other','hw','env',1000,3);").unwrap();
    db.execute_batch(SCHEMA).unwrap();
    identity::upgrade(&db).unwrap();
    assert!(!db.table_exists(None, "learning_means").unwrap());
    let value = || {
        db.query_row("SELECT sum(duration_ns) FROM learning_latest", [], |r| {
            r.get::<_, Option<f64>>(0)
        })
        .unwrap()
    };
    assert_eq!(value(), None);
    assert_eq!(
        db.query_row("SELECT count(*) FROM learning_marks", [], |r| r
            .get::<_, u64>(0))
            .unwrap(),
        0
    );
    let deliver = |attempt: &str, nanos: u64| {
        let start:Start=serde_json::from_value(json!({"batch_id":attempt,"attempt_id":attempt,"test_id":"t","snapshot_id":"s",
            "identity":{"source":"repo","manifest":{"tests.py":digest(b"test")},"adapter":"pytest/v1","logical_path":"test","parameters":{}},
            "environment":"env","host_id":"target","worker_id":"worker-1","block_id":"b","occupancy_id":"o","purpose":"regular","required":[]})).unwrap();
        let finish = Finish {
            key: start.key.clone(),
            outcome: Outcome::Passed,
            reason: None,
            runtime: Runtime::Measured { nanos },
            artifacts: Default::default(),
            optional_artifacts: Default::default(),
            phases: vec![],
            phase: None,
            adapter_report: None,
        };
        finished(&db, &start, &finish).unwrap().is_some()
    };
    assert!(!deliver("old", 2345));
    assert_eq!(value(), None);
    db.execute(
        "INSERT INTO learning_context VALUES('new','t','target','hw','env',NULL,1)",
        [],
    )
    .unwrap();
    assert!(deliver("new", 77));
    db.execute_batch(SCHEMA).unwrap();
    identity::upgrade(&db).unwrap();
    assert!(!deliver("old", 2345));
    assert_eq!(value(), Some(77.0));
}

#[test]
fn parameter_reordering_reuses_the_proven_series_across_hosts_and_active_claims() {
    use crate::adapter::{Item, Kind};
    let db = memory();
    for host in ["alpha", "beta"] {
        add_host(&db, host);
    }
    let name = "test_x.py::test_pair[explicit]";
    for (index, id) in ["before", "after"].into_iter().enumerate() {
        let item = Item {
            compatible_module: None,
            nodeid: name.into(),
            logical_path: "test_x.py::test_pair".into(),
            parameters: std::collections::BTreeMap::from([
                (
                    "@pytest:indices".into(),
                    Parameter {
                        kind: "pytest_indices".into(),
                        value: json!({"n":index}),
                    },
                ),
                (
                    "n".into(),
                    Parameter {
                        kind: "int".into(),
                        value: json!(9),
                    },
                ),
            ]),
        };
        identity::register(
            &db,
            "repo",
            Kind::Pytest,
            &[(name.into(), id.to_owned().try_into().unwrap())],
            &[vec![item]],
        )
        .unwrap();
    }
    let slots = || {
        vec![
            candidate("alpha", "worker-1"),
            candidate("beta", "worker-1"),
        ]
    };
    let before = vec![TestId::try_from("before".to_owned()).unwrap()];
    let after = vec![TestId::try_from("after".to_owned()).unwrap()];
    let a = choose(&db, slots(), &before, "env").unwrap();
    assert_eq!(a.slot.0.as_str(), "alpha");
    a.claim(&db, "first", 1, &before, "env").unwrap();
    let b = choose(&db, slots(), &after, "env").unwrap();
    assert_eq!(b.slot.0.as_str(), "beta");
    db.execute("DELETE FROM learning_claims", []).unwrap();
    db.execute(
        "INSERT INTO learning_latest(test,host,profile,environment,duration_ns,samples) VALUES(?,'alpha','cpu1/','env',42,1)",
        [runtime_key("repo", "pytest/v1", name).unwrap()],
    )
    .unwrap();
    let next = choose(&db, slots(), &after, "env").unwrap();
    assert_eq!(next.slot.0.as_str(), "beta");
    assert_eq!(
        choose(&db, slots(), &after, "other")
            .unwrap()
            .slot
            .0
            .as_str(),
        "alpha"
    );
    db.execute(
        "UPDATE learning_hosts SET hardware='cpu2' WHERE host='alpha'",
        [],
    )
    .unwrap();
    assert_eq!(
        choose(&db, slots(), &after, "env").unwrap().slot.0.as_str(),
        "alpha"
    );
}
