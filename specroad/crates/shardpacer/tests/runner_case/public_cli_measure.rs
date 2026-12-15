use super::{
    Fixture, binary,
    collection::{await_value, checked, database},
    planning::python,
};
use serde_json::{Value, json};
use shardpacer::{clock::Stamp, domain::digest};
use std::path::Path;
use std::process::Command;

// One controller with three independent local SSH endpoints for the V1 series.
// Keep the endpoint fixtures alive until the last measured batch has finished.
fn cluster(program: &str, full: bool) -> Vec<Fixture> {
    let first = Fixture::with_binary(if full { 1 } else { 2 }, program);
    first.add();
    let mut group = vec![first];
    if full {
        for name in ["fixture-two", "fixture-three"] {
            let runner = Fixture::with_binary(1, program);
            super::learning::attach(&group[0], &runner, name);
            group.push(runner);
        }
    }
    group
}

fn sample(group: &[Fixture], repo: &Path, env: &str) -> Value {
    let f = &group[0];
    // A previous batch may have completed while its final SSH slot is still held.
    await_value(f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    let load_before = std::fs::read_to_string("/proc/loadavg").unwrap();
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
        Command::new("timeout")
            .arg(if group.len() == 3 { "1800" } else { "180" })
            .arg(program)
            .arg("--server")
            .arg(&f.socket)
            .args(["batch", "wait", batch])
            .output()
            .unwrap(),
    );
    let db = database(f);
    let attempts: usize = db
        .query_row(
            "SELECT count(*) FROM attempts WHERE batch_id=?",
            [batch],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        attempts,
        if group.len() == 3 { 1500 } else { 24 },
        "unexpected retry"
    );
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
    let mut events = Vec::new();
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
        events.push(
            json!({"attempt":row.get::<_, String>(1).unwrap(),"ready":ready,
                           "sent":grant,"durable":durable}),
        );
        end = end.max(durable.nanos);
    }
    let hosts: usize = db
        .query_row(
            "SELECT count(DISTINCT json_extract(a.start,'$.host_id'))
        FROM attempts a JOIN winners w USING(attempt_id) WHERE a.batch_id=?",
            [batch],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(hosts, group.len());
    assert_eq!(latencies.len(), if group.len() == 3 { 1500 } else { 24 });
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
    let middle = latencies.len() / 2;
    let median = (latencies[(latencies.len() - 1) / 2] as f64 + latencies[middle] as f64) / 2.0;
    json!({"runners":hosts,"load_before":load_before,"load_after":std::fs::read_to_string("/proc/loadavg").unwrap(),"batch":batch,"received":received,"last_required_ack_ns":end,"events":events,"batch_ns":end-received.nanos,"p50_ns":median,"p95_ns":rank(95),"p99_ns":rank(99),"grant_ns":latencies,"receipts":ids,"artifact":hash})
}
#[test]
fn short_cli_batch_binds_all_receipts_and_keeps_large_bytes_on_the_data_channel() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path();
    std::fs::write(repo.join("pytest.ini"), "[pytest]\naddopts=-s\n").unwrap();
    let full = std::env::var_os("SHARDPACER_BENCH_V1").is_some();
    for index in 0..if full { 60 } else { 12 } {
        let write = if index == 0 {
            "import os; os.write(2,b'B'*(1024*1024))"
        } else {
            "pass"
        };
        let mut source = format!("def test_a(): {write}\ndef test_b(): pass\n");
        if full {
            for number in 2..25 {
                source.push_str(&format!("def test_case_{number:02}(): pass\n"));
            }
        }
        std::fs::write(repo.join(format!("test_{index:02}.py")), source).unwrap();
    }
    let env = python();
    let Some(ref_path) = std::env::var_os("SHARDPACER_BENCH_REFERENCE") else {
        let program =
            std::env::var("SHARDPACER_MEASURE_BINARY").unwrap_or_else(|_| binary().into());
        let group = cluster(&program, full);
        let result = sample(&group, repo, &env);
        if let Some(output) = std::env::var_os("SHARDPACER_BENCH_REPORT") {
            std::fs::write(output, serde_json::to_vec_pretty(&result).unwrap()).unwrap();
        }
        return;
    };
    let candidate = std::env::var("SHARDPACER_BENCH_CANDIDATE").unwrap_or_else(|_| binary().into());
    let output = std::env::var_os("SHARDPACER_BENCH_REPORT").unwrap();
    // Two fresh instances per phase. Reusing the first controller for the
    // comparison would give it every calibration batch as additional history.
    const PAIRS: usize = 12;
    let mut measures = Vec::new();
    for phase in ["reference", "comparison"] {
        let control = cluster(ref_path.to_str().unwrap(), full);
        let reference_only = phase == "reference";
        let other = cluster(
            if reference_only {
                ref_path.to_str().unwrap()
            } else {
                &candidate
            },
            full,
        );
        let _ = sample(&control, repo, &env);
        let _ = sample(&other, repo, &env);
        for pair in 0..PAIRS {
            let mut observations = Vec::new();
            for second in [pair % 2 == 0, pair % 2 != 0] {
                let runner = if second && !reference_only {
                    "candidate"
                } else {
                    "reference"
                };
                let record = sample(if second { &other } else { &control }, repo, &env);
                observations.push(json!({"build":runner, "measurement":record}));
            }
            measures.push(json!({"phase":phase,"pair":pair,"runs":observations}));
            std::fs::write(&output, serde_json::to_vec_pretty(&measures).unwrap()).unwrap();
        }
        if reference_only {
            let tolerance = |metric: &str| {
                let mut deltas: Vec<_> = measures
                    .iter()
                    .map(|p| {
                        let value =
                            |i: usize| p["runs"][i]["measurement"][metric].as_u64().unwrap();
                        value(0).abs_diff(value(1))
                    })
                    .collect();
                deltas.sort_unstable();
                f64::midpoint(deltas[(PAIRS - 1) / 2] as f64, deltas[PAIRS / 2] as f64)
            };
            let limits = json!({"batch_ns":tolerance("batch_ns"),"p99_ns":tolerance("p99_ns")});
            std::fs::write(
                Path::new(&output).with_extension("limits.json"),
                serde_json::to_vec(&limits).unwrap(),
            )
            .unwrap();
        }
    }
}
