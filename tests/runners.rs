mod common;
mod fixtures {
    pub(crate) mod handoff;
    pub(crate) mod ssh;
}
mod adapters {
    mod android;
    mod cargo;
    pub(crate) mod collection;
    mod ctest;
    mod flutter;
    mod go;
    mod group_workspace;
    mod node;
    mod script;
}
mod integration {
    mod install;
    mod monitor;
    mod phase_timing;
    mod public_cli;
    mod public_cli_measure;
    mod saved_profiles;
    mod timeline;
}
mod recovery {
    mod delivery;
    pub(crate) mod failfast;
    mod handoff;
    mod optional;
    mod retry;
    mod teardown;
}
mod runner {
    mod bundles;
    mod bytecode;
    mod cache;
    mod calibration;
    pub(crate) mod capacity;
    mod database;
    mod prefetch;
    mod preflight;
    mod profiles;
}
mod scheduler {
    mod copies;
    mod exchange;
    pub(crate) mod learning;
    mod learning_deadline;
    pub(crate) mod planning;
}
use adapters::collection;
use common::{Fixture, binary};
use recovery::failfast;
use scheduler::{learning, planning};
use shardpacer::protocol::{Reply, Request};
use shardpacer::runner::AgentReply;

#[test]
fn pinned_ssh_starts_isolated_disk_attempts_and_deduplicates_a_grant() {
    let f = Fixture::new(1);
    f.add();
    let reports = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = reports.local_addr().unwrap().port();
    let test = r#"from pathlib import Path
import os, socket, subprocess, sys
def test_case():
    socket.create_connection(("127.0.0.1", REPORT_PORT)).close()
    paths = [Path.cwd(), *(Path(os.environ[name]) for name in
             ('HOME', 'TMPDIR', 'XDG_CACHE_HOME', 'XDG_CONFIG_HOME', 'SHARDPACER_ARTIFACTS'))]
    for base in paths[1:]:
        assert base.stat().st_mode & 0o7777 == 0o700
    assert Path.home().parent.stat().st_mode & 0o7777 == 0o700
    for base in paths:
        private = base / 'private.bin'
        assert not private.exists()
        private.write_bytes(b'x' * 262144)
        subprocess.run([sys.executable, '-c', 'from pathlib import Path; import sys; assert Path(sys.argv[1]).stat().st_size == 262144', str(private)], check=True)
"#.replace("REPORT_PORT",&port.to_string());
    for attempt in ["first", "second"] {
        let (grant, job) = f.grant(&test, attempt, "slot-1");
        for _ in 0..2 {
            let reply = f.call(&Request::RunnerStart {
                grant: Box::new(grant.clone()),
                job: job.clone(),
            });
            assert!(
                matches!(
                    reply,
                    Reply::RunnerAttempt {
                        response: AgentReply::Attempt { .. }
                    }
                ),
                "{reply:?}"
            );
        }
        f.until_released(&grant);
        f.verify_pass(&grant);
        assert!(
            matches!(f.call(&Request::RunnerShow{host:grant.host_id.clone()}),Reply::Runner(s) if s.occupied==0 && s.free_slots==1)
        );
    }
    reports.set_nonblocking(true).unwrap();
    let mut processes = 0;
    while reports.accept().is_ok() {
        processes += 1;
    }
    assert_eq!(
        processes, 2,
        "each distinct attempt must execute exactly once"
    );
    let log = std::fs::read_to_string(f.root.join("sshd.log")).unwrap();
    // One persistent work connection and one separate capacity check.
    crate::runner::capacity::observed(&f);
    assert_eq!(
        std::fs::read_to_string(f.root.join("sshd.log"))
            .unwrap()
            .matches("Accepted publickey")
            .count(),
        2,
        "{log}"
    );
}

#[test]
fn hundred_writing_attempts_leave_only_confirmed_state() {
    let f = Fixture::new(1);
    f.add();
    let control = f.root.join("foreign-control");
    std::fs::write(&control, "unchanged").unwrap();
    let test=r#"from pathlib import Path
import os, subprocess, sys
def test_case():
    for path in [Path.cwd(), *(Path(os.environ[name]) for name in
                 ('HOME','TMPDIR','XDG_CACHE_HOME','XDG_CONFIG_HOME','SHARDPACER_ARTIFACTS'))]:
        p=path/'same-name'
        assert not p.exists()
        p.write_text(Path(__file__).read_text()[-6:])
    subprocess.run([sys.executable,'-c','from pathlib import Path; import sys; Path(sys.argv[1]).write_text("wrong")',CONTROL],check=False)
"#.replace("CONTROL",&format!("{:?}",control.to_str().unwrap()));
    for n in 0..100 {
        let (grant, job) = f.grant(&format!("{test}\n# {n:03}"), &format!("n{n}"), "slot-1");
        assert!(matches!(
            f.call(&Request::RunnerStart {
                grant: Box::new(grant.clone()),
                job
            }),
            Reply::RunnerAttempt { .. }
        ));
        f.until_released(&grant);
        f.verify_pass(&grant);
        assert!(std::fs::read_dir(f.root.join("runner")).unwrap().all(|p| {
            !p.unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with("attempt-")
        }));
    }
    assert_eq!(std::fs::read_to_string(&control).unwrap(), "unchanged");
}

#[test]
fn low_disk_is_reported_before_a_grant_and_other_hosts_stay_eligible() {
    let f = Fixture::new(1);
    f.add();
    let mut reg = f.registration.clone();
    reg.host = "other".to_string().try_into().unwrap();
    reg.state = Some(f.root.join("other"));
    reg.min_free_bytes = u64::MAX;
    assert!(matches!(
        f.call(&Request::RunnerAdd(reg.clone())),
        Reply::Runner(_)
    ));
    let (mut grant, job) = f.grant("def test_case(): pass", "disk", "slot");
    grant.host_id = reg.host.clone();
    let declined = f.call(&Request::RunnerStart {
        grant: Box::new(grant.clone()),
        job: job.clone(),
    });
    assert!(matches!(declined,Reply::Error{message,..} if message.contains("disk_reserve")));
    assert!(
        matches!(f.call(&Request::RunnerShow{host:reg.host}),Reply::Runner(s) if s.status=="disk_reserve" && s.occupied==0)
    );
    grant.host_id = f.registration.host.clone();
    assert!(matches!(
        f.call(&Request::RunnerStart {
            grant: Box::new(grant.clone()),
            job
        }),
        Reply::RunnerAttempt { .. }
    ));
    f.until_released(&grant);
    f.verify_pass(&grant);
}

#[test]
fn blocked_cleanup_and_late_ack_do_not_release_the_next_occupancy() {
    use std::os::unix::fs::PermissionsExt;
    use std::time::{Duration, Instant};
    let f = Fixture::new(1);
    f.add();
    let (first, job) = f.grant("def test_case(): pass", "first", "slot");
    assert!(matches!(
        f.call(&Request::RunnerStart {
            grant: Box::new(first.clone()),
            job
        }),
        Reply::RunnerAttempt { .. }
    ));
    let runner = f.root.join("runner");
    let db = rusqlite::Connection::open(runner.join("runner.sqlite3")).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let phase: String = db
            .query_row("SELECT phase FROM jobs WHERE attempt='first'", [], |r| {
                r.get(0)
            })
            .unwrap();
        if phase == "finished" {
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
    std::fs::set_permissions(&runner, std::fs::Permissions::from_mode(0o500)).unwrap();
    let failed = f.call(&Request::RunnerReconcile {
        attempt_id: first.key.attempt_id.clone(),
    });
    std::fs::set_permissions(&runner, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert!(
        matches!(&failed,Reply::Error{message,..} if message.contains("cleanup_failed")),
        "{failed:?}"
    );
    assert!(
        matches!(f.call(&Request::RunnerShow{host:first.host_id.clone()}),Reply::Runner(s) if s.occupied==1 && s.free_slots==0 && s.reason.is_some())
    );
    f.until_released(&first);
    let (second, job) = f.grant("def test_case(): pass", "second", "slot");
    assert!(matches!(
        f.call(&Request::RunnerStart {
            grant: Box::new(second.clone()),
            job
        }),
        Reply::RunnerAttempt { .. }
    ));
    f.until_released(&first);
    assert!(
        matches!(f.call(&Request::RunnerShow{host:second.host_id.clone()}),Reply::Runner(s) if s.occupied==1 && s.free_slots==0)
    );
    let drained = f.call(&Request::RunnerRemove {
        host: second.host_id.clone(),
    });
    assert!(matches!(drained,Reply::Runner(s) if s.status=="draining" && s.occupied==1));
    f.until_released(&second);
    f.verify_pass(&second);
    assert!(
        matches!(f.call(&Request::RunnerShow{host:second.host_id}),Reply::Runner(s) if s.status=="removed" && s.occupied==0)
    );
}

#[test]
fn two_concurrent_namespaces_keep_each_others_files_and_children_isolated() {
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };
    let f = Fixture::new(2);
    f.add();
    let control = f.root.join("control");
    std::fs::write(&control, "unchanged").unwrap();
    let gate = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = gate.local_addr().unwrap().port();
    let script=r#"from pathlib import Path
import os, socket, subprocess, sys
def test_case():
    paths = [Path.cwd(), *(Path(os.environ[k]) for k in ('HOME','TMPDIR','XDG_CACHE_HOME','SHARDPACER_ARTIFACTS','XDG_CONFIG_HOME'))]
    for base in paths:
        f=base/'private'
        assert not f.exists()
        subprocess.run([sys.executable,'-c','import sys; from pathlib import Path; Path(sys.argv[1]).write_text(sys.argv[2])',str(f),'TAG'],check=True)
    with socket.create_connection(('127.0.0.1',PORT),timeout=15) as check:
        check.sendall(b'TAG')
        assert check.recv(1)==b'+'
    assert all((p/'private').read_text()=='TAG' for p in paths)
"#.replace("PORT",&port.to_string());
    let (a, ja) = f.grant(&script.replace("TAG", "A"), "a", "one");
    f.start_attempt(&a, &ja);
    let (mut ma, _) = gate.accept().unwrap();
    let mut tag = [0; 1];
    ma.read_exact(&mut tag).unwrap();
    assert_eq!(&tag, b"A");
    let (mut b, jb) = f.grant(&script.replace("TAG", "B"), "b", "two");
    f.prioritize(&mut b, 10);
    f.start_attempt(&b, &jb);
    let (mut mb, _) = gate.accept().unwrap();
    mb.read_exact(&mut tag).unwrap();
    assert_eq!(&tag, b"B");
    let limited = f.call(&Request::RunnerSlots {
        host: a.host_id.clone(),
        slots: 1,
    });
    assert!(matches!(limited,Reply::Runner(s) if s.occupied==2 && s.free_slots==0));
    ma.write_all(b"+").unwrap();
    f.until_released(&a);
    f.verify_pass(&a);
    assert!(
        matches!(f.call(&Request::RunnerShow{host:b.host_id.clone()}),Reply::Runner(s) if s.occupied==1 && s.free_slots==0)
    );
    assert_eq!(std::fs::read_to_string(&control).unwrap(), "unchanged");
    mb.write_all(b"+").unwrap();
    f.until_released(&b);
    f.verify_pass(&b);
}

#[test]
fn changed_host_key_blocks_transfers_and_pinned_key_restores_reuse() {
    let mut f = Fixture::new(1);
    f.add();
    crate::runner::capacity::observed(&f);
    let (a, ja) = f.grant("def test_case(): pass", "pin-a", "slot");
    f.start_attempt(&a, &ja);
    f.until_released(&a);
    f.stop_controller();
    f.replace_host_key(false);
    f.start_controller();
    let (b, jb) = f.grant("def test_case(): pass", "pin-b", "slot");
    let refused = f.call(&Request::RunnerStart {
        grant: Box::new(b.clone()),
        job: jb.clone(),
    });
    assert!(matches!(refused, Reply::Error { .. }), "{refused:?}");
    let count = || {
        std::fs::read_to_string(f.root.join("sshd.log"))
            .unwrap()
            .matches("Accepted publickey")
            .count()
    };
    assert_eq!(count(), 2);
    let remote = rusqlite::Connection::open(f.root.join("runner/runner.sqlite3")).unwrap();
    assert_eq!(
        remote
            .query_row("SELECT count(*) FROM jobs", [], |row| row
                .get::<_, usize>(0))
            .unwrap(),
        1
    );
    f.stop_controller();
    f.replace_host_key(true);
    f.start_controller();
    crate::runner::capacity::observed(&f);
    f.start_attempt(&b, &jb);
    f.until_released(&b);
    let (c, jc) = f.grant("def test_case(): pass", "pin-c", "slot");
    f.start_attempt(&c, &jc);
    f.until_released(&c);
    f.verify_pass(&c);
    assert_eq!(
        std::fs::read_to_string(f.root.join("sshd.log"))
            .unwrap()
            .matches("Accepted publickey")
            .count(),
        4
    );
}

#[test]
fn slow_authentication_on_one_host_does_not_hold_a_healthy_hosts_slot() {
    use std::{fs, net::TcpListener};
    let f = Fixture::new(1);
    f.add();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let mut slow = f.registration.clone();
    slow.host = "delayed".to_string().try_into().unwrap();
    slow.ssh = format!("ssh://127.0.0.1:{port}");
    slow.known_hosts = f.root.join("delayed.pub");
    fs::write(
        &slow.known_hosts,
        format!(
            "[127.0.0.1]:{port} {}",
            fs::read_to_string(f.root.join("hostkey.pub")).unwrap()
        ),
    )
    .unwrap();
    std::thread::scope(|s| {
        let request = s.spawn(|| f.call(&Request::RunnerAdd(slow)));
        let (handshake, _) = listener.accept().unwrap();
        let (g, j) = f.grant("def test_case(): pass", "healthy", "slot");
        f.start_attempt(&g, &j);
        f.until_released(&g);
        f.verify_pass(&g);
        assert!(!request.is_finished());
        drop(handshake);
        assert!(matches!(request.join().unwrap(), Reply::Error { .. }));
    });
}

#[test]
fn restarted_controller_uses_the_same_release_for_success_failure_and_abort() {
    use shardpacer::domain::{Outcome, Runtime};
    use std::{io::Read, net::TcpListener, time::Duration};
    let f = Fixture::new(1);
    f.add();
    let (a, ja) = f.grant("def test_case(): assert False", "fail", "slot");
    f.start_attempt(&a, &ja);
    f.stop_controller();
    f.start_controller();
    f.until_released(&a);
    let Reply::Attempt { record } = f.call(&Request::AttemptShow {
        attempt_id: a.key.attempt_id.clone(),
    }) else {
        panic!("missing failure")
    };
    assert_eq!(record.result.unwrap().outcome, Outcome::Failed);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let script = format!(
        r#"import subprocess,sys
def test_case():
    subprocess.run([sys.executable,'-c','import socket; s=socket.create_connection(("127.0.0.1",{port})); s.sendall(b"x"); s.recv(1)'],check=True)
"#
    );
    let (b, jb) = f.grant(&script, "abort", "slot");
    f.start_attempt(&b, &jb);
    let (mut child, _) = listener.accept().unwrap();
    child
        .set_read_timeout(Some(Duration::from_secs(8)))
        .unwrap();
    let mut bytes = [0];
    child.read_exact(&mut bytes).unwrap();
    assert_eq!(&bytes, b"x");
    f.stop_controller();
    f.start_controller();
    let before = f.call(&Request::RunnerShow {
        host: b.host_id.clone(),
    });
    assert!(matches!(before,Reply::Runner(s) if s.occupied==1 && s.free_slots==0));
    let abort = f.call(&Request::RunnerAbort {
        attempt_id: b.key.attempt_id.clone(),
        reason: "stop requested".into(),
    });
    assert!(matches!(abort, Reply::RunnerAttempt { .. }), "{abort:?}");
    assert_eq!(
        child.read(&mut bytes).unwrap(),
        0,
        "the child process must exit with its namespace"
    );
    f.until_released(&b);
    let Reply::Attempt { record } = f.call(&Request::AttemptShow {
        attempt_id: b.key.attempt_id.clone(),
    }) else {
        panic!("missing aborted outcome")
    };
    let result = record.result.unwrap();
    assert_eq!(result.outcome, Outcome::Aborted);
    assert_eq!(result.reason.as_deref(), Some("stop requested"));
    assert!(matches!(result.runtime, Runtime::Incomplete { .. }));
    assert!(record.ack.is_some());
    let (mut c, jc) = f.grant("def test_case(): pass", "success", "slot");
    f.prioritize(&mut c, 10);
    f.start_attempt(&c, &jc);
    f.until_released(&b);
    assert!(
        matches!(f.call(&Request::RunnerShow{host:c.host_id.clone()}),Reply::Runner(s) if s.occupied==1)
    );
    f.until_released(&c);
    f.verify_pass(&c);
}

fn test_window(f: &Fixture, batch: &str, selector: Option<&str>) -> shardpacer::monitor::Status {
    use shardpacer::monitor::{Column, Reader, TestQuery};
    let mut r = Reader::connect(&f.socket).unwrap();
    r.set_read_timeout(Some(std::time::Duration::from_secs(8)))
        .unwrap();
    let mut query = TestQuery {
        batch: batch.to_owned().try_into().unwrap(),
        column: Column::Total,
        ascending: false,
        filters: Default::default(),
        offset: 0,
        limit: 64,
        anchor: None,
        inspect: false,
    };
    let mut view = r.tests(&query).unwrap();
    if let Some(name) = selector {
        let page = view.tests.as_ref().unwrap();
        let row = page
            .rows
            .iter()
            .find(|r| r.selector == name)
            .expect("requested test");
        query.anchor = Some(row.id.clone());
        query.inspect = true;
        view = r.tests(&query).unwrap();
    }
    view
}
