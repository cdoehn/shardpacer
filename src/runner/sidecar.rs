//! Optional files leave the slot by rename. Only a separate, byte-bound receipt removes them.
use super::agent;
use crate::domain::{Artifact, AttemptKey, Finish, digest, optional_leaf};
use crate::{Error, Result};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

pub(super) const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS optional_offers(
    attempt TEXT NOT NULL, name TEXT NOT NULL, sha256 TEXT NOT NULL, length INTEGER NOT NULL,
    PRIMARY KEY(attempt,name));";

fn spool(root: &Path, key: &AttemptKey) -> PathBuf {
    root.join(format!(
        "optional-{}",
        digest(key.attempt_id.as_str().as_bytes())
    ))
}

pub(super) fn discover(area: &Path) -> Result<BTreeSet<String>> {
    let source = area.join("artifacts/optional");
    let mut names = BTreeSet::new();
    match fs::symlink_metadata(&source) {
        Ok(meta) if meta.is_dir() => (),
        Ok(_) => return Ok(names),
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(names),
        Err(e) => return Err(e.into()),
    }
    for entry in source.read_dir()? {
        let entry = entry?;
        if entry.file_type()?.is_file()
            && let Some(leaf) = entry.file_name().to_str()
        {
            names.insert(format!("optional/{leaf}"));
        }
    }
    Ok(names)
}

pub(super) fn preserve(root: &Path, finish: &Finish) -> Result<()> {
    let destination = spool(root, &finish.key);
    crate::service::create_state(&destination)?;
    let source = agent::area(root, &finish.key).join("artifacts/optional");
    if !fs::symlink_metadata(&source)?.is_dir() {
        return Err(Error::Conflict(
            "optional artifact directory changed".into(),
        ));
    }
    for name in &finish.optional_artifacts {
        let leaf = optional_leaf(name)?;
        let target = destination.join(leaf);
        if target.try_exists()? {
            continue;
        } // A crash can precede the SQLite ACK.
        let local = source.join(leaf);
        if !fs::symlink_metadata(&local)?.is_file() {
            return Err(Error::Conflict("optional artifact type changed".into()));
        }
        // Persist the source before removing the slot's only directory entry.
        File::open(&local)?.sync_all()?;
        fs::rename(local, target)?;
    }
    File::open(destination)?.sync_all()?;
    File::open(source)?.sync_all()?;
    File::open(root)?.sync_all()?;
    Ok(())
}

fn offer(db: &Connection, key: &AttemptKey, name: &str) -> Result<Option<Artifact>> {
    Ok(db
        .query_row(
            "SELECT sha256,length FROM optional_offers WHERE attempt=? AND name=?",
            params![key.attempt_id.as_str(), name],
            |r| {
                Ok(Artifact {
                    sha256: r.get(0)?,
                    length: r.get(1)?,
                })
            },
        )
        .optional()?)
}

pub(super) fn open(
    root: &Path,
    db: &Connection,
    key: &AttemptKey,
    name: &str,
) -> Result<(File, Artifact)> {
    let path = spool(root, key).join(optional_leaf(name)?);
    let known = offer(db, key, name)?;
    let object = match known {
        Some(object) => object,
        None => {
            let object = agent::file_artifact(&path)?;
            let inserted = super::writer::change(
                db,
                super::writer::Change::Offer(
                    key.attempt_id.as_str().into(),
                    name.to_owned(),
                    object.clone(),
                ),
            )?;
            if inserted == 1 {
                object
            } else {
                offer(db, key, name)?.ok_or_else(|| Error::Missing("optional offer".into()))?
            }
        }
    };
    Ok((File::open(path)?, object))
}

pub(super) fn confirm(
    root: &Path,
    db: &Connection,
    key: &AttemptKey,
    name: &str,
    object: &Artifact,
) -> Result<()> {
    // Bind all three IDs before interpreting a receipt, including after slot cleanup.
    let (_, finish) = agent::record(db, key)?;
    if !finish.is_some_and(|f| f.optional_artifacts.contains(name)) {
        return Err(Error::Conflict("optional artifact not declared".into()));
    }
    let offered = match offer(db, key, name)? {
        Some(artifact) => artifact,
        None => open(root, db, key, name)?.1,
    };
    if offered != *object {
        return Err(Error::Conflict("unconfirmed optional artifact".into()));
    }
    let dir = spool(root, key);
    match fs::remove_file(dir.join(optional_leaf(name)?)) {
        Ok(()) => (),
        Err(e) if e.kind() == ErrorKind::NotFound => (),
        Err(e) => return Err(e.into()),
    }
    match fs::remove_dir(&dir) {
        Ok(()) => File::open(root)?.sync_all()?,
        Err(e) if e.kind() == ErrorKind::DirectoryNotEmpty => File::open(dir)?.sync_all()?,
        Err(e) if e.kind() == ErrorKind::NotFound => File::open(root)?.sync_all()?,
        Err(e) => return Err(e.into()),
    }
    Ok(())
}
