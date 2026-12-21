pub(crate) mod parts;
use crate::domain::{Artifact, is_digest};
use crate::{Error, Result};
use std::collections::BTreeMap;
use std::fs::{DirBuilder, File};
use std::io::{ErrorKind, Read, Seek, Write};
use std::os::unix::fs::MetadataExt;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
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
/// Sealed outputs keep a link in their attempt until the controller ACK.
/// Other publishers may keep a verified object already at this digest.
enum Publication {
    Content(Option<std::fs::Permissions>),
    Sealed,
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
        Ok(self.verified_file(hash)?.0)
    }
    fn verified_file(&self, hash: &str) -> Result<(File, FileState)> {
        let path = self.path(hash)?;
        match File::options()
            .read(true)
            .custom_flags(
                (rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32,
            )
            .open(path)
        {
            Err(e) if e.kind() == ErrorKind::NotFound => {
                Err(Error::Missing(format!("artifact {hash}")))
            }
            Err(e) => Err(e.into()),
            Ok(mut file) => {
                if !file.metadata()?.is_file() {
                    return Err(Error::Conflict("expected a regular stored object".into()));
                }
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
                Ok((file, before))
            }
        }
    }

    /// The open descriptor and its ctime bind this copy to the bytes previously
    /// hashed. Keep the kernel copy path for both packs and detached checkouts.
    pub(crate) fn append_to(&self, hash: &str, pack: &mut File) -> Result<u64> {
        self.copy_verified(hash, pack, false)
    }

    pub(crate) fn checkout(&self, hash: &str, path: &Path, mode: u32) -> Result<()> {
        let mut target = File::create_new(path)?;
        self.copy_verified(hash, &mut target, true)?;
        target.set_permissions(std::fs::Permissions::from_mode(mode & 0o777))?;
        target.sync_all()?;
        Ok(())
    }

    fn copy_verified(&self, hash: &str, target: &mut File, clone: bool) -> Result<u64> {
        let (mut file, before) = self.verified_file(hash)?;
        let copied = if clone && rustix::fs::ioctl_ficlone(&*target, &file).is_ok() {
            target.metadata()?.len()
        } else {
            std::io::copy(&mut file, target)?
        };
        if copied != before.length || FileState::read(&file)? != before {
            return Err(Error::Conflict("stored object changed during copy".into()));
        }
        Ok(copied)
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
    /// The script namespace is gone. Keep a second link to the sealed result
    /// in the host's object store. The attempt owns its link until ACK, even
    /// when a concurrent transfer replaces the cached copy of the same bytes.
    pub(crate) fn seal_output(&self, path: &Path) -> Result<Artifact> {
        use std::fs;
        let mut file = File::open(path)?;
        let meta = file.metadata()?;
        if !meta.is_file() || !fs::symlink_metadata(path)?.is_file() {
            return Err(Error::Invalid("expected a regular script result".into()));
        }
        let staging = tempfile::Builder::new()
            .prefix("sealing-")
            .tempdir_in(&self.directory)?;
        let link = staging.path().join("result");
        // Do not change permissions on any pre-existing aliases. A separate
        // cache mount may also require streaming the result into a new inode.
        if meta.nlink() != 1 || fs::hard_link(path, &link).is_err() {
            return self.import_file(&mut file);
        }
        file.set_permissions(fs::Permissions::from_mode(0o400))?;
        let before = FileState::read(&file)?;
        let (length, sha256) =
            crate::payload::copy_hashed(&mut file, &mut std::io::sink(), |_| {})?;
        if before.length != length || FileState::read(&File::open(&link)?)? != before {
            return Err(Error::Conflict(
                "script output changed while sealing".into(),
            ));
        }
        let object = Artifact { sha256, length };
        let tmp = NamedTempFile::from_parts(file, tempfile::TempPath::try_from_path(link)?);
        self.publish_temp(&object, tmp, Publication::Sealed, std::time::Instant::now())?;
        Ok(object)
    }

    /// Capture an input in one pass, publishing only the complete content.
    pub(crate) fn import_input(&self, source: &mut File) -> Result<String> {
        Ok(self.import_file(source)?.sha256)
    }

    fn import_file(&self, source: &mut File) -> Result<Artifact> {
        let before = FileState::read(source)?;
        let mut pending = NamedTempFile::new_in(&self.directory)?;
        let (length, sha256) = crate::payload::copy_hashed(source, &mut pending, |_| {})?;
        if before.length != length || FileState::read(source)? != before {
            return Err(Error::Conflict("object changed during import".into()));
        }
        let object = Artifact { sha256, length };
        self.publish_temp(
            &object,
            pending,
            Publication::Content(None),
            std::time::Instant::now(),
        )?;
        Ok(object)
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
        self.publish_temp(object, tmp, Publication::Content(permissions), publish_at)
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
            Publication::Content(Some(permissions)),
            std::time::Instant::now(),
        )
    }

    fn publish_temp(
        &self,
        object: &Artifact,
        tmp: NamedTempFile,
        publication: Publication,
        publish_at: std::time::Instant,
    ) -> Result<()> {
        let final_path = self.path(&object.sha256)?;
        if tmp.as_file().metadata()?.len() != object.length {
            return Err(Error::Conflict(
                "object length changed before publication".into(),
            ));
        }
        if let Publication::Content(Some(ref permissions)) = publication {
            tmp.as_file().set_permissions(permissions.clone())?;
        }
        tmp.as_file().sync_all()?;
        let published = if matches!(publication, Publication::Sealed) {
            Some(tmp.persist(&final_path).map_err(|e| e.error)?)
        } else {
            match tmp.persist_noclobber(&final_path) {
                Ok(file) => Some(file),
                Err(e) if e.error.kind() == ErrorKind::AlreadyExists => {
                    match self.require(object) {
                        Ok(()) => None,
                        Err(Error::Conflict(_)) => {
                            Some(e.file.persist(&final_path).map_err(|e| e.error)?)
                        }
                        Err(other) => return Err(other),
                    }
                }
                Err(e) => return Err(e.error.into()),
            }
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
