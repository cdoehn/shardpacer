use crate::{
    Fixture, binary,
    collection::{checked, command, database},
};
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::process::Command;
use std::time::{Duration, Instant};

#[test]
fn two_ssh_slots_share_the_verified_source_and_keep_private_writes() {
    let f = Fixture::new(2);
    f.add();
    checked(
        Command::new(binary())
            .arg("--server")
            .arg(&f.socket)
            .args(["config", "set", "test_block_max_bytes", "7"])
            .output()
            .unwrap(),
    );
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    fs::write(repo.join("shared.txt"), b"unchanged").unwrap();
    fs::write(repo.join("tool"), b"unchanged").unwrap();
    fs::set_permissions(repo.join("tool"), fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(
        repo.join("test_cache.py"),
        r#"import os, time
from pathlib import Path
import pytest
@pytest.mark.parametrize('value', ['eins', 'zwei'])
def test_private(value):
    out = Path(os.environ['SHARDPACER_ARTIFACTS'])
    shared = Path('shared.txt')
    assert shared.read_bytes() == b'unchanged'
    assert shared.stat().st_nlink == 1
    tool = Path('tool')
    assert tool.read_bytes() == shared.read_bytes()
    assert tool.stat().st_nlink == 1 and not tool.samefile(shared)
    assert os.access(tool, os.X_OK) and not os.access(shared, os.X_OK)
    assert Path('/var/tmp').resolve() == Path('/var/tmp')
    assert not Path('/var/tmp').samefile('/tmp')
    Path('/tmp/private-name').write_text('tmp')
    assert not Path('/var/tmp/private-name').exists()
    Path('/var/tmp/private-name').write_text(value)
    assert Path('/tmp/private-name').read_text() == 'tmp'
    ipc = Path('/dev/shm/private-name')
    device = ipc.parent.stat().st_dev
    assert device != Path('/tmp').stat().st_dev
    assert any(line.split()[2] == f'{os.major(device)}:{os.minor(device)}'
               and ' - tmpfs ' in line for line in Path('/proc/self/mountinfo').read_text().splitlines())
    runtime = Path('/run/systemd/private-name')
    assert not Path('/run/systemd/private').exists()
    assert not ipc.exists() and not runtime.exists()
    ipc.write_text(value)
    runtime.write_text(value)
    shared.write_text(value)
    Path('private-large').write_bytes(b'p' * (2**17))
    (out / 'ready').write_text(value)
    end = time.monotonic() + 30
    while not (out / 'go').exists():
        assert time.monotonic() < end
        time.sleep(0.01)
    assert shared.read_text() == value
    assert ipc.read_text() == runtime.read_text() == value
"#,
    )
    .unwrap();
    let python =
        std::env::var("SHARDPACER_TEST_PYTEST").unwrap_or_else(|_| "/usr/bin/python3".into());
    let runner = f.root.join("runner");
    let db = database(&f);
    let mut previous = None;
    for iteration in 0..2 {
        let batch = checked(
            command(&f, &repo, &python, &["batch", "submit"])
                .arg("--all")
                .output()
                .unwrap(),
        )
        .trim()
        .to_owned();
        if let Some(old) = previous.replace(batch.clone()) {
            assert_ne!(old, batch);
        }
        let end = Instant::now() + Duration::from_secs(20);
        let areas = loop {
            let live = fs::read_dir(&runner)
                .unwrap()
                .filter_map(|ent| {
                    let p = ent.unwrap().path();
                    (p.join("artifacts/ready").is_file() && !p.join("artifacts/go").exists())
                        .then_some(p)
                })
                .collect::<Vec<_>>();
            if live.len() == 2 {
                break live;
            }
            assert!(
                Instant::now() < end,
                "two private workers did not reach the barrier"
            );
            std::thread::sleep(Duration::from_millis(10));
        };
        let mut values = Vec::new();
        for p in &areas {
            assert!(
                !p.join("source").exists(),
                "unexpected per-worker source copy"
            );
            let value = fs::read_to_string(p.join("artifacts/ready")).unwrap();
            assert_eq!(
                fs::read_to_string(p.join("upper/shared.txt")).unwrap(),
                value
            );
            assert_eq!(
                fs::metadata(p.join("upper/private-large")).unwrap().len(),
                1 << 17
            );
            values.push(value);
        }
        values.sort();
        assert_eq!(values, ["eins", "zwei"]);
        let snapshots = fs::read_dir(runner.join("code-cache/snapshots"))
            .unwrap()
            .collect::<std::io::Result<Vec<_>>>()
            .unwrap();
        let original: Vec<_> = snapshots
            .iter()
            .filter(|s| s.path().join("tree/shared.txt").exists())
            .collect();
        assert_eq!(original.len(), 1);
        let shared = original[0].path().join("tree/shared.txt");
        assert_eq!(fs::read(&shared).unwrap(), b"unchanged");
        let object = runner
            .join("code-cache/objects")
            .join(shardpacer::domain::digest(b"unchanged"));
        assert_eq!(fs::metadata(&shared).unwrap().nlink(), 1);
        assert_ne!(
            fs::metadata(&shared).unwrap().ino(),
            fs::metadata(object).unwrap().ino()
        );
        if iteration == 0 {
            use shardpacer::protocol::{Reply, Request};
            let slots = |n| {
                assert!(matches!(
                    f.call(&Request::RunnerSlots {
                        host: f.registration.host.clone(),
                        slots: n
                    }),
                    Reply::Runner(_)
                ))
            };
            slots(3);
            let additional = f.root.join("additional");
            fs::create_dir(&additional).unwrap();
            let bytes = vec![b'a'; 4096];
            fs::write(additional.join("asset"), &bytes).unwrap();
            fs::write(additional.join("test_asset.py"),"def test_asset():\n    from pathlib import Path\n    assert len(Path('asset').read_bytes()) == 4096\n").unwrap();
            let other = checked(
                command(&f, &additional, &python, &["batch", "submit"])
                    .args(["--all", "--priority", "99"])
                    .output()
                    .unwrap(),
            );
            checked(
                Command::new(binary())
                    .arg("--server")
                    .arg(&f.socket)
                    .args(["batch", "wait", other.trim()])
                    .output()
                    .unwrap(),
            );
            let cached = runner
                .join("code-cache/objects")
                .join(shardpacer::domain::digest(&bytes));
            assert_eq!(fs::read(cached).unwrap(), bytes);
            for area in &areas {
                assert_eq!(
                    fs::metadata(area.join("upper/private-large"))
                        .unwrap()
                        .len(),
                    1 << 17
                );
            }
            slots(2);
            println!(
                "disk_and_transport_check limit=7 additional_cache_bytes=4096 private_bytes_per_running_attempt=131072"
            );
        }
        for p in areas {
            fs::write(p.join("artifacts/go"), b"").unwrap();
        }
        checked(
            Command::new(binary())
                .arg("--server")
                .arg(&f.socket)
                .args(["batch", "wait", &batch])
                .output()
                .unwrap(),
        );
        let (workers,winners):(usize,usize)=db.query_row("SELECT count(DISTINCT json_extract(a.start,'$.worker_id')),count(*) FROM winners w JOIN attempts a USING(attempt_id) WHERE w.batch_id=?",[&batch],|r|Ok((r.get(0)?,r.get(1)?))).unwrap();
        assert_eq!((workers, winners), (2, 2));
        if iteration == 0 {
            // Simulate a pre-upgrade checkout: an extra directory entry and no
            // standalone checkout size. Reopen through the actual wire protocol.
            let marker = original[0].path().join("checkout-bytes");
            fs::remove_file(marker).unwrap();
            fs::hard_link(&shared, f.root.join("legacy-object")).unwrap();
            assert_eq!(fs::metadata(&shared).unwrap().nlink(), 2);
        } else {
            assert_eq!(
                fs::read(f.root.join("legacy-object")).unwrap(),
                b"unchanged"
            );
            assert!(original[0].path().join("checkout-bytes").is_file());
        }
    }
    assert_eq!(fs::read(repo.join("shared.txt")).unwrap(), b"unchanged");
}

#[test]
fn discovery_waits_for_disk_then_finishes_with_its_original_priority() {
    use shardpacer::protocol::{Reply, Request};
    use shardpacer::runner::sandbox::free_bytes;
    use std::process::Stdio;

    let f = Fixture::new(1);
    assert!(matches!(
        f.call(&Request::Config {
            key: Some("test_block_max_bytes".into()),
            value: Some("1024".into())
        }),
        Reply::Settings { .. }
    ));
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    fs::write(repo.join("test_disk.py"),"def test_private_disk():\n    from pathlib import Path\n    p = Path('large-output')\n    p.write_bytes(b'x' * (2**20))\n    assert p.stat().st_size == 2**20\n").unwrap();
    // Two profile runs may share this user-state filesystem. Releasing another
    // run's ballast would satisfy this run's reserve before its observation.
    let disk_probe = fs::File::open(f.root.parent().unwrap()).unwrap();
    disk_probe.lock().unwrap();
    let ballast = f.root.join("unrelated-disk-use");
    let file = fs::File::create(&ballast).unwrap();
    let size = (free_bytes(&f.root).unwrap() / 8).min(256 * 1024 * 1024);
    rustix::fs::fallocate(&file, rustix::fs::FallocateFlags::empty(), 0, size).unwrap();
    drop(file);
    let mut reg = f.registration.clone();
    reg.min_free_bytes = free_bytes(&f.root).unwrap() + size / 2;
    assert!(matches!(
        f.call(&Request::RunnerAdd(reg.clone())),
        Reply::Runner(_)
    ));
    let python =
        std::env::var("SHARDPACER_TEST_PYTEST").unwrap_or_else(|_| "/usr/bin/python3".into());
    let mut submit = command(&f, &repo, &python, &["batch", "submit"])
        .args(["--all", "--priority", "37"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let db = database(&f);
    let end = Instant::now() + Duration::from_secs(30);
    loop {
        let waiting: bool = db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM collection_queue WHERE priority=37)",
                [],
                |r| r.get(0),
            )
            .unwrap();
        if waiting
            && matches!(f.call(&Request::RunnerShow{host:reg.host.clone()}),Reply::Runner(h) if h.status=="disk_reserve" && h.occupied==0)
        {
            break;
        }
        assert!(
            submit.try_wait().unwrap().is_none() && Instant::now() < end,
            "collection did not wait for space"
        );
        std::thread::sleep(Duration::from_millis(15));
    }
    assert!(ballast.is_file());
    fs::remove_file(ballast).unwrap();
    let end = Instant::now() + Duration::from_secs(30);
    while submit.try_wait().unwrap().is_none() {
        assert!(Instant::now() < end, "waiting submission failed to resume");
        std::thread::sleep(Duration::from_millis(30));
    }
    let id = checked(submit.wait_with_output().unwrap());
    checked(
        Command::new(binary())
            .arg("--server")
            .arg(&f.socket)
            .args(["batch", "wait", id.trim()])
            .output()
            .unwrap(),
    );
    let result:(i64,i64)=db.query_row("SELECT b.priority,count(w.test_id) FROM batches b JOIN winners w USING(batch_id) WHERE b.batch_id=? GROUP BY b.priority",[id.trim()],|r|Ok((r.get(0)?,r.get(1)?))).unwrap();
    assert_eq!(result, (37, 1));
}

#[test]
fn interrupted_source_is_invisible_and_a_second_agent_reuses_only_verified_bytes() {
    use shardpacer::{
        domain::digest,
        protocol,
        runner::{AgentReply, Operation},
        snapshot,
    };
    use std::io::{BufReader, Write};
    use std::process::Stdio;

    let f = Fixture::new(1);
    let host = f.root.join("runner");
    let repo = f.root.join("source");
    fs::create_dir_all(&host).unwrap();
    fs::create_dir(&repo).unwrap();
    let packs = f.root.join("packs");
    fs::write(repo.join("a"), b"before").unwrap();
    let first = snapshot::capture(&packs, &repo, "WORKTREE").unwrap();
    let spawn = || {
        let mut p = Command::new(binary())
            .arg("runner-agent")
            .arg("--state")
            .arg(&host)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdin = p.stdin.take().unwrap();
        let stdout = BufReader::new(p.stdout.take().unwrap());
        (p, stdin, stdout)
    };
    let token = "a".repeat(32);
    let offer = |stdin: &mut std::process::ChildStdin, snap: &snapshot::Snapshot| {
        let header = serde_json::to_vec(snap).unwrap();
        protocol::write(
            stdin,
            &Operation::Source {
                snapshot: snap.id.clone(),
                metadata_length: header.len() as u64,
                length: snap.manifest.files.values().map(|m| m.length).sum(),
                incremental: true,
                parts: false,
                reserve: 0,
                max_payload: None,
                reservation: (snap.id == first.id).then(|| shardpacer::runner::SourceReservation {
                    token: token.clone(),
                    release: vec![],
                }),
            },
        )
        .unwrap();
        header
    };
    let read = |out: &mut BufReader<std::process::ChildStdout>| {
        protocol::read::<AgentReply>(out).unwrap().unwrap()
    };
    let (mut original, mut oi, mut oo) = spawn();
    let header = offer(&mut oi, &first);
    assert!(matches!(read(&mut oo), AgentReply::SendManifest));
    oi.write_all(&header).unwrap();
    assert!(matches!(read(&mut oo),AgentReply::MissingSource{members} if members==[0]));
    oi.write_all(b"before").unwrap();
    let AgentReply::Source { path: old, .. } = read(&mut oo) else {
        panic!("missing old version")
    };
    fs::write(repo.join("a"), b"validated").unwrap();
    fs::write(repo.join("b"), b"complete").unwrap();
    let next = snapshot::capture(&packs, &repo, "WORKTREE").unwrap();
    let target = host
        .join("code-cache/snapshots")
        .join(next.id.as_str())
        .join("tree");
    let (mut writer, mut wi, mut wo) = spawn();
    let header = offer(&mut wi, &next);
    assert!(matches!(read(&mut wo), AgentReply::SendManifest));
    wi.write_all(&header).unwrap();
    assert!(matches!(read(&mut wo),AgentReply::MissingSource{members} if members==[0,1]));
    wi.write_all(b"validatedin").unwrap();
    let objects = host.join("code-cache/objects");
    let end = Instant::now() + Duration::from_secs(12);
    while !objects.join(digest(b"validated")).exists() {
        assert!(Instant::now() < end);
        std::thread::yield_now();
    }
    assert!(!objects.join(digest(b"complete")).exists());
    let (mut reader, mut ri, mut ro) = spawn();
    let again = offer(&mut ri, &next);
    let (send, recv) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        scope.spawn(move || send.send((read(&mut ro), ro)).unwrap());
        assert!(matches!(
            recv.recv_timeout(Duration::from_millis(100)),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        ));
        assert!(!target.exists());
        assert_eq!(fs::read(old.join("a")).unwrap(), b"before");
        writer.kill().unwrap();
        writer.wait().unwrap();
        let (reply, mut ro) = recv.recv_timeout(Duration::from_secs(12)).unwrap();
        assert!(matches!(reply, AgentReply::SendManifest));
        ri.write_all(&again).unwrap();
        assert!(matches!(read(&mut ro),AgentReply::MissingSource{members} if members==[1]));
        assert!(!target.exists());
        ri.write_all(b"complete").unwrap();
        assert!(matches!(read(&mut ro),AgentReply::Source{path,..} if path==target));
        offer(&mut ri, &next);
        assert!(matches!(read(&mut ro),AgentReply::Source{path,..} if path==target));
    });
    assert_eq!(fs::read(target.join("a")).unwrap(), b"validated");
    assert_eq!(fs::read(target.join("b")).unwrap(), b"complete");
    assert_eq!(fs::read(old.join("a")).unwrap(), b"before");
    // Lose the reservation-holding process before the first snapshot has a job.
    original.kill().unwrap();
    original.wait().unwrap();
    let (mut restart, mut input, mut output) = spawn();
    protocol::write(
        &mut input,
        &Operation::Disk {
            reserve: u64::MAX,
            release: vec![],
        },
    )
    .unwrap();
    assert!(matches!(read(&mut output), AgentReply::Disk { .. }));
    assert_eq!(fs::read(old.join("a")).unwrap(), b"before");
    protocol::write(
        &mut input,
        &Operation::ReleaseSource {
            token: token.clone(),
        },
    )
    .unwrap();
    assert!(matches!(read(&mut output),AgentReply::SourceReleased{token:t} if t==token));
    protocol::write(
        &mut input,
        &Operation::Disk {
            reserve: u64::MAX,
            release: vec![token.clone()],
        },
    )
    .unwrap();
    assert!(matches!(read(&mut output), AgentReply::Disk { .. }));
    assert!(!old.exists());
    assert_eq!(fs::read(target.join("b")).unwrap(), b"complete");
    offer(&mut input, &first);
    assert!(
        matches!(read(&mut output),AgentReply::Failure{message} if message.contains("already released"))
    );
    drop((input, ri, oi, wi));
    assert!(reader.wait().unwrap().success() && restart.wait().unwrap().success());
}

#[test]
fn controller_reconciles_unclaimed_source_offers_after_restart() {
    use rusqlite::Connection;
    use shardpacer::protocol::{Reply, Request};
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    fs::write(
        repo.join("test_check.py"),
        "def test_check():\n    assert True\n",
    )
    .unwrap();
    let python =
        std::env::var("SHARDPACER_TEST_PYTEST").unwrap_or_else(|_| "/usr/bin/python3".into());
    let list = || {
        checked(
            command(&f, &repo, &python, &["test", "list"])
                .output()
                .unwrap(),
        )
    };
    assert!(list().contains("test_check"));
    let db = database(&f);
    let agent = Connection::open(f.root.join("runner/runner.sqlite3")).unwrap();
    let id = fs::read_dir(f.root.join("runner/code-cache/snapshots"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .file_name()
        .into_string()
        .unwrap();
    f.stop_controller();
    // At a controller crash both durable records can still say the source was offered,
    // before a grant or collection exists on either side.
    let token = "b".repeat(32);
    db.execute(
        "INSERT INTO runner_source_offers VALUES(?,?,?,0)",
        rusqlite::params![token, f.registration.host.as_str(), id],
    )
    .unwrap();
    agent
        .execute(
            "INSERT INTO cache_reservations VALUES(?,?)",
            rusqlite::params![token, id],
        )
        .unwrap();
    f.start_controller();
    assert!(matches!(
        f.call(&Request::RunnerCheck {
            host: f.registration.host.clone()
        }),
        Reply::Runner(_)
    ));
    assert!(list().contains("test_check"));
    let until = Instant::now() + Duration::from_secs(8);
    loop {
        let local: usize = db
            .query_row("SELECT count(*) FROM runner_source_offers", [], |r| {
                r.get(0)
            })
            .unwrap();
        let remote: usize = agent
            .query_row("SELECT count(*) FROM cache_reservations", [], |r| r.get(0))
            .unwrap();
        if (local, remote) == (0, 0) {
            break;
        }
        assert!(
            Instant::now() < until,
            "source reservations after reconciliation {local}/{remote}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn external_source_link_is_rejected_without_writing_through_it() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("application");
    let outside = f.root.join("outside");
    fs::create_dir(&repo).unwrap();
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("keep"), b"original").unwrap();
    std::os::unix::fs::symlink(&outside, repo.join("link")).unwrap();
    fs::write(repo.join("test_check.py"), "def test_check(): pass\n").unwrap();
    let python =
        std::env::var("SHARDPACER_TEST_PYTEST").unwrap_or_else(|_| "/usr/bin/python3".into());
    let result = command(&f, &repo, &python, &["batch", "submit"])
        .arg("--all")
        .output()
        .unwrap();
    assert!(!result.status.success());
    let message = format!(
        "{}{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(
        message.contains("symbolic link leaves bound snapshot"),
        "{message}"
    );
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 1);
    assert_eq!(fs::read(outside.join("keep")).unwrap(), b"original");
}
