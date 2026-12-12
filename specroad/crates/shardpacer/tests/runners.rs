mod runner_case;
use runner_case::Fixture;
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
    assert_eq!(log.matches("Accepted publickey").count(), 1, "{log}");
}
