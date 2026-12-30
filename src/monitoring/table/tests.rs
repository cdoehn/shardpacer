use super::*;
use crate::store::Store;
use rusqlite::params;
use serde_json::json;

fn query() -> TestQuery {
    TestQuery {
        batch: "batch".to_owned().try_into().unwrap(),
        column: Column::Total,
        ascending: false,
        filters: Filters::default(),
        offset: 0,
        limit: 17,
        anchor: None,
        inspect: false,
    }
}

fn db_with(n: usize) -> (tempfile::TempDir, Connection) {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open(tmp.path()).unwrap();
    let db = Connection::open(tmp.path().join("shardpacer.sqlite3")).unwrap();
    drop(store);
    db.execute_batch(
        "INSERT INTO batches VALUES(1,'batch','repo',null,'{}','snapshot','[]',1,'{}',1);
        INSERT INTO batch_contexts VALUES('batch','env',0);",
    )
    .unwrap();
    db.execute(
        "WITH RECURSIVE seq(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM seq WHERE i<?1)
        INSERT INTO batch_members(batch_id,selector,retry_allowed) SELECT 'batch',printf('test_%05d[Case-%d]',i,i%4),1 FROM seq",
        [n],
    )
    .unwrap();
    db.execute_batch(
        "INSERT INTO batch_identities SELECT batch_id,selector,'proof-'||rowid FROM batch_members;
        INSERT INTO test_proofs SELECT test_id,'{}' FROM batch_identities;",
    )
    .unwrap();
    (tmp, db)
}

fn grant(db: &Connection, name: &str, index: usize, runner: &str, kind: &str) {
    db.execute("INSERT INTO attempts SELECT ?1,'batch',test_id,
        json_object('selector',selector,'host_id',?3,'worker_id','worker-1','purpose',?4),'{}','{}',NULL
        FROM batch_identities WHERE rowid=?2", params![name,index,runner,kind]).unwrap();
}

fn finish(db: &Connection, name: &str, call: u64, fail: bool) {
    let phase = |name: &str, a: u64, b: u64| json!({"phase":name,"start":{"domain":"local","nanos":a},"end":{"domain":"local","nanos":b}});
    let delivery = json!({
        "outcome":if fail{"failed"}else{"passed"},
        "runtime":{"quality":"measured","nanos":call+12},
        "phases":[phase("pytest_setup",0,5),phase("pytest_call",7,7+call),phase("pytest_teardown",10+call,17+call)],
        "artifacts":{"trace.log":{"sha256":"content"}},
        "adapter_report":{"measured_end_unix_ns":1700000000000000000u64+call,
         "reports":[{"when":"call","outcome":"passed"},{"when":"teardown","outcome":if fail{"failed"}else{"passed"},
           "details":"fixture failed to close","subtest":{"name":"part B"}}]}
    });
    db.execute(
        "INSERT INTO results VALUES(?1,?2,'hash','{\"domain\":\"local\",\"nanos\":30}',99)",
        params![name, delivery.to_string()],
    )
    .unwrap();
}

#[test]
fn full_batch_sorts_before_paging_and_follows_identity_on_fresh_failures() {
    let (_tmp, db) = db_with(30_000);
    let name = "ü".repeat(12_000) + "[parameter-End]";
    db.execute(
        "UPDATE batch_members SET selector=? WHERE rowid=100",
        [&name],
    )
    .unwrap();
    db.execute(
        "UPDATE batch_identities SET selector=? WHERE rowid=100",
        [&name],
    )
    .unwrap();
    for (id, i, time) in [
        ("origin", 30000, 6_000_001),
        ("copy", 30000, 2),
        ("retry", 30000, 1),
        ("tie-a", 1, 100),
        ("tie-b", 2, 100),
        ("same-display", 3, 6_000_000),
    ] {
        grant(
            &db,
            id,
            i,
            "north",
            if id == "copy" { "copy" } else { "regular" },
        );
        finish(&db, id, time, false);
    }
    db.execute(
        "INSERT INTO winners VALUES('batch','proof-30000','origin')",
        [],
    )
    .unwrap();
    grant(&db, "running", 100, "south", "regular");
    db.execute("INSERT INTO permitted_tests VALUES('running')", [])
        .unwrap();
    let mut q = query();
    let mut cache = Cache::default();
    let t = Instant::now();
    let page = cache.window(&db, &q, 1).unwrap();
    eprintln!(
        "30,000 logical tests, first materialization {:?}",
        t.elapsed()
    );
    assert_eq!(
        (page.total, page.matches, page.running, page.failed),
        (30_000, 30_000, 1, 0)
    );
    let r = &page.rows[0];
    assert_eq!(r.id, "proof-30000");
    assert_eq!(r.phases, [Some(5), Some(6_000_001), Some(7)]);
    assert_eq!(r.total, Some(6_000_013));
    assert_eq!(r.elapsed, Some(6_000_018));
    assert_eq!(r.end.unwrap() - r.start.unwrap(), 6_000_018);
    assert_eq!(page.rows[1].id, "proof-3");
    assert_eq!(page.rows[2].id, "proof-1");
    assert_eq!(page.rows[3].id, "proof-2");
    q.filters.status = "running".into();
    let live = cache.window(&db, &q, 2).unwrap();
    assert_eq!(live.matches, 1);
    assert_eq!(live.rows[0].selector, name);
    assert!(live.rows[0].elapsed.is_some() && live.rows[0].total.is_none());
    finish(&db, "running", 9_000_000, true);
    q.filters = Filters {
        text: "[PARAMETER-end]".into(),
        status: "Failed".into(),
        runner: "SOUTH".into(),
        minimum_ns: Some(9_000_012),
    };
    q.inspect = true;
    q.anchor = Some("proof-100".into());
    let failed = cache.window(&db, &q, 3).unwrap();
    assert_eq!((failed.failed, failed.running, failed.matches), (1, 0, 1));
    let ev = &failed.info.unwrap().evidence[0];
    assert_eq!(ev.errors.len(), 1);
    assert!(
        ev.errors[0].contains("teardown")
            && ev.errors[0].contains("part B")
            && ev.errors[0].contains("failed to close")
    );
    assert_eq!(ev.artifacts, ["trace.log  content"]);
    q.filters.minimum_ns = Some(9_000_013);
    assert_eq!(cache.window(&db, &q, 3).unwrap().matches, 0);
    q.filters = Filters::default();
    q.column = Column::Test;
    q.anchor = Some("proof-30000".into());
    q.ascending = true;
    let last = cache.window(&db, &q, 4).unwrap();
    assert!(last.first > 29_970);
    assert_eq!(last.info.unwrap().test.attempts.len(), 3);
    q.inspect = false;
    q.offset = last.first;
    q.column = Column::Total;
    q.ascending = false;
    let t = Instant::now();
    let moved = cache.window(&db, &q, 5).unwrap();
    eprintln!(
        "30,000 logical tests, re-sort and refresh {:?}",
        t.elapsed()
    );
    assert_eq!(moved.first, 1);
    assert_eq!(moved.rows[0].id, "proof-30000");
    assert_eq!(moved.rows[0].total, Some(6_000_013));
}

#[test]
fn junit_reported_zero_sorts_as_a_measured_time_before_unknowns() {
    let mut book = Book::default();
    for (id, total) in [("missing", None), ("zero", Some(0)), ("positive", Some(1))] {
        book.members.push(TestRow {
            id: id.into(),
            total,
            ..Default::default()
        });
    }
    for (ascending, order) in [
        (true, ["zero", "positive", "missing"]),
        (false, ["positive", "zero", "missing"]),
    ] {
        let mut q = query();
        q.column = Column::Total;
        q.ascending = ascending;
        assert_eq!(
            book.window(&q)
                .rows
                .into_iter()
                .map(|r| r.id)
                .collect::<Vec<_>>(),
            order
        );
    }
}

#[test]
fn every_column_uses_original_values_and_sorts_unknown_last_in_both_directions() {
    let mut book = Book::default();
    for (id, name, n) in [
        ("z", "beta", Some(8)),
        ("b", "alpha", Some(5)),
        ("a", "alpha", Some(5)),
        ("c", "gamma", None),
    ] {
        let text = n.map(|x| format!("{x}"));
        book.members.push(TestRow {
            selector: name.into(),
            id: id.into(),
            status: if n == Some(5) { "Failed" } else { "Running" }.into(),
            runner: text.clone(),
            worker: text,
            total: n,
            elapsed: n,
            phases: [n; 3],
            start: n,
            end: n,
            ..Default::default()
        });
    }
    for column in Column::ALL {
        for ascending in [true, false] {
            let mut q = query();
            q.column = column;
            q.ascending = ascending;
            let ids = book
                .window(&q)
                .rows
                .into_iter()
                .map(|r| r.id)
                .collect::<Vec<_>>();
            let expected = match (column, ascending) {
                (Column::Test, false) => ["c", "z", "a", "b"],
                (_, true) => ["a", "b", "z", "c"],
                (Column::Status, false) => ["z", "c", "a", "b"],
                (_, false) => ["z", "a", "b", "c"],
            };
            assert_eq!(ids, expected, "{column:?} asc={ascending}");
        }
    }
}

#[test]
fn automatic_bundle_reports_position_and_size_until_the_active_member_finishes() {
    let (_tmp, db) = db_with(254);
    db.execute_batch("INSERT INTO optional_sessions VALUES('batch',1);
        INSERT INTO attempts SELECT 'a'||rowid,'batch',test_id,
        json_object('selector',selector,'host_id','north','worker_id','worker-1','purpose','regular'),'{}','{}',NULL
        FROM batch_identities ORDER BY rowid;
        INSERT INTO runner_parts SELECT attempt_id,'a1','batch',1 FROM attempts ORDER BY rowid;
        INSERT INTO permitted_tests VALUES('a37');").unwrap();
    let mut cache = Cache::default();
    let mut q = query();
    q.filters.status = "Running".into();
    let page = cache.window(&db, &q, 1).unwrap();
    assert_eq!((page.matches, page.total, page.workers.len()), (1, 254, 1));
    assert_eq!(page.rows[0].bundle, Some((37, 254)));
    let w = &page.workers[0];
    assert_eq!((w.position, w.size), (37, 254));
    finish(&db, "a37", 25, false);
    assert!(cache.window(&db, &q, 2).unwrap().workers.is_empty());
    assert_eq!(cache.window(&db, &q, 2).unwrap().matches, 0);
}

#[test]
fn incomplete_timing_unknown_host_and_unresolved_proof_cannot_invent_measurements() {
    let (_tmp, db) = db_with(2);
    grant(&db, "partial", 1, "north", "regular");
    db.execute_batch(r#"INSERT INTO results VALUES('partial',
       '{"outcome":"aborted","runtime":{"quality":"incomplete/censored","lower_bound_nanos":9},"phases":[{"phase":"pytest_teardown","start":{"domain":"x","nanos":0},"end":{"domain":"x","nanos":9}}]}',
       'hash','{"domain":"x","nanos":11}',70);
       INSERT INTO runner_hosts VALUES('north','{"slots":1}','','ready',NULL);"#).unwrap();
    let mut q = query();
    q.inspect = true;
    q.anchor = Some("proof-1".into());
    let p = Cache::default().window(&db, &q, 1).unwrap();
    let row = &p.rows[0];
    assert!(row.partial);
    assert_eq!(row.total, Some(9));
    assert_eq!(row.status, "Cancelled");
    assert_eq!((row.start, row.end), (None, None));
    assert_eq!((p.exact, p.reused), (0, 0));
    let i = p.info.unwrap();
    assert!(!i.test.coverage_known);
    assert_eq!(i.unresolved, ["north"]);
    assert!(i.missing.is_empty() && i.measurements.is_empty());
}

#[test]
fn thirty_thousand_results_match_sql_while_new_samples_and_cleanup_replace_history() {
    let (_tmp, db) = db_with(30_000);
    db.execute_batch(r#"BEGIN;
        INSERT INTO runner_hosts VALUES('north','{"slots":1}','','ready',NULL);
        INSERT INTO learning_hosts VALUES('north','hardware');
        INSERT INTO runtime_keys SELECT 'series-'||rowid,'repo','pytest/v1',selector,'{}',0 FROM batch_identities;
        INSERT INTO runtime_aliases SELECT test_id,'series-'||rowid FROM batch_identities;
        INSERT INTO attempts SELECT 'attempt-'||rowid,'batch',test_id,
            json_object('selector',selector,'host_id','north','worker_id','worker-1','purpose','regular',
                'occupancy_id', (rowid-1)/100),'{}','{}',NULL FROM batch_identities ORDER BY rowid;
        INSERT INTO results SELECT attempt_id,
            json_object('outcome','passed','phases',json_array(
                json_object('phase','pytest_setup','start',json_object('domain','x','nanos',0),'end',json_object('domain','x','nanos',1)),
                json_object('phase','pytest_call','start',json_object('domain','x','nanos',2),'end',json_object('domain','x','nanos',rowid+2)),
                json_object('phase','pytest_teardown','start',json_object('domain','x','nanos',rowid+2),'end',json_object('domain','x','nanos',rowid+5))
            )), 'hash','{"domain":"x","nanos":99999}',1 FROM attempts;
        INSERT INTO learning_context SELECT attempt_id,'series-'||rowid,'north','hardware/','env',NULL,1 FROM attempts ORDER BY rowid;
        INSERT INTO learning_latest SELECT test,host,profile,environment,rowid+4,1,rowid,rowid FROM learning_context;
        INSERT INTO pytest_counts VALUES('batch',1,300,0,0,0,300,30000,29700);
        COMMIT;"#).unwrap();
    let mut q = query();
    let mut cache = Cache::default();
    cache.0.entry(q.batch.clone()).or_default().environment = Some("env".into());
    let t = Instant::now();
    let first = cache.window(&db, &q, 1).unwrap();
    let initial = t.elapsed();
    assert_eq!(
        (first.exact, first.reused, first.matches, first.rows.len()),
        (30_000, 0, 30_000, 17)
    );
    let mut reference=db.prepare("SELECT a.test_id,sum(json_extract(p.value,'$.end.nanos')-json_extract(p.value,'$.start.nanos')) AS ns
            FROM attempts a JOIN results r USING(attempt_id),json_each(r.delivery,'$.phases') p GROUP BY a.test_id ORDER BY ns DESC").unwrap();
    let expected = reference
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, u64>(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<Vec<_>>>()
        .unwrap();
    let starts = db
        .query_row(
            "SELECT count(DISTINCT json_extract(start,'$.occupancy_id')) FROM attempts",
            [],
            |r| r.get::<_, u64>(0),
        )
        .unwrap();
    let counts=db.query_row("SELECT 0,0,0,0,0,discoveries,invocations,retries,required,single_session,automatic,bundled_members,avoided FROM pytest_counts",[],crate::monitor::PytestCounts::read).unwrap().unwrap();
    assert_eq!(
        (counts.invocations, counts.avoided),
        (starts, 30_000 - starts)
    );
    let at = Instant::now();
    q.limit = 256;
    let mut actual = Vec::new();
    for offset in (0..30_000).step_by(256) {
        q.offset = offset;
        let page = cache.window(&db, &q, 2).unwrap();
        assert!(page.rows.len() <= 256);
        actual.extend(
            page.rows
                .into_iter()
                .skip(offset - page.first)
                .map(|r| (r.id, r.total.unwrap())),
        );
    }
    let scan = at.elapsed();
    assert_eq!(expected.len(), actual.len());
    assert!(expected.iter().eq(actual.iter()));
    let at = Instant::now();
    q.anchor = Some("proof-30000".into());
    q.offset = 0;
    q.inspect = true;
    let refresh = cache.window(&db, &q, 3).unwrap();
    let detail = at.elapsed();
    assert_eq!(refresh.info.unwrap().measurements[0].nanos, 30_004);
    db.execute_batch("INSERT INTO attempts SELECT 'later','other',test_id,start,received,ready,NULL FROM attempts WHERE rowid=30000;
        INSERT INTO learning_context VALUES('later','series-30000','north','hardware/','env',NULL,1);
        INSERT INTO results SELECT 'later',delivery,binding,durable,3 FROM results WHERE rowid=30000;
        UPDATE learning_latest SET duration_ns=9,grant_seq=30001 WHERE test='series-30000';").unwrap();
    let replaced = cache.window(&db, &q, 4).unwrap();
    assert_eq!(replaced.info.unwrap().measurements[0].nanos, 9);
    db.execute_batch(
        "DELETE FROM learning_latest WHERE test='series-30000';
        INSERT INTO clean_jobs VALUES('cleanup','nonce','{}',10,1);",
    )
    .unwrap();
    let removed = cache.window(&db, &q, 5).unwrap();
    assert_eq!(removed.exact, 29_999);
    assert_eq!(removed.info.unwrap().missing, ["north"]);
    eprintln!(
        "30,000 measured tests · initial {initial:?} · all 118 pages {scan:?} · fresh window and details {detail:?} · {starts} starts, {} avoided",
        counts.avoided
    );
}

#[test]
fn shared_fixture_pending_results_are_not_still_running_on_the_worker() {
    let (_tmp, db) = db_with(10);
    db.execute_batch("INSERT INTO attempts SELECT 'a'||rowid,'batch',test_id,
        json_object('selector',selector,'host_id','north','worker_id','worker-1','purpose','regular'),'{}','{}',NULL
        FROM batch_identities ORDER BY rowid;
        INSERT INTO runner_parts SELECT attempt_id,'a1','batch',1 FROM attempts ORDER BY rowid;
        INSERT INTO permitted_tests SELECT attempt_id FROM attempts;
        INSERT INTO boundary_decisions SELECT 'a1',rowid,json_object('key',json_object('attempt_id',attempt_id),
            'notice',json_object('type','start')),1 FROM attempts ORDER BY rowid;").unwrap();
    let mut cache = Cache::default();
    let mut q = query();
    q.filters.status = "Running".into();
    let page = cache.window(&db, &q, 1).unwrap();
    assert_eq!((page.matches, page.running), (1, 1));
    assert_eq!(page.rows[0].id, "proof-10");
    q.filters.status = "Saving".into();
    assert_eq!(cache.window(&db, &q, 1).unwrap().matches, 9);
    db.execute_batch("INSERT INTO boundary_decisions VALUES('a1',11,
        json_object('key',json_object('attempt_id','a10'),'notice',json_object('type','session_exit')),1);").unwrap();
    let page = cache.window(&db, &q, 2).unwrap();
    assert_eq!((page.matches, page.running), (10, 0));
}

#[test]
fn native_outcome_totals_and_filter_cover_the_whole_batch() {
    let (_tmp, db) = db_with(6);
    let statuses = [
        ("passed", "passed", "Passed"),
        ("skipped", "skipped", "Skipped"),
        ("skipped", "xfail", "XFail"),
        ("passed", "xpass", "XPass"),
        ("failed", "xpass_strict", "XPass (strict)"),
        ("failed", "teardown_error", "Failed"),
    ];
    for (n, (base, native, _)) in statuses.iter().enumerate() {
        let index = n + 1;
        let name = format!("attempt-{index}");
        grant(&db, &name, index, "south", "regular");
        finish(&db, &name, 100, false);
        db.execute("UPDATE results SET delivery=json_set(delivery,'$.outcome',?1,'$.adapter_report.outcome',?2) WHERE attempt_id=?3",
            params![base,native,name]).unwrap();
        db.execute(
            "INSERT INTO winners VALUES('batch',?,?)",
            params![format!("proof-{index}"), name],
        )
        .unwrap();
    }
    let mut q = query();
    let mut cache = Cache::default();
    let page = cache.window(&db, &q, 1).unwrap();
    assert_eq!(page.failed, 2);
    for (_, _, label) in statuses {
        assert!(
            page.rows.iter().any(|r| r.status == label),
            "{label}: {:?}",
            page.rows
        );
    }
    assert_eq!(
        page.totals,
        crate::domain::OutcomeTotals {
            passed: 1,
            skipped: 1,
            xfail: 1,
            xpass: 1,
            xpass_strict: 1,
            failed: 1
        }
    );
    db.execute("UPDATE results SET delivery=json_set(delivery,'$.reason','pending fix') WHERE attempt_id='attempt-3'",[]).unwrap();
    q.inspect = true;
    q.anchor = Some("proof-3".into());
    let info = cache.window(&db, &q, 1).unwrap().info.unwrap();
    let proof = &info.evidence[0];
    assert_eq!(proof.reason.as_deref(), Some("pending fix"));
    assert!(proof.errors.is_empty());
    assert_eq!(proof.times.status, "XFail");
    q.inspect = false;
    q.anchor = None;
    q.filters.status = "failed".into();
    q.limit = 1;
    let filtered = cache.window(&db, &q, 1).unwrap();
    assert_eq!(filtered.matches, 2);
    assert_eq!(filtered.rows.len(), 1);
    assert_eq!(filtered.totals, page.totals);
}

#[test]
fn native_skip_metadata_survives_reload_in_rows_filters_counts_and_details() {
    let cases = [
        ("passed", json!({"ctest":{"status":"disabled"}}), "Skipped"),
        (
            "passed",
            json!({"ctest":{"status":"notrun","message":"SKIP_RETURN_CODE=1"}}),
            "Skipped",
        ),
        ("passed", json!({"android_jvm":{"skipped":true}}), "Skipped"),
        ("passed", json!({"android_jvm":{"skipped":false}}), "Passed"),
        (
            "failed",
            json!({"ctest":{"status":"notrun","message":"Unable to find executable"}}),
            "Failed",
        ),
        ("failed", json!({"android_jvm":{"skipped":true}}), "Failed"),
    ];
    let (_tmp, db) = db_with(cases.len());
    for (n, (base, report, _)) in cases.iter().enumerate() {
        let index = n + 1;
        let name = format!("attempt-{index}");
        grant(&db, &name, index, "south", "regular");
        finish(&db, &name, 100, false);
        let delivery = json!({"outcome":base,"adapter_report":report,
            "runtime":{"quality":"incomplete/censored","lower_bound_nanos":0},"phases":[]});
        db.execute(
            "UPDATE results SET delivery=?1 WHERE attempt_id=?2",
            params![delivery.to_string(), name],
        )
        .unwrap();
        db.execute(
            "INSERT INTO winners VALUES('batch',?,?)",
            params![format!("proof-{index}"), name],
        )
        .unwrap();
    }
    let mut cache = Cache::default();
    let mut q = query();
    q.inspect = true;
    for (n, (_, _, label)) in cases.into_iter().enumerate() {
        let id = format!("proof-{}", n + 1);
        q.anchor = Some(id.clone());
        let page = cache.window(&db, &q, 1).unwrap();
        let row = page.rows.iter().find(|r| r.id == id).unwrap();
        assert_eq!(row.status, label);
        assert_eq!(page.info.unwrap().evidence[0].times.status, label);
    }
    q.inspect = false;
    q.anchor = None;
    q.filters.status = "skipped".into();
    let page = Cache::default().window(&db, &q, 2).unwrap();
    assert_eq!(page.matches, 3);
    assert_eq!(page.totals.skipped, 3);
    assert_eq!(page.totals.failed, 2);
    assert_eq!(page.totals.passed, 1);
}

// AK-176. The ledger contains one row per durable outcome even when the
// runner sent two logs or the attempt never produced any artifact.
#[test]
fn build_diagnoses_group_across_runners_and_reject_untrusted_metadata() {
    let (_tmp, db) = db_with(4);
    for (i, (runner, task)) in [
        ("east", ":app:compileKotlin"),
        ("west", ":app:compileKotlin"),
        ("east", ":lib:compileJava"),
        ("east", "https://secret:token@invalid/?p=hidden"),
    ]
    .into_iter()
    .enumerate()
    {
        let id = format!("build-{i}");
        grant(&db, &id, i + 1, runner, "regular");
        let dependency = if i == 3 {
            "https://example/?token=value"
        } else {
            "org.sample:lib:1.0"
        };
        let receipt = json!({"outcome":"infrastructure_error","phase":if i==3{"token=value"}else{"execution"},
            "reason":if i==3{"password=private"}else{"Android JVM execution exit status: 1"},
            "adapter_report":{"build_failure":{"task":task,"dependency":dependency}}});
        db.execute(
            "INSERT INTO results VALUES(?1,?2,'hash',NULL,99)",
            params![id, receipt.to_string()],
        )
        .unwrap();
    }
    db.execute_batch("INSERT INTO artifact_refs VALUES('build-0','stderr','abc',20),('build-0','stdout','def',6),('build-1','metadata','ghi',1)").unwrap();
    let attempts =
        crate::history::attempts(&db, &query().batch, crate::history::Filter::Single(None))
            .unwrap();
    assert_eq!(attempts.len(), 4);
    assert_eq!(attempts[0].logs["stderr"].length, 20);
    assert_eq!(attempts[0].logs["stdout"].sha256, "def");
    assert!(attempts[1..].iter().all(|a| a.logs.is_empty()));
    let groups = crate::history::infrastructure_failures(&attempts);
    assert_eq!(groups.len(), 3);
    let common = groups.iter().find(|g| g.count == 2).unwrap();
    assert_eq!(common.runners, ["east".into(), "west".into()].into());
    assert!(common.diagnosis.contains("task :app:compileKotlin"));
    assert!(common.diagnosis.contains("dependency org.sample:lib:1.0"));
    let text = serde_json::to_string(&attempts).unwrap();
    for secret in ["secret", "password", "token", "hidden", "https://"] {
        assert!(!text.contains(secret));
    }
}

#[test]
fn shared_slot_and_outstanding_attempts_drain_independently() {
    let (_tmp, db) = db_with(2);
    for (i, id) in ["a", "b"].into_iter().enumerate() {
        grant(&db, id, i + 1, "west", "regular");
        db.execute("INSERT INTO runner_parts VALUES(?,'a','batch',1)", [id])
            .unwrap();
    }
    db.execute_batch("INSERT INTO runner_bookings VALUES('a','west','slot','ticket','{}',1)")
        .unwrap();
    let counts = || crate::progress::live_usage(&db, "batch").unwrap();
    assert_eq!(counts(), (1, 2));
    finish(&db, "a", 1, true);
    assert_eq!(counts(), (1, 1));
    finish(&db, "b", 3, false);
    assert_eq!(counts(), (1, 0));
    db.execute("UPDATE runner_bookings SET active=0", [])
        .unwrap();
    assert_eq!(counts(), (0, 0));
}
