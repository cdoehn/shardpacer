use crate::domain::{Artifact, is_digest};
use crate::{Error, Result};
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
    streams: crate::progress::Streams,
    publish: Arc<crate::progress::Latency>,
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
            streams: Default::default(),
            publish: Default::default(),
            verified: Arc::default(),
        })
    }
    pub(crate) fn path(&self, hash: &str) -> Result<PathBuf> {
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
                    let actual = crate::payload::stored_digest(&mut file)?;
                    if actual != hash || FileState::read(&file)? != before {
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
    pub(crate) fn publication_latency(&self) -> Option<std::time::Duration> {
        self.publish.get()
    }
    pub(crate) fn transfer_remaining(&self, object: &Artifact) -> Option<std::time::Duration> {
        self.streams.remaining(object)
    }
    pub(crate) fn verified_here(&self, object: &Artifact) -> bool {
        let cached = self.verified.lock().unwrap().get(&object.sha256).copied();
        cached.is_some_and(|state| {
            state.length == object.length
                && self
                    .path(&object.sha256)
                    .ok()
                    .and_then(|path| File::open(path).ok())
                    .and_then(|file| FileState::read(&file).ok())
                    == Some(state)
        })
    }
    /// Capture an input in one pass, publishing only the complete content.
    pub(crate) fn import_input(&self, source: &mut File) -> Result<String> {
        let mut pending = NamedTempFile::new_in(&self.directory)?;
        let (length, sha256) = crate::payload::copy_hashed(source, &mut pending, |_| {})?;
        let object = Artifact { sha256, length };
        self.publish_temp(&object, pending, None, std::time::Instant::now())?;
        Ok(object.sha256)
    }

    pub fn receive(&self, object: &Artifact, source: &mut impl Read) -> Result<()> {
        self.receive_with_permissions(object, source, None)
    }
    pub(crate) fn receive_with_permissions(
        &self,
        object: &Artifact,
        source: &mut impl Read,
        permissions: Option<std::fs::Permissions>,
    ) -> Result<()> {
        let mut tmp = if permissions.is_some() {
            tempfile::Builder::new()
                .prefix("pending-source-")
                .tempfile_in(&self.directory)?
        } else {
            NamedTempFile::new_in(&self.directory)?
        };
        let mut reader = source.take(object.length);
        let progress = (object.length > 0).then(|| self.streams.observe(&object.sha256));
        let (length, hash) = crate::payload::copy_hashed(&mut reader, &mut tmp, |n| {
            if let Some(stream) = &progress {
                stream.advanced(n);
            }
        })?;
        let publish_at = std::time::Instant::now();
        if length != object.length || hash != object.sha256 {
            return Err(Error::Invalid(
                "incomplete artifact or digest mismatch".into(),
            ));
        }
        self.publish_temp(object, tmp, permissions, publish_at)
    }

    pub(crate) fn publish_prefetched(
        &self,
        received: &crate::runner::prefetch::Received,
        permissions: std::fs::Permissions,
    ) -> Result<()> {
        let mut tmp = tempfile::Builder::new()
            .prefix("pending-source-")
            .tempfile_in(&self.directory)?;
        tmp.write_all(&received.data)?;
        self.publish_temp(
            &received.object,
            tmp,
            Some(permissions),
            std::time::Instant::now(),
        )
    }

    fn publish_temp(
        &self,
        object: &Artifact,
        tmp: NamedTempFile,
        permissions: Option<std::fs::Permissions>,
        publish_at: std::time::Instant,
    ) -> Result<()> {
        let final_path = self.path(&object.sha256)?;
        if let Some(permissions) = permissions {
            tmp.as_file().set_permissions(permissions)?;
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
        self.publish.record(publish_at.elapsed());
        Ok(())
    }
}
