//! Observations from the runner's workspace volume. Only the monitor channel
//! requests inventories; dispatch and result delivery never traverse the workspace.
use super::{prefetch, sandbox};
use crate::{Result, domain::is_digest};
use rusqlite::{Connection, OptionalExtension};
use rustix::fs::{self, AtFlags, Dir, FileType, Mode, OFlags};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs::File;
use std::io::{self, ErrorKind};
use std::os::unix::fs::MetadataExt;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CacheUsage {
    pub bytes: u64,
    pub hits: u64,
    pub misses: u64,
    pub transferred_bytes: u64,
    pub saved_ssh_bytes: u64,
    pub evictions: u64,
    pub pinned_snapshots: u64,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct BytecodeUsage {
    pub bytes: u64,
    pub hits: u64,
    pub misses: u64,
    pub recompilations: u64,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Resources {
    #[serde(default)]
    pub cpu_threads: Option<usize>,
    #[serde(default)]
    pub(crate) clock_domain: Option<String>,
    #[serde(default)]
    pub database: crate::storage::health::DatabaseStats,
    pub free_disk_bytes: u64,
    pub available_ram_bytes: Option<u64>,
    pub code_cache: CacheUsage,
    pub bytecode: BytecodeUsage,
    pub prefetch: Option<prefetch::Reservation>,
    pub workspace_bytes: u64,
    pub unacknowledged_results: u64,
    pub unacknowledged_required_bytes: u64,
    pub optional_spool_bytes: u64,
}

// Traverse directory descriptors so a running test can replace a directory by
// a symlink without redirecting the observation outside its private tree.
fn usage(path: &Path, seen: &mut BTreeSet<(u64, u64)>) -> io::Result<u64> {
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let transient = |e: rustix::io::Errno| {
        matches!(
            e,
            rustix::io::Errno::NOENT
                | rustix::io::Errno::NOTDIR
                | rustix::io::Errno::LOOP
                | rustix::io::Errno::ACCESS
        )
    };
    let initial = match fs::open(path, flags, Mode::empty()) {
        Ok(fd) => fd,
        Err(e) if transient(e) => return Ok(0),
        Err(e) => return Err(e.into()),
    };
    let mut dirs = vec![Dir::new(initial)?];
    let mut bytes = 0u64;
    while let Some(dir) = dirs.last_mut() {
        let Some(entry) = dir.next() else {
            dirs.pop();
            continue;
        };
        let entry = entry?;
        let name = entry.file_name();
        if matches!(name.to_bytes(), b"." | b"..") {
            continue;
        }
        let fd = dir.fd()?;
        let stat = match fs::statat(fd, name, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(st) => st,
            Err(e) if transient(e) => continue,
            Err(e) => return Err(e.into()),
        };
        match FileType::from_raw_mode(stat.st_mode) {
            FileType::Directory => match fs::openat(fd, name, flags, Mode::empty()) {
                Ok(child) => dirs.push(Dir::new(child)?),
                Err(e) if transient(e) => {}
                Err(e) => return Err(e.into()),
            },
            FileType::RegularFile if seen.insert((stat.st_dev, stat.st_ino)) => {
                bytes = bytes.saturating_add(stat.st_size.max(0) as u64);
            }
            _ => {}
        }
    }
    Ok(bytes)
}
fn entries(path: &Path) -> io::Result<Vec<std::fs::DirEntry>> {
    match path.read_dir() {
        Ok(v) => v.collect(),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(e),
    }
}
#[derive(PartialEq, Eq)]
struct DirectoryVersion(u64, u64, i64, i64);
fn directory_version(path: &Path) -> io::Result<Option<DirectoryVersion>> {
    match std::fs::symlink_metadata(path) {
        Ok(m) => Ok(Some(DirectoryVersion(
            m.dev(),
            m.ino(),
            m.ctime(),
            m.ctime_nsec(),
        ))),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
#[derive(Default)]
pub(super) struct Inventory {
    published: Option<([Option<DirectoryVersion>; 2], u64)>,
}
impl Inventory {
    // Published content-addressed objects are immutable. Renaming or unlinking one
    // invalidates its parent directory's version. In-progress transfers have different names.
    fn payload_bytes(&mut self, cache: &Path) -> io::Result<u64> {
        let directories = [cache.join("objects"), cache.join("executables")];
        let versions = || -> io::Result<_> {
            Ok([
                directory_version(&directories[0])?,
                directory_version(&directories[1])?,
            ])
        };
        let before = versions()?;
        if let Some((old, size)) = &self.published
            && old == &before
        {
            return Ok(*size);
        }
        let mut seen = BTreeSet::new();
        let mut bytes = 0u64;
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        for path in &directories {
            let fd = match fs::open(path, flags, Mode::empty()) {
                Ok(fd) => fd,
                Err(
                    rustix::io::Errno::NOENT | rustix::io::Errno::NOTDIR | rustix::io::Errno::LOOP,
                ) => continue,
                Err(e) => return Err(e.into()),
            };
            for entry in Dir::read_from(&fd)? {
                let name = entry?;
                if !name.file_name().to_str().is_ok_and(is_digest) {
                    continue;
                }
                let st = match fs::statat(&fd, name.file_name(), AtFlags::SYMLINK_NOFOLLOW) {
                    Ok(st) => st,
                    Err(rustix::io::Errno::NOENT) => continue,
                    Err(e) => return Err(e.into()),
                };
                if FileType::from_raw_mode(st.st_mode) == FileType::RegularFile
                    && seen.insert((st.st_dev, st.st_ino))
                {
                    bytes = bytes.saturating_add(st.st_size.max(0) as u64);
                }
            }
        }
        self.published = (versions()? == before).then_some((before, bytes));
        Ok(bytes)
    }
    pub(super) fn observe(&mut self, root: &Path, db: &Connection) -> Result<Resources> {
        let mut v = Resources {
            cpu_threads: std::thread::available_parallelism().ok().map(usize::from),
            clock_domain: crate::clock::Clock::linux()
                .ok()
                .map(|clock| clock.domain().to_owned()),
            database: super::writer::stats(root),
            free_disk_bytes: sandbox::free_bytes(root)?,
            ..Default::default()
        };
        v.available_ram_bytes = prefetch::available_ram();
        let cache = root.join("code-cache");
        v.code_cache.bytes = self.payload_bytes(&cache)?;
        let mut bytecode = BTreeSet::new();
        for entry in entries(&cache.join("snapshots"))? {
            if entry.file_type()?.is_dir() && entry.file_name().to_str().is_some_and(is_digest) {
                // Logical checkout bytes are additional to the distinct
                // transfer objects, even if the filesystem shares extents.
                match std::fs::read_to_string(entry.path().join("checkout-bytes")) {
                    Ok(raw) => {
                        let size = raw.trim().parse::<u64>().map_err(|_| {
                            io::Error::new(
                                io::ErrorKind::InvalidData,
                                "invalid checkout byte count",
                            )
                        })?;
                        v.code_cache.bytes = v.code_cache.bytes.saturating_add(size);
                    }
                    Err(e) if e.kind() == io::ErrorKind::NotFound => (),
                    Err(e) => return Err(e.into()),
                }
                v.bytecode.bytes = v
                    .bytecode
                    .bytes
                    .saturating_add(usage(&entry.path().join("bytecode"), &mut bytecode)?);
            }
        }
        let mut work = BTreeSet::new();
        let mut optional = BTreeSet::new();
        for item in entries(root)? {
            let name = item.file_name();
            let name = name.to_string_lossy();
            if name.starts_with("attempt-") {
                v.workspace_bytes = v
                    .workspace_bytes
                    .saturating_add(usage(&item.path(), &mut work)?);
            }
            if name.starts_with("optional-") {
                v.optional_spool_bytes = v
                    .optional_spool_bytes
                    .saturating_add(usage(&item.path(), &mut optional)?);
            }
        }
        v.prefetch = prefetch::status(root)?;
        let tx = db.unchecked_transaction()?;
        if let Some((sent, saved)) = tx
            .query_row(
                "SELECT transferred,reused FROM source_cache_bytes WHERE id=1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
        {
            v.code_cache.transferred_bytes = sent;
            v.code_cache.saved_ssh_bytes = saved;
        }
        if let Some((hits, misses, evictions)) = tx
            .query_row(
                "SELECT hits,misses,evictions FROM source_cache_counts WHERE id=1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?
        {
            v.code_cache.hits = hits;
            v.code_cache.misses = misses;
            v.code_cache.evictions = evictions;
        }
        if tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='snapshot_bytecode_stats')",
            [],
            |r| r.get::<_, bool>(0),
        )? && let Some((hits, misses, compiled)) = tx
            .query_row(
                "SELECT hits,misses,recompilations FROM snapshot_bytecode_stats WHERE id=1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?
        {
            v.bytecode.hits = hits;
            v.bytecode.misses = misses;
            v.bytecode.recompilations = compiled;
        }
        let mut pins=tx.prepare("SELECT snapshot FROM cache_reservations UNION SELECT json_extract(grant,'$.snapshot_id') FROM jobs WHERE phase!='released' AND leader IS NULL")?
        .query_map([],|r|r.get::<_,String>(0))?.collect::<rusqlite::Result<BTreeSet<_>>>()?;
        for entry in entries(&cache.join("pins"))? {
            let id = entry.file_name();
            let Some(id) = id.to_str().filter(|n| is_digest(n)) else {
                continue;
            };
            if pins.contains(id) {
                continue;
            }
            if let Ok(f) = File::open(entry.path()) {
                match f.try_lock() {
                    Ok(()) => f.unlock()?,
                    Err(std::fs::TryLockError::WouldBlock) => {
                        pins.insert(id.into());
                    }
                    Err(std::fs::TryLockError::Error(e)) => return Err(e.into()),
                }
            }
        }
        v.code_cache.pinned_snapshots = pins.len() as u64;
        (v.unacknowledged_results,v.unacknowledged_required_bytes)=tx.query_row("SELECT count(*),coalesce(sum((SELECT sum(json_extract(o.value,'$.length')) FROM json_each(j.result,'$.artifacts') o WHERE o.key NOT IN(SELECT value FROM json_each(j.result,'$.optional_artifacts')))),0) FROM jobs j WHERE j.result IS NOT NULL AND j.ack IS NULL",[],|r|Ok((r.get(0)?,r.get(1)?)))?;
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};
    #[test]
    fn separate_workspace_bytecode_buffer_pending_upload_and_optional_disk_usage() {
        let home = std::env::var_os("HOME").unwrap();
        let disk = tempfile::tempdir_in(home).unwrap();
        let root = disk.path();
        let db = crate::runner::agent::database(root).unwrap();
        let code = root.join("code-cache/objects");
        fs::create_dir_all(&code).unwrap();
        fs::write(code.join(crate::domain::digest(b"1234")), b"1234").unwrap();
        // Both views of an object occupy the same storage.
        let executable = root.join("code-cache/executables");
        fs::create_dir(&executable).unwrap();
        fs::hard_link(
            code.join(crate::domain::digest(b"1234")),
            executable.join(crate::domain::digest(b"1234")),
        )
        .unwrap();
        let snapshot = crate::domain::digest(b"source");
        let bytecode = root
            .join("code-cache/snapshots")
            .join(&snapshot)
            .join("bytecode");
        fs::create_dir_all(&bytecode).unwrap();
        fs::write(bytecode.join("cached.pyc"), b"12345").unwrap();
        let mut inventory = Inventory::default();
        let mut sample = || inventory.observe(root, &db).unwrap();
        fs::write(code.join("pending-source-part"), [0u8; 32]).unwrap();
        let clean = sample();
        assert_eq!(
            (
                clean.code_cache.bytes,
                clean.bytecode.bytes,
                clean.workspace_bytes
            ),
            (4, 5, 0)
        );
        let work = root.join("attempt-abc");
        fs::create_dir(&work).unwrap();
        fs::write(work.join("out"), b"1234567").unwrap();
        symlink(&bytecode, work.join("external")).unwrap();
        let workspace = sample();
        assert_eq!(
            (
                workspace.code_cache,
                workspace.bytecode,
                workspace.workspace_bytes
            ),
            (clean.code_cache.clone(), clean.bytecode.clone(), 7)
        );
        let dir = root.join("optional-spool");
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("log"), b"XX").unwrap();
        db.execute("INSERT INTO jobs(attempt,occupancy,slot,grant,job,phase,result) VALUES('a','occ','x',?,'{}','done',?)", rusqlite::params![serde_json::json!({"snapshot_id":snapshot}).to_string(),serde_json::json!({"artifacts":{"required":{"length":13},"extra":{"length":2}},"optional_artifacts":["extra"]}).to_string()]).unwrap();
        let held = sample();
        assert_eq!(
            (
                held.unacknowledged_results,
                held.unacknowledged_required_bytes,
                held.optional_spool_bytes,
                held.code_cache.pinned_snapshots
            ),
            (1, 13, 2, 1)
        );
        assert_eq!((held.workspace_bytes, held.bytecode.bytes), (7, 5));
        db.execute("UPDATE jobs SET ack='{}',phase='released'", [])
            .unwrap();
        let done = sample();
        assert_eq!(
            (
                done.unacknowledged_results,
                done.unacknowledged_required_bytes,
                done.code_cache.pinned_snapshots
            ),
            (0, 0, 0)
        );
        assert_eq!((done.workspace_bytes, done.optional_spool_bytes), (7, 2));
        let next = code.join(crate::domain::digest(b"new"));
        fs::write(&next, b"new").unwrap();
        assert_eq!(sample().code_cache.bytes, 7);
        fs::remove_file(next).unwrap();
        assert_eq!(sample().code_cache.bytes, 4);
    }
}
