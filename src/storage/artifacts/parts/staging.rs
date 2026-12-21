//! Private data and receipts belong to the same unfinished object. Cache
//! maintenance holds the runner transfer gate (or an idle controller reset)
//! before removing either entry. A changed pair invalidates a frozen selection.
use super::{Artifact, MetadataExt, Objects, PART, Path, PathBuf, fs, io};
use crate::{Error, Result, domain::is_digest};
use std::collections::BTreeSet;
use std::time::SystemTime;

fn directory(objects: &Path) -> Result<Option<PathBuf>> {
    let dir = objects.join(".incoming");
    match dir.symlink_metadata() {
        Ok(meta) if meta.is_dir() => Ok(Some(dir)),
        Ok(_) => Err(Error::Conflict("invalid transfer directory".into())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub(super) fn stem(object: &Artifact) -> String {
    format!("{}-{}", object.sha256, object.length)
}

pub(crate) fn digest(key: &str) -> Option<&str> {
    let (hash, number) = key.split_once('-')?;
    let length: u64 = number.parse().ok()?;
    (is_digest(hash) && length > PART && length <= i64::MAX as u64 && length.to_string() == number)
        .then_some(hash)
}

impl Objects {
    /// Sparse holes and the receipt file are not allocated payload space.
    /// Integrity is checked separately, even for an already allocated range.
    pub(crate) fn additional_bytes(&self, object: &Artifact) -> Result<u64> {
        let Some(dir) = directory(&self.directory)? else {
            return Ok(object.length);
        };
        let file = dir.join(stem(object)).with_extension("data");
        let allocated = match file.symlink_metadata() {
            Ok(m) if m.is_file() && m.nlink() == 1 => m.len().min(m.blocks().saturating_mul(512)),
            Ok(_) => return Err(Error::Conflict("invalid staged input".into())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => 0,
            Err(e) => return Err(e.into()),
        };
        Ok(object.length.saturating_sub(allocated))
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Entry {
    pub key: String,
    pub token: String,
    pub modified: SystemTime,
    files: Vec<PathBuf>,
}

pub(crate) fn inspect(objects: &Path, key: &str) -> Result<Option<Entry>> {
    if digest(key).is_none() {
        return Err(Error::Invalid("invalid transfer key".into()));
    }
    let Some(dir) = directory(objects)? else {
        return Ok(None);
    };
    let mut files = Vec::new();
    let mut modified = SystemTime::UNIX_EPOCH;
    let mut token = String::new();
    for suffix in ["data", "sha256"] {
        let path = dir.join(key).with_extension(suffix);
        match path.symlink_metadata() {
            Ok(meta) if meta.is_file() && meta.nlink() == 1 => {
                modified = modified.max(meta.modified()?);
                token.push_str(&format!(
                    "{suffix}:{}:{}:{}",
                    crate::clean::stamp(&meta),
                    meta.ctime(),
                    meta.ctime_nsec()
                ));
                files.push(path);
            }
            Ok(_) => return Ok(None),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok((!files.is_empty()).then(|| Entry {
        key: key.to_owned(),
        token,
        modified,
        files,
    }))
}

pub(crate) fn inventory(objects: &Path) -> Result<Vec<Entry>> {
    let Some(dir) = directory(objects)? else {
        return Ok(Vec::new());
    };
    let mut keys = BTreeSet::new();
    for f in fs::read_dir(dir)? {
        let name = f?.file_name();
        if let Some((key, "sha256" | "data")) = name.to_str().and_then(|n| n.rsplit_once('.'))
            && digest(key).is_some()
        {
            keys.insert(key.to_owned());
        }
    }
    let mut entries = Vec::new();
    for key in keys {
        if let Some(entry) = inspect(objects, &key)? {
            entries.push(entry)
        }
    }
    Ok(entries)
}

impl Entry {
    pub(crate) fn matches(&self, scope: &crate::clean::Scope) -> Result<bool> {
        for path in &self.files {
            match path.symlink_metadata() {
                Ok(meta) if crate::clean::matches_time(&meta, scope) => (),
                Ok(_) => return Ok(false),
                Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
                Err(e) => return Err(e.into()),
            }
        }
        Ok(true)
    }
    pub(crate) fn remove(self) -> Result<()> {
        for path in &self.files {
            fs::remove_file(path)?;
        }
        fs::File::open(self.files[0].parent().unwrap())?.sync_all()?;
        Ok(())
    }
}
