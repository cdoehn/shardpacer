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
    let second = observed(&f);
    assert!(second.measured_unix_ms > first.measured_unix_ms);
    assert_eq!(second.observed, 10);
    let Reply::Runner(h) = f.call(&Request::RunnerShow {
        host: f.registration.host.clone(),
    }) else {
        panic!()
    };
    assert_eq!(h.status, "ready");
    assert_eq!((h.slots, h.free_slots), (16, 16));
}
