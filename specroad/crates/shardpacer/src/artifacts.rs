use crate::domain::{Artifact, is_digest};
use crate::{Error, Result};
use sha2::{Digest, Sha256};
use std::fs::{DirBuilder, File};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

#[derive(Clone)]
pub struct Objects(PathBuf);
impl Objects {
    pub fn open(state: &Path) -> Result<Self> {
        let path = state.join("objects");
        match DirBuilder::new().mode(0o700).create(&path) {
            Ok(()) => File::open(state)?.sync_all()?,
            Err(e) if e.kind() == ErrorKind::AlreadyExists => (),
            Err(e) => return Err(e.into()),
        }
        Ok(Self(path))
    }
    fn path(&self, hash: &str) -> Result<PathBuf> {
        if !is_digest(hash) {
            return Err(Error::Invalid("invalid SHA-256".into()));
        }
        Ok(self.0.join(hash))
    }
    pub fn file(&self, hash: &str) -> Result<File> {
        let path = self.path(hash)?;
        match File::open(path) {
            Err(e) if e.kind() == ErrorKind::NotFound => {
                Err(Error::Missing(format!("artifact {hash}")))
            }
            other => Ok(other?),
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
        let mut tmp = NamedTempFile::new_in(&self.0)?;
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
        match tmp.persist_noclobber(final_path) {
            Ok(_) => (),
            Err(e) if e.error.kind() == ErrorKind::AlreadyExists => self.require(object)?,
            Err(e) => return Err(e.error.into()),
        }
        File::open(&self.0)?.sync_all()?;
        Ok(())
    }
}
