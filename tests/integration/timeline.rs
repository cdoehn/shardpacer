use crate::{
    Fixture, binary,
    collection::{await_value, checked, command, database},
};
use shardpacer::protocol::{Reply, Request};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::Command;
use std::time::{Duration, Instant};

// The adapter times the hooks, whereas pytest reports its own elapsed seconds.
// A live trace may contain only part of a hook. The stored runtime must still
// include the three complete, unsliced intervals exactly once.
fn assert_complete_runtime(result: &shardpacer::domain::Finish) -> u64 {
    let reports = result.adapter_report.as_ref().unwrap()["reports"]
        .as_array()
        .unwrap();
    let phases = ["setup", "call", "teardown"];
    assert_eq!(reports.len(), phases.len());
    assert_eq!(result.phases.len(), phases.len());
    let mut nanos = 0;
    for ((name, report), span) in phases.into_iter().zip(reports).zip(&result.phases) {
        assert_eq!(report["when"], name);
        assert!(report.get("subtest").is_none());
        Duration::try_from_secs_f64(report["duration"].as_f64().unwrap()).unwrap();
        assert_eq!(span.phase, format!("pytest_{name}"));
        span.validate().unwrap();
        assert_eq!(span.start.domain, result.phases[0].start.domain);
        assert!(span.end.nanos <= report["monotonic_ns"].as_u64().unwrap());
        nanos += span.end.nanos - span.start.nanos;
    }
    assert_eq!(
        result.runtime,
        shardpacer::domain::Runtime::Measured { nanos }
    );
    nanos
}

#[test]
fn two_independent_ssh_runners_share_a_local_slot_name_and_overlap_on_one_batch() {
    let controller = Fixture::new(1);
    let other = Fixture::new(1);
    controller.add();
    checked(
        Command::new("ssh-add")
            .env("SSH_AUTH_SOCK", controller.agent_socket())
            .arg(other.root.join("client"))
            .output()
            .unwrap(),
    );
    let mut second = other.registration.clone();
    second.host = "fixture-two".to_owned().try_into().unwrap();
    assert!(matches!(
        controller.call(&Request::RunnerAdd(second)),
        Reply::Runner(_)
    ));
    assert!(matches!(
        controller.call(&Request::Config {
            key: Some("profiling_enabled".into()),
            value: Some("1".into())
        }),
        Reply::Settings { .. }
    ));
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let repo = controller.root.join("application");
    std::fs::create_dir(&repo).unwrap();
    std::fs::write(
        repo.join("test_pair.py"),
        format!(
            r#"import socket

def gate(mark):
    with socket.create_connection(('127.0.0.1', {port}), timeout=45) as connection:
        connection.sendall(mark)
        assert connection.recv(1) == b'X'

def test_short():
    gate(b's')

def test_long():
    gate(b'l')
    assert False
"#
        ),
    )
    .unwrap();
    let python =
        std::env::var("SHARDPACER_TEST_PYTEST").unwrap_or_else(|_| "/usr/bin/python3".into());
    let batch = checked(
        command(&controller, &repo, &python, &["batch", "submit"])
            .arg("--all")
            .output()
            .unwrap(),
    )
    .trim()
    .to_owned();
    let end = Instant::now() + Duration::from_secs(30);
    let mut clients = BTreeMap::<u8, TcpStream>::new();
    while clients.len() < 2 {
        match listener.accept() {
            Ok((mut c, _)) => {
                c.set_read_timeout(Some(Duration::from_secs(8))).unwrap();
                let mut b = [0];
                c.read_exact(&mut b).unwrap();
                assert!(clients.insert(b[0], c).is_none());
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(
                    Instant::now() < end,
                    "both hosts must enter call concurrently"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(e) => panic!("{e}"),
        }
    }
    let db = database(&controller);
    let n = |q: &str| db.query_row(q, [&batch], |r| r.get::<_, usize>(0)).unwrap();
    assert_eq!(n("SELECT count(*) FROM winners WHERE batch_id=?"), 0);
    clients.get_mut(&b's').unwrap().write_all(b"X").unwrap();
    while n("SELECT count(*) FROM winners WHERE batch_id=?") != 1 {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(5));
    }
    clients.get_mut(&b'l').unwrap().write_all(b"X").unwrap();
    let wait = Command::new(binary())
        .arg("--server")
        .arg(&controller.socket)
        .args(["batch", "wait", &batch])
        .output()
        .unwrap();
    assert_eq!(wait.status.code(), Some(1));
    await_value(
        &controller,
        "SELECT count(*) FROM profile_events WHERE phase='result_durable_ack'",
        2,
    );
    let raw: String = db
        .query_row(
            "SELECT received FROM batches WHERE batch_id=?",
            [&batch],
            |r| r.get(0),
        )
        .unwrap();
    let received: shardpacer::clock::Stamp = serde_json::from_str(&raw).unwrap();
    // Discovery occupied one runner. The other was not eligible until its
    // batch-specific tool check had released the same slot.
    for phase in [
        "scheduler_collection_slot_returned",
        "scheduler_profile_slot_returned",
    ] {
        let matches: usize = db
            .query_row(
                "SELECT count(*) FROM runner_bookings b
             JOIN attempts a ON a.attempt_id=b.attempt
             JOIN profile_events e ON e.host=b.host AND e.worker=b.slot
             WHERE e.batch=a.batch_id AND e.batch=? AND e.phase=?
               AND e.domain=json_extract(a.ready,'$.domain')
               AND e.ended=json_extract(a.ready,'$.nanos')
               AND e.ended>=?",
                rusqlite::params![batch, phase, received.nanos],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(matches, 1, "wrong or missing slot return for {phase}");
    }
    await_value(
        &controller,
        "SELECT count(DISTINCT b.occupancy) FROM runner_bookings b
           JOIN attempts a ON a.attempt_id=b.attempt JOIN results r USING(attempt_id)
           JOIN profile_events e ON e.batch=a.batch_id AND e.host=b.host AND e.worker=b.slot
           WHERE e.phase='scheduler_slot_returned' AND e.domain=json_extract(r.durable,'$.domain')
           AND e.ended>=json_extract(r.durable,'$.nanos') AND b.active=0",
        2,
    );
    let mut q=db.prepare("SELECT a.start,r.delivery,r.durable FROM attempts a JOIN results r USING(attempt_id) WHERE a.batch_id=? ORDER BY r.durable").unwrap();
    let mut rows = Vec::new();
    let mut hosts = BTreeSet::new();
    let mut workers = BTreeSet::new();
    let mut outcomes = BTreeSet::new();
    let mut windows = Vec::new();
    let mut last = 0;
    for tuple in q
        .query_map([&batch], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })
        .unwrap()
    {
        let (g, f, t) = tuple.unwrap();
        let g: shardpacer::domain::Start = serde_json::from_str(&g).unwrap();
        let f: shardpacer::domain::Finish = serde_json::from_str(&f).unwrap();
        let durable: shardpacer::clock::Stamp = serde_json::from_str(&t).unwrap();
        assert_eq!(received.domain, durable.domain);
        last = last.max(durable.nanos);
        let (occupancy, returned): (String, u64) = db
            .query_row(
                "SELECT b.occupancy, min(e.ended) FROM runner_bookings b
             JOIN profile_events e ON e.host=b.host AND e.worker=b.slot
             WHERE b.attempt=? AND e.phase='scheduler_slot_returned'
             AND e.batch=? AND e.domain=? AND e.ended>=?",
                rusqlite::params![
                    g.key.attempt_id.as_str(),
                    batch,
                    received.domain,
                    durable.nanos
                ],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        let slices = f.adapter_report.as_ref().unwrap()["profile_slices"]
            .as_array()
            .unwrap();
        for kind in ["import", "setup", "call", "teardown"] {
            assert!(
                slices.iter().any(|part| part["phase"] == kind
                    && part["run"] == 1
                    && part["partial_start"] == false
                    && part["partial_end"] == false),
                "missing {kind}"
            );
        }
        let phase = f.phases.iter().find(|p| p.phase == "pytest_call").unwrap();
        let measured = assert_complete_runtime(&f);
        hosts.insert(g.host_id.clone());
        workers.insert(g.worker_id.clone());
        outcomes.insert(format!("{:?}", f.outcome));
        windows.push((phase.start.nanos, phase.end.nanos));
        rows.push(serde_json::json!({"host":g.host_id,"worker":g.worker_id,"batch":g.key.batch_id,"snapshot":g.snapshot_id,"attempt":g.key.attempt_id,"test":g.key.test_id,"block":g.block_id,"outcome":f.outcome,"call":phase,"runtime_ns":measured,"durable_ns":durable.nanos,"occupancy":occupancy,"slot_returned_ns":returned}));
    }
    assert_eq!((hosts.len(), workers.len(), outcomes.len()), (2, 1, 2));
    assert_eq!(windows.len(), 2);
    // Both independent SSH endpoints in this fixture share the Linux boot clock.
    assert!(windows[0].0.max(windows[1].0) < windows[0].1.min(windows[1].1));
    let mut r=db.prepare("SELECT ended FROM profile_events WHERE batch=? AND phase='result_durable_ack' ORDER BY ended").unwrap();
    let stamps = r
        .query_map([&batch], |r| r.get::<_, u64>(0))
        .unwrap()
        .collect::<rusqlite::Result<Vec<_>>>()
        .unwrap();
    assert_eq!(stamps.last(), Some(&last));
    println!(
        "overlap_check {}",
        serde_json::json!({"last_required_ack_ns":last,"batch_ns":last-received.nanos,"received_ns":received.nanos,"server_domain":received.domain,"attempts":rows})
    );
}

#[test]
fn live_switch_splits_the_same_ssh_call_without_shortening_its_result() {
    let f = Fixture::new(1);
    f.add();
    let socket = TcpListener::bind("127.0.0.1:0").unwrap();
    let repo = f.root.join("application");
    std::fs::create_dir(&repo).unwrap();
    // Make the two clocks observably different without a timing threshold.
    std::fs::write(
        repo.join("conftest.py"),
        r#"import pytest
@pytest.hookimpl(wrapper=True)
def pytest_runtest_makereport(item, call):
    report = yield
    if call.when == "call":
        report.duration = 0.0
    return report
"#,
    )
    .unwrap();
    std::fs::write(repo.join("test_pause.py"),format!(
        "import socket\ndef test_gate():\n    with socket.create_connection(('127.0.0.1',{}),timeout=45) as c:\n        c.sendall(b'S')\n        assert c.recv(1)==b'G'\n    print('whole result')\n",socket.local_addr().unwrap().port())).unwrap();
    let python =
        std::env::var("SHARDPACER_TEST_PYTEST").unwrap_or_else(|_| "/usr/bin/python3".into());
    let cfg = |key: &str, val: Option<&str>| {
        let reply = f.call(&Request::Config {
            key: Some(key.into()),
            value: val.map(String::from),
        });
        let Reply::Settings { values } = reply else {
            panic!("unexpected config response {reply:?}");
        };
        values[key]
    };
    assert_eq!(cfg("profiling_enabled", None), 0);
    let id = checked(
        command(&f, &repo, &python, &["batch", "submit"])
            .arg("--all")
            .output()
            .unwrap(),
    )
    .trim()
    .to_owned();
    socket.set_nonblocking(true).unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut connection = loop {
        match socket.accept() {
            Ok((c, _)) => break c,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(e) => panic!("{e}"),
        }
    };
    let mut marker = [0];
    connection.read_exact(&mut marker).unwrap();
    assert_eq!(&marker, b"S");
    for state in ["1", "1", "0", "0", "1"] {
        cfg("profiling_enabled", Some(state));
    }
    assert_eq!(cfg("profiling_run_id", None), 2);
    connection.write_all(b"G").unwrap();
    checked(
        Command::new(binary())
            .arg("--server")
            .arg(&f.socket)
            .args(["batch", "wait", &id])
            .output()
            .unwrap(),
    );
    let db = database(&f);
    let (count,raw):(u64,String)=db.query_row("SELECT count(*),delivery FROM results JOIN attempts USING(attempt_id) WHERE batch_id=? AND durable IS NOT NULL",[&id],|r|Ok((r.get(0)?,r.get(1)?))).unwrap();
    assert_eq!(count, 1);
    let fresult: shardpacer::domain::Finish = serde_json::from_str(&raw).unwrap();
    let key = fresult.key.attempt_id.as_str();
    let joined:u64=db.query_row("SELECT count(*) FROM profile_timeline WHERE batch=? AND attempt=? AND test=? AND phase='call'",rusqlite::params![id,key,fresult.key.test_id.as_str()],|r|r.get(0)).unwrap();
    assert_eq!(joined, 2);
    let report = fresult.adapter_report.as_ref().unwrap();
    let trace = report["profile_slices"].as_array().unwrap();
    assert!(
        trace.iter().all(|e| e["phase"] != "import"
            && e["phase"] != "setup"
            && e["phase"] != "test_started")
    );
    let parts: Vec<_> = trace.iter().filter(|e| e["phase"] == "call").collect();
    let full = fresult
        .phases
        .iter()
        .find(|p| p.phase == "pytest_call")
        .unwrap();
    let runner = rusqlite::Connection::open(
        f.registration
            .state
            .as_ref()
            .unwrap()
            .join("runner.sqlite3"),
    )
    .unwrap();
    let mut query = runner
        .prepare("SELECT run,opened,closed,domain FROM trace_windows ORDER BY run")
        .unwrap();
    let bounds = query
        .query_map([], |r| {
            Ok((
                r.get::<_, u64>(0)?,
                r.get::<_, u64>(1)?,
                r.get::<_, Option<u64>>(2)?,
                r.get::<_, String>(3)?,
            ))
        })
        .unwrap()
        .collect::<rusqlite::Result<Vec<_>>>()
        .unwrap();
    assert_eq!((bounds.len(), parts.len()), (2, 2));
    for (part, (run, opened, closed, domain)) in parts.iter().zip(&bounds) {
        assert_eq!(part["run"], *run);
        assert_eq!(part["start"]["nanos"], *opened);
        assert_eq!(part["end"]["nanos"], closed.unwrap_or(full.end.nanos));
        assert_eq!(part["start"]["domain"], domain.as_str());
        assert_eq!(part["end"]["domain"], domain.as_str());
        assert_eq!(part["partial_start"], true);
        assert_eq!(part["partial_end"], closed.is_some());
    }
    assert!(full.start.nanos < bounds[0].1 && bounds[0].2.unwrap() < bounds[1].1);
    let nanos = assert_complete_runtime(&fresult);
    assert_eq!(report["reports"][1]["duration"], 0.0);
    assert!(full.end.nanos > full.start.nanos);
    assert_eq!(fresult.outcome, shardpacer::domain::Outcome::Passed);
    assert!(fresult.artifacts.contains_key("stdout") && fresult.artifacts.contains_key("stderr"));
    println!(
        "live_profile_check {}",
        serde_json::json!({"batch":id,"attempt":fresult.key.attempt_id,"call":parts,"complete_runtime_ns":nanos,"durable_results":count})
    );
}
