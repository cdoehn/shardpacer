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
        INSERT INTO batch_members SELECT 'batch',printf('test_%05d[Case-%d]',i,i%4),1 FROM seq",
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
