use crate::{
    Fixture, binary,
    collection::{await_value, checked, command, database},
    failfast::signal,
};
use rusqlite::Connection;
use serde_json::Value;
use shardpacer::{
    domain::{Artifact, digest},
    protocol::{self, Reply, Request},
};
use std::{
    collections::BTreeMap,
    fs,
    io::{BufReader, Write},
    net::TcpListener,
    os::unix::net::UnixStream,
    process::Command,
};

fn completion(f: &Fixture, batch: &str) -> Value {
    let output = Command::new(binary())
        .arg("--server")
        .arg(&f.socket)
        .args(["--json", "batch", "show", batch])
        .output()
        .unwrap();
    serde_json::from_str::<Value>(&checked(output)).unwrap()["completion"].clone()
}

#[test]
fn shared_teardown_withholds_only_its_group_and_matches_direct_pytest() {
    let f = Fixture::new(2);
    f.add();
    let gate = TcpListener::bind("127.0.0.1:0").unwrap();
    gate.set_nonblocking(true).unwrap();
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    fs::write(
        repo.join("test_group.py"),
        format!(
            r#"import os, socket, pytest
def wait_for(label):
    if os.getenv('DIRECT_REFERENCE'): return
    with socket.create_connection(('127.0.0.1',{}), timeout=40) as s:
        s.sendall((label+'\n').encode())
        assert s.recv(1)==b'p'
@pytest.fixture(scope='module')
def shared():
    yield
    wait_for('teardown')
    raise RuntimeError('shared teardown failed')
def test_first(shared): pass
def test_last(shared): pass
"#,
            gate.local_addr().unwrap().port()
        ),
    )
    .unwrap();
    fs::write(
        repo.join("test_independent.py"),
        "from test_group import wait_for\ndef test_independent(): wait_for('independent')\n",
    )
    .unwrap();
    let python =
        std::env::var("SHARDPACER_TEST_PYTEST").unwrap_or_else(|_| "/usr/bin/python3".into());
    let mut upload = UnixStream::connect(&f.socket).unwrap();
    protocol::write(
        &mut upload,
        &Request::ArtifactUpload(Artifact {
            sha256: digest(b""),
            length: 0,
        }),
    )
    .unwrap();
    assert!(matches!(
        protocol::read::<Reply>(&mut BufReader::new(upload)).unwrap(),
        Some(Reply::ArtifactStored(_))
    ));
    let batch = checked(
        command(&f, &repo, &python, &["batch", "submit"])
            .args([
                "--all",
                "--group",
                "test_group.py::test_first",
                "test_group.py::test_last",
            ])
            .output()
            .unwrap(),
    )
    .trim()
    .to_owned();
    let mut sockets = BTreeMap::new();
    for _ in 0..2 {
        let (name, socket) = signal(&gate);
        sockets.insert(name, socket);
    }
    await_value(&f, "SELECT count(*) FROM fixture_waits", 2);
    sockets
        .get_mut("independent")
        .unwrap()
        .write_all(b"p")
        .unwrap();
    await_value(&f, "SELECT count(*) FROM winners", 1);
    await_value(
        &f,
        "SELECT count(*) FROM runner_bookings WHERE NOT active",
        1,
    );
    let db = database(&f);
    let runner = Connection::open(f.root.join("runner/runner.sqlite3")).unwrap();
    let early = completion(&f, &batch);
    assert_eq!(early["wait_reason"], "shared_fixture_teardown");
    assert!(early["estimated_finish_unix_ms"].is_null() && early["remaining_ms"].is_null());
    let observe = |complete: bool| {
        use shardpacer::monitor::Reader;
        let mut reader = Reader::connect(&f.socket).unwrap();
        reader
            .set_read_timeout(Some(std::time::Duration::from_secs(6)))
            .unwrap();
        let end = std::time::Instant::now() + std::time::Duration::from_secs(6);
        loop {
            let frame = reader.receive().unwrap();
            if let Some(b) = frame.batches.iter().find(|b| b.batch_id.as_str() == batch) {
                if complete && !b.open && b.remaining_ms == Some(0) && b.cleanup_slots == 1 {
                    break;
                }
                if !complete && b.wait_reason.as_deref() == Some("shared_fixture_teardown") {
                    assert!(b.estimated_finish_unix_ms.is_none() && b.remaining_ms.is_none());
                    break;
                }
            }
            assert!(std::time::Instant::now() < end, "{:?}", frame.batches);
        }
    };
    observe(false);
    let id:String=db.query_row("SELECT attempt_id FROM attempts WHERE json_extract(start,'$.selector') LIKE '%::test_last'",[],|r|r.get(0)).unwrap();
    let show = || match f.call(&Request::AttemptShow {
        attempt_id: id.clone().try_into().unwrap(),
    }) {
        Reply::Attempt { record } => record,
        other => panic!("attempt show: {other:?}"),
    };
    let provisional = show();
    assert_eq!(
        provisional.pending_reason.as_deref(),
        Some("shared_fixture_teardown")
    );
    assert!(provisional.ack.is_none() && provisional.result.is_none());
    f.stop_controller();
    f.start_controller();
    assert_eq!(completion(&f, &batch)["wait_reason"], early["wait_reason"]);
    // Only the independent attempt has reached cleanup. Hold the group's final release.
    runner.execute_batch("CREATE TRIGGER withhold_cleanup BEFORE UPDATE OF phase ON jobs WHEN NEW.phase='released' AND OLD.phase!='released' BEGIN SELECT RAISE(FAIL,'held cleanup'); END;").unwrap();
    sockets
        .get_mut("teardown")
        .unwrap()
        .write_all(b"p")
        .unwrap();
    await_value(&f, "SELECT count(*) FROM batch_terminal", 1);
    // The writer can observe the commit time only after the terminal row is
    // visible. Wait for all three winning receipts before comparing clocks.
    await_value(
        &f,
        "SELECT count(r.durable) FROM winners w JOIN results r USING(attempt_id)",
        3,
    );
    let stamp: String = db
        .query_row(
            "SELECT r.durable FROM winners w JOIN results r USING(attempt_id)
             WHERE w.batch_id=? ORDER BY r.rowid DESC LIMIT 1",
            [&batch],
            |r| r.get(0),
        )
        .unwrap();
    let final_state = completion(&f, &batch);
    assert_eq!(
        final_state["last_required_result"],
        serde_json::from_str::<Value>(&stamp).unwrap()
    );
    assert_eq!(final_state["remaining_ms"], 0);
    assert_eq!(final_state["occupied_after_completion"], 1);
    observe(true);
    let original = show();
    assert!(original.pending_reason.is_none() && original.ack.is_some());
    let real = original.result.unwrap();
    assert!(real.artifacts.values().all(|obj| obj.sha256 == digest(b"")));
    assert!(
        real.adapter_report
            .unwrap()
            .to_string()
            .contains("shared teardown failed")
    );
    let view = crate::test_window(&f, &batch, Some("test_group.py::test_last"));
    let p = view.tests.unwrap();
    let info = p.info.unwrap();
    assert!(info.group.starts_with("Required group"));
    assert!(
        info.evidence
            .iter()
            .flat_map(|e| &e.errors)
            .any(|s| s.contains("teardown") && s.contains("shared teardown failed")),
        "{:?}",
        info.evidence
    );
    let counts = view
        .batches
        .iter()
        .find(|b| b.batch_id.as_str() == batch)
        .unwrap()
        .pytest
        .as_ref()
        .unwrap();
    assert_eq!(counts.required, 1);
    assert_eq!(counts.avoided, 0);
    f.stop_controller();
    runner
        .execute_batch("DROP TRIGGER withhold_cleanup")
        .unwrap();
    f.start_controller();
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    assert_eq!(
        completion(&f, &batch)["last_required_result"],
        final_state["last_required_result"]
    );
    compare_reference(&f, &repo, &python);
}

fn compare_reference(f: &Fixture, repo: &std::path::Path, python: &str) {
    let db = database(f);
    let xml = f.root.join("reference.xml");
    let direct = Command::new(python)
        .current_dir(repo)
        .env("DIRECT_REFERENCE", "1")
        .args(["-m", "pytest", "--junitxml"])
        .arg(&xml)
        .arg(".")
        .output()
        .unwrap();
    assert_eq!(direct.status.code(), Some(1));
    let decode=Command::new(python).args(["-c",r#"import sys,json,xml.etree.ElementTree as ET
out={}
for case in ET.parse(sys.argv[1]).iter('testcase'):
    failed=case.find('error') is not None or case.find('failure') is not None
    if failed or case.attrib['name'] not in out: out[case.attrib['name']]='failed' if failed else 'passed'
print(json.dumps(out))"#]).arg(xml).output().unwrap();
    let reference: BTreeMap<String, String> = serde_json::from_str(&checked(decode)).unwrap();
    let received=db.prepare("SELECT json_extract(a.start,'$.selector'),json_extract(r.delivery,'$.outcome') FROM winners w JOIN results r USING(attempt_id) JOIN attempts a USING(attempt_id)").unwrap()
        .query_map([],|r|Ok((r.get::<_,String>(0)?.rsplit("::").next().unwrap().to_owned(),r.get(1)?))).unwrap().collect::<rusqlite::Result<BTreeMap<String,String>>>().unwrap();
    assert_eq!(received, reference);
}

#[test]
fn single_session_keeps_pytests_teardown_attribution_to_the_last_item_in_module() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    fs::write(repo.join("test_group.py"),"import pytest\n@pytest.fixture(scope='module')\ndef shared():\n    yield\n    raise RuntimeError('late module failure')\ndef test_first(shared): pass\ndef test_second(shared): pass\ndef test_last_without_request(): pass\n").unwrap();
    let python =
        std::env::var("SHARDPACER_TEST_PYTEST").unwrap_or_else(|_| "/usr/bin/python3".into());
    checked(
        command(&f, &repo, &python, &["batch", "submit"])
            .args(["--all", "--single-session"])
            .output()
            .unwrap(),
    );
    await_value(&f, "SELECT count(*) FROM winners", 3);
    compare_reference(&f, &repo, &python);
}
