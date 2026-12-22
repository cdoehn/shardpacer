//! References across SSH requests and disk-pressure reclamation on a single runner.
use crate::artifacts::parts::staging;
use crate::domain::{SnapshotId, is_digest};
use crate::runner::writer::{self, Change};
use crate::runner::{agent, sandbox, source_cache};
use crate::{Error, Result};
use rusqlite::Connection;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, TryLockError};
use std::io::ErrorKind;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub(crate) const SCHEMA: &str =
    "CREATE TABLE IF NOT EXISTS cache_reservations(token TEXT PRIMARY KEY, snapshot TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS cache_reserved_snapshot ON cache_reservations(snapshot);
CREATE TABLE IF NOT EXISTS cache_cancelled_offers(token TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS source_cache_counts(id INTEGER PRIMARY KEY CHECK(id=1),hits INTEGER NOT NULL DEFAULT 0,misses INTEGER NOT NULL DEFAULT 0,evictions INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS source_cache_bytes(id INTEGER PRIMARY KEY CHECK(id=1),transferred INTEGER NOT NULL,reused INTEGER NOT NULL);";

fn release_in(db: &Connection, tokens: &[String]) -> Result<()> {
    let list = serde_json::to_string(tokens)?;
    // A previous connection can still be delivering an offer that another connection
    // has already released. Only an unobserved (or replayed) release needs a tombstone.
    db.execute(
        "INSERT OR IGNORE INTO cache_cancelled_offers SELECT value FROM json_each(?)
        WHERE NOT EXISTS (SELECT 1 FROM cache_reservations WHERE token=value)",
        [&list],
    )?;
    db.execute(
        "DELETE FROM cache_reservations WHERE token IN (SELECT value FROM json_each(?))",
        [list],
    )?;
    Ok(())
}

pub(crate) fn release(db: &mut Connection, tokens: &[String]) -> Result<()> {
    if !tokens.is_empty() {
        if writer::remote(db) {
            return writer::call(db, Change::Release(tokens.to_vec()));
        }
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        release_in(&tx, tokens)?;
        tx.commit()?;
    }
    Ok(())
}

pub(crate) fn reserve(
    db: &mut Connection,
    id: &SnapshotId,
    offer: &crate::runner::SourceReservation,
) -> Result<()> {
    if writer::remote(db) {
        return writer::call(db, Change::Reserve(id.clone(), offer.clone()));
    }
    if !valid_token(&offer.token) || offer.release.contains(&offer.token) {
        return Err(Error::Invalid("invalid source reservation".into()));
    }
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    if !offer.release.is_empty() {
        release_in(&tx, &offer.release)?;
    }
    if tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM cache_cancelled_offers WHERE token=?)",
        [&offer.token],
        |r| r.get::<_, bool>(0),
    )? {
        return Err(Error::Conflict(
            "source reservation already released".into(),
        ));
    }
    let changed=tx.execute("INSERT INTO cache_reservations VALUES(?,?) ON CONFLICT(token) DO UPDATE SET snapshot=excluded.snapshot WHERE snapshot=excluded.snapshot",
        rusqlite::params![offer.token,id.as_str()])?;
    if changed != 1 {
        return Err(Error::Conflict("source reservation already bound".into()));
    }
    Ok(tx.commit()?)
}

fn lock_file(path: &Path) -> Result<File> {
    crate::service::create_state(path.parent().unwrap())?;
    Ok(File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)?)
}

fn pin_file(cache: &Path, id: &SnapshotId) -> Result<File> {
    if !is_digest(id.as_str()) {
        return Err(Error::Invalid("invalid snapshot reservation".into()));
    }
    lock_file(&cache.join("pins").join(id.as_str()))
}

// Readers keep the same inode from the source offer until the consuming job has taken over.
pub(crate) fn pin(root: &Path, id: &SnapshotId) -> Result<File> {
    let file = pin_file(&root.join("code-cache"), id)?;
    file.lock_shared()?;
    match File::open(root.join("code-cache/snapshots").join(id.as_str())) {
        Ok(dir) => dir.set_modified(SystemTime::now())?,
        Err(e) if e.kind() == ErrorKind::NotFound => (),
        Err(e) => return Err(e.into()),
    }
    Ok(file)
}

pub(crate) struct TransferGate(File);

impl Drop for TransferGate {
    fn drop(&mut self) {
        // A concurrent spawn may still hold a duplicate between fork and
        // exec. Release our flock now, even if this isn't the last close.
        let _ = self.0.unlock();
    }
}

fn transfer_file(root: &Path) -> Result<File> {
    lock_file(&root.join("code-cache/transfers.lock"))
}

pub(crate) fn transfer(root: &Path) -> Result<TransferGate> {
    let file = transfer_file(root)?;
    file.lock_shared()?;
    Ok(TransferGate(file))
}

fn try_maintenance(root: &Path) -> Result<Option<TransferGate>> {
    let file = transfer_file(root)?;
    if exclusive(&file)? {
        Ok(Some(TransferGate(file)))
    } else {
        Ok(None)
    }
}

fn exclusive(file: &File) -> Result<bool> {
    match file.try_lock() {
        Ok(()) => Ok(true),
        Err(TryLockError::WouldBlock) => Ok(false),
        Err(TryLockError::Error(e)) => Err(e.into()),
    }
}

fn entries(path: &Path) -> Result<Vec<fs::DirEntry>> {
    match fs::read_dir(path) {
        Ok(iter) => Ok(iter.collect::<std::io::Result<_>>()?),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.into()),
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Victim {
    Snapshot(SnapshotId),
    Object(PathBuf),
    Partial(staging::Entry),
}

struct Inventory {
    ordered: Vec<(SystemTime, Victim)>,
    references: BTreeMap<String, usize>,
}

// A transfer drops its shared gate only to request reclamation. Keep the known
// manifest objects reserved across that gap, also when a different collector wins.
pub(crate) fn demand<'a>(
    root: &Path,
    hashes: impl Iterator<Item = &'a String>,
) -> Result<tempfile::NamedTempFile> {
    let dir = root.join("code-cache/demands");
    crate::service::create_state(&dir)?;
    let f = tempfile::Builder::new()
        .prefix("objects-")
        .tempfile_in(dir)?;
    f.as_file().lock_shared()?;
    serde_json::to_writer(f.as_file(), &hashes.collect::<BTreeSet<_>>())?;
    Ok(f)
}

pub(crate) fn claim_parts<'a>(
    root: &Path,
    token: &str,
    hashes: impl Iterator<Item = &'a String>,
) -> Result<PathBuf> {
    if !valid_token(token) {
        return Err(Error::Invalid("invalid transfer reservation".into()));
    }
    let file = demand(root, hashes)?;
    let path = file.path().with_file_name(format!("reserved-{token}"));
    file.as_file().sync_all()?;
    file.persist(&path).map_err(|e| e.error)?;
    File::open(path.parent().unwrap())?.sync_all()?;
    Ok(path)
}

fn valid_token(token: &str) -> bool {
    token.len() == 32 && token.bytes().all(|b| b.is_ascii_hexdigit())
}

fn inventory(cache: &Path, db: &Connection, purge_stale: bool) -> Result<Inventory> {
    let mut order = Vec::new();
    let mut references = BTreeMap::new();
    for entry in entries(&cache.join("demands"))? {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let token = name.strip_prefix("reserved-").filter(|s| valid_token(s));
        if entry.file_type()?.is_file() && (token.is_some() || name.starts_with("objects-")) {
            let f = match File::open(entry.path()) {
                Ok(f) => f,
                Err(e) if e.kind() == ErrorKind::NotFound => continue,
                Err(e) => return Err(e.into()),
            };
            let reserved = match token {
                Some(token) => db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM cache_reservations WHERE token=?)",
                    [token],
                    |r| r.get::<_, bool>(0),
                )?,
                None => false,
            };
            if !reserved && exclusive(&f)? {
                if !purge_stale {
                    continue;
                }
                match fs::remove_file(entry.path()) {
                    Ok(()) => (),
                    Err(e) if e.kind() == ErrorKind::NotFound => (),
                    Err(e) => return Err(e.into()),
                }
            } else {
                for hash in serde_json::from_reader::<_, BTreeSet<String>>(f)? {
                    *references.entry(hash).or_insert(0) += 1;
                }
            }
        }
    }

    for entry in entries(&cache.join("snapshots"))? {
        let name = entry.file_name();
        let Some(key) = name.to_str().filter(|s| is_digest(s)) else {
            continue;
        };
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let id = SnapshotId::try_from(key.to_owned())?;
        for hash in source_cache::contents(&entry.path(), &id)? {
            *references.entry(hash).or_insert(0) += 1;
        }
        order.push((entry.metadata()?.modified()?, Victim::Snapshot(id)));
    }
    for kind in ["objects", "executables"] {
        for entry in entries(&cache.join(kind))? {
            let name = entry.file_name();
            if name
                .to_str()
                .is_some_and(|s| is_digest(s) && !references.contains_key(s))
                && entry.file_type()?.is_file()
            {
                order.push((entry.metadata()?.modified()?, Victim::Object(entry.path())));
            }
        }
    }
    for partial in staging::inventory(&cache.join("objects"))? {
        if !references.contains_key(staging::digest(&partial.key).unwrap()) {
            order.push((partial.modified, Victim::Partial(partial)));
        }
    }
    order.sort_unstable();
    Ok(Inventory {
        ordered: order,
        references,
    })
}

fn unlink_unshared(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_file() && m.nlink() == 1 => {
            fs::remove_file(path)?;
            File::open(path.parent().unwrap())?.sync_all()?;
            Ok(true)
        }
        Ok(_) => Ok(false),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

fn record_eviction(db: &Connection) -> Result<()> {
    writer::change(db, Change::Evict)?;
    Ok(())
}
pub(crate) fn reclaim(root: &Path, db: &Connection, needed: u64) -> Result<u64> {
    reclaim_with(root, db, needed, || sandbox::free_bytes(root))
}

pub(crate) fn reclaim_with(
    root: &Path,
    db: &Connection,
    needed: u64,
    mut space: impl FnMut() -> Result<u64>,
) -> Result<u64> {
    let mut free = space()?;
    let cache = root.join("code-cache");
    if free >= needed || !cache.is_dir() {
        return Ok(free);
    }
    // A transfer can reference verified objects before its tree exists. Other transfers
    // proceed concurrently. Reclamation retries later if one still owns this lock.
    let Some(_gate) = try_maintenance(root)? else {
        return Ok(free);
    };
    // A killed publisher may have left private staging files. The exclusive gate
    // proves that no producer can still be writing these names.
    for (subdir, prefix, dirs) in [
        ("objects", "pending-source-", false),
        ("executables", "pending-source-", false),
        ("snapshots", "receiving-", true),
    ] {
        let parent = cache.join(subdir);
        for entry in entries(&parent)? {
            if !entry
                .file_name()
                .to_str()
                .is_some_and(|s| s.starts_with(prefix))
            {
                continue;
            }
            let ty = entry.file_type()?;
            if dirs && ty.is_dir() {
                fs::remove_dir_all(entry.path())?;
            } else if !dirs && ty.is_file() {
                fs::remove_file(entry.path())?;
            } else {
                continue;
            }
            File::open(&parent)?.sync_all()?;
            free = space()?;
            if free >= needed {
                return Ok(free);
            }
        }
    }
    let retired = cache.join("retired");
    for old in entries(&retired)? {
        if old.file_type()?.is_dir() && old.file_name().to_str().is_some_and(is_digest) {
            fs::remove_dir_all(old.path())?;
            File::open(&retired)?.sync_all()?;
            free = space()?;
            if free >= needed {
                return Ok(free);
            }
        }
    }
    let Inventory {
        ordered: order,
        references: mut refs,
    } = inventory(&cache, db, true)?;
    for (last_used, victim) in order {
        if free >= needed {
            break;
        }
        match victim {
            Victim::Partial(entry) => {
                entry.remove()?;
                record_eviction(db)?;
                free = space()?;
            }
            Victim::Object(path) => {
                if unlink_unshared(&path)? {
                    record_eviction(db)?;
                    free = space()?;
                }
            }
            Victim::Snapshot(id) => {
                let dir = cache.join("snapshots").join(id.as_str());
                let lock = pin_file(&cache, &id)?;
                if !exclusive(&lock)? || dir.metadata()?.modified()? != last_used {
                    continue;
                }
                if snapshot_busy(db, id.as_str())? {
                    continue;
                }
                let contents = source_cache::contents(&dir, &id)?;
                retire_snapshot(&dir, &retired.join(id.as_str()))?;
                record_eviction(db)?;
                free = space()?;
                for hash in contents {
                    let count = refs.get_mut(&hash).expect("inventoried snapshot member");
                    *count -= 1;
                    if *count == 0 {
                        for kind in ["executables", "objects"] {
                            if free < needed && unlink_unshared(&cache.join(kind).join(&hash))? {
                                record_eviction(db)?;
                                free = space()?;
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(free)
}

pub(crate) fn require_for_transfer(root: &Path, needed: u64) -> Result<()> {
    if sandbox::free_bytes(root)? < needed
        && reclaim(root, &agent::database(root)?, needed)? < needed
    {
        return Err(Error::Conflict("disk_reserve".into()));
    }
    Ok(())
}

/// Freeze actual managed entries; filesystem tokens prevent a later reuse of the same name being removed.
pub(crate) fn clean_inventory(
    root: &Path,
    db: &Connection,
    s: &crate::clean::Scope,
    candidates: &mut crate::clean::Items,
) -> Result<usize> {
    use crate::clean::{FileItem, Kind, matches_time, stamp};
    let cache = root.join("code-cache");
    let known: std::collections::BTreeSet<_> = std::mem::take(&mut candidates.snapshots)
        .into_iter()
        .map(|item| item.id)
        .collect();
    let mut protected = 0;
    let mut source_objects = BTreeSet::new();
    for (_, victim) in inventory(&cache, db, false)?.ordered {
        match victim {
            Victim::Snapshot(id) => {
                if !known.contains(id.as_str()) && s.kind != Kind::Reset {
                    continue;
                }
                let dir = cache.join("snapshots").join(id.as_str());
                let meta = fs::symlink_metadata(&dir)?;
                if !matches_time(&meta, s) {
                    continue;
                }
                let snapshot = crate::snapshot::Snapshot::load(&cache.join("snapshots"), &id)?;
                if s.source
                    .as_ref()
                    .is_some_and(|src| src != &snapshot.manifest.source)
                {
                    continue;
                }
                if s.source.is_some() {
                    source_objects.extend(source_cache::contents(&dir, &id)?);
                }
                protected += usize::from(snapshot_busy(db, id.as_str())?);
                candidates.snapshots.push(FileItem {
                    id: id.as_str().into(),
                    token: stamp(&meta),
                });
            }
            Victim::Partial(partial) if s.source.is_none() && partial.matches(s)? => {
                candidates.objects.push(FileItem {
                    id: format!("incoming/{}", partial.key),
                    token: partial.token,
                });
            }
            Victim::Object(path) if s.source.is_none() => {
                let meta = fs::symlink_metadata(&path)?;
                if !matches_time(&meta, s) {
                    continue;
                }
                let id = path
                    .strip_prefix(&cache)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                candidates.objects.push(FileItem {
                    id,
                    token: stamp(&meta),
                });
            }
            _ => (),
        }
    }
    // Keep an object receipt even if a crash removes the manifest before the unlinks finish.
    for hash in source_objects {
        for kind in ["objects", "executables"] {
            let path = cache.join(kind).join(&hash);
            match path.symlink_metadata() {
                Ok(meta) if meta.is_file() && matches_time(&meta, s) => {
                    candidates.objects.push(FileItem {
                        id: format!("{kind}/{hash}"),
                        token: stamp(&meta),
                    })
                }
                Ok(_) => {}
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
        }
    }
    if s.source.is_none() {
        for (kind, directory) in retired_directories(root) {
            for entry in entries(&directory)? {
                let name = entry.file_name();
                let Some(id) = name.to_str().filter(|name| is_digest(name)) else {
                    continue;
                };
                let meta = entry.path().symlink_metadata()?;
                if meta.is_dir() && matches_time(&meta, s) {
                    candidates.objects.push(FileItem {
                        id: format!("{kind}/{id}"),
                        token: stamp(&meta),
                    });
                }
            }
        }
    }
    candidates.objects.sort_by(|a, b| a.id.cmp(&b.id));
    for entry in entries(&root.join("sources"))? {
        let name = entry.file_name();
        let Some(id) = name.to_str().filter(|v| is_digest(v)) else {
            continue;
        };
        if !entry.file_type()?.is_dir() || (s.kind != Kind::Reset && !known.contains(id)) {
            continue;
        }
        let tree = entry.path().join("tree");
        let meta = match tree.symlink_metadata() {
            Ok(meta) if meta.is_dir() && matches_time(&meta, s) => meta,
            Ok(_) => continue,
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(e) => return Err(e.into()),
        };
        candidates.legacy_sources.push(FileItem {
            id: id.into(),
            token: stamp(&meta),
        });
        protected += usize::from(snapshot_busy(db, id)?);
    }
    candidates.legacy_sources.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(protected)
}
fn retired_directories(root: &Path) -> [(&'static str, PathBuf); 2] {
    [
        ("retired", root.join("code-cache/retired")),
        ("retired-source", root.join("sources/.retired")),
    ]
}

/// A detached directory is no longer visible to checkouts. Its private name survives a crash.
fn purge_detached(path: &Path) -> Result<bool> {
    match path.symlink_metadata() {
        Ok(meta) if meta.is_dir() => sandbox::remove_tree(path)?,
        Ok(_) => {
            return Err(Error::Conflict(
                "unexpected entry in retired snapshot area".into(),
            ));
        }
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.into()),
    }
    File::open(path.parent().unwrap())?.sync_all()?;
    Ok(true)
}
fn retire_snapshot(dir: &Path, trash: &Path) -> Result<()> {
    let retired = trash.parent().unwrap();
    crate::service::create_state(retired)?;
    purge_detached(trash)?;
    fs::rename(dir, trash)?;
    File::open(dir.parent().unwrap())?.sync_all()?;
    File::open(retired)?.sync_all()?;
    purge_detached(trash)?;
    Ok(())
}
fn snapshot_busy(db: &Connection, id: &str) -> Result<bool> {
    Ok(db.query_row("SELECT EXISTS(SELECT 1 FROM cache_reservations WHERE snapshot=?1)
        OR EXISTS(SELECT 1 FROM jobs WHERE phase!='released' AND leader IS NULL AND json_extract(grant,'$.snapshot_id')=?1)",[id],|r|r.get(0))?)
}
pub(crate) fn clean_frozen(
    root: &Path,
    db: &Connection,
    items: &crate::clean::Items,
) -> Result<crate::clean::Counts> {
    let cache = root.join("code-cache");
    let mut n = crate::clean::Counts::default();
    let matched = items.snapshots.len() + items.objects.len() + items.legacy_sources.len();
    if matched == 0 {
        return Ok(n);
    }
    let Some(_gate) = try_maintenance(root)? else {
        n.protected = matched;
        return Ok(n);
    };
    for item in &items.legacy_sources {
        let id: SnapshotId = item.id.clone().try_into()?;
        let tree = crate::snapshot::source_dir(root, &id)?;
        let trash = root
            .join("sources/.retired")
            .join(crate::domain::digest(item.token.as_bytes()));
        if purge_detached(&trash)? {
            n.removed += 1;
            continue;
        }
        let parent = tree.parent().unwrap();
        let lock = pin_file(&cache, &id)?;
        match parent.symlink_metadata() {
            Ok(meta) if !meta.is_dir() => {
                n.protected += 1;
                continue;
            }
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
        match tree.symlink_metadata() {
            Ok(meta)
                if meta.is_dir()
                    && crate::clean::stamp(&meta) == item.token
                    && exclusive(&lock)?
                    && !snapshot_busy(db, id.as_str())? =>
            {
                retire_snapshot(&tree, &trash)?;
                match fs::remove_dir(parent) {
                    Ok(()) => File::open(parent.parent().unwrap())?.sync_all()?,
                    Err(e) if e.kind() == ErrorKind::DirectoryNotEmpty => {}
                    Err(e) => return Err(e.into()),
                }
                n.removed += 1;
            }
            Ok(_) => n.protected += 1,
            Err(e) if e.kind() == ErrorKind::NotFound => n.removed += 1,
            Err(e) => return Err(e.into()),
        }
    }
    let mut refs = inventory(&cache, db, true)?.references;
    for item in &items.snapshots {
        if !is_digest(&item.id) {
            return Err(Error::Invalid("invalid cleanup snapshot".into()));
        }
        let id: SnapshotId = item.id.clone().try_into()?;
        let trash = cache
            .join("retired")
            .join(crate::domain::digest(item.token.as_bytes()));
        if purge_detached(&trash)? {
            n.removed += 1;
            continue;
        }
        let dir = cache.join("snapshots").join(&item.id);
        let lock = pin_file(&cache, &id)?;
        let meta = match fs::symlink_metadata(&dir) {
            Ok(meta) => meta,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                n.removed += 1;
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        if !meta.is_dir()
            || !exclusive(&lock)?
            || crate::clean::stamp(&meta) != item.token
            || snapshot_busy(db, &item.id)?
        {
            n.protected += 1;
            continue;
        }
        let hashes = source_cache::contents(&dir, &id)?;
        retire_snapshot(&dir, &trash)?;
        for hash in hashes {
            let count = refs
                .get_mut(&hash)
                .ok_or_else(|| Error::Conflict("snapshot inventory changed".into()))?;
            *count -= 1;
            if *count == 0 {
                for kind in ["objects", "executables"] {
                    unlink_unshared(&cache.join(kind).join(&hash))?;
                }
            }
        }
        record_eviction(db)?;
        n.removed += 1;
    }
    for obj in &items.objects {
        let (kind, hash) = obj
            .id
            .split_once('/')
            .ok_or_else(|| Error::Invalid("invalid cache object".into()))?;
        if kind == "incoming" {
            let digest = staging::digest(hash)
                .ok_or_else(|| Error::Invalid("invalid transfer key".into()))?;
            match staging::inspect(&cache.join("objects"), hash)? {
                Some(entry)
                    if entry.token == obj.token && refs.get(digest).copied().unwrap_or(0) == 0 =>
                {
                    entry.remove()?;
                    n.removed += 1;
                }
                Some(_) => n.protected += 1,
                None => n.removed += 1,
            }
            continue;
        }
        if !is_digest(hash) {
            return Err(Error::Invalid("invalid cache object digest".into()));
        }
        if let Some((_, parent)) = retired_directories(root)
            .into_iter()
            .find(|(name, _)| *name == kind)
        {
            let path = parent.join(hash);
            let trash = parent
                .join(".cleaning")
                .join(crate::domain::digest(obj.token.as_bytes()));
            if purge_detached(&trash)? {
                n.removed += 1;
                continue;
            }
            match path.symlink_metadata() {
                Ok(meta) if meta.is_dir() && crate::clean::stamp(&meta) == obj.token => {
                    retire_snapshot(&path, &trash)?;
                    n.removed += 1;
                }
                Ok(_) => n.protected += 1,
                Err(e) if e.kind() == ErrorKind::NotFound => n.removed += 1,
                Err(e) => return Err(e.into()),
            }
            continue;
        }
        if !matches!(kind, "objects" | "executables") {
            return Err(Error::Invalid("invalid cache object".into()));
        }
        let path = cache.join(kind).join(hash);
        match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == ErrorKind::NotFound => n.removed += 1,
            Ok(meta)
                if crate::clean::stamp(&meta) == obj.token
                    && refs.get(hash).copied().unwrap_or(0) == 0
                    && unlink_unshared(&path)? =>
            {
                n.removed += 1
            }
            Ok(_) => n.protected += 1,
            Err(e) => return Err(e.into()),
        }
    }
    Ok(n)
}

#[cfg(test)]
mod cleanup_recovery {
    use super::*;
    use crate::clean::{FileItem, Items, stamp};
    use crate::domain::digest;

    #[test]
    fn inherited_descriptor_does_not_extend_a_finished_transfer() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let gate = transfer(root).unwrap();
        // Like a concurrent spawn between fork and exec, the duplicate
        // keeps the same open file description alive after our close.
        let inherited = gate.0.try_clone().unwrap();
        let other_reader = transfer(root).unwrap();
        assert!(try_maintenance(root).unwrap().is_none());
        drop(gate);
        assert!(try_maintenance(root).unwrap().is_none());
        drop(other_reader);
        let cleanup = try_maintenance(root).unwrap().unwrap();
        let inherited_cleanup = cleanup.0.try_clone().unwrap();
        assert!(try_maintenance(root).unwrap().is_none());
        drop(cleanup);
        assert!(try_maintenance(root).unwrap().is_some());
        drop((inherited, inherited_cleanup));
    }

    #[test]
    fn replay_removes_partly_erased_trees_and_keeps_a_replacement_with_the_same_id() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let db = agent::database(root).unwrap();
        let cache = root.join("code-cache");
        let id = digest(b"snapshot");
        let legacy = root.join("sources").join(&id).join("tree");
        let snapshot = cache.join("snapshots").join(&id);
        let orphan = cache.join("retired").join(digest(b"earlier retirement"));
        let mut items = Items::default();
        for (dir, destination, bucket, key) in [
            (
                &legacy,
                root.join("sources/.retired"),
                &mut items.legacy_sources,
                id.clone(),
            ),
            (
                &snapshot,
                cache.join("retired"),
                &mut items.snapshots,
                id.clone(),
            ),
            (
                &orphan,
                cache.join("retired/.cleaning"),
                &mut items.objects,
                format!("retired/{}", digest(b"earlier retirement")),
            ),
        ] {
            fs::create_dir_all(dir).unwrap();
            fs::write(dir.join("removed"), b"before interruption").unwrap();
            fs::write(dir.join("remaining"), b"after interruption").unwrap();
            let token = stamp(&dir.symlink_metadata().unwrap());
            let detached = destination.join(digest(token.as_bytes()));
            fs::create_dir_all(destination).unwrap();
            fs::rename(dir, &detached).unwrap();
            fs::remove_file(detached.join("removed")).unwrap();
            bucket.push(FileItem { id: key, token });
        }
        let blob = b"unreferenced data";
        let hash = digest(blob);
        let path = cache.join("objects").join(&hash);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, blob).unwrap();
        items.objects.push(FileItem {
            id: format!("objects/{hash}"),
            token: stamp(&path.symlink_metadata().unwrap()),
        });
        fs::create_dir_all(&legacy).unwrap();
        fs::write(legacy.join("new"), b"later checkout").unwrap();
        let counts = clean_frozen(root, &db, &items).unwrap();
        assert_eq!((counts.removed, counts.protected), (4, 0));
        assert_eq!(fs::read(legacy.join("new")).unwrap(), b"later checkout");
        assert!(!path.exists());
        for (bucket, destination) in [
            (&items.legacy_sources[0], root.join("sources/.retired")),
            (&items.snapshots[0], cache.join("retired")),
            (&items.objects[0], cache.join("retired/.cleaning")),
        ] {
            assert!(!destination.join(digest(bucket.token.as_bytes())).exists());
        }
    }
}
