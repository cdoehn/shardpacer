use crate::domain::{Artifact, is_digest};
use crate::{Error, Result};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{DirBuilder, File};
use std::io::{ErrorKind, Read, Seek, Write};
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tempfile::NamedTempFile;

#[derive(Clone)]
pub struct Objects {
    directory: PathBuf,
    verified: Arc<Mutex<BTreeMap<String, FileState>>>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
struct FileState {
    device: u64,
    inode: u64,
    length: u64,
    changed: (i64, i64),
}
impl FileState {
    fn read(file: &File) -> std::io::Result<Self> {
        let meta = file.metadata()?;
        Ok(Self {
            device: meta.dev(),
            inode: meta.ino(),
            length: meta.len(),
            changed: (meta.ctime(), meta.ctime_nsec()),
        })
    }
}
impl Objects {
    pub fn open(state: &Path) -> Result<Self> {
        let path = state.join("objects");
        match DirBuilder::new().mode(0o700).create(&path) {
            Ok(()) => File::open(state)?.sync_all()?,
            Err(e) if e.kind() == ErrorKind::AlreadyExists => (),
            Err(e) => return Err(e.into()),
        }
        Ok(Self {
            directory: path,
            verified: Arc::default(),
        })
    }
    fn path(&self, hash: &str) -> Result<PathBuf> {
        if !is_digest(hash) {
            return Err(Error::Invalid("invalid SHA-256".into()));
        }
        Ok(self.directory.join(hash))
    }
    pub fn file(&self, hash: &str) -> Result<File> {
        let path = self.path(hash)?;
        match File::open(path) {
            Err(e) if e.kind() == ErrorKind::NotFound => {
                Err(Error::Missing(format!("artifact {hash}")))
            }
            Err(e) => Err(e.into()),
            Ok(mut file) => {
                let before = FileState::read(&file)?;
                if self.verified.lock().unwrap().get(hash) != Some(&before) {
                    let mut hasher = Sha256::new();
                    std::io::copy(&mut file, &mut hasher)?;
                    if format!("{:x}", hasher.finalize()) != hash
                        || FileState::read(&file)? != before
                    {
                        return Err(Error::Conflict("stored artifact digest mismatch".into()));
                    }
                    file.rewind()?;
                    self.verified
                        .lock()
                        .unwrap()
                        .insert(hash.to_owned(), before);
                }
                Ok(file)
            }
        }
    }
    pub fn require(&self, object: &Artifact) -> Result<()> {
        if self.file(&object.sha256)?.metadata()?.len() != object.length {
            return Err(Error::Conflict("artifact length".into()));
        }
        Ok(())
    }
    pub fn receive(&self, object: &Artifact, source: &mut impl Read) -> Result<()> {
        let final_path = self.path(&object.sha256)?;
        let mut tmp = NamedTempFile::new_in(&self.directory)?;
        let mut hasher = Sha256::new();
        let mut reader = source.take(object.length);
        let mut buf = [0u8; 65536];
        loop {
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            tmp.write_all(&buf[..n])?;
            hasher.update(&buf[..n]);
        }
        if reader.limit() != 0 || format!("{:x}", hasher.finalize()) != object.sha256 {
            return Err(Error::Invalid(
                "incomplete artifact or digest mismatch".into(),
            ));
        }
        tmp.as_file().sync_all()?;
        let published = match tmp.persist_noclobber(&final_path) {
            Ok(file) => Some(file),
            Err(e) if e.error.kind() == ErrorKind::AlreadyExists => match self.require(object) {
                Ok(()) => None,
                Err(Error::Conflict(_)) => Some(e.file.persist(&final_path).map_err(|e| e.error)?),
                Err(other) => return Err(other),
            },
            Err(e) => return Err(e.error.into()),
        };
        if let Some(file) = published {
            self.verified
                .lock()
                .unwrap()
                .insert(object.sha256.clone(), FileState::read(&file)?);
        }
        File::open(&self.directory)?.sync_all()?;
        Ok(())
    }
}
