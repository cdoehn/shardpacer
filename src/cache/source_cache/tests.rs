use super::*;
use std::io::BufReader;
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixStream;
use std::time::Duration;

fn disk_temp() -> tempfile::TempDir {
    let root = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap()).join(".local/state"));
    fs::create_dir_all(&root).unwrap();
    tempfile::tempdir_in(root).unwrap()
}
type Delivered = (PathBuf, Option<Vec<usize>>, Vec<u8>);

fn offer(host: &Path, packs: &Path, snap: &Snapshot) -> Delivered {
    measured_offer(host, packs, snap).0
}

fn measured_offer(
    host: &Path,
    packs: &Path,
    snap: &Snapshot,
) -> (
    Delivered,
    crate::payload::observation::Counts,
    crate::payload::observation::Counts,
) {
    use crate::payload::observation::{Counts, measure};
    let header = serde_json::to_vec(snap).unwrap();
    let mut pack = File::open(packs.join(snap.id.as_str()).join("bytes")).unwrap();
    let length = pack.metadata().unwrap().len();
    let (agent, mut peer) = UnixStream::pair().unwrap();
    peer.set_read_timeout(Some(Duration::from_secs(8))).unwrap();
    let mut response = BufReader::new(peer.try_clone().unwrap());
    std::thread::scope(|scope| {
        let size = header.len() as u64;
        let receiving = scope.spawn(move || {
            measure(|| {
                receive(
                    host,
                    &snap.id,
                    size,
                    length,
                    None,
                    &mut BufReader::new(agent.try_clone().unwrap()),
                    &mut &agent,
                )
            })
        });
        let mut first = protocol::read(&mut response).unwrap().unwrap();
        let mut sent = Vec::new();
        let mut sender = Counts::default();
        let mut asked = None;
        if matches!(first, AgentReply::SendManifest) {
            peer.write_all(&header).unwrap();
            let Some(AgentReply::MissingSource { members }) =
                protocol::read(&mut response).unwrap()
            else {
                panic!("missing source selection");
            };
            let (result, count) = measure(|| snap.send_members(&mut pack, &members, &mut sent));
            result.unwrap();
            sender = count;
            peer.write_all(&sent).unwrap();
            asked = Some(members);
            first = protocol::read(&mut response).unwrap().unwrap();
        }
        let (result, receiver) = receiving.join().unwrap();
        result.unwrap();
        let AgentReply::Source {
            path,
            bytes: Some(bytes),
            ..
        } = first
        else {
            panic!("missing published snapshot");
        };
        let distinct: BTreeMap<_, _> = snap
            .manifest
            .files
            .values()
            .map(|m| (&m.digest, m.length))
            .collect();
        assert_eq!(bytes.transferred, sent.len() as u64);
        assert_eq!(
            bytes.transferred + bytes.reused,
            distinct.values().sum::<u64>()
        );
        ((path, asked, sent), sender, receiver)
    })
}

#[test]
fn sha256_inline_counts_and_helper_only_revision() {
    use crate::domain::TestIdentity;
    use crate::payload::observation::Counts;
    let tmp = disk_temp();
    let host = tmp.path().join("host");
    let repo = tmp.path().join("repo");
    let packs = tmp.path().join("packs");
    fs::create_dir(&host).unwrap();
    fs::create_dir(&repo).unwrap();
    let test = b"from helper import value\ndef test_value(): assert value > 0\n";
    let helper = b"value = 7\n";
    fs::write(repo.join("test_value.py"), test).unwrap();
    fs::write(repo.join("helper.py"), helper).unwrap();
    let capture = || crate::snapshot::capture(&packs, &repo, "WORKTREE").unwrap();
    let identity = |s: &Snapshot| {
        TestIdentity {
            source: s.manifest.source.clone(),
            manifest: s.identity_manifest(),
            adapter: "pytest".into(),
            logical_path: "test_value.py::test_value".into(),
            parameters: BTreeMap::new(),
        }
        .id()
        .unwrap()
    };
    let inline = |size, passes| Counts {
        read: size,
        hashed: size,
        passes,
        ..Counts::default()
    };
    let a = capture();
    let (cold, send, recv) = measured_offer(&host, &packs, &a);
    assert_eq!(cold.1, Some(vec![0, 1]));
    assert_eq!(send, inline(test.len() + helper.len(), 2));
    assert_eq!(recv, send);
    let (again, send, recv) = measured_offer(&host, &packs, &a);
    assert_eq!(again.0, cold.0);
    assert_eq!((send, recv), (Counts::default(), Counts::default()));
    let other = b"value = 42\n";
    fs::write(repo.join("helper.py"), other).unwrap();
    let b = capture();
    assert_ne!(a.id, b.id);
    assert_ne!(identity(&a), identity(&b));
    let (changed, send, recv) = measured_offer(&host, &packs, &b);
    assert_eq!(changed.1, Some(vec![0]));
    assert_eq!(changed.2, other);
    assert_eq!(fs::read(cold.0.join("helper.py")).unwrap(), helper);
    assert_eq!(fs::read(changed.0.join("helper.py")).unwrap(), other);
    assert_eq!(send, inline(other.len(), 1));
    // The new agent validates its existing local object independently of the payload.
    assert_eq!(
        recv,
        Counts {
            stored_read: test.len(),
            stored_hashed: test.len(),
            stored_passes: 1,
            ..send
        }
    );
}

#[test]
fn partial_handoff_exposes_only_verified_objects_until_direct_delivery_completes_the_tree() {
    let tmp = disk_temp();
    let repo = tmp.path().join("repo");
    let host = tmp.path().join("host");
    let packs = tmp.path().join("packs");
    fs::create_dir(&repo).unwrap();
    fs::create_dir(&host).unwrap();
    let first = b"first missing object";
    let last = b"already measured in RAM";
    fs::write(repo.join("a"), first).unwrap();
    fs::write(repo.join("b"), last).unwrap();
    fs::write(repo.join("c"), last).unwrap();
    let snap = crate::snapshot::capture(&packs, &repo, "WORKTREE").unwrap();
    let received = crate::runner::prefetch::Received {
        object: Artifact {
            sha256: digest(last),
            length: last.len() as u64,
        },
        data: last.to_vec(),
    };
    publish_received(&host, Some(&snap), &[received], 0).unwrap();
    assert!(!tree(&host, &snap.id).unwrap().exists());
    let objects = Objects::open(&host.join("code-cache")).unwrap();
    assert_eq!(
        fs::read(objects.path(&digest(last)).unwrap()).unwrap(),
        last
    );
    let (path, requested, sent) = offer(&host, &packs, &snap);
    assert_eq!(requested, Some(vec![0]));
    assert_eq!(sent, first);
    for (name, value) in [("a", &first[..]), ("b", &last[..]), ("c", &last[..])] {
        assert_eq!(fs::read(path.join(name)).unwrap(), value);
    }
    let (path_again, requested, sent) = offer(&host, &packs, &snap);
    assert_eq!(path_again, path);
    assert!(requested.is_none() && sent.is_empty());
}

#[test]
fn cold_warm_and_new_revision_transfer_only_missing_source_bytes() {
    let tmp = disk_temp();
    let host = tmp.path().join("host");
    fs::create_dir(&host).unwrap();
    let repo = tmp.path().join("repo");
    fs::create_dir(&repo).unwrap();
    let packs = tmp.path().join("packs");
    fs::write(repo.join("a"), b"shared").unwrap();
    fs::write(repo.join("b"), b"old").unwrap();
    fs::write(repo.join("copy"), b"shared").unwrap();
    symlink("a", repo.join("link")).unwrap();
    let a = crate::snapshot::capture(&packs, &repo, "WORKTREE").unwrap();
    let (first, missing, bytes) = offer(&host, &packs, &a);
    assert_eq!(missing, Some(vec![0, 1, 3]));
    assert_eq!(bytes, b"sharedolda");
    // A snapshot published before byte accounting can be reused without retransmitting it.
    let metadata = first.with_file_name("binding");
    let mut legacy: serde_json::Value =
        serde_json::from_slice(&fs::read(&metadata).unwrap()).unwrap();
    legacy
        .as_object_mut()
        .unwrap()
        .remove("distinct_bytes")
        .unwrap();
    fs::write(&metadata, serde_json::to_vec(&legacy).unwrap()).unwrap();
    let (again, request, warm) = offer(&host, &packs, &a);
    assert_eq!(first, again);
    assert_eq!(request, None);
    assert!(warm.is_empty());
    fs::write(repo.join("b"), b"new!").unwrap();
    fs::set_permissions(repo.join("copy"), fs::Permissions::from_mode(0o755)).unwrap();
    let b = crate::snapshot::capture(&packs, &repo, "WORKTREE").unwrap();
    let (second, changed, bytes) = offer(&host, &packs, &b);
    assert_ne!(first, second);
    assert_eq!(changed, Some(vec![1]));
    assert_eq!(bytes, b"new!");
    assert_eq!(fs::read(first.join("b")).unwrap(), b"old");
    assert_eq!(fs::read(second.join("b")).unwrap(), b"new!");
    assert_eq!(fs::read(second.join("link")).unwrap(), b"shared");
    assert_ne!(fs::metadata(second.join("copy")).unwrap().mode() & 0o111, 0);
    assert_eq!(fs::metadata(first.join("copy")).unwrap().mode() & 0o111, 0);
    let mut identities = std::collections::BTreeSet::new();
    for path in [
        first.join("a"),
        first.join("copy"),
        second.join("a"),
        second.join("copy"),
        host.join("code-cache/objects").join(digest(b"shared")),
    ] {
        assert_eq!(fs::read(&path).unwrap(), b"shared");
        let object = fs::metadata(path).unwrap();
        assert_eq!(object.nlink(), 1);
        assert!(identities.insert((object.dev(), object.ino())));
    }
    let (back, request, bytes) = offer(&host, &packs, &a);
    assert_eq!(back, first);
    assert!(request.is_none() && bytes.is_empty());
    let db = crate::runner::agent::database(&host).unwrap();
    let totals: (u64, u64) = db
        .query_row(
            "SELECT transferred,reused FROM source_cache_bytes WHERE id=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(totals, (14, 27));
    fs::write(first.join("a"), b"broken").unwrap();
    assert!(binding(&first, &a.id).is_err());
    assert!(binding(&second, &b.id).unwrap().is_some());
    assert_eq!(fs::read(second.join("a")).unwrap(), b"shared");
    assert_eq!(
        fs::read(host.join("code-cache/objects").join(digest(b"shared"))).unwrap(),
        b"shared"
    );
    fs::write(second.join("a"), b"broken").unwrap();
    assert!(binding(&second, &b.id).is_err());
}
#[test]
fn reclamation_rechecks_space_and_preserves_reservations_across_restart() {
    use crate::runner::{agent, cache_space};
    use std::time::{Duration, UNIX_EPOCH};
    let tmp = disk_temp();
    let host = tmp.path().join("host");
    let repo = tmp.path().join("repo");
    let packs = tmp.path().join("packs");
    fs::create_dir(&host).unwrap();
    fs::create_dir(&repo).unwrap();
    fs::write(repo.join("copy"), b"shared contents").unwrap();
    fs::set_permissions(repo.join("copy"), fs::Permissions::from_mode(0o755)).unwrap();
    symlink("copy", repo.join("link")).unwrap();
    let db = agent::database(&host).unwrap();
    let mut available = Vec::new();
    for (i, word) in ["active", "reserved", "old", "new", "last"]
        .iter()
        .enumerate()
    {
        fs::write(repo.join("version"), word).unwrap();
        let snap = crate::snapshot::capture(&packs, &repo, "WORKTREE").unwrap();
        let (path, _, _) = offer(&host, &packs, &snap);
        File::open(path.parent().unwrap())
            .unwrap()
            .set_modified(UNIX_EPOCH + Duration::from_secs(i as u64 + 1))
            .unwrap();
        available.push((snap, path));
    }
    let env = host.join("environments/still-in-use");
    fs::create_dir_all(env.parent().unwrap()).unwrap();
    fs::write(&env, b"registered interpreter").unwrap();
    db.execute("INSERT INTO jobs(attempt,occupancy,slot,grant,job,phase) VALUES('attempt','book','1',?,?,'finished')",
        rusqlite::params![serde_json::json!({"snapshot_id":available[0].0.id}).to_string(),serde_json::json!({"python":env}).to_string()]).unwrap();
    drop(db);
    let reopened = agent::database(&host).unwrap();
    let reservation = cache_space::pin(&host, &available[1].0.id).unwrap();
    let old = &available[2].1;
    let old_bytes = host.join("code-cache/objects").join(digest(b"old"));
    let new_bytes = host.join("code-cache/objects").join(digest(b"new"));
    let threshold = crate::runner::DEFAULT_RESERVE;
    let mut observed = Vec::new();
    let mut newly_reserved = None;
    // Collection is deliberately nonblocking. Under concurrent process launches an
    // inherited lock can outlive its owner's call until the child completes exec.
    let reclaim_until = |ready: &mut dyn FnMut() -> bool, collect: &mut dyn FnMut()| {
        let until = std::time::Instant::now() + Duration::from_secs(5);
        while !ready() {
            assert!(
                std::time::Instant::now() < until,
                "an eligible snapshot remained protected"
            );
            collect();
            if !ready() {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    };
    let mut free = 0;
    reclaim_until(&mut || !old_bytes.exists(), &mut || {
        free = cache_space::reclaim_with(&host, &reopened, threshold, || {
            if !old.exists() && newly_reserved.is_none() {
                newly_reserved = Some(cache_space::pin(&host, &available[3].0.id)?);
            }
            observed.push((old.exists(), old_bytes.exists()));
            Ok(if old_bytes.exists() {
                threshold - 1
            } else {
                threshold
            })
        })
        .unwrap();
    });
    assert_eq!(free, 10_000_000_000);
    assert!(observed.contains(&(false, true)) && observed.last() == Some(&(false, false)));
    assert!(new_bytes.exists());
    assert_eq!(fs::read(available[0].1.join("version")).unwrap(), b"active");
    assert_eq!(fs::read(&env).unwrap(), b"registered interpreter");
    assert_eq!(
        fs::read(available[1].1.join("version")).unwrap(),
        b"reserved"
    );
    assert_eq!(
        fs::read(available[3].1.join("link")).unwrap(),
        b"shared contents"
    );
    let always_low = || Ok(0);
    let collect = &mut || {
        assert_eq!(
            cache_space::reclaim_with(&host, &reopened, 1, always_low).unwrap(),
            0
        )
    };
    // Keep an actual transfer active for the first pass, then let collection retry.
    let busy = cache_space::transfer(&host).unwrap();
    collect();
    assert!(available[4].1.exists());
    drop(busy);
    reclaim_until(&mut || !available[4].1.exists(), collect);
    assert!(available[0].1.exists() && available[1].1.exists() && available[3].1.exists());
    assert!(!available[4].1.exists());
    let objects = host.join("code-cache/objects");
    assert_eq!(fs::read(objects.join(digest(b"copy"))).unwrap(), b"copy");
    assert_eq!(
        fs::read(objects.join(digest(b"shared contents"))).unwrap(),
        b"shared contents"
    );
    drop((reservation, newly_reserved));
    reopened
        .execute(
            "UPDATE jobs SET phase='released' WHERE attempt='attempt'",
            [],
        )
        .unwrap();
    reclaim_until(&mut || !available.iter().any(|(_, p)| p.exists()), collect);
    assert!(!available.iter().any(|(_, p)| p.exists()));
    assert!(!objects.join(digest(b"shared contents")).exists());
    assert!(env.exists());
}

#[test]
fn equal_bytes_from_different_sources_keep_distinct_bindings_and_one_object() {
    let tmp = disk_temp();
    let host = tmp.path().join("host");
    fs::create_dir(&host).unwrap();
    let packs = tmp.path().join("packs");
    let mut seen = Vec::new();
    for name in ["repo-1", "repo-2"] {
        let repo = tmp.path().join(name);
        fs::create_dir(&repo).unwrap();
        fs::write(repo.join("model.py"), b"number = 5").unwrap();
        let snap = crate::snapshot::capture(&packs, &repo, "WORKTREE").unwrap();
        let (path, asked, bytes) = offer(&host, &packs, &snap);
        if seen.is_empty() {
            assert_eq!(bytes, b"number = 5");
        } else {
            assert_eq!(asked, Some(vec![]));
            assert!(bytes.is_empty());
        }
        seen.push((snap, path));
    }
    let (a, pa) = &seen[0];
    let (b, pb) = &seen[1];
    assert_ne!(a.id, b.id);
    assert_ne!(a.manifest.source, b.manifest.source);
    assert!(binding(pa, &b.id).is_err() && binding(pb, &a.id).is_err());
    assert_eq!(
        fs::read(pa.join("model.py")).unwrap(),
        fs::read(pb.join("model.py")).unwrap()
    );
    assert_ne!(
        fs::metadata(pa.join("model.py")).unwrap().ino(),
        fs::metadata(pb.join("model.py")).unwrap().ino()
    );
}

#[test]
fn incoming_manifest_rejects_external_targets_before_publication() {
    use crate::snapshot::{Manifest, Member};

    let dir = disk_temp();
    let host = dir.path().join("host");
    let outside = dir.path().join("outside");
    fs::create_dir(&host).unwrap();
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("keep"), b"original").unwrap();
    let untouched = || {
        let entries = fs::read_dir(&outside)
            .unwrap()
            .collect::<std::io::Result<Vec<_>>>()
            .unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].file_name(), "keep");
        assert_eq!(fs::read(entries[0].path()).unwrap(), b"original");
    };

    let transmit = |name: &str, mode: u32, bytes: &[u8]| {
        let member = Member {
            mode,
            length: bytes.len() as u64,
            digest: digest(bytes),
        };
        let manifest = Manifest {
            commit_object: None,
            source: "repo".into(),
            revision: "worktree".into(),
            files: BTreeMap::from([(name.to_owned(), member)]),
        };
        let id: SnapshotId = digest(&serde_json::to_vec(&manifest).unwrap())
            .try_into()
            .unwrap();
        let mut wire = serde_json::to_vec(&Snapshot {
            id: id.clone(),
            manifest,
        })
        .unwrap();
        let size = wire.len() as u64;
        wire.extend_from_slice(bytes);
        let result = receive(
            &host,
            &id,
            size,
            bytes.len() as u64,
            None,
            &mut wire.as_slice(),
            &mut Vec::new(),
        );
        (tree(&host, &id).unwrap(), result)
    };
    let (dst, pin) = transmit("inside/data", 0o100644, b"verified");
    let _pin = pin.unwrap();
    assert_eq!(fs::read(dst.join("inside/data")).unwrap(), b"verified");
    untouched();
    let invalid = SnapshotId::try_from("../outside".to_owned()).unwrap();
    assert!(tree(&host, &invalid).is_err());
    untouched();
    for (name, mode, body) in [
        ("../outside/keep", 0o100644, b"changed".as_slice()),
        (
            outside.join("new").to_str().unwrap(),
            0o100644,
            b"new".as_slice(),
        ),
        ("link", 0o120000, outside.as_os_str().as_encoded_bytes()),
    ] {
        let (target, result) = transmit(name, mode, body);
        assert!(matches!(result, Err(Error::Invalid(_))), "{result:?}");
        assert!(!target.exists());
        untouched();
    }
}

mod object_lifecycle;
