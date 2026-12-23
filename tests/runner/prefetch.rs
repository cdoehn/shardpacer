use crate::{
    Fixture, binary,
    collection::{checked, command, database},
};
use shardpacer::{
    domain::{Artifact, digest},
    protocol::{self, Reply, Request},
    runner::{
        AgentReply, Operation,
        prefetch::{Binding, Offer, Policy},
    },
};
use std::io::{BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};
use std::{fs, net::TcpListener};

struct Channel(Child, ChildStdin, BufReader<ChildStdout>);
impl Channel {
    fn open(root: &Path) -> Self {
        let mut child = Command::new(binary())
            .arg("runner-agent")
            .arg("--state")
            .arg(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let input = child.stdin.take().unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        Self(child, input, output)
    }
    fn send(&mut self, op: &Operation) {
        protocol::write(&mut self.1, op).unwrap();
    }
    fn reply(&mut self) -> AgentReply {
        protocol::read(&mut self.2).unwrap().unwrap()
    }
    fn call(&mut self, op: &Operation) -> AgentReply {
        self.send(op);
        self.reply()
    }
}
impl Drop for Channel {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn policy(revision: u64, budget: u64, enabled: bool) -> Policy {
    Policy {
        revision,
        budget,
        enabled,
    }
}
fn limits(agent: &mut Channel, p: Policy) {
    assert!(matches!(
        agent.call(&Operation::PrefetchPolicy { policy: p }),
        AgentReply::PrefetchPolicySet
    ));
}
fn reservation(agent: &mut Channel) -> Option<shardpacer::runner::prefetch::Reservation> {
    let AgentReply::PrefetchStatus { reservation } = agent.call(&Operation::PrefetchState) else {
        panic!("missing prefetch status")
    };
    reservation
}
#[test]
fn live_budget_interrupts_stalled_payload_and_disable_drops_only_unclaimed_buffers() {
    let root = tempfile::tempdir_in(std::env::var_os("HOME").unwrap()).unwrap();
    let mut admin = Channel::open(root.path());
    let mut sender = Channel::open(root.path());
    let selection = br#"["opaque|selection"]"#;
    let binding = Binding {
        host: "h".to_owned().try_into().unwrap(),
        batch: "b".to_owned().try_into().unwrap(),
        block: "p".to_owned().try_into().unwrap(),
        snapshot: digest(b"s").try_into().unwrap(),
        plan_generation: 2,
        focus_generation: 1,
        adapter: "example".into(),
        repository: "source".into(),
        environment: "profile".into(),
        selection_sha256: digest(selection),
    };
    let bytes = vec![42u8; 24 * 1024 * 1024];
    let object = Artifact {
        sha256: digest(&bytes),
        length: bytes.len() as u64,
    };
    let mut offer = Offer {
        token: "first".into(),
        binding: binding.clone(),
        policy: policy(1, 32 * 1024 * 1024, true),
        selection_bytes: selection.len() as u64,
        objects: vec![object.clone()],
    };
    let start = |ch: &mut Channel, o: &Offer| {
        ch.call(&Operation::Prefetch {
            profile_owner: None,
            offer: Box::new(o.clone()),
        })
    };
    assert!(matches!(
        start(&mut sender, &offer),
        AgentReply::PrefetchData
    ));
    sender.1.write_all(selection).unwrap();
    sender.1.write_all(&bytes[..4096]).unwrap();
    sender.1.flush().unwrap();
    let pending = reservation(&mut admin).unwrap();
    let mut observer = Channel::open(root.path());
    let observe = |channel: &mut Channel| match channel.call(&Operation::Resources) {
        AgentReply::Resources(v) => v,
        reply => panic!("resource view {reply:?}"),
    };
    let initial = observe(&mut observer);
    assert_eq!(initial.prefetch.as_ref(), Some(&pending));
    assert_eq!(
        (
            initial.code_cache.bytes,
            initial.bytecode.bytes,
            initial.workspace_bytes
        ),
        (0, 0, 0)
    );
    assert!(!pending.buffered);
    assert_eq!(pending.bytes, offer.selection_bytes + object.length);
    let mut other = Channel::open(root.path());
    assert!(matches!(
        start(&mut other, &offer),
        AgentReply::PrefetchSkipped
    ));
    limits(&mut admin, policy(2, 8 * 1024 * 1024, true));
    assert!(reservation(&mut admin).is_none());
    assert!(observe(&mut observer).prefetch.is_none());
    assert!(!root.path().join("code-cache").exists());
    drop(sender);
    let mut small = Channel::open(root.path());
    offer.objects.clear();
    offer.token = "second".into();
    offer.policy = policy(2, 8 * 1024 * 1024, true);
    assert!(matches!(
        start(&mut small, &offer),
        AgentReply::PrefetchData
    ));
    small.1.write_all(selection).unwrap();
    small.1.flush().unwrap();
    assert!(matches!(small.reply(), AgentReply::Buffered { .. }));
    limits(&mut admin, policy(3, selection.len() as u64, true));
    assert!(reservation(&mut admin).unwrap().buffered);
    limits(&mut admin, policy(4, 8 * 1024 * 1024, false));
    assert!(reservation(&mut admin).is_none());
    assert!(!root.path().join("code-cache").exists());
}

#[test]
fn config_cancels_the_next_ssh_delivery_while_the_running_test_finishes() {
    for mode in ["lower", "disable", "fits", "focus", "plan"] {
        let f = Fixture::new(1);
        f.add();
        let trace = |enabled: &str| {
            assert!(matches!(
                f.call(&Request::Config {
                    key: Some("profiling_enabled".into()),
                    value: Some(enabled.into())
                }),
                Reply::Settings { .. }
            ))
        };
        trace("1");
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let repo = f.root.join("application");
        fs::create_dir(&repo).unwrap();
        fs::write(
            repo.join("test_ram.py"),
            format!(
                r#"import socket
def barrier(marker):
    with socket.create_connection(('127.0.0.1',{}),timeout=30) as c:
        c.sendall(marker)
        assert c.recv(1)==b'G'
def test_running(): barrier(b'S')
def test_followup(): barrier(b'F')
"#,
                server.local_addr().unwrap().port()
            ),
        )
        .unwrap();
        let python =
            std::env::var("SHARDPACER_TEST_PYTEST").unwrap_or_else(|_| "/usr/bin/python3".into());
        let id = checked(
            command(&f, &repo, &python, &["batch", "submit"])
                .arg("--all")
                .output()
                .unwrap(),
        )
        .trim()
        .to_owned();
        server.set_nonblocking(true).unwrap();
        let deadline = Instant::now() + Duration::from_secs(25);
        let mut live = loop {
            if let Ok((c, _)) = server.accept() {
                break c;
            }
            assert!(Instant::now() < deadline, "no running test");
            std::thread::sleep(Duration::from_millis(10));
        };
        let mut byte = [0];
        live.read_exact(&mut byte).unwrap();
        assert_eq!(&byte, b"S");
        let mut admin = Channel::open(f.registration.state.as_ref().unwrap());
        loop {
            if reservation(&mut admin).is_some_and(|r| r.buffered && r.binding.batch.as_str() == id)
            {
                break;
            }
            assert!(Instant::now() < deadline, "next block was not prefetched");
            std::thread::sleep(Duration::from_millis(15));
        }
        let buffered = reservation(&mut admin).unwrap();
        if mode == "focus" {
            trace("0");
            trace("1");
        }
        let bytes = buffered.bytes.to_string();
        let mut competing = None;
        if mode == "focus" {
            let (mut other, _) = f.grant("def test_case(): pass", "other", "spare");
            f.prioritize(&mut other, 100);
            competing = Some(other);
        } else {
            let (key, value) = match mode {
                "disable" => ("prefetch_enabled", "0"),
                "lower" => ("prefetch_host_ram_budget", "1"),
                "plan" => ("test_block_max_tests", "1"),
                _ => ("prefetch_host_ram_budget", bytes.as_str()),
            };
            assert!(matches!(
                f.call(&Request::Config {
                    key: Some(key.into()),
                    value: Some(value.into())
                }),
                Reply::Settings { .. }
            ));
        }
        if matches!(mode, "focus" | "plan") {
            while reservation(&mut admin).is_some_and(|r| r.token == buffered.token) {
                assert!(
                    Instant::now() < deadline,
                    "stale {mode} still occupies the host"
                );
                std::thread::sleep(Duration::from_millis(10));
            }
        } else {
            assert_eq!(reservation(&mut admin).is_some(), mode == "fits");
        }
        if let Some(mut other) = competing {
            f.prioritize(&mut other, -1);
        }
        if mode == "focus" {
            let returned = database(&f)
                .query_row("SELECT generation FROM queue_focus", [], |row| {
                    row.get::<_, u64>(0)
                })
                .unwrap();
            assert!(returned > buffered.binding.focus_generation);
            let stale = admin.call(&Operation::ClaimPrefetch {
                binding: buffered.binding.clone(),
                token: buffered.token.clone(),
                reserve: 0,
            });
            // The original payload stream was discarded. Replaying its claim on
            // a new stream cannot hand off that buffer or create an execution.
            assert!(
                matches!(stale, AgentReply::Failure {ref message} if message.contains("requires a stream")),
                "{stale:?}"
            );
            let runner = rusqlite::Connection::open(
                f.registration
                    .state
                    .as_ref()
                    .unwrap()
                    .join("runner.sqlite3"),
            )
            .unwrap();
            assert_eq!(
                runner
                    .query_row(
                        "SELECT count(*) FROM claimed_blocks WHERE token=?",
                        [&buffered.token],
                        |r| r.get::<_, usize>(0)
                    )
                    .unwrap(),
                0
            );
            assert_eq!(database(&f).query_row("SELECT count(*) FROM attempts WHERE batch_id=? AND json_extract(start,'$.selector') LIKE '%test_followup'",[&id],|row|row.get::<_,usize>(0)).unwrap(),0);
        }
        let db = database(&f);
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM runner_bookings WHERE active",
                [],
                |r| r.get::<_, usize>(0)
            )
            .unwrap(),
            1
        );
        live.write_all(b"G").unwrap();
        // Inspect the binding while its owner is alive. The runner retires it
        // after ACK, which can happen before the client returns from batch wait.
        let cutoff = Instant::now() + Duration::from_secs(25);
        let mut next = loop {
            if let Ok((c, _)) = server.accept() {
                break c;
            }
            assert!(
                Instant::now() < cutoff,
                "follow-up did not start for {mode}"
            );
            std::thread::sleep(Duration::from_millis(10));
        };
        next.set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        next.read_exact(&mut byte).unwrap();
        assert_eq!(&byte, b"F");
        let runner = rusqlite::Connection::open(
            f.registration
                .state
                .as_ref()
                .unwrap()
                .join("runner.sqlite3"),
        )
        .unwrap();
        let used: usize = runner
            .query_row(
                "SELECT count(*) FROM claimed_blocks WHERE token=? AND occupancy IS NOT NULL",
                [&buffered.token],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(used, usize::from(mode == "fits"), "claim during {mode}");
        next.write_all(b"G").unwrap();
        checked(
            Command::new(binary())
                .arg("--server")
                .arg(&f.socket)
                .args(["batch", "wait", &id])
                .output()
                .unwrap(),
        );
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM winners WHERE batch_id=?",
                [&id],
                |r| r.get::<_, usize>(0)
            )
            .unwrap(),
            2
        );
        if matches!(mode, "lower" | "disable" | "focus" | "plan") {
            let count = |phase: &str| {
                db.query_row(
                    "SELECT count(*) FROM profile_events WHERE correlation=? AND phase=?",
                    rusqlite::params![buffered.token, phase],
                    |r| r.get::<_, usize>(0),
                )
                .unwrap()
            };
            let cutoff = Instant::now() + Duration::from_secs(10);
            while count("prefetch_discarded") == 0 {
                assert!(
                    Instant::now() < cutoff,
                    "missing remote discard receipt for {mode}"
                );
                std::thread::sleep(Duration::from_millis(10));
            }
            assert_eq!(count("prefetch_handoff"), 0);
            let released:(u64,u64)=db.query_row("SELECT payload_bytes,buffer_bytes FROM profile_events WHERE correlation=? AND phase='prefetch_discarded'",[&buffered.token],|r|Ok((r.get(0)?,r.get(1)?))).unwrap();
            assert_eq!(released, (buffered.bytes, 0));
            if mode == "focus" {
                assert_eq!(count("prefetch_resident"), 2);
                let mut selected=db.prepare("SELECT run,partial_start,partial_end,buffer_bytes FROM profile_events WHERE correlation=? AND phase='prefetch_resident' ORDER BY run").unwrap();
                let rows = selected
                    .query_map([&buffered.token], |r| {
                        Ok((
                            r.get::<_, u64>(0)?,
                            r.get::<_, bool>(1)?,
                            r.get::<_, bool>(2)?,
                            r.get::<_, u64>(3)?,
                        ))
                    })
                    .unwrap()
                    .collect::<rusqlite::Result<Vec<_>>>()
                    .unwrap();
                assert_eq!(
                    rows,
                    [
                        (1, false, true, buffered.bytes),
                        (2, true, false, buffered.bytes)
                    ]
                );
            }
        }
        let cutoff = Instant::now() + Duration::from_secs(10);
        while runner
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM claimed_blocks WHERE token=?)",
                [&buffered.token],
                |r| r.get::<_, bool>(0),
            )
            .unwrap()
        {
            assert!(
                Instant::now() < cutoff,
                "claim still present after ACK for {mode}"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

#[test]
fn cold_source_bytes_stay_in_ram_until_the_matching_delivery_is_claimed() {
    let fixture = Fixture::new(1);
    let dir = tempfile::tempdir_in(&fixture.root).unwrap();
    let repo = dir.path().join("repo");
    fs::create_dir(&repo).unwrap();
    let data = b"new source on a second host";
    fs::write(repo.join("data"), data).unwrap();
    let snap =
        shardpacer::snapshot::capture(&dir.path().join("snapshots"), &repo, "WORKTREE").unwrap();
    let state = dir.path().join("runner");
    fs::create_dir(&state).unwrap();
    let mut transfer = Channel::open(&state);
    // Keep an independent reader ready before the handoff. The sender is
    // entitled to close its SSH channel as soon as the confirmation arrives.
    let mut reader = Channel::open(&state);
    let owner = "0123456789abcdef0123456789abcdef".to_owned();
    assert!(matches!(
        reader.call(&Operation::ProfilePolicy {
            policy: shardpacer::runner::TracePolicy {
                controller: owner.clone(),
                epoch: 1
            }
        }),
        AgentReply::ProfilePolicySet
    ));
    assert!(matches!(
        transfer.call(&Operation::PrefetchInventory {
            manifest_at_handoff: true,
            snapshot: snap.id.clone()
        }),
        AgentReply::SendManifest
    ));
    protocol::write(&mut transfer.1, &snap).unwrap();
    assert!(matches!(transfer.reply(),AgentReply::PrefetchMissing{members} if members==[0]));
    let selection = br#"["opaque|selection"]"#;
    let key = Binding {
        host: "h".to_owned().try_into().unwrap(),
        batch: "b".to_owned().try_into().unwrap(),
        block: "p".to_owned().try_into().unwrap(),
        snapshot: snap.id.clone(),
        plan_generation: 2,
        focus_generation: 1,
        adapter: "example".into(),
        repository: snap.manifest.source.clone(),
        environment: "profile".into(),
        selection_sha256: digest(selection),
    };
    let object = Artifact {
        sha256: digest(data),
        length: data.len() as u64,
    };
    let offer = Offer {
        token: "cold".into(),
        binding: key.clone(),
        policy: policy(1, 1024, true),
        selection_bytes: selection.len() as u64,
        objects: vec![object.clone()],
    };
    assert!(matches!(
        transfer.call(&Operation::Prefetch {
            profile_owner: Some(owner.clone()),
            offer: Box::new(offer)
        }),
        AgentReply::PrefetchData
    ));
    transfer.1.write_all(selection).unwrap();
    transfer.1.write_all(data).unwrap();
    transfer.1.flush().unwrap();
    assert!(matches!(transfer.reply(), AgentReply::Buffered { .. }));
    let file = state.join("code-cache/objects").join(&object.sha256);
    assert!(!file.exists());
    transfer.send(&Operation::ClaimPrefetch {
        binding: key,
        token: "cold".into(),
        reserve: 0,
    });
    assert!(matches!(transfer.reply(), AgentReply::SendManifest));
    protocol::write(&mut transfer.1, &snap).unwrap();
    let response = transfer.reply();
    assert!(
        matches!(response, AgentReply::PrefetchClaimed { .. }),
        "{response:?}"
    );
    drop(transfer);
    let receipt = Operation::PrefetchReceipt {
        controller: owner,
        token: "cold".into(),
    };
    for _ in 0..2 {
        let AgentReply::PrefetchReceipt { samples } = reader.call(&receipt) else {
            panic!("missing prefetch receipt after acknowledged handoff");
        };
        let phases: Vec<_> = samples
            .iter()
            .map(|s| s.part.interval.phase.as_str())
            .collect();
        assert_eq!(
            phases,
            ["prefetch_receive", "prefetch_resident", "prefetch_handoff"]
        );
        assert_eq!(
            samples[2].payload_bytes,
            Some((selection.len() + data.len()) as u64)
        );
        assert_eq!(samples[2].buffer_bytes, Some(0));
    }
    assert_eq!(fs::read(file).unwrap(), data);
}

#[test]
fn a_slow_runner_does_not_delay_other_discards_or_allow_reenable_to_overtake() {
    use crate::collection::await_value;
    use std::os::unix::net::UnixStream;
    let f = Fixture::new(1);
    f.add();
    let first = f.registration.state.as_ref().unwrap();
    let second = f.root.join("second-runner");
    let mut reg = f.registration.clone();
    reg.host = "zweiter".to_owned().try_into().unwrap();
    reg.state = Some(second.clone());
    assert!(matches!(f.call(&Request::RunnerAdd(reg)),Reply::Runner(s) if s.status=="ready"));
    let names = br#"["next"]"#;
    let mut channels = Vec::new();
    for (host, root) in [("fixture", first), ("zweiter", &second)] {
        let mut ch = Channel::open(root);
        let offer = Offer {
            token: host.into(),
            binding: Binding {
                host: host.to_owned().try_into().unwrap(),
                batch: "batch".to_owned().try_into().unwrap(),
                block: "next".to_owned().try_into().unwrap(),
                snapshot: digest(b"source").try_into().unwrap(),
                plan_generation: 1,
                focus_generation: 1,
                adapter: "pytest/v1".into(),
                repository: "source".into(),
                environment: "env".into(),
                selection_sha256: digest(names),
            },
            policy: policy(1, 32 * 1024 * 1024, true),
            selection_bytes: names.len() as u64,
            objects: vec![],
        };
        assert!(matches!(
            ch.call(&Operation::Prefetch {
                profile_owner: None,
                offer: Box::new(offer)
            }),
            AgentReply::PrefetchData
        ));
        ch.1.write_all(names).unwrap();
        ch.1.flush().unwrap();
        assert!(matches!(ch.reply(), AgentReply::Buffered { .. }));
        channels.push(ch);
    }
    let mut fast = Channel::open(&second);
    let config = |value: &str| Request::Config {
        key: Some("prefetch_enabled".into()),
        value: Some(value.into()),
    };
    std::thread::scope(|scope| {
        let hold = fs::File::open(first.join("prefetch-control/admit")).unwrap();
        hold.lock().unwrap();
        let off = scope.spawn(|| f.call(&config("0")));
        await_value(&f, "SELECT prefetch FROM block_policy WHERE id=1", 0);
        let until = Instant::now() + Duration::from_secs(8);
        while reservation(&mut fast).is_some() {
            assert!(
                Instant::now() < until,
                "the second runner waited for the first"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        let mut on = UnixStream::connect(&f.socket).unwrap();
        protocol::write(&mut on, &config("1")).unwrap();
        on.set_read_timeout(Some(Duration::from_millis(200)))
            .unwrap();
        let mut on = BufReader::new(on);
        assert!(
            matches!(protocol::read::<Reply>(&mut on),Err(shardpacer::Error::Io(e)) if matches!(e.kind(),std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut))
        );
        let current: bool = database(&f)
            .query_row("SELECT prefetch FROM block_policy WHERE id=1", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert!(!current, "re-enable overtook a pending disable");
        drop(hold);
        assert!(matches!(off.join().unwrap(), Reply::Settings { .. }));
        on.get_ref()
            .set_read_timeout(Some(Duration::from_secs(8)))
            .unwrap();
        assert!(matches!(
            protocol::read::<Reply>(&mut on).unwrap(),
            Some(Reply::Settings { .. })
        ));
    });
    assert!(reservation(&mut Channel::open(first)).is_none());
    assert!(reservation(&mut fast).is_none());
    await_value(&f, "SELECT prefetch FROM block_policy WHERE id=1", 1);
}

#[test]
fn a_completed_buffer_rejects_each_crossed_identity_without_creating_a_job() {
    let root = tempfile::tempdir().unwrap();
    let mut admin = Channel::open(root.path());
    let selection = br#"["opaque"]"#;
    let original = Binding {
        batch: "batch-a".to_owned().try_into().unwrap(),
        host: "host-a".to_owned().try_into().unwrap(),
        block: "block-a".to_owned().try_into().unwrap(),
        snapshot: digest(b"source").try_into().unwrap(),
        adapter: "example/v1".into(),
        repository: "repo".into(),
        environment: "env-a".into(),
        focus_generation: 3,
        plan_generation: 5,
        selection_sha256: digest(selection),
    };
    for component in [
        "batch",
        "host",
        "block",
        "snapshot",
        "adapter",
        "repository",
        "environment",
        "focus",
        "plan",
        "selection",
        "token",
    ] {
        let mut ch = Channel::open(root.path());
        let offer = Offer {
            binding: original.clone(),
            token: component.into(),
            policy: policy(1, 1024, true),
            selection_bytes: selection.len() as u64,
            objects: vec![],
        };
        assert!(matches!(
            ch.call(&Operation::Prefetch {
                profile_owner: None,
                offer: Box::new(offer)
            }),
            AgentReply::PrefetchData
        ));
        ch.1.write_all(selection).unwrap();
        ch.1.flush().unwrap();
        assert!(matches!(ch.reply(), AgentReply::Buffered { .. }));
        let mut claim = original.clone();
        let mut token = component.to_owned();
        match component {
            "batch" => claim.batch = "batch-b".to_owned().try_into().unwrap(),
            "host" => claim.host = "host-b".to_owned().try_into().unwrap(),
            "block" => claim.block = "block-b".to_owned().try_into().unwrap(),
            "snapshot" => claim.snapshot = digest(b"other source").try_into().unwrap(),
            "adapter" => claim.adapter = "other/v1".into(),
            "repository" => claim.repository = "other source".into(),
            "environment" => claim.environment = "env-b".into(),
            "focus" => claim.focus_generation += 1,
            "plan" => claim.plan_generation += 1,
            "selection" => claim.selection_sha256 = digest(b"other selection"),
            "token" => token.push('2'),
            _ => unreachable!(),
        }
        assert!(
            matches!(
                ch.call(&Operation::ClaimPrefetch {
                    binding: claim,
                    token,
                    reserve: 0
                }),
                AgentReply::PrefetchSkipped
            ),
            "{component}"
        );
        drop(ch);
        assert!(reservation(&mut admin).is_none(), "{component}");
    }
    let db = rusqlite::Connection::open(root.path().join("runner.sqlite3")).unwrap();
    let count: i64 = db
        .query_row(
            "SELECT (SELECT count(*) FROM jobs)+(SELECT count(*) FROM claimed_blocks)",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 0);
}

#[test]
fn an_interrupted_prefetch_reports_only_bytes_read_and_keeps_off_time_out_of_the_trace() {
    let root = tempfile::tempdir().unwrap();
    let mut admin = Channel::open(root.path());
    let owner = "0123456789abcdef0123456789abcdef".to_owned();
    let switch = |ch: &mut Channel, epoch| {
        assert!(matches!(
            ch.call(&Operation::ProfilePolicy {
                policy: shardpacer::runner::TracePolicy {
                    controller: owner.clone(),
                    epoch
                }
            }),
            AgentReply::ProfilePolicySet
        ))
    };
    switch(&mut admin, 1);
    let mut child = Command::new(binary())
        .arg("runner-agent")
        .arg("--state")
        .arg(root.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut wire = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let selection = br#"["test_file.py::test_task"]"#;
    let data = [42u8; 256];
    let offer = Offer {
        binding: Binding {
            batch: "batch".to_owned().try_into().unwrap(),
            host: "host".to_owned().try_into().unwrap(),
            block: "block".to_owned().try_into().unwrap(),
            snapshot: digest(b"snap").try_into().unwrap(),
            adapter: "pytest/v1".into(),
            repository: "source".into(),
            environment: "environment".into(),
            focus_generation: 1,
            plan_generation: 1,
            selection_sha256: digest(selection),
        },
        token: "interrupted".into(),
        policy: policy(1, 4096, true),
        selection_bytes: selection.len() as u64,
        objects: vec![Artifact {
            sha256: digest(&data),
            length: data.len() as u64,
        }],
    };
    protocol::write(
        &mut wire,
        &Operation::Prefetch {
            profile_owner: Some(owner.clone()),
            offer: Box::new(offer),
        },
    )
    .unwrap();
    assert!(matches!(
        protocol::read(&mut output).unwrap(),
        Some(AgentReply::PrefetchData)
    ));
    wire.write_all(selection).unwrap();
    wire.write_all(&data[..13]).unwrap();
    switch(&mut admin, 2);
    switch(&mut admin, 3);
    wire.write_all(&data[13..37]).unwrap();
    drop(wire);
    assert!(matches!(
        protocol::read(&mut output).unwrap(),
        Some(AgentReply::Failure { .. })
    ));
    assert!(child.wait().unwrap().success());
    let AgentReply::PrefetchReceipt { samples } = admin.call(&Operation::PrefetchReceipt {
        controller: owner,
        token: "interrupted".into(),
    }) else {
        panic!("missing interrupted prefetch receipt");
    };
    let received = selection.len() as u64 + 37;
    let parts: Vec<_> = samples
        .iter()
        .filter(|s| s.part.interval.phase == "prefetch_receive")
        .collect();
    assert_eq!(parts.len(), 2);
    assert_eq!(
        (
            parts[0].part.run,
            parts[0].part.partial_start,
            parts[0].part.partial_end
        ),
        (1, false, true)
    );
    assert_eq!(
        (
            parts[1].part.run,
            parts[1].part.partial_start,
            parts[1].part.partial_end
        ),
        (2, true, false)
    );
    assert_eq!(
        (
            parts[0].payload_bytes,
            parts[0].buffer_bytes,
            parts[1].payload_bytes,
            parts[1].buffer_bytes
        ),
        (None, None, None, Some(received))
    );
    assert!(parts[0].part.interval.end.nanos < parts[1].part.interval.start.nanos);
    let end = samples
        .iter()
        .find(|s| s.part.interval.phase == "prefetch_discarded")
        .unwrap();
    assert_eq!(
        (end.part.run, end.payload_bytes, end.buffer_bytes),
        (2, Some(received), Some(0))
    );
    assert!(
        !samples
            .iter()
            .any(|s| s.part.interval.phase == "prefetch_handoff")
    );
    println!(
        "prefetch_cut_check {}",
        serde_json::to_string(&samples).unwrap()
    );
}
