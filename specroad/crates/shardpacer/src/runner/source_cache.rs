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
        let current = FileStamp::read(&path)?;
        if *stamp == current {
            continue;
        }
        // Adding a hard link for another revision changes ctime. Check content before refreshing.
        let Some(expected) = hash.as_ref().filter(|_| current.mode == stamp.mode) else {
            return Err(Error::Conflict("published source tree changed".into()));
        };
        if &super::agent::file_artifact(&path)?.sha256 != expected
            || current != FileStamp::read(&path)?
        {
            return Err(Error::Conflict("published source bytes changed".into()));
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
        let mut tmp = tempfile::NamedTempFile::new_in(&dir)?;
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

pub(super) fn receive(
    root: &Path,
    id: &SnapshotId,
    metadata_length: u64,
    length: u64,
    input: &mut impl BufRead,
    out: &mut impl Write,
) -> Result<()> {
    let dst = tree(root, id)?;
    if binding(&dst, id)?.is_some() {
        return protocol::write(out, &AgentReply::Source { path: dst });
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
        if total != length {
            return Err(Error::Invalid("source pack length mismatch".into()));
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
    }
    protocol::write(out, &AgentReply::Source { path: dst })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufReader;
    use std::os::unix::fs::MetadataExt;
    use std::os::unix::net::UnixStream;
    use std::time::Duration;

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
            let AgentReply::Source { path } = first else {
                panic!("missing published snapshot");
            };
            (path, asked, sent)
        })
    }

    #[test]
    fn cold_warm_and_new_revision_transfer_only_missing_source_bytes() {
        let tmp = tempfile::tempdir().unwrap();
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
}
