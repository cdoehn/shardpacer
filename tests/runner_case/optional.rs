use super::{
    Fixture, binary,
    collection::{await_value, checked, command, database},
};
use rusqlite::Connection;
use shardpacer::{
    domain::{Artifact, Finish, digest},
    protocol::{Reply, Request},
};
use std::{fs, process::Command};

fn inventory(f: &Fixture, id: &str) -> serde_json::Value {
    let out = Command::new(binary())
        .arg("--server")
        .arg(&f.socket)
        .args(["--json", "attempt", "artifacts", id])
        .output()
        .unwrap();
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn optional_delivery_survives_slot_reuse_and_restart_with_the_original_ack() {
    let f = Fixture::new(2);
    f.add();
    let db = database(&f);
    db.execute_batch("CREATE TRIGGER withhold_required BEFORE INSERT ON results
        WHEN (SELECT json_extract(start,'$.selector') FROM attempts WHERE attempt_id=NEW.attempt_id) LIKE '%::test_a'
        BEGIN SELECT RAISE(FAIL,'required commit held'); END;
        CREATE TRIGGER withhold_optional BEFORE INSERT ON artifact_refs WHEN NEW.name='optional/detail.bin'
        BEGIN SELECT RAISE(FAIL,'optional commit held'); END;").unwrap();
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    fs::write(repo.join("pytest.ini"), "[pytest]\naddopts=-s\n").unwrap();
    fs::write(
        repo.join("test_files.py"),
        r#"from pathlib import Path
import os, sys
def test_a():
    sys.stdout.buffer.write(b'required-a' * 100000)
def test_b():
    target = Path(os.environ['SHARDPACER_ARTIFACTS']) / 'optional'
    target.mkdir()
    (target / 'detail.bin').write_bytes(bytes(range(256)) * 257)
    (target / 'link').symlink_to('/etc/hosts')
def test_c(): pass
"#,
    )
    .unwrap();
    let python =
        std::env::var("SHARDPACER_TEST_PYTEST").unwrap_or_else(|_| "/usr/bin/python3".into());
    let batch = checked(
        command(&f, &repo, &python, &["batch", "submit"])
            .arg("--all")
            .output()
            .unwrap(),
    )
    .trim()
    .to_owned();
    await_value(&f, "SELECT count(*) FROM winners", 2);
    await_value(&f, "SELECT count(*) FROM pending_deliveries", 1);
    await_value(
        &f,
        "SELECT count(*) FROM optional_deliveries WHERE failures>=1",
        1,
    );
    let b: String = db
        .query_row("SELECT attempt_id FROM optional_deliveries", [], |r| {
            r.get(0)
        })
        .unwrap();
    let a: String = db
        .query_row("SELECT attempt_id FROM pending_deliveries", [], |r| {
            r.get(0)
        })
        .unwrap();
    await_value(
        &f,
        "SELECT count(*) FROM runner_bookings WHERE NOT active",
        2,
    );
    let (a_slot,b_slot):(String,String)=db.query_row("SELECT (SELECT slot FROM runner_bookings WHERE attempt=?1 AND active),(SELECT slot FROM runner_bookings WHERE attempt=?2 AND NOT active)",[&a,&b],|r| Ok((r.get(0)?,r.get(1)?))).unwrap();
    assert_ne!(a_slot, b_slot);
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM runner_bookings WHERE slot=? AND NOT active",
            [&b_slot],
            |r| r.get::<_, usize>(0)
        )
        .unwrap(),
        2
    );
    let (raw, binding, durable): (String, String, String) = db
        .query_row(
            "SELECT delivery,binding,durable FROM results WHERE attempt_id=?",
            [&b],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    let finish: Finish = serde_json::from_str(&raw).unwrap();
    let name = "optional/detail.bin";
    assert_eq!(
        finish
            .optional_artifacts
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        [name]
    );
    assert_eq!(
        inventory(&f, &b)["pending_optional"],
        serde_json::json!([name])
    );
    let spool = f
        .root
        .join("runner")
        .join(format!("optional-{}", digest(b.as_bytes())))
        .join("detail.bin");
    let bytes = fs::read(&spool).unwrap();
    assert_eq!(bytes, (0..257).flat_map(|_| 0..=255u8).collect::<Vec<_>>());
    assert!(
        !f.root
            .join("runner")
            .join(format!("attempt-{}", digest(b.as_bytes())))
            .exists()
    );
    // The original result is independently replayable while optional bytes are still missing.
    let ack = f.call(&Request::Result(finish.clone()));
    assert!(matches!(ack,Reply::Ack(ack) if ack.binding_sha256==binding));

    f.stop_controller();
    db.execute_batch("DROP TRIGGER withhold_required; DROP TRIGGER withhold_optional;")
        .unwrap();
    // Simulate a truncated SSH delivery and then same-length corruption with the original offered hash.
    fs::write(&spool, &bytes[..bytes.len() / 2]).unwrap();
    let initial: i64 = db
        .query_row("SELECT failures FROM optional_deliveries", [], |r| r.get(0))
        .unwrap();
    f.start_controller();
    await_value(&f, "SELECT count(*) FROM batch_terminal", 1);
    await_value(
        &f,
        &format!("SELECT count(*) FROM optional_deliveries WHERE failures>{initial}"),
        1,
    );
    let mut corrupt = bytes.clone();
    corrupt[0] ^= 1;
    fs::write(&spool, corrupt).unwrap();
    await_value(
        &f,
        "SELECT count(*) FROM optional_deliveries WHERE problem LIKE '%digest mismatch%'",
        1,
    );
    assert!(inventory(&f, &b)["artifacts"].get(name).is_none());
    // Lose the controller's record of the optional receipt after the remote removed its copy.
    db.execute_batch("CREATE TRIGGER lose_optional_receipt BEFORE UPDATE OF remote_done ON optional_deliveries WHEN NEW.remote_done=1 BEGIN SELECT RAISE(FAIL,'receipt lost'); END;").unwrap();
    fs::write(&spool, &bytes).unwrap();
    await_value(
        &f,
        "SELECT count(*) FROM artifact_refs WHERE name='optional/detail.bin'",
        1,
    );
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while spool.exists() {
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    f.stop_controller();
    assert_eq!(
        db.query_row("SELECT remote_done FROM optional_deliveries", [], |row| row
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
    db.execute_batch("DROP TRIGGER lose_optional_receipt")
        .unwrap();
    f.start_controller();
    await_value(
        &f,
        "SELECT count(*) FROM optional_deliveries WHERE remote_done=1",
        1,
    );
    assert!(!spool.exists());
    f.stop_controller();
    f.start_controller();
    let files = inventory(&f, &b);
    let object: Artifact = serde_json::from_value(files["artifacts"][name].clone()).unwrap();
    let out = f.root.join("download");
    checked(
        Command::new(binary())
            .arg("--server")
            .arg(&f.socket)
            .args(["artifact", "get", &object.sha256, "--output"])
            .arg(&out)
            .output()
            .unwrap(),
    );
    assert_eq!(fs::read(out).unwrap(), bytes);
    assert!(
        matches!(f.call(&Request::OptionalArtifact{key:finish.key.clone(),name:name.into(),object:object.clone()}),Reply::ArtifactStored(o) if o==object)
    );
    let other = finish.artifacts["stdout"].clone();
    assert!(matches!(
        f.call(&Request::OptionalArtifact {
            key: finish.key.clone(),
            name: name.into(),
            object: other
        }),
        Reply::Error { code: 2, .. }
    ));
    assert!(matches!(
        f.call(&Request::OptionalArtifact {
            key: finish.key.clone(),
            name: "optional/undeclared".into(),
            object: object.clone()
        }),
        Reply::Error { code: 2, .. }
    ));
    let mut wrong = finish.key.clone();
    wrong.attempt_id = a.try_into().unwrap();
    assert!(matches!(
        f.call(&Request::OptionalArtifact {
            key: wrong,
            name: name.into(),
            object
        }),
        Reply::Error { code: 2, .. }
    ));
    assert!(
        matches!(f.call(&Request::Result(finish)),Reply::Ack(ack) if ack.binding_sha256==binding)
    );
    assert_eq!(
        db.query_row(
            "SELECT durable FROM results WHERE attempt_id=?",
            [&b],
            |r| r.get::<_, String>(0)
        )
        .unwrap(),
        durable
    );
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM winners WHERE batch_id=?",
            [batch],
            |r| r.get::<_, usize>(0)
        )
        .unwrap(),
        3
    );
    assert_eq!(
        db.query_row("SELECT count(*) FROM timings", [], |r| r.get::<_, usize>(0))
            .unwrap(),
        3
    );
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM artifact_refs WHERE name=?",
            [name],
            |r| r.get::<_, usize>(0)
        )
        .unwrap(),
        1
    );
    assert_eq!(
        Connection::open(f.root.join("runner/runner.sqlite3"))
            .unwrap()
            .query_row("SELECT count(*) FROM jobs WHERE ack IS NOT NULL", [], |r| r
                .get::<_, usize>(0))
            .unwrap(),
        3
    );
}
