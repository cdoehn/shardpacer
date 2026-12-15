//! A collection holds a real runner slot; a lost connection releases its process lease.
use super::writer::{self, Change};
use crate::{Error, Result, domain::digest};
use rusqlite::{Connection, TransactionBehavior, params};
use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
pub const SCHEMA: &str =
    "CREATE TABLE IF NOT EXISTS discoveries(id TEXT PRIMARY KEY,lease TEXT NOT NULL);
     CREATE TABLE IF NOT EXISTS fenced_collections(id TEXT PRIMARY KEY)";
pub const OCCUPIED: &str = "SELECT (SELECT count(*) FROM jobs WHERE phase!='released' AND leader IS NULL)+(SELECT count(*) FROM discoveries)";
pub struct Lease {
    db: Connection,
    id: String,
    path: PathBuf,
    _file: File,
}
impl Drop for Lease {
    fn drop(&mut self) {
        let _ = writer::change(&self.db, Change::EndDiscovery(self.id.clone()));
        let _ = std::fs::remove_file(&self.path);
    }
}
pub fn reap(db: &Connection) -> Result<()> {
    if writer::remote(db) {
        writer::change(db, Change::Reap)?;
        return Ok(());
    }
    let mut stmt = db.prepare("SELECT id,lease FROM discoveries")?;
    let old = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (id, path) in old {
        match File::open(&path) {
            Ok(f) => match f.try_lock() {
                Ok(()) => (),
                Err(TryLockError::WouldBlock) => continue,
                Err(TryLockError::Error(e)) => return Err(e.into()),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
        db.execute(
            "DELETE FROM discoveries WHERE id=? AND lease=?",
            params![id, path],
        )?;
        let _ = std::fs::remove_file(path);
    }
    Ok(())
}
/// Persist the fence before waiting on a collection left in flight by a controller restart.
pub fn fence(db: &mut Connection, id: &str) -> Result<()> {
    let lease: Option<String> = if writer::remote(db) {
        writer::call(db, Change::FenceDiscovery(id.into()))?
    } else {
        fence_db(db, id)?
    };
    if let Some(path) = lease {
        match File::open(path) {
            Ok(file) => {
                file.lock()?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        reap(db)?;
    }
    Ok(())
}
pub fn acquire(
    root: &Path,
    db: &mut Connection,
    id: &str,
    slots: u32,
    reserve: u64,
) -> Result<Lease> {
    if super::recovery::clean_acknowledged(root, db, reserve)? < reserve {
        return Err(Error::Conflict("disk_reserve".into()));
    }
    let path = root.join(format!("collect-{}.lock", digest(id.as_bytes())));
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)?;
    file.try_lock()
        .map_err(|_| Error::Conflict("collection in progress".into()))?;
    if writer::remote(db) {
        writer::call::<()>(
            db,
            Change::BeginDiscovery(id.into(), path.clone(), slots, reserve),
        )?;
    } else {
        register(root, db, id, &path, slots, reserve)?;
    }
    Ok(Lease {
        db: super::agent::database(root)?,
        id: id.into(),
        path,
        _file: file,
    })
}

pub(super) fn register(
    root: &Path,
    db: &mut Connection,
    id: &str,
    path: &Path,
    slots: u32,
    reserve: u64,
) -> Result<()> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    reap(&tx)?;
    if tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM fenced_collections WHERE id=?)",
        [id],
        |r| r.get::<_, bool>(0),
    )? {
        return Err(Error::Conflict("collection already fenced".into()));
    }
    let occupied: u32 = tx.query_row(OCCUPIED, [], |r| r.get(0))?;
    let draining: bool =
        tx.query_row("SELECT draining FROM settings WHERE id=1", [], |r| r.get(0))?;
    if draining || occupied >= slots {
        return Err(Error::Conflict("runner_capacity_or_draining".into()));
    }
    if super::sandbox::free_bytes(root)? < reserve {
        return Err(Error::Conflict("disk_reserve".into()));
    }
    tx.execute(
        "INSERT INTO discoveries VALUES(?,?)",
        params![id, path.to_string_lossy()],
    )?;
    tx.commit()?;
    Ok(())
}
pub(super) fn fence_db(db: &mut Connection, id: &str) -> Result<Option<String>> {
    use rusqlite::OptionalExtension;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute("INSERT OR IGNORE INTO fenced_collections VALUES(?)", [id])?;
    let lease: Option<String> = tx
        .query_row("SELECT lease FROM discoveries WHERE id=?", [id], |r| {
            r.get(0)
        })
        .optional()?;
    tx.commit()?;
    Ok(lease)
}
