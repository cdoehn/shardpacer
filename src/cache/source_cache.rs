//! Host-local verified source objects and atomic checkouts shared by runner slots.
use crate::artifacts::Objects;
use crate::domain::{Artifact, SnapshotId, Start, digest, is_digest};
use crate::runner::{AgentReply, SourceBytes};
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
    #[serde(default)]
    distinct_bytes: Option<u64>,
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

impl Binding {
    fn warm_bytes(&self) -> SourceBytes {
        SourceBytes {
            transferred: 0,
            reused: self.distinct_bytes.expect("validated binding"),
            hits: self
                .members
                .values()
                .filter_map(|(_, hash)| hash.as_ref())
                .collect::<BTreeSet<_>>()
                .len() as u64,
            misses: 0,
        }
    }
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

pub(crate) fn tree(root: &Path, id: &SnapshotId) -> Result<PathBuf> {
    if !is_digest(id.as_str()) {
        return Err(Error::Invalid("invalid cached snapshot id".into()));
    }
    Ok(root
        .join("code-cache/snapshots")
        .join(id.as_str())
        .join("tree"))
}

fn cached_checkout(root: &Path, path: &Path, id: &SnapshotId) -> Result<bool> {
    if !path.starts_with(root.join("code-cache/snapshots")) {
        return Ok(false);
    }
    if path != tree(root, id)? {
        return Err(Error::Conflict(
            "checkout belongs to another snapshot".into(),
        ));
    }
    Ok(true)
}

pub(crate) fn pin_checkout(root: &Path, path: &Path, id: &SnapshotId) -> Result<Option<File>> {
    if !cached_checkout(root, path, id)? {
        return Ok(None);
    }
    let pin = super::space::pin(root, id)?;
    if !path.is_dir() {
        return Err(Error::Conflict("cached source is missing".into()));
    }
    Ok(Some(pin))
}

fn load_binding(tree: &Path, id: &SnapshotId) -> Result<Option<Binding>> {
    let file = match File::open(tree.with_file_name("binding")) {
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
        other => other?,
    };
    let saved: Binding = serde_json::from_reader(file)?;
    if saved.snapshot != *id || !tree.is_dir() {
        return Err(Error::Conflict(
            "cached source binding does not match the requested snapshot".into(),
        ));
    }
    Ok(Some(saved))
}

fn binding(tree: &Path, id: &SnapshotId) -> Result<Option<Binding>> {
    let Some(mut saved) = load_binding(tree, id)? else {
        return Ok(None);
    };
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
        // Revalidate metadata changes, including changes to legacy link counts.
        loop {
            let Some(expected) = hash.as_ref().filter(|_| current.mode == stamp.mode) else {
                return Err(Error::Conflict("published source tree changed".into()));
            };
            if &crate::runner::agent::file_artifact(&path)?.sha256 != expected {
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
    if saved.distinct_bytes.is_none() {
        saved.distinct_bytes = Some(sum_bytes(objects_in_tree(tree, &saved)?.into_values())?);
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
    // Older versions published hard links. Rebuild once from the verified
    // object store under the normal publication lock and space reservation.
    Ok(tree
        .with_file_name("checkout-bytes")
        .is_file()
        .then_some(saved))
}

// Includes the raw bytes of symbolic links and of executable variants. Those objects
// do not necessarily share an inode with their representation in the published tree.
pub(crate) fn contents(dir: &Path, id: &SnapshotId) -> Result<BTreeSet<String>> {
    let tree = dir.join("tree");
    let saved = load_binding(&tree, id)?
        .ok_or_else(|| Error::Conflict("missing snapshot inventory binding".into()))?;
    Ok(objects_in_tree(&tree, &saved)?.into_keys().collect())
}

fn objects_in_tree(tree: &Path, saved: &Binding) -> Result<BTreeMap<String, u64>> {
    let mut objects = BTreeMap::new();
    for (name, (stamp, hash)) in &saved.members {
        if !name
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
        {
            return Err(Error::Conflict("invalid snapshot inventory path".into()));
        }
        if let Some(hash) = hash {
            if !is_digest(hash) {
                return Err(Error::Conflict("invalid snapshot inventory object".into()));
            }
            objects.insert(hash.clone(), stamp.size);
        } else if stamp.mode & 0o170000 == 0o120000 {
            objects.insert(
                digest(
                    fs::read_link(tree.join(name))?
                        .as_os_str()
                        .as_encoded_bytes(),
                ),
                stamp.size,
            );
        }
    }
    Ok(objects)
}

pub(crate) fn bound(root: &Path, checkout: &Path, grant: &Start) -> Result<bool> {
    let id = &grant.snapshot_id;
    if !cached_checkout(root, checkout, id)? {
        return Ok(false);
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

/// A checkout is shared read-only by every slot, never by hard link with
/// another path. Reflinks share extents without exposing cache link counts.
fn publish(
    snapshot: &Snapshot,
    objects: &Objects,
    target: &Path,
    distinct_bytes: u64,
) -> Result<()> {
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
            mode => objects.checkout(&member.digest, &path, mode)?,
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
    let view_bytes = sum_bytes(
        snapshot
            .manifest
            .files
            .values()
            .filter(|m| m.mode != 0o120000)
            .map(|m| m.length),
    )?;
    let size = File::create(tmp.path().join("checkout-bytes"))?;
    writeln!(&size, "{view_bytes}")?;
    size.sync_all()?;
    let saved = Binding {
        snapshot: snapshot.id.clone(),
        source: snapshot.manifest.source.clone(),
        manifest_sha256: digest(&serde_json::to_vec(&snapshot.identity_manifest())?),
        distinct_bytes: Some(distinct_bytes),
        members,
    };
    let raw = File::create(tmp.path().join("manifest"))?;
    serde_json::to_writer(&raw, snapshot)?;
    raw.sync_all()?;
    let file = File::create(tmp.path().join("binding"))?;
    serde_json::to_writer(&file, &saved)?;
    file.sync_all()?;
    File::open(tmp.path())?.sync_all()?;
    if target.exists() {
        // Replace a validated pre-1.0.2 hard-link checkout in one operation.
        // Old readers retain their view until the new checkout is published.
        let old = load_binding(&target.join("tree"), &snapshot.id)?
            .ok_or_else(|| Error::Conflict("missing legacy snapshot binding".into()))?;
        if target.join("checkout-bytes").exists()
            || old.source != saved.source
            || old.manifest_sha256 != saved.manifest_sha256
        {
            return Err(Error::Conflict(
                "unexpected checkout during publication".into(),
            ));
        }
        rustix::fs::renameat_with(
            rustix::fs::CWD,
            tmp.path(),
            rustix::fs::CWD,
            target,
            rustix::fs::RenameFlags::EXCHANGE,
        )
        .map_err(std::io::Error::from)?;
    } else {
        fs::rename(tmp.path(), target)?;
    }
    File::open(parent)?.sync_all()?;
    Ok(())
}

struct Selection {
    members: Vec<usize>,
    missing: Vec<Artifact>,
    space: u64,
    bytes: SourceBytes,
}

impl Selection {
    /// Publish verified objects as they arrive. A partial delivery can warm the
    /// object cache, but only a complete selection can publish a checkout.
    fn provision(
        &self,
        snapshot: &Snapshot,
        objects: &Objects,
        target: &Path,
        mut receive: impl FnMut(&Artifact) -> Result<bool>,
    ) -> Result<()> {
        let mut complete = true;
        for object in &self.missing {
            if !receive(object)? {
                complete = false;
            }
        }
        if complete {
            publish(
                snapshot,
                objects,
                target,
                self.bytes.transferred + self.bytes.reused,
            )?;
        }
        Ok(())
    }
}

fn sum_bytes(mut lengths: impl Iterator<Item = u64>) -> Result<u64> {
    lengths
        .try_fold(0u64, u64::checked_add)
        .ok_or_else(|| Error::Invalid("source storage size overflow".into()))
}

fn missing_objects(
    snap: &Snapshot,
    objects: &Objects,
    length: u64,
    resume: bool,
    reserve: u64,
) -> Result<Selection> {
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
    let checkout = sum_bytes(
        snap.manifest
            .files
            .values()
            .filter(|m| m.mode != 0o120000)
            .map(|m| m.length),
    )?;
    let transferred = sum_bytes(missing.iter().map(|a| a.length))?;
    let misses = missing.len() as u64;
    let hits = known.len() as u64 - misses;
    let distinct = sum_bytes(known.into_values())?;
    // Already allocated data counts only when the negotiated transfer writes
    // back to that same staging file. The detached checkout still needs space.
    let mut space = checkout.saturating_add(reserve);
    for object in &missing {
        let needed = if resume && object.length > crate::artifacts::parts::PART {
            objects.additional_bytes(object)?
        } else {
            object.length
        };
        space = space.saturating_add(needed);
    }
    if total != length {
        return Err(Error::Invalid("source pack length mismatch".into()));
    }
    Ok(Selection {
        members,
        missing,
        space,
        bytes: SourceBytes {
            hits,
            misses,
            transferred,
            reused: distinct - transferred,
        },
    })
}

pub(crate) fn publish_received(
    root: &Path,
    snapshot: Option<&Snapshot>,
    received: &[crate::runner::prefetch::Received],
    reserve: u64,
) -> Result<()> {
    let Some(snap) = snapshot else {
        return Ok(());
    };
    let dst = tree(root, &snap.id)?;
    let _pin = super::space::pin(root, &snap.id)?;
    let cache = root.join("code-cache");
    let _lock = publication_lock(&cache, &snap.id)?;
    if binding(&dst, &snap.id)?.is_some() {
        return Ok(());
    }
    let objects = Objects::open(&cache)?;
    let _transfer = super::space::transfer(root)?;
    let length = sum_bytes(snap.manifest.files.values().map(|m| m.length))?;
    let selection = missing_objects(snap, &objects, length, false, reserve)?;
    if crate::runner::sandbox::free_bytes(root)? < selection.space {
        return Err(Error::Conflict("disk_reserve".into()));
    }
    let available: BTreeMap<_, _> = received.iter().map(|r| (&r.object.sha256, r)).collect();
    selection.provision(snap, &objects, dst.parent().unwrap(), |object| {
        let Some(data) = available.get(&object.sha256) else {
            return Ok(false);
        };
        if data.object.length != object.length {
            return Err(Error::Conflict("incorrect prefetched object length".into()));
        }
        objects.publish_prefetched(data, fs::Permissions::from_mode(0o644))?;
        Ok(true)
    })
}

#[cfg(test)]
pub(crate) fn receive(
    root: &Path,
    id: &SnapshotId,
    metadata_length: u64,
    length: u64,
    reservation: Option<&crate::runner::SourceReservation>,
    input: &mut impl BufRead,
    out: &mut impl Write,
) -> Result<File> {
    receive_wire(
        root,
        id,
        metadata_length,
        length,
        SourceWire {
            reservation,
            packet_limit: None,
            parts: false,
            reserve: 0,
            input,
        },
        out,
    )
}

pub(crate) struct SourceWire<'a, R> {
    pub reservation: Option<&'a crate::runner::SourceReservation>,
    pub packet_limit: Option<u64>,
    pub parts: bool,
    pub reserve: u64,
    pub input: &'a mut R,
}

pub(crate) fn receive_wire(
    root: &Path,
    id: &SnapshotId,
    metadata_length: u64,
    length: u64,
    wire: SourceWire<'_, impl BufRead>,
    out: &mut impl Write,
) -> Result<File> {
    let dst = tree(root, id)?;
    let pin = super::space::pin(root, id)?;
    let mut db = crate::runner::agent::database(root)?;
    let reservation = wire.reservation;
    if let Some(record) = reservation {
        super::space::reserve(&mut db, id, record)?;
    }
    let bytes = if let Some(saved) = binding(&dst, id)? {
        let manifest = dst.with_file_name("manifest");
        if wire.packet_limit.is_some() && !manifest.is_file() {
            protocol::write(out, &AgentReply::SendManifest)?;
            let mut raw = wire.input.take(metadata_length);
            let snap: Snapshot = serde_json::from_reader(&mut raw)?;
            if raw.limit() != 0 || snap.id != *id {
                return Err(Error::Conflict("wrong cached manifest".into()));
            }
            snap.check()?;
            let dir = manifest.parent().unwrap();
            let temp = tempfile::NamedTempFile::new_in(dir)?;
            serde_json::to_writer(temp.as_file(), &snap)?;
            temp.as_file().sync_all()?;
            temp.persist(&manifest).map_err(|e| e.error)?;
            File::open(dir)?.sync_all()?;
        }
        saved.warm_bytes()
    } else {
        materialize(root, id, &dst, metadata_length, length, wire, out)?
    };
    crate::runner::writer::change(&db, crate::runner::writer::Change::Source(bytes))?;
    protocol::write(
        out,
        &AgentReply::Source {
            path: dst,
            reservation: reservation.map(|r| r.token.clone()),
            bytes: Some(bytes),
        },
    )?;
    Ok(pin)
}

fn publication_lock(cache: &Path, id: &SnapshotId) -> Result<File> {
    crate::service::create_state(cache)?;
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
    Ok(lock)
}

fn materialize(
    root: &Path,
    id: &SnapshotId,
    dst: &Path,
    metadata_length: u64,
    length: u64,
    wire: SourceWire<'_, impl BufRead>,
    out: &mut impl Write,
) -> Result<SourceBytes> {
    let SourceWire {
        reservation,
        packet_limit,
        parts,
        reserve,
        input,
    } = wire;
    let resume = parts && packet_limit.is_some();
    let cache = root.join("code-cache");
    let _lock = publication_lock(&cache, id)?;
    if let Some(saved) = binding(dst, id)? {
        return Ok(saved.warm_bytes());
    }
    protocol::write(out, &AgentReply::SendManifest)?;
    let mut metadata = input.take(metadata_length);
    let snap: Snapshot = serde_json::from_reader(&mut metadata)?;
    if metadata.limit() != 0 || snap.id != *id {
        return Err(Error::Conflict("incorrect source envelope".into()));
    }
    snap.check()?;
    let objects = Objects::open(&cache)?;
    let mut transferring = super::space::transfer(root)?;
    let mut selection = missing_objects(&snap, &objects, length, resume, reserve)?;
    let _demand;
    if crate::runner::sandbox::free_bytes(root)? < selection.space {
        _demand = super::space::demand(root, snap.manifest.files.values().map(|m| &m.digest))?;
        drop(transferring);
        super::space::require_for_transfer(root, selection.space)?;
        transferring = super::space::transfer(root)?;
        selection = missing_objects(&snap, &objects, length, resume, reserve)?;
        if crate::runner::sandbox::free_bytes(root)? < selection.space {
            return Err(Error::Conflict("disk_reserve".into()));
        }
    }
    let members = std::mem::take(&mut selection.members);
    if let Some(maximum) = packet_limit
        && parts
        && selection
            .missing
            .iter()
            .any(|o| o.length > crate::artifacts::parts::PART)
    {
        // Preserve the reservation across a lost SSH process, until the
        // next offer releases it or a complete checkout takes ownership.
        let claim = reservation
            .map(|r| {
                super::space::claim_parts(
                    root,
                    &r.token,
                    snap.manifest.files.values().map(|m| &m.digest),
                )
            })
            .transpose()?;
        protocol::write(out, &AgentReply::MissingParts { members })?;
        let wire = crate::artifacts::parts::Wire {
            maximum,
            stream: None,
        };
        let mut saved = 0;
        selection.provision(&snap, &objects, dst.parent().unwrap(), |object| {
            let mode = Some(fs::Permissions::from_mode(0o644));
            if object.length > crate::artifacts::parts::PART {
                saved += object.length - objects.receive_parts(object, &wire, input, out, mode)?;
            } else {
                let mut packets =
                    crate::transport::packets::PacketReader::new(input, maximum, object.length);
                objects.receive_with_permissions(object, &mut packets, mode)?;
            }
            Ok(true)
        })?;
        if let Some(path) = claim {
            fs::remove_file(path)?;
        }
        selection.bytes.transferred -= saved;
        selection.bytes.reused += saved;
        return Ok(selection.bytes);
    }
    let missing = if packet_limit.is_some() {
        AgentReply::MissingPackets { members }
    } else {
        AgentReply::MissingSource { members }
    };
    protocol::write(out, &missing)?;
    let mut packets;
    let mut stream: &mut dyn Read = if let Some(limit) = packet_limit {
        packets =
            crate::transport::packets::PacketReader::new(input, limit, selection.bytes.transferred);
        &mut packets
    } else {
        input
    };
    selection.provision(&snap, &objects, dst.parent().unwrap(), |object| {
        objects.receive_with_permissions(
            object,
            &mut stream,
            Some(fs::Permissions::from_mode(0o644)),
        )?;
        Ok(true)
    })?;
    drop(transferring);
    Ok(selection.bytes)
}

#[cfg(test)]
mod tests;
