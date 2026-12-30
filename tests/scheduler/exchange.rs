use crate::{
    Fixture,
    collection::{await_value, database},
    learning::{attach, run_batch},
    planning::{cli, python},
};

/// Seed only the input prices. Use real registration, SSH, collection, Python,
/// result delivery and sample accounting for both placements.
#[test]
fn two_idle_runners_keep_one_grant_per_test_and_report_new_pairs() {
    let a = Fixture::new(1);
    let b = Fixture::new(1);
    a.add();
    attach(&a, &b, "second");
    let repo = a.root.join("pair");
    std::fs::create_dir(&repo).unwrap();
    for suffix in ["a", "b"] {
        std::fs::write(
            repo.join(format!("test_{suffix}.py")),
            format!("def test_{suffix}(): assert sum(range(10000)) == 49995000\n"),
        )
        .unwrap();
    }
    cli(&a, &["config", "set", "bundle_max_tests", "1"]);
    let warmup = run_batch(&a, &repo, &python());
    let mut db = database(&a);
    // Cross both assignments with explicit measurement requests for the
    // comparison only. Automatic dispatch must retain the regular placement.
    for requested in [false, true] {
        await_value(&a, "SELECT count(*) FROM runner_bookings WHERE active", 0);
        let seed = db.transaction().unwrap();
        seed.execute_batch("DELETE FROM learning_latest; DELETE FROM learning_marks;")
            .unwrap();
        assert_eq!(seed.execute("INSERT INTO learning_latest(test,host,profile,environment,duration_ns,samples)
            SELECT c.test,h.host,h.hardware||'/',c.environment,CASE h.host WHEN 'fixture' THEN 4000000000 ELSE 5000000000 END,1
              FROM attempts a JOIN learning_context c ON c.attempt=a.attempt_id JOIN runner_parts p USING(attempt) CROSS JOIN learning_hosts h
             WHERE a.batch_id=?1 AND h.host=CASE p.unit_no
                   WHEN (SELECT MIN(unit_no) FROM runner_parts WHERE batch_id=?1) THEN 'fixture' ELSE 'second' END",[&warmup]).unwrap(),2);
        // Both workers share a timing anchor. The two missing prices scale by 5/4 and 4/5.
        assert_eq!(
            seed.execute(
                "INSERT INTO learning_latest(test,host,profile,environment,duration_ns,samples)
            SELECT 'anchor',host,profile,environment,duration_ns,1 FROM learning_latest",
                []
            )
            .unwrap(),
            2
        );
        if requested {
            assert_eq!(seed.execute("INSERT INTO learning_marks
                SELECT x.test,y.host,y.profile,y.environment,1 FROM learning_latest x
                JOIN learning_latest y ON y.test='anchor' AND x.host<>y.host WHERE x.test<>'anchor'",[]).unwrap(),2);
        }
        seed.commit().unwrap();
        let id = run_batch(&a, &repo, &python());
        let report: serde_json::Value =
            serde_json::from_str(&cli(&a, &["batch", "show", "--json", &id])).unwrap();
        let summary = &report["timing"]["learning"];
        let start = &report["received"];
        let end = &report["completion"]["last_required_result"];
        assert_eq!(start["domain"], end["domain"]);
        let elapsed = end["nanos"].as_u64().unwrap() - start["nanos"].as_u64().unwrap();
        let counts: (usize,usize,usize,usize) = db.query_row(
            "SELECT count(*), count(DISTINCT a.test_id), count(DISTINCT c.host), count(w.attempt_id)
             FROM attempts a JOIN learning_context c ON c.attempt=a.attempt_id
             LEFT JOIN winners w USING(attempt_id) WHERE a.batch_id=?",
            [&id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))
        ).unwrap();
        let same_host: usize = db.query_row(
            "SELECT count(*) FROM attempts a JOIN learning_context c ON c.attempt=a.attempt_id
             JOIN runner_parts p ON p.attempt=c.attempt WHERE a.batch_id=?1
             AND c.host=CASE p.unit_no WHEN (SELECT min(unit_no) FROM runner_parts WHERE batch_id=?1)
             THEN 'fixture' ELSE 'second' END", [&id], |r|r.get(0)
        ).unwrap();
        assert_eq!(same_host, if requested { 0 } else { 2 });
        assert!(elapsed > 0);
        eprintln!(
            "PAIR requested={requested} elapsed={elapsed} starts={} new={} marked={}",
            counts.0, summary["new_pairs"], summary["marked_attempts"]
        );
        assert_eq!(counts, (2, 2, 2, 2));
        assert_eq!(summary["confirmed_attempts"], 2);
        let expected = if requested { 2 } else { 0 };
        assert_eq!(summary["new_pairs"], expected);
        assert_eq!(summary["marked_attempts"], expected);
    }
}
