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
use sha2::{Digest, Sha256};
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

#[derive(Clone, Debug, Serialize, Deserialize)]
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
    let d = dir(root)?;
    let policy = lock(&d, "admit")?;
    policy.lock_shared()?;
    active(&d, &lock(&d, "slot")?)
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
    input: &mut impl BufRead,
    out: &mut impl Write,
) -> Result<Option<crate::snapshot::Snapshot>> {
    let tree = super::source_cache::tree(root, id)?;
    if tree.is_dir() {
        protocol::write(out, &AgentReply::PrefetchMissing { members: vec![] })?;
        return Ok(None);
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
    protocol::write(out, &AgentReply::PrefetchMissing { members })?;
    Ok(Some(snap))
}

// Readiness of policy notifications and SSH input is observed together.
// A policy update can interrupt a partially received packet with no more SSH bytes.
struct LiveInput<'a, R> {
    wire: &'a mut BufReader<R>,
    watch: OwnedFd,
    directory: &'a Path,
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
                return self.wire.read(data);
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
        let mut sum = Sha256::new();
        let mut chunk = [0u8; 65536];
        while data.len() < length {
            let n = (length - data.len()).min(chunk.len());
            let got = reader.read(&mut chunk[..n])?;
            if got == 0 {
                return Err(io::Error::from(io::ErrorKind::UnexpectedEof).into());
            }
            sum.update(&chunk[..got]);
            data.extend_from_slice(&chunk[..got]);
        }
        if format!("{:x}", sum.finalize()) != object.sha256 {
            return Err(Error::Conflict(
                "prefetch bytes differ from manifest".into(),
            ));
        }
        Ok(Self { object, data })
    }
}
fn available_ram() -> Option<u64> {
    fs::read_to_string("/proc/meminfo")
        .ok()?
        .lines()
        .find_map(|line| {
            line.strip_prefix("MemAvailable:")?
                .split_whitespace()
                .next()?
                .parse::<u64>()
                .ok()?
                .checked_mul(1024)
        })
}

pub(super) fn receive<R: Read + AsFd>(
    root: &Path,
    offer: &Offer,
    inventory: Option<&crate::snapshot::Snapshot>,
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
    let mut wire = LiveInput {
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
    let names: Vec<String> = serde_json::from_slice(&selectors.data)?;
    if names.is_empty() {
        return Err(Error::Invalid("empty prefetched selection".into()));
    }
    if !objects.is_empty() {
        let snap = inventory
            .ok_or_else(|| Error::Conflict("source inventory is missing at handoff".into()))?;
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
    }
    // Handoff linearizes while the slot is held. A later policy change only concerns
    // future buffers; the assigned worker now owns these bytes.
    drop(slot);
    super::source_cache::publish_received(root, inventory, &objects, reserve)?;
    super::agent::database(root)?.execute(
        "INSERT INTO claimed_blocks(token,binding,selectors,bytes) VALUES(?,?,?,?)",
        rusqlite::params![
            token,
            serde_json::to_string(&binding)?,
            serde_json::to_string(&names)?,
            bytes
        ],
    )?;
    protocol::write(
        out,
        &AgentReply::PrefetchClaimed {
            selectors: digest(&selectors.data),
            bytes,
        },
    )
}
