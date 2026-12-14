use super::{
    Fixture, binary,
    collection::{checked, database},
    planning::python,
};
use serde_json::{Value, json};
use shardpacer::{clock::Stamp, domain::digest};
use std::path::Path;
use std::process::Command;

fn sample(f: &Fixture, repo: &Path, env: &str) -> Value {
    let program = &f.registration.binary;
    let batch = checked(
        Command::new(program)
            .arg("--server")
            .arg(&f.socket)
            .args([
                "batch",
                "submit",
                "--all",
                "--snapshot",
                "WORKTREE",
                "--env",
                env,
                "--repo",
            ])
            .arg(repo)
            .output()
            .unwrap(),
    );
    let batch = batch.trim();
    checked(
        Command::new(program)
            .arg("--server")
            .arg(&f.socket)
            .args(["batch", "wait", batch])
            .output()
            .unwrap(),
    );
    let db = database(f);
    let stamp = |raw: String| serde_json::from_str::<Stamp>(&raw).unwrap();
    let received = stamp(
        db.query_row(
            "SELECT received FROM batches WHERE batch_id=?",
            [batch],
            |r| r.get(0),
        )
        .unwrap(),
    );
    let mut latencies = Vec::new();
    let mut end = 0;
    let mut ids = Vec::new();
    let mut q=db.prepare("SELECT a.test_id,a.attempt_id,r.binding,a.ready,a.grant_sent,r.durable,w.test_id,json_extract(r.delivery,'$.outcome')
        FROM attempts a JOIN results r USING(attempt_id) JOIN winners w USING(attempt_id) WHERE a.batch_id=? ORDER BY a.test_id").unwrap();
    let mut rows = q.query([batch]).unwrap();
    while let Some(row) = rows.next().unwrap() {
        let id: String = row.get(0).unwrap();
        assert_eq!(row.get::<_, String>(6).unwrap(), id);
        assert_eq!(row.get::<_, String>(7).unwrap(), "passed");
        ids.push(json!([
            id,
            row.get::<_, String>(1).unwrap(),
            row.get::<_, String>(2).unwrap()
        ]));
        let ready = stamp(row.get(3).unwrap());
        let grant = stamp(row.get(4).unwrap());
        let durable = stamp(row.get(5).unwrap());
        assert_eq!(ready.domain, grant.domain);
        assert_eq!(received.domain, durable.domain);
        latencies.push(grant.nanos.checked_sub(ready.nanos).unwrap());
        end = end.max(durable.nanos);
    }
    assert_eq!(latencies.len(), 24);
    let body = vec![b'B'; 1024 * 1024];
    let hash = digest(&body);
    let n:usize=db.query_row("SELECT count(*) FROM artifact_refs f JOIN attempts a USING(attempt_id) WHERE a.batch_id=? AND f.name='stderr' AND f.sha256=? AND f.length=?",
        rusqlite::params![batch,hash,body.len()],|r|r.get(0)).unwrap();
    assert_eq!(n, 1);
    let out = f.root.join("retrieved.bin");
    checked(
        Command::new(program)
            .arg("--server")
            .arg(&f.socket)
            .args(["artifact", "get", &hash, "--output"])
            .arg(&out)
            .output()
            .unwrap(),
    );
    assert_eq!(std::fs::read(out).unwrap(), body);
    latencies.sort_unstable();
    let rank = |percent: usize| latencies[(percent * latencies.len()).div_ceil(100) - 1];
    json!({"batch":batch,"batch_ns":end-received.nanos,"p50_ns":rank(50),"p95_ns":rank(95),"p99_ns":rank(99),"grant_ns":latencies,"receipts":ids,"artifact":hash})
}
#[test]
fn short_cli_batch_binds_all_receipts_and_keeps_large_bytes_on_the_data_channel() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path();
    std::fs::write(repo.join("pytest.ini"), "[pytest]\naddopts=-s\n").unwrap();
    for index in 0..12 {
        let write = if index == 0 {
            "import os; os.write(2,b'B'*(1024*1024))"
        } else {
            "pass"
        };
        std::fs::write(
            repo.join(format!("test_{index:02}.py")),
            format!("def test_a(): {write}\ndef test_b(): pass\n"),
        )
        .unwrap();
    }
    let env = python();
    let Some(ref_path) = std::env::var_os("SHARDPACER_BENCH_REFERENCE") else {
        let program =
            std::env::var("SHARDPACER_MEASURE_BINARY").unwrap_or_else(|_| binary().into());
        let f = Fixture::with_binary(2, &program);
        f.add();
        sample(&f, repo, &env);
        return;
    };
    let candidate = std::env::var("SHARDPACER_BENCH_CANDIDATE").unwrap_or_else(|_| binary().into());
    let reference = Fixture::with_binary(2, ref_path.to_str().unwrap());
    reference.add();
    let variant = Fixture::with_binary(2, &candidate);
    variant.add();
    let output = std::env::var_os("SHARDPACER_BENCH_REPORT").unwrap();
    let mut measures = Vec::new();
    sample(&reference, repo, &env);
    sample(&variant, repo, &env);
    for pair in 0..10 {
        let order = if pair < 5 {
            ["reference", "reference"]
        } else if pair % 2 == 1 {
            ["candidate", "reference"]
        } else {
            ["reference", "candidate"]
        };
        let mut observations = Vec::new();
        for runner in order {
            let record = sample(
                if runner == "reference" {
                    &reference
                } else {
                    &variant
                },
                repo,
                &env,
            );
            observations.push(json!({"build":runner,"measurement":record}));
        }
        measures.push(json!({"pair":pair,"runs":observations}));
        std::fs::write(&output, serde_json::to_vec_pretty(&measures).unwrap()).unwrap();
    }
}
