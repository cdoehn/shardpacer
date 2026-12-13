use super::{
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
    let root = tempfile::tempdir().unwrap();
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
    assert!(!pending.buffered);
    assert_eq!(pending.bytes, offer.selection_bytes + object.length);
    let mut other = Channel::open(root.path());
    assert!(matches!(
        start(&mut other, &offer),
        AgentReply::PrefetchSkipped
    ));
    limits(&mut admin, policy(2, 8 * 1024 * 1024, true));
    assert!(reservation(&mut admin).is_none());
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
    for mode in ["lower", "disable", "fits"] {
        let f = Fixture::new(1);
        f.add();
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let repo = f.root.join("application");
        fs::create_dir(&repo).unwrap();
        fs::write(
            repo.join("test_ram.py"),
            format!(
                r#"import socket
def test_running():
    with socket.create_connection(('127.0.0.1',{}),timeout=30) as c:
        c.sendall(b'S')
        assert c.recv(1)==b'G'
def test_followup(): assert True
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
        let bytes = reservation(&mut admin).unwrap().bytes.to_string();
        let (key, value) = match mode {
            "disable" => ("prefetch_enabled", "0"),
            "lower" => ("prefetch_host_ram_budget", "1"),
            _ => ("prefetch_host_ram_budget", bytes.as_str()),
        };
        assert!(matches!(
            f.call(&Request::Config {
                key: Some(key.into()),
                value: Some(value.into())
            }),
            Reply::Settings { .. }
        ));
        assert_eq!(reservation(&mut admin).is_some(), mode == "fits");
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
                "SELECT count(*) FROM claimed_blocks WHERE occupancy IS NOT NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(used, usize::from(mode == "fits"));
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
    assert!(matches!(
        transfer.call(&Operation::PrefetchInventory {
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
    let response = transfer.call(&Operation::ClaimPrefetch {
        binding: key,
        token: "cold".into(),
        reserve: 0,
    });
    assert!(
        matches!(response, AgentReply::PrefetchClaimed { .. }),
        "{response:?}"
    );
    assert_eq!(fs::read(file).unwrap(), data);
}

#[test]
fn a_slow_runner_does_not_delay_other_discards_or_allow_reenable_to_overtake() {
    use super::collection::await_value;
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
