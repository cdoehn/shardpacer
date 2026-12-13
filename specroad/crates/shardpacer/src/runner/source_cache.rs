//! Host-local verified source objects and atomic checkouts shared by runner slots.
use super::AgentReply;
use crate::artifacts::Objects;
use crate::domain::{Artifact, SnapshotId, Start, digest, is_digest};
use crate::snapshot::{Snapshot, safe_link};
use crate::{Error, Result, protocol};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{BufRead, ErrorKind, Read, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize)]
struct Binding {
    snapshot: SnapshotId,
    source: String,
    manifest_sha256: String,
    members: BTreeMap<PathBuf, (FileStamp, Option<String>)>,
}

#[derive(Serialize, Deserialize, PartialEq)]
struct FileStamp {
    device: u64,
    inode: u64,
    mode: u32,
    size: u64,
    changed: (i64, i64),
}

impl FileStamp {
    fn read(path: &Path) -> Result<Self> {
        let m = fs::symlink_metadata(path)?;
        Ok(Self {
            device: m.dev(),
            inode: m.ino(),
            mode: m.mode(),
            size: m.size(),
            changed: (m.ctime(), m.ctime_nsec()),
        })
    }
}

pub(super) fn tree(root: &Path, id: &SnapshotId) -> Result<PathBuf> {
    if !is_digest(id.as_str()) {
        return Err(Error::Invalid("invalid cached snapshot id".into()));
    }
    Ok(root
        .join("code-cache/snapshots")
        .join(id.as_str())
        .join("tree"))
}

fn binding(tree: &Path, id: &SnapshotId) -> Result<Option<Binding>> {
    let file = match File::open(tree.with_file_name("binding")) {
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
        other => other?,
    };
    let mut saved: Binding = serde_json::from_reader(file)?;
    if saved.snapshot != *id || !tree.is_dir() {
        return Err(Error::Conflict(
            "cached source binding does not match the requested snapshot".into(),
        ));
    }
    let mut refresh = false;
    for (name, (stamp, hash)) in &mut saved.members {
        if !name
            .components()
            .all(|part| matches!(part, std::path::Component::Normal(_)))
        {
            return Err(Error::Conflict("invalid cached member path".into()));
        }
        let path = tree.join(name);
        let mut current = FileStamp::read(&path)?;
        if *stamp == current {
            continue;
        }
        // Adding a hard link for another revision changes ctime. Check content before refreshing.
        loop {
            let Some(expected) = hash.as_ref().filter(|_| current.mode == stamp.mode) else {
                return Err(Error::Conflict("published source tree changed".into()));
            };
            if &super::agent::file_artifact(&path)?.sha256 != expected {
                return Err(Error::Conflict("published source bytes changed".into()));
            }
            let after = FileStamp::read(&path)?;
            if after == current {
                break;
            }
            current = after;
        }
        *stamp = current;
        refresh = true;
    }
    if refresh {
        let dir = tree.parent().unwrap();
        let temp = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(temp.as_file(), &saved)?;
        temp.as_file().sync_all()?;
        temp.persist(dir.join("binding")).map_err(|e| e.error)?;
        File::open(dir)?.sync_all()?;
    }
    Ok(Some(saved))
}

// Includes the raw bytes of symbolic links and of executable variants. Those objects
// do not necessarily share an inode with their representation in the published tree.
pub(super) fn contents(dir: &Path, id: &SnapshotId) -> Result<BTreeSet<String>> {
    let saved: Binding = serde_json::from_reader(File::open(dir.join("binding"))?)?;
    if saved.snapshot != *id {
        return Err(Error::Conflict("invalid snapshot inventory binding".into()));
    }
    let mut objects = BTreeSet::new();
    for (name, (stamp, hash)) in saved.members {
        if !name
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
        {
            return Err(Error::Conflict("invalid snapshot inventory path".into()));
        }
        if let Some(hash) = hash {
            if !is_digest(&hash) {
                return Err(Error::Conflict("invalid snapshot inventory object".into()));
            }
            objects.insert(hash);
        } else if stamp.mode & 0o170000 == 0o120000 {
            objects.insert(digest(
                fs::read_link(dir.join("tree").join(name))?
                    .as_os_str()
                    .as_encoded_bytes(),
            ));
        }
    }
    Ok(objects)
}

pub(super) fn bound(root: &Path, checkout: &Path, grant: &Start) -> Result<bool> {
    if !checkout.starts_with(root.join("code-cache/snapshots")) {
        return Ok(false);
    }
    let id = &grant.snapshot_id;
    if checkout != tree(root, id)? {
        return Err(Error::Conflict(
            "checkout belongs to another snapshot".into(),
        ));
    }
    let saved =
        binding(checkout, id)?.ok_or_else(|| Error::Conflict("source binding missing".into()))?;
    if saved.source != grant.identity.source
        || saved.manifest_sha256 != digest(&serde_json::to_vec(&grant.identity.manifest)?)
    {
        return Err(Error::Conflict(
            "grant does not match verified source".into(),
        ));
    }
    Ok(true)
}

fn executable(objects: &Objects, cache: &Path, sha: &str) -> Result<PathBuf> {
    let dir = cache.join("executables");
    fs::create_dir_all(&dir)?;
    let target = dir.join(sha);
    if target.is_file() && super::agent::file_artifact(&target)?.sha256 != sha {
        return Err(Error::Conflict(
            "stored executable source object changed".into(),
        ));
    }
    if !target.is_file() {
        let mut tmp = tempfile::Builder::new()
            .prefix("pending-source-")
            .tempfile_in(&dir)?;
        std::io::copy(&mut objects.file(sha)?, &mut tmp)?;
        tmp.as_file()
            .set_permissions(fs::Permissions::from_mode(0o755))?;
        tmp.as_file().sync_all()?;
        match tmp.persist_noclobber(&target) {
            Ok(_) => File::open(&dir)?.sync_all()?,
            Err(err) if err.error.kind() == ErrorKind::AlreadyExists => (),
            Err(err) => return Err(err.error.into()),
        }
    }
    Ok(target)
}

fn publish(snapshot: &Snapshot, objects: &Objects, cache: &Path, target: &Path) -> Result<()> {
    let parent = target.parent().unwrap();
    let tmp = tempfile::Builder::new()
        .prefix("receiving-")
        .tempdir_in(parent)?;
    let tree = tmp.path().join("tree");
    fs::create_dir(&tree)?;
    let mut directories = BTreeSet::from([tree.clone()]);
    for (name, member) in &snapshot.manifest.files {
        let rel = Path::new(name);
        let path = tree.join(rel);
        let dir = path.parent().unwrap();
        fs::create_dir_all(dir)?;
        for ancestor in dir.ancestors().take_while(|p| p.starts_with(&tree)) {
            if !directories.insert(ancestor.to_owned()) {
                break;
            }
        }
        match member.mode {
            0o120000 => {
                if member.length > 4096 {
                    return Err(Error::Invalid("invalid symbolic link length".into()));
                }
                let mut link = String::new();
                objects.file(&member.digest)?.read_to_string(&mut link)?;
                safe_link(rel, &link)?;
                symlink(link, path)?;
            }
            0o100755 => fs::hard_link(executable(objects, cache, &member.digest)?, path)?,
            _ => fs::hard_link(objects.path(&member.digest)?, path)?,
        }
    }
    for dir in directories.iter().rev() {
        File::open(dir)?.sync_all()?;
    }
    let mut members = BTreeMap::new();
    for dir in &directories {
        members.insert(
            dir.strip_prefix(&tree).unwrap().to_owned(),
            (FileStamp::read(dir)?, None),
        );
    }
    for (name, member) in &snapshot.manifest.files {
        let hash = (member.mode != 0o120000).then(|| member.digest.clone());
        members.insert(
            PathBuf::from(name),
            (FileStamp::read(&tree.join(name))?, hash),
        );
    }
    let saved = Binding {
        snapshot: snapshot.id.clone(),
        source: snapshot.manifest.source.clone(),
        manifest_sha256: digest(&serde_json::to_vec(&snapshot.identity_manifest())?),
        members,
    };
    let file = File::create(tmp.path().join("binding"))?;
    serde_json::to_writer(&file, &saved)?;
    file.sync_all()?;
    File::open(tmp.path())?.sync_all()?;
    fs::rename(tmp.path(), target)?;
    File::open(parent)?.sync_all()?;
    Ok(())
}

fn missing_objects(
    snap: &Snapshot,
    objects: &Objects,
    cache: &Path,
    length: u64,
) -> Result<(Vec<usize>, Vec<Artifact>, u64)> {
    let mut known = BTreeMap::new();
    let mut members = Vec::new();
    let mut missing = Vec::new();
    let mut total = 0u64;
    for (index, member) in snap.manifest.files.values().enumerate() {
        total = total
            .checked_add(member.length)
            .ok_or_else(|| Error::Invalid("source length overflow".into()))?;
        if let Some(prior) = known.insert(&member.digest, member.length) {
            if prior != member.length {
                return Err(Error::Conflict("inconsistent source object length".into()));
            }
            continue;
        }
        let object = Artifact {
            sha256: member.digest.clone(),
            length: member.length,
        };
        match objects.require(&object) {
            Ok(()) => (),
            Err(Error::Missing(_) | Error::Conflict(_)) => {
                members.push(index);
                missing.push(object);
            }
            Err(err) => return Err(err),
        }
    }
    let extra: BTreeMap<_, _> = snap
        .manifest
        .files
        .values()
        .filter(|m| m.mode == 0o100755 && !cache.join("executables").join(&m.digest).is_file())
        .map(|m| (&m.digest, m.length))
        .collect();
    let needed = missing
        .iter()
        .map(|a| a.length)
        .chain(extra.values().copied())
        .try_fold(0u64, u64::checked_add)
        .ok_or_else(|| Error::Invalid("source storage size overflow".into()))?;
    if total != length {
        return Err(Error::Invalid("source pack length mismatch".into()));
    }
    Ok((members, missing, needed))
}

pub(super) fn receive(
    root: &Path,
    id: &SnapshotId,
    metadata_length: u64,
    length: u64,
    reservation: Option<&super::SourceReservation>,
    input: &mut impl BufRead,
    out: &mut impl Write,
) -> Result<File> {
    let dst = tree(root, id)?;
    let pin = super::cache_space::pin(root, id)?;
    if let Some(record) = reservation {
        super::cache_space::reserve(root, id, record)?;
    }
    if binding(&dst, id)?.is_some() {
        protocol::write(
            out,
            &AgentReply::Source {
                path: dst,
                reservation: reservation.map(|r| r.token.clone()),
            },
        )?;
        return Ok(pin);
    }
    let cache = root.join("code-cache");
    crate::service::create_state(&cache)?;
    let snapshots = cache.join("snapshots");
    crate::service::create_state(&snapshots)?;
    let locks = cache.join("locks");
    crate::service::create_state(&locks)?;
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(locks.join(id.as_str()))?;
    lock.lock()?;
    if binding(&dst, id)?.is_none() {
        protocol::write(out, &AgentReply::SendManifest)?;
        let mut metadata = input.take(metadata_length);
        let snap: Snapshot = serde_json::from_reader(&mut metadata)?;
        if metadata.limit() != 0 || snap.id != *id {
            return Err(Error::Conflict("incorrect source envelope".into()));
        }
        snap.check()?;
        let objects = Objects::open(&cache)?;
        let mut transferring = super::cache_space::transfer(root)?;
        let (mut members, mut missing, needed) = missing_objects(&snap, &objects, &cache, length)?;
        let _demand;
        if super::sandbox::free_bytes(root)? < needed {
            _demand =
                super::cache_space::demand(root, snap.manifest.files.values().map(|m| &m.digest))?;
            drop(transferring);
            super::cache_space::require_for_transfer(root, needed)?;
            transferring = super::cache_space::transfer(root)?;
            let again = missing_objects(&snap, &objects, &cache, length)?;
            if super::sandbox::free_bytes(root)? < again.2 {
                return Err(Error::Conflict("disk_reserve".into()));
            }
            (members, missing) = (again.0, again.1);
        }
        protocol::write(out, &AgentReply::MissingSource { members })?;
        for object in &missing {
            objects.receive_with_permissions(
                object,
                input,
                Some(fs::Permissions::from_mode(0o644)),
            )?;
        }
        publish(&snap, &objects, &cache, dst.parent().unwrap())?;
        drop(transferring);
    }
    protocol::write(
        out,
        &AgentReply::Source {
            path: dst,
            reservation: reservation.map(|r| r.token.clone()),
        },
    )?;
    Ok(pin)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufReader;
    use std::os::unix::fs::MetadataExt;
    use std::os::unix::net::UnixStream;
    use std::time::Duration;

    fn disk_temp() -> tempfile::TempDir {
        let root = std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(std::env::var_os("HOME").unwrap()).join(".local/state")
            });
        fs::create_dir_all(&root).unwrap();
        tempfile::tempdir_in(root).unwrap()
    }
    fn offer(host: &Path, packs: &Path, snap: &Snapshot) -> (PathBuf, Option<Vec<usize>>, Vec<u8>) {
        let header = serde_json::to_vec(snap).unwrap();
        let mut pack = File::open(packs.join(snap.id.as_str()).join("bytes")).unwrap();
        let length = pack.metadata().unwrap().len();
        let (agent, mut peer) = UnixStream::pair().unwrap();
        peer.set_read_timeout(Some(Duration::from_secs(8))).unwrap();
        let mut response = BufReader::new(peer.try_clone().unwrap());
        std::thread::scope(|scope| {
            let size = header.len() as u64;
            let receiving = scope.spawn(move || {
                receive(
                    host,
                    &snap.id,
                    size,
                    length,
                    None,
                    &mut BufReader::new(agent.try_clone().unwrap()),
                    &mut &agent,
                )
            });
            let mut first = protocol::read(&mut response).unwrap().unwrap();
            let mut sent = Vec::new();
            let mut asked = None;
            if matches!(first, AgentReply::SendManifest) {
                peer.write_all(&header).unwrap();
                let Some(AgentReply::MissingSource { members }) =
                    protocol::read(&mut response).unwrap()
                else {
                    panic!("missing source selection");
                };
                snap.send_members(&mut pack, &members, &mut sent).unwrap();
                peer.write_all(&sent).unwrap();
                asked = Some(members);
                first = protocol::read(&mut response).unwrap().unwrap();
            }
            receiving.join().unwrap().unwrap();
            let AgentReply::Source { path, .. } = first else {
                panic!("missing published snapshot");
            };
            (path, asked, sent)
        })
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
        let shared = fs::metadata(first.join("a")).unwrap();
        for path in [
            first.join("copy"),
            second.join("a"),
            host.join("code-cache/objects").join(digest(b"shared")),
        ] {
            let object = fs::metadata(path).unwrap();
            assert_eq!((object.dev(), object.ino()), (shared.dev(), shared.ino()));
        }
        let (back, request, bytes) = offer(&host, &packs, &a);
        assert_eq!(back, first);
        assert!(request.is_none() && bytes.is_empty());
        fs::write(first.join("a"), b"broken").unwrap();
        assert!(binding(&first, &a.id).is_err());
        assert!(binding(&second, &b.id).is_err());
    }
    #[test]
    fn reclamation_rechecks_space_and_preserves_reservations_across_restart() {
        use super::super::{agent, cache_space};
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
        let threshold = super::super::DEFAULT_RESERVE;
        let mut observed = Vec::new();
        let mut newly_reserved = None;
        let free = cache_space::reclaim_with(&host, &reopened, threshold, || {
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
        assert_eq!(
            cache_space::reclaim_with(&host, &reopened, 1, always_low).unwrap(),
            0
        );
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
        cache_space::reclaim_with(&host, &reopened, 1, always_low).unwrap();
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
            fs::metadata(pa.join("model.py")).unwrap().ino(),
            fs::metadata(pb.join("model.py")).unwrap().ino()
        );
    }
}
