use crate::{Fixture, Reply, Request, binary};
use shardpacer::runner::transport::{CapacityStatus, SshCapacity};
use std::process::Command;
use std::time::{Duration, Instant};

pub(crate) fn observed(f: &Fixture) -> SshCapacity {
    let end = Instant::now() + Duration::from_secs(15);
    loop {
        let reply = f.call(&Request::RunnerShow {
            host: f.registration.host.clone(),
        });
        let Reply::Runner(host) = reply else {
            panic!("{reply:?}")
        };
        if let Some(measurement) = host.ssh_capacity {
            return measurement;
        }
        assert!(Instant::now() < end, "missing SSH measurement");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn manual_check_measures_the_control_session_and_nine_mux_sessions() {
    let f = Fixture::new(16);
    f.add();
    let first = observed(&f);
    eprintln!("AK-145 {first:?}");
    assert_eq!(first.status, CapacityStatus::Warning);
    assert_eq!(
        (
            first.observed,
            first.target,
            first.workers,
            first.recommended_max_sessions
        ),
        (10, 36, 16, 64)
    );
    let out = Command::new(binary())
        .arg("--server")
        .arg(&f.socket)
        .args(["runner", "check", "fixture"])
        .output()
        .unwrap();
    let note = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{out:?}");
    for expected in [
        "Warning fixture",
        "10 shared SSH sessions",
        "16 workers",
        "target 36",
        "MaxSessions 64",
    ] {
        assert!(note.contains(expected), "{note}");
    }
    // The writer can commit between the CLI reply and the next monitor frame.
    // Check the text against the JSON from the same reply, including the backlog.
    let Reply::Runner(checked) = serde_json::from_slice::<Reply>(&out.stdout).unwrap() else {
        panic!("expected runner check reply")
    };
    assert_eq!(checked.host, f.registration.host);
    let second = checked.ssh_capacity.unwrap();
    assert!(second.measured_unix_ms > first.measured_unix_ms);
    assert_eq!(second.observed, 10);
    let counts = checked.ssh_rejections;
    assert_eq!((counts.runtime.count, counts.probe.count), (0, 2));
    assert!(
        counts.pending <= counts.probe.count && !counts.write_delayed,
        "{counts:?}"
    );
    let [runtime, probe, pending] = counts.lines();
    assert_eq!(
        note.lines().collect::<Vec<_>>(),
        [second.message(&checked.host), runtime, probe, pending]
    );
    // Once drained, every count and timestamp must still match the CLI snapshot.
    let settled = shardpacer::storage::ssh::Summary {
        pending: 0,
        ..counts
    };
    let mut reader = shardpacer::monitor::Reader::connect(&f.socket).unwrap();
    reader
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        let view = reader.overview().unwrap();
        let host = view
            .hosts
            .iter()
            .find(|h| h.host == f.registration.host)
            .unwrap();
        if let Some(result) = &host.ssh_capacity
            && result.measured_unix_ms == second.measured_unix_ms
            && host.ssh_rejections.pending == 0
        {
            assert_eq!(note.lines().next().unwrap(), result.message(&host.host));
            assert_eq!(host.ssh_rejections, settled);
            break;
        }
        assert!(
            Instant::now() < deadline,
            "monitor did not publish the manual measurement with a drained backlog: {:?}",
            host.ssh_rejections
        );
    }
    let Reply::Runner(h) = f.call(&Request::RunnerShow {
        host: f.registration.host.clone(),
    }) else {
        panic!()
    };
    assert_eq!(h.status, "ready");
    assert_eq!((h.slots, h.free_slots), (16, 16));
    assert_eq!(
        h.ssh_capacity.unwrap().measured_unix_ms,
        second.measured_unix_ms
    );
    assert_eq!(h.ssh_rejections, settled);
    f.stop_controller();
    let logs = std::fs::read_to_string(f.root.join("controller/service.log")).unwrap();
    assert_eq!(
        logs.matches("Warning fixture: 10 shared SSH sessions")
            .count(),
        1,
        "{logs}"
    );
    assert!(
        logs.contains("SSH capacity fixture: repeated warnings 1"),
        "{logs}"
    );
}

fn slots(f: &Fixture, n: u32) {
    let reply = f.call(&Request::RunnerSlots {
        host: f.registration.host.clone(),
        slots: n,
    });
    assert!(
        matches!(reply,Reply::Runner(ref host) if host.slots==n),
        "{reply:?}"
    );
}

#[test]
fn active_registration_limit_and_restart_replace_the_previous_diagnosis() {
    let f = Fixture::ssh_fixture(16, binary(), 36, None);
    f.add();
    let first = observed(&f);
    assert_eq!(first.status, CapacityStatus::Ok, "{first:?}");
    assert_eq!((first.observed, first.target), (36, 36));
    slots(&f, 17);
    let next = observed(&f);
    assert_eq!(next.status, CapacityStatus::Warning);
    assert_eq!((next.observed, next.target), (36, 38));
    slots(&f, 16);
    let Reply::Runner(reduced) = f.call(&Request::RunnerShow {
        host: f.registration.host.clone(),
    }) else {
        panic!()
    };
    assert!(reduced.ssh_capacity.is_none());
    f.stop_controller();
    f.start_controller();
    let after = observed(&f);
    assert_eq!(after.status, CapacityStatus::Ok);
    assert_eq!((after.workers, after.observed), (16, 36));
    assert!(after.measured_unix_ms > next.measured_unix_ms);
    let logs = std::fs::read_to_string(f.root.join("controller/service.log")).unwrap();
    assert!(
        logs.contains("Warning fixture: 36 shared SSH sessions"),
        "{logs}"
    );
    assert!(logs.contains("OK fixture: At least 36"), "{logs}");
    eprintln!("AK-145 36/36 OK, 36/38 Warning, restart 36/36 OK");
}

#[test]
fn connection_fallback_is_not_counted_as_an_additional_mux_session() {
    // Successful commands with a different connection tuple are not proof
    // of either a refusal or a second usable channel on the first master.
    let f = Fixture::ssh_fixture(
        3,
        binary(),
        10,
        Some(
            r#"#!/bin/sh
case "$SSH_ORIGINAL_COMMAND" in
  *sp-capacity*)
     if ! mkdir "$(dirname "$0")/first" 2>/dev/null; then
         export SSH_CONNECTION='127.0.0.1 22 127.0.0.1 22'
     fi ;;
esac
exec sh -c "$SSH_ORIGINAL_COMMAND"
"#,
        ),
    );
    f.add();
    let r = observed(&f);
    assert_eq!(r.status, CapacityStatus::Unknown, "{r:?}");
    assert_eq!(r.observed, 1);
    assert!(r.reason.unwrap().contains("separate connection"));
}

#[test]
fn stalled_diagnosis_neither_blocks_real_work_nor_publishes_an_obsolete_result() {
    use std::{io::Write, net::TcpListener};
    let barrier = TcpListener::bind("127.0.0.1:0").unwrap();
    barrier.set_nonblocking(true).unwrap();
    let hook=r#"#!/bin/sh
case "$SSH_ORIGINAL_COMMAND" in
  *sp-capacity*)
     root=$(dirname "$0")
     printf '%s\n' "$SSH_CONNECTION" >> "$root/probes"
     if mkdir "$root/first" 2>/dev/null; then
        python3 -c 'import socket; c=socket.create_connection(("127.0.0.1",PORT),timeout=14); c.sendall(b"A"); c.recv(1)'
     fi ;;
esac
exec sh -c "$SSH_ORIGINAL_COMMAND"
"#.replace("PORT",&barrier.local_addr().unwrap().port().to_string());
    let f = Fixture::ssh_fixture(1, binary(), 10, Some(&hook));
    f.add();
    let mut gate = crate::planning::step(&barrier, b'A');
    slots(&f, 2);
    slots(&f, 3);
    let (a, job) = f.grant("def test_case(): pass", "while-checking", "slot");
    f.start_attempt(&a, &job);
    f.until_released(&a);
    f.verify_pass(&a);
    let trace = || std::fs::read_to_string(f.root.join("probes")).unwrap();
    assert_eq!(trace().lines().count(), 1, "overlapping probes");
    gate.write_all(b"1").unwrap();
    let latest = observed(&f);
    assert_eq!(
        (latest.workers, latest.target, latest.status),
        (3, 10, CapacityStatus::Ok)
    );
    assert_eq!(
        trace()
            .lines()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        2
    );
    let log = std::fs::read_to_string(f.root.join("controller/service.log")).unwrap();
    assert!(
        !log.contains("target 6)") && !log.contains("target 8)"),
        "{log}"
    );
    eprintln!("AK-144 live work completed before first reply, only latest target 10 published");
}

fn silent() -> Fixture {
    Fixture::ssh_fixture(
        1,
        binary(),
        10,
        Some(
            r#"#!/bin/sh
case "$SSH_ORIGINAL_COMMAND" in
  *sp-capacity*)
     root=$(dirname "$0")
     trap 'touch "$root/closed"' EXIT
     touch "$root/waiting"
     IFS= read -r line
     exit 0 ;;
esac
exec sh -c "$SSH_ORIGINAL_COMMAND"
"#,
        ),
    )
}

fn await_marker(f: &Fixture, marker: &str) {
    let end = Instant::now() + Duration::from_secs(5);
    while !f.root.join(marker).exists() {
        assert!(Instant::now() < end, "missing diagnostic marker {marker}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn silent_authenticated_session_times_out_as_unknown_and_is_closed() {
    let f = silent();
    f.add();
    let result = observed(&f);
    assert_eq!(result.status, CapacityStatus::Unknown, "{result:?}");
    assert_eq!(result.observed, 0);
    assert!(result.reason.unwrap().contains("timed out"));
    await_marker(&f, "closed");
}

#[test]
fn shutdown_interrupts_the_pending_handshake_and_reaps_the_remote_shell() {
    let f = silent();
    f.add();
    await_marker(&f, "waiting");
    let start = Instant::now();
    f.stop_controller();
    await_marker(&f, "closed");
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "waited for the full check timeout"
    );
    eprintln!(
        "AK-144 stopped during check, remote EOF after {:?}",
        start.elapsed()
    );
}

#[test]
fn only_the_local_client_can_identify_a_refused_session() {
    let f = Fixture::ssh_fixture(
        1,
        binary(),
        10,
        Some(
            r#"#!/bin/sh
case "$SSH_ORIGINAL_COMMAND" in
  *sp-capacity*)
     printf '%s\n' 'mux_client_request_session: session request failed: Session open refused by peer'
     printf '%s\n' 'Permission denied' >&2 ;;
esac
exec sh -c "$SSH_ORIGINAL_COMMAND"
"#,
        ),
    );
    f.add();
    let measurement = observed(&f);
    assert_eq!(measurement.status, CapacityStatus::Ok, "{measurement:?}");
    assert_eq!(measurement.observed, 6);
}

#[test]
fn seven_successful_fallbacks_and_one_probe_are_counted_separately() {
    let mut f = Fixture::ssh_fixture(1, binary(), 1, None);
    f.add();
    let capacity = observed(&f);
    assert_eq!(
        (capacity.status, capacity.observed),
        (CapacityStatus::Warning, 1)
    );
    let accepted = || {
        std::fs::read_to_string(f.root.join("sshd.log"))
            .unwrap()
            .matches("Accepted publickey")
            .count()
    };
    let base = accepted();
    let report = || {
        let Reply::Runner(host) = f.call(&Request::RunnerShow {
            host: f.registration.host.clone(),
        }) else {
            panic!("runner not available")
        };
        host.ssh_rejections
    };
    assert_eq!(report().runtime.count, 0);
    for index in 1..=7 {
        let reply = f.call(&Request::Config {
            key: Some("profiling_enabled".into()),
            value: Some((index % 2).to_string()),
        });
        assert!(matches!(reply, Reply::Settings { .. }), "{reply:?}");
        assert_eq!(accepted() - base, index);
        let counts = report();
        assert_eq!(counts.runtime.count, index as u64, "{counts:?}");
        assert_eq!(counts.unassigned, counts.runtime);
        assert_eq!(counts.probe.count, 1);
    }
    let end = Instant::now() + Duration::from_secs(5);
    while report().pending > 0 {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(10));
    }
    let before = report();
    let db = rusqlite::Connection::open_with_flags(
        f.root.join("controller/shardpacer.sqlite3"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    for (origin, count) in [("runtime", &before.runtime), ("probe", &before.probe)] {
        let row:(u64,i64,i64)=db.query_row("SELECT count,first_utc_ms,last_utc_ms FROM ssh_rejections WHERE host='fixture' AND origin=? AND batch_id='' ",[origin],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap();
        assert_eq!(
            row,
            (
                count.count,
                count.first_utc_ms.unwrap(),
                count.last_utc_ms.unwrap()
            )
        );
        assert!(row.1 > 0 && row.1 <= row.2);
        eprintln!("AK-146 {origin} {row:?}");
    }

    drop(db);
    f.stop_controller();
    // Healthy after restart, so neither the new manual check nor a resources
    // poll should add a real refusal to the seven-plus-one fixture.
    let logs = std::fs::read_to_string(f.root.join("controller/service.log")).unwrap();
    assert_eq!(logs.matches("SSH runtime session rejected").count(), 1);
    assert_eq!(
        logs.matches("7 runtime session rejections in total")
            .count(),
        1
    );
    f.increase_session_limit();
    f.start_controller();
    assert_eq!(observed(&f).status, CapacityStatus::Ok);
    let output = Command::new(binary())
        .arg("--server")
        .arg(&f.socket)
        .args(["runner", "check", "fixture"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let Reply::Runner(host) = serde_json::from_slice::<Reply>(&output.stdout).unwrap() else {
        panic!("runner reply")
    };
    assert_eq!(host.ssh_rejections, before);
    let text = String::from_utf8_lossy(&output.stderr);
    for line in before.lines() {
        assert!(text.contains(&line), "{text}");
    }
    let mut reader = shardpacer::monitor::Reader::connect(&f.socket).unwrap();
    reader
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(6);
    loop {
        let view = reader.overview().unwrap();
        if let Some(host) = view.hosts.iter().find(|h| h.host == f.registration.host) {
            assert_eq!(host.ssh_rejections, before);
            break;
        }
        assert!(Instant::now() < deadline);
    }
}

#[test]
fn start_and_ack_finish_while_statistics_fail_for_two_batches() {
    let f = Fixture::ssh_fixture(1, binary(), 1, None);
    let db = rusqlite::Connection::open(f.root.join("controller/shardpacer.sqlite3")).unwrap();
    db.execute_batch("CREATE TRIGGER reject_statistics BEFORE INSERT ON ssh_rejections BEGIN SELECT RAISE(ABORT,'statistics unavailable'); END;").unwrap();
    f.add();
    assert_eq!(observed(&f).status, CapacityStatus::Warning);
    let mut batches = Vec::new();
    for attempt in ["first", "second"] {
        let (grant, job) = f.grant("def test_case(): pass", attempt, "slot-1");
        f.start_attempt(&grant, &job);
        f.until_released(&grant);
        f.verify_pass(&grant);
        batches.push(grant.key.batch_id);
    }
    let report = || {
        let Reply::Runner(host) = f.call(&Request::RunnerShow {
            host: f.registration.host.clone(),
        }) else {
            panic!("runner missing")
        };
        host.ssh_rejections
    };
    let counts = report();
    assert!(
        counts.write_delayed && counts.runtime.count >= 2,
        "{counts:?}"
    );
    assert_eq!(counts.runtime.count + 1, counts.pending);
    assert_eq!(
        db.query_row("SELECT count(*) FROM ssh_rejections", [], |r| r
            .get::<_, usize>(0))
            .unwrap(),
        0
    );
    let refused = f.call(&Request::Stop);
    assert!(
        matches!(refused,Reply::Error{ref message,..} if message.contains("SSH statistics pending")),
        "{refused:?}"
    );
    assert_eq!(report(), counts);
    db.execute_batch("DROP TRIGGER reject_statistics").unwrap();
    f.stop_controller();
    let log = std::fs::read_to_string(f.root.join("controller/service.log")).unwrap();
    assert_eq!(log.matches("SSH statistics write delayed").count(), 1);
    assert_eq!(log.matches("SSH statistics writes resumed").count(), 1);
    let mut sum = 0;
    for id in batches {
        let n:u64=db.query_row("SELECT count FROM ssh_rejections WHERE host='fixture' AND origin='runtime' AND batch_id=?",[id.as_str()],|r|r.get(0)).unwrap();
        assert!(n > 0);
        sum += n;
    }
    assert_eq!(sum + counts.unassigned.count, counts.runtime.count);
    assert_eq!(
        db.query_row(
            "SELECT count FROM ssh_rejections WHERE origin='probe'",
            [],
            |r| r.get::<_, u64>(0)
        )
        .unwrap(),
        1
    );
    eprintln!(
        "AK-147 both grants, durable ACKs and releases completed during statistics failure. Drained {} events on stop",
        counts.pending
    );
}
