//! A single SSH data channel owns the future delivery in memory. All channels
//! for the same registered runner share the admission lock and its live policy.
use super::{AgentReply, Operation};
use crate::domain::{Artifact, BatchId, BlockId, HostId, SnapshotId, digest, is_digest};
use crate::{Error, Result, protocol};
use rustix::{
    event::{PollFd, PollFlags, poll},
    fs::inotify,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Binding {
    pub batch: BatchId,
    pub host: HostId,
    pub block: BlockId,
    pub snapshot: SnapshotId,
    pub adapter: String,
    pub repository: String,
    pub environment: String,
    pub focus_generation: u64,
    pub plan_generation: u64,
    pub selection_sha256: String,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Policy {
    pub revision: u64,
    pub enabled: bool,
    pub budget: u64,
}

impl Policy {
    fn allows(self, bytes: u64) -> bool {
        self.enabled && bytes <= self.budget
    }
}
impl From<crate::transfer::BlockLimits> for Policy {
    fn from(v: crate::transfer::BlockLimits) -> Self {
        Self {
            revision: v.revision,
            enabled: v.prefetch,
            budget: v.ram_bytes,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Offer {
    pub binding: Binding,
    pub token: String,
    pub policy: Policy,
    pub selection_bytes: u64,
    pub objects: Vec<Artifact>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reservation {
    pub binding: Binding,
    pub token: String,
    pub bytes: u64,
    pub buffered: bool,
}

fn dir(root: &Path) -> Result<PathBuf> {
    let d = root.join("prefetch-control");
    crate::service::create_state(&d)?;
    Ok(d)
}
fn lock(d: &Path, name: &str) -> Result<File> {
    Ok(File::options()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(d.join(name))?)
}
fn load_policy(d: &Path) -> Result<Option<Policy>> {
    match File::open(d.join("policy")) {
        Ok(f) => Ok(Some(serde_json::from_reader(f)?)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}
fn store_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let f = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    serde_json::to_writer(f.as_file(), value)?;
    f.persist(path).map_err(|e| e.error)?;
    Ok(())
}
fn current(d: &Path, proposed: Policy) -> Result<Policy> {
    if let Some(old) = load_policy(d)?
        && old.revision >= proposed.revision
    {
        return Ok(old);
    }
    store_json(&d.join("policy"), &proposed)?;
    Ok(proposed)
}

pub(super) fn status(root: &Path) -> Result<Option<Reservation>> {
    let directory = root.join("prefetch-control");
    let existing = |name: &str| -> io::Result<Option<File>> {
        match File::open(directory.join(name)) {
            Ok(f) => Ok(Some(f)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    };
    let Some(policy) = existing("admit")? else {
        return Ok(None);
    };
    policy.lock_shared()?;
    let Some(slot) = existing("slot")? else {
        return Ok(None);
    };
    active(&directory, &slot)
}
// The sender requests its receipt only after closing the transfer. Wait for
// that receiver to finish writing before reading its samples on another channel.
pub(super) fn await_observation(root: &Path, token: &str) -> Result<()> {
    let d = dir(root)?;
    let admission = lock(&d, "admit")?;
    admission.lock_shared()?;
    let slot = lock(&d, "slot")?;
    let wait = active(&d, &slot)?.is_some_and(|r| r.token == token);
    drop(admission);
    if wait {
        slot.lock_shared()?;
    }
    Ok(())
}
fn active(d: &Path, slot: &File) -> Result<Option<Reservation>> {
    match slot.try_lock() {
        Ok(()) => {
            slot.unlock()?;
            Ok(None)
        }
        Err(std::fs::TryLockError::WouldBlock) => Ok(Some(serde_json::from_reader(File::open(
            d.join("reservation"),
        )?)?)),
        Err(std::fs::TryLockError::Error(e)) => Err(e.into()),
    }
}
pub(super) fn apply_policy(root: &Path, proposed: Policy) -> Result<()> {
    let d = dir(root)?;
    let admission = lock(&d, "admit")?;
    admission.lock()?;
    let effective = current(&d, proposed)?;
    let slot = lock(&d, "slot")?;
    if active(&d, &slot)?.is_some_and(|r| !effective.allows(r.bytes)) {
        // The atomic policy rename wakes even a receiver stalled mid-object.
        // Admission remains closed until the exact old owner has freed its bytes.
        slot.lock()?;
    }
    Ok(())
}

pub(super) fn inventory(
    root: &Path,
    id: &SnapshotId,
    manifest_at_handoff: bool,
    input: &mut impl BufRead,
    out: &mut impl Write,
) -> Result<()> {
    let tree = super::source_cache::tree(root, id)?;
    if tree.is_dir() {
        return protocol::write(out, &AgentReply::PrefetchMissing { members: vec![] });
    }
    if !manifest_at_handoff {
        return protocol::write(out, &AgentReply::PrefetchSkipped);
    }
    protocol::write(out, &AgentReply::SendManifest)?;
    let snap: crate::snapshot::Snapshot = protocol::read(input)?.ok_or(Error::Closed)?;
    snap.check()?;
    if snap.id != *id {
        return Err(Error::Conflict("wrong inventory snapshot".into()));
    }
    let mut seen = BTreeSet::new();
    let mut members = vec![];
    for (index, m) in snap.manifest.files.values().enumerate() {
        if seen.insert(&m.digest)
            && !fs::metadata(root.join("code-cache/objects").join(&m.digest))
                .is_ok_and(|v| v.is_file() && v.len() == m.length)
        {
            members.push(index);
        }
    }
    protocol::write(out, &AgentReply::PrefetchMissing { members })
}

// Readiness of policy notifications and SSH input is observed together.
// A policy update can interrupt a partially received packet with no more SSH bytes.
struct LiveInput<'a, R> {
    wire: &'a mut BufReader<R>,
    watch: OwnedFd,
    directory: &'a Path,
    received: Option<&'a std::cell::Cell<u64>>,
    bytes: u64,
}
impl<R: Read + AsFd> Read for LiveInput<'_, R> {
    fn read(&mut self, data: &mut [u8]) -> io::Result<usize> {
        if data.is_empty() {
            return Ok(0);
        }
        loop {
            let buffered = !self.wire.buffer().is_empty();
            let mut fds = [
                PollFd::new(&self.watch, PollFlags::IN),
                PollFd::new(self.wire.get_ref(), PollFlags::IN),
            ];
            let zero = rustix::time::Timespec {
                tv_sec: 0,
                tv_nsec: 0,
            };
            match poll(&mut fds, buffered.then_some(&zero)) {
                Err(rustix::io::Errno::INTR) => continue,
                other => {
                    other.map_err(io::Error::from)?;
                }
            }
            if !fds[0].revents().is_empty() {
                let mut events = [0u8; 4096];
                rustix::io::read(&self.watch, &mut events[..]).map_err(io::Error::from)?;
                if !load_policy(self.directory)
                    .map_err(io::Error::other)?
                    .is_some_and(|p| p.allows(self.bytes))
                {
                    return Err(io::Error::new(
                        io::ErrorKind::ConnectionAborted,
                        "prefetch cancelled by live policy",
                    ));
                }
            }
            if buffered || !fds[1].revents().is_empty() {
                let n = self.wire.read(data)?;
                if let Some(counter) = self.received {
                    counter.set(counter.get() + n as u64);
                }
                return Ok(n);
            }
        }
    }
}

pub(crate) struct Received {
    pub(crate) object: Artifact,
    pub(crate) data: Vec<u8>,
}
impl Received {
    fn read(object: Artifact, reader: &mut impl Read) -> Result<Self> {
        let length =
            usize::try_from(object.length).map_err(|_| Error::Invalid("prefetch size".into()))?;
        let mut data = Vec::new();
        data.try_reserve_exact(length)
            .map_err(|_| Error::Conflict("prefetch memory unavailable".into()))?;
        let (actual, hash) =
            crate::payload::copy_hashed(&mut reader.take(object.length), &mut data, |_| {})?;
        if actual != object.length {
            return Err(io::Error::from(io::ErrorKind::UnexpectedEof).into());
        }
        if hash != object.sha256 {
            return Err(Error::Conflict(
                "prefetch bytes differ from manifest".into(),
            ));
        }
        Ok(Self { object, data })
    }
}
fn cgroup_headroom(root: &Path, relative: &Path) -> Option<u64> {
    if relative
        .components()
        .any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        return None;
    }
    let mut available = None;
    let leaf = root.join(relative);
    for group in leaf.ancestors().take_while(|p| p.starts_with(root)) {
        let usage = |file: &str| {
            fs::read_to_string(group.join(file))
                .ok()?
                .trim()
                .parse::<u64>()
                .ok()
        };
        if let Some(limit) = usage("memory.max")
            && let Some(used) = usage("memory.current")
        {
            let remaining = limit.saturating_sub(used);
            available = Some(available.map_or(remaining, |old: u64| old.min(remaining)));
        }
    }
    available
}

pub(super) fn available_ram() -> Option<u64> {
    let host = fs::read_to_string("/proc/meminfo").ok().and_then(|raw| {
        raw.lines().find_map(|line| {
            line.strip_prefix("MemAvailable:")?
                .split_whitespace()
                .next()?
                .parse::<u64>()
                .ok()?
                .checked_mul(1024)
        })
    });
    let group = fs::read_to_string("/proc/self/cgroup")
        .ok()
        .and_then(|raw| {
            let path = raw.lines().find_map(|line| line.strip_prefix("0::/"))?;
            cgroup_headroom(Path::new("/sys/fs/cgroup"), Path::new(path))
        });
    host.into_iter().chain(group).min()
}

pub(super) fn receive<R: Read + AsFd>(
    root: &Path,
    offer: &Offer,
    profile_owner: Option<&str>,
    manifest_at_handoff: bool,
    input: &mut BufReader<R>,
    out: &mut impl Write,
) -> Result<()> {
    if !is_digest(offer.binding.snapshot.as_str())
        || !is_digest(&offer.binding.selection_sha256)
        || offer.objects.iter().any(|o| !is_digest(&o.sha256))
    {
        return Err(Error::Invalid("invalid prefetch manifest".into()));
    }
    let bytes = offer
        .objects
        .iter()
        .try_fold(offer.selection_bytes, |n, o| n.checked_add(o.length))
        .ok_or_else(|| Error::Invalid("prefetch length overflow".into()))?;
    let d = dir(root)?;
    let admission = lock(&d, "admit")?;
    admission.lock()?;
    let policy = current(&d, offer.policy)?;
    let slot = lock(&d, "slot")?;
    if !policy.allows(bytes) || available_ram().is_some_and(|n| bytes > n) {
        return protocol::write(out, &AgentReply::PrefetchSkipped);
    }
    match slot.try_lock() {
        Ok(()) => (),
        Err(std::fs::TryLockError::WouldBlock) => {
            return protocol::write(out, &AgentReply::PrefetchSkipped);
        }
        Err(std::fs::TryLockError::Error(e)) => return Err(e.into()),
    }
    let watch = inotify::init(inotify::CreateFlags::CLOEXEC).map_err(io::Error::from)?;
    inotify::add_watch(&watch, &d, inotify::WatchFlags::MOVED_TO).map_err(io::Error::from)?;
    let mut reservation = Reservation {
        binding: offer.binding.clone(),
        token: offer.token.clone(),
        bytes,
        buffered: false,
    };
    store_json(&d.join("reservation"), &reservation)?;
    drop(admission);
    // Variables owning payloads are dropped before the locked slot on all early returns.
    let mut trace = super::profiling::BufferObservation::new(root, profile_owner, &offer.token);
    let mut wire = LiveInput {
        received: Some(&trace.received),
        wire: input,
        watch,
        directory: &d,
        bytes,
    };
    protocol::write(out, &AgentReply::PrefetchData)?;
    let selectors = Received::read(
        Artifact {
            sha256: offer.binding.selection_sha256.clone(),
            length: offer.selection_bytes,
        },
        &mut wire,
    )?;
    let mut objects = Vec::with_capacity(offer.objects.len());
    for object in &offer.objects {
        objects.push(Received::read(object.clone(), &mut wire)?);
    }
    trace.buffered_at = Some(crate::clock::monotonic_nanos());
    wire.received = None;
    reservation.buffered = true;
    store_json(&d.join("reservation"), &reservation)?;
    protocol::write(out, &AgentReply::Buffered { bytes })?;
    let mut control = BufReader::new(wire);
    let Some(Operation::ClaimPrefetch {
        binding,
        token,
        reserve,
    }) = protocol::read(&mut control)?
    else {
        return Ok(());
    };
    if token != offer.token
        || binding != offer.binding
        || !load_policy(&d)?.is_some_and(|p| p.allows(bytes))
    {
        return protocol::write(out, &AgentReply::PrefetchSkipped);
    }
    drop(control);
    let names: Vec<String> = serde_json::from_slice(&selectors.data)?;
    if names.is_empty() {
        return Err(Error::Invalid("empty prefetched selection".into()));
    }
    let needs_source =
        !objects.is_empty() || !super::source_cache::tree(root, &binding.snapshot)?.is_dir();
    if needs_source && !manifest_at_handoff {
        return protocol::write(out, &AgentReply::PrefetchSkipped);
    }
    // Dropping the host reservation transfers ownership of these bytes. An incoming
    // policy update can no longer interrupt verification for this assigned worker.
    drop(slot);
    let inventory = if needs_source {
        protocol::write(out, &AgentReply::SendManifest)?;
        let snap: crate::snapshot::Snapshot = protocol::read(input)?.ok_or(Error::Closed)?;
        snap.check()?;
        if snap.id != binding.snapshot || snap.manifest.source != binding.repository {
            return Err(Error::Conflict(
                "handoff source differs from inventory".into(),
            ));
        }
        let files = snap
            .manifest
            .files
            .values()
            .map(|m| (&m.digest, m.length))
            .collect::<BTreeSet<_>>();
        if objects
            .iter()
            .any(|r| !files.contains(&(&r.object.sha256, r.object.length)))
        {
            return Err(Error::Conflict("prefetched object outside snapshot".into()));
        }
        Some(snap)
    } else {
        None
    };
    super::source_cache::publish_received(root, inventory.as_ref(), &objects, reserve)?;
    // The slot no longer protects this handoff. A different SSH session can
    // request its receipt immediately after the following reply.
    let db = super::agent::database(root)?;
    super::writer::change(
        &db,
        super::writer::Change::Claim(
            token.to_owned(),
            serde_json::to_string(&binding)?,
            serde_json::to_string(&names)?,
            bytes,
            trace.handoff(&db)?,
        ),
    )?;
    trace.handed_off = true;
    protocol::write(
        out,
        &AgentReply::PrefetchClaimed {
            selectors: digest(&selectors.data),
            bytes,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefetch_verifies_each_received_byte_once_and_leaves_the_next_frame_unread() {
        use crate::payload::observation::measure;
        let correct = vec![b'c'; 140_000];
        let object = Artifact {
            sha256: digest(&correct),
            length: correct.len() as u64,
        };
        let scenarios = [
            correct.clone(),
            vec![b'x'; correct.len()],
            correct[1..].to_vec(),
        ];
        for (i, mut bytes) in scenarios.into_iter().enumerate() {
            if i == 0 {
                bytes.push(b'Z');
            }
            let mut input = bytes.as_slice();
            let (result, observed) = measure(|| Received::read(object.clone(), &mut input));
            assert_eq!(observed.read, bytes.len().min(correct.len()));
            assert_eq!(observed.read, observed.hashed);
            assert_eq!(observed.passes, 1);
            if i == 0 {
                assert_eq!(result.unwrap().data, correct);
                assert_eq!(input, b"Z");
            } else {
                assert!(result.is_err());
            }
        }
    }

    #[test]
    fn remaining_memory_includes_a_more_restrictive_ancestor() {
        let root = tempfile::tempdir().unwrap();
        let parent = root.path().join("service");
        let leaf = parent.join("runner");
        fs::create_dir_all(&leaf).unwrap();
        fs::write(parent.join("memory.max"), "2048\n").unwrap();
        fs::write(parent.join("memory.current"), "1700\n").unwrap();
        fs::write(leaf.join("memory.max"), "max\n").unwrap();
        assert_eq!(
            cgroup_headroom(root.path(), Path::new("service/runner")),
            Some(348)
        );
        fs::write(leaf.join("memory.max"), "512\n").unwrap();
        fs::write(leaf.join("memory.current"), "600\n").unwrap();
        assert_eq!(
            cgroup_headroom(root.path(), Path::new("service/runner")),
            Some(0)
        );
    }
}
