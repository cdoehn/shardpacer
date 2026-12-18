//! Exercise the real two database projections. Run one side and size per
//! process when measuring, so a previous run cannot inflate VmHWM.
use super::*;
use crate::domain::{AttemptKey, IdentityManifest, Purpose};
use std::time::Instant;

fn restore(side: Session, count: usize, files: usize) -> Result<()> {
    let db = Connection::open_in_memory()?;
    db.execute_batch(SCHEMA)?;
    db.execute_batch(
        "CREATE TABLE jobs(attempt TEXT,leader TEXT,ordinal INTEGER,grant TEXT);
        CREATE TABLE attempts(attempt_id TEXT PRIMARY KEY, test_id TEXT, start TEXT);
        CREATE TABLE runner_parts(leader TEXT,attempt TEXT);",
    )?;
    let manifest: IdentityManifest = (0..files)
        .map(|i| (format!("source/{i}.py"), digest(i.to_string().as_bytes())))
        .collect();
    let payload = serde_json::to_string(&manifest)?;
    let id = intern(&db, &digest(payload.as_bytes()), &payload)?;
    let controller = matches!(side, Session::Controller);
    for i in 0..count {
        let identity = TestIdentity {
            source: "repo".into(),
            adapter: "pytest/v1".into(),
            logical_path: format!("tests/item.py::test_case[{i}]"),
            parameters: Default::default(),
            manifest: manifest.clone(),
        };
        let grant = Start {
            key: AttemptKey {
                batch_id: "b".to_owned().try_into()?,
                test_id: identity.id()?,
                attempt_id: format!("a-{i}").try_into()?,
            },
            snapshot_id: "s".to_owned().try_into()?,
            environment: "e".into(),
            host_id: "h".to_owned().try_into()?,
            worker_id: "w".to_owned().try_into()?,
            block_id: format!("q-{}", i / 16).try_into()?,
            occupancy_id: "o".to_owned().try_into()?,
            purpose: Purpose::Regular,
            generation: None,
            selector: Some(identity.logical_path.clone()),
            identity,
            required: vec!["report".into()],
        };
        let raw = store(&db, &grant, id)?;
        let a = grant.key.attempt_id.as_str();
        if controller {
            db.execute(
                "INSERT INTO attempts VALUES(?,?,?)",
                params![a, grant.key.test_id.as_str(), raw],
            )?;
            db.execute("INSERT INTO runner_parts VALUES('a-0',?)", [a])?;
        } else {
            db.execute("INSERT INTO jobs VALUES(?,'a-0',?,?)", params![a, i, raw])?;
        }
    }
    drop(manifest);
    let start = Instant::now();
    let grants = session(&db, "a-0", side)?;
    assert_eq!(grants.len(), count);
    let first = &grants[0].identity.manifest;
    let mut copies = grants.clone();
    for grant in &mut copies {
        grant.purpose = Purpose::Copy;
    }
    for g in grants.iter().chain(&copies) {
        assert!(first.shares_files_with(&g.identity.manifest));
        assert_eq!(g.key.test_id, g.identity.id()?);
    }
    let elapsed = start.elapsed().as_micros();
    assert_eq!(serde_json::to_string(first)?, payload);
    assert_eq!(first.preparations(), 1);
    let status = std::fs::read_to_string("/proc/self/status")?;
    let peak = status
        .lines()
        .find(|line| line.starts_with("VmHWM:"))
        .unwrap();
    eprintln!(
        "AK-137 side={} files={files} members={count} copies={count} manifests=1 prefixes=1 restore_and_verify_us={elapsed} {peak}",
        if controller { "controller" } else { "runner" }
    );
    for grant in &grants {
        let full = serde_json::to_vec(&(1, &grant.identity))?;
        assert_eq!(grant.key.test_id.as_str(), format!("t1-{}", digest(&full)));
    }
    Ok(())
}

#[test]
fn shared_snapshot_proof_survives_reload_and_copy() -> Result<()> {
    for side in [Session::Controller, Session::Runner] {
        restore(side, 17, 50)?;
    }
    Ok(())
}

#[test]
#[ignore = "AK-137 isolated controller/runner memory measurements"]
fn snapshot_measurement() -> Result<()> {
    let side = match std::env::var("SP_MEASURE_SIDE").unwrap().as_str() {
        "controller" => Session::Controller,
        "runner" => Session::Runner,
        _ => panic!("invalid side"),
    };
    let n = std::env::var("SP_MEASURE_COUNT")
        .unwrap()
        .parse::<usize>()
        .unwrap();
    assert!([1, 100, 1000].contains(&n));
    restore(side, n, 4096)
}
