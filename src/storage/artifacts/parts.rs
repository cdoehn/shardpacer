//! Request checked ranges of one bound object on the existing SSH channel.
//! A digest follows each binary range. The next request acknowledges its
//! durable receipt. Neither incomplete bytes nor receipts are public objects.
use super::{Artifact, File, NamedTempFile, Objects};
use crate::transport::packets::{PacketReader, PacketWriter};
use crate::{Error, Result, payload, protocol, transfer::Stream};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, OpenOptions, Permissions};
use std::io::{self, BufRead, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::Instant;

pub(crate) mod staging;

pub(crate) const PART: u64 = 16 * 1024 * 1024;
const RECEIPT: u64 = 64; // ASCII SHA-256 per slot, implicit position and length.

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Request {
    ReadPart { offset: u64, length: u64 },
    PartsComplete,
}

#[derive(Serialize, Deserialize)]
struct Seal {
    offset: u64,
    length: u64,
    sha256: String,
}

fn control<T: serde::de::DeserializeOwned>(reader: &mut impl BufRead) -> Result<T> {
    protocol::read(&mut reader.take(1024))?
        .ok_or_else(|| io::Error::from(io::ErrorKind::UnexpectedEof).into())
}

/// Feed the aggregate and the part hash from the same bounded read.
struct Hashed<'a, R>(&'a mut R, &'a mut Sha256);
impl<R: Read> Read for Hashed<'_, R> {
    fn read(&mut self, data: &mut [u8]) -> io::Result<usize> {
        let n = self.0.read(data)?;
        self.1.update(&data[..n]);
        Ok(n)
    }
}

/// The controller owns the permit and counts only file bytes inside framing.
pub(crate) struct Wire<'a> {
    pub maximum: u64,
    pub stream: Option<&'a Stream<'a>>,
}

impl Wire<'_> {
    pub(crate) fn send(
        &self,
        object: &Artifact,
        file: &mut File,
        incoming: &mut impl BufRead,
        outgoing: &mut impl Write,
    ) -> Result<u64> {
        let base = file.stream_position()?;
        let mut next = 0;
        let mut sent = 0;
        let mut full = Sha256::new();
        while let Request::ReadPart { offset, length } = control(incoming)? {
            if offset < next
                || offset >= object.length
                || offset % PART != 0
                || length != PART.min(object.length - offset)
            {
                return Err(Error::Invalid("invalid or repeated object range".into()));
            }
            if offset != next {
                file.seek(SeekFrom::Start(
                    base.checked_add(offset)
                        .ok_or_else(|| Error::Invalid("source offset overflow".into()))?,
                ))?;
            }
            let mut range = Read::by_ref(file).take(length);
            let mut input = Hashed(&mut range, &mut full);
            let mut packets = PacketWriter::new(outgoing, self.maximum);
            let (n, sha256) = match self.stream {
                Some(permit) => {
                    payload::copy_hashed(&mut input, &mut permit.sender(&mut packets), |_| {})?
                }
                None => payload::copy_hashed(&mut input, &mut packets, |_| {})?,
            };
            if n != length {
                return Err(Error::Conflict("truncated source object".into()));
            }
            sent += n;
            next = offset + length;
            if sent == object.length && format!("{:x}", full.clone().finalize()) != object.sha256 {
                return Err(Error::Conflict("source object digest changed".into()));
            }
            protocol::write(
                outgoing,
                &Seal {
                    offset,
                    length,
                    sha256,
                },
            )?;
        }
        Ok(sent)
    }
}

struct Pending {
    data: File,
    journal: File,
    path: PathBuf,
    index: PathBuf,
}

fn writable(path: &Path) -> Result<File> {
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .read(true)
        .write(true)
        .open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.nlink() > 1 {
        return Err(Error::Conflict("invalid transfer staging file".into()));
    }
    Ok(file)
}

impl Pending {
    fn open(root: &Path, object: &Artifact) -> Result<Self> {
        let dir = root.join(".incoming");
        crate::service::create_state(&dir)?;
        if !dir.symlink_metadata()?.is_dir() {
            return Err(Error::Conflict("invalid transfer directory".into()));
        }
        let stem = dir.join(staging::stem(object));
        let path = stem.with_extension("data");
        let index = stem.with_extension("sha256");
        // A waiter may have opened the old journal just before publication.
        // In that case bind the new lock before opening any payload file.
        let journal = loop {
            let file = writable(&index)?;
            file.lock()?;
            if file.metadata()?.nlink() != 0 {
                break file;
            }
        };
        let data = writable(&path)?;
        if data.metadata()?.len() > object.length {
            data.set_len(object.length)?;
        }
        File::open(&dir)?.sync_all()?;
        Ok(Self {
            data,
            journal,
            path,
            index,
        })
    }

    fn reuse(&mut self, offset: u64, length: u64, full: &mut Sha256) -> Result<bool> {
        let mut expected = [0; RECEIPT as usize];
        let pos = offset / PART * RECEIPT;
        if self.journal.metadata()?.len() < pos + RECEIPT
            || self.data.metadata()?.len() < offset + length
        {
            return Ok(false);
        }
        self.journal.seek(SeekFrom::Start(pos))?;
        self.journal.read_exact(&mut expected)?;
        self.data.seek(SeekFrom::Start(offset))?;
        let mut range = Read::by_ref(&mut self.data).take(length);
        let mut candidate = full.clone();
        let (n, hash) = payload::copy_hashed(
            &mut Hashed(&mut range, &mut candidate),
            &mut io::sink(),
            |_| {},
        )?;
        if n != length || hash.as_bytes() != expected {
            return Ok(false);
        }
        *full = candidate;
        Ok(true)
    }

    fn finish(
        self,
        objects: &Objects,
        object: &Artifact,
        permissions: Option<Permissions>,
    ) -> Result<()> {
        let file =
            NamedTempFile::from_parts(self.data, tempfile::TempPath::try_from_path(self.path)?);
        objects.publish_temp(
            object,
            file,
            super::Publication::Content(permissions),
            Instant::now(),
        )?;
        fs::remove_file(&self.index)?;
        File::open(self.index.parent().unwrap())?.sync_all()?;
        Ok(())
    }
}

impl Objects {
    pub(crate) fn receive_parts(
        &self,
        object: &Artifact,
        wire: &Wire<'_>,
        input: &mut impl BufRead,
        out: &mut impl Write,
        permissions: Option<Permissions>,
    ) -> Result<u64> {
        let target = self.path(&object.sha256)?;
        if object.length == 0 || object.length > i64::MAX as u64 || wire.maximum == 0 {
            return Err(Error::Invalid("invalid object or packet length".into()));
        }
        let mut saved = Pending::open(&self.directory, object)?;
        if target.exists() && self.require(object).is_ok() {
            fs::remove_file(&saved.path)?;
            fs::remove_file(&saved.index)?;
            protocol::write(out, &Request::PartsComplete)?;
            return Ok(0);
        }
        let progress = self.streams.observe(&object.sha256);
        let mut full = Sha256::new();
        let mut received = 0u64;
        for offset in (0..object.length).step_by(PART as usize) {
            let length = PART.min(object.length - offset);
            if saved.reuse(offset, length, &mut full)? {
                progress.advanced(length);
                continue;
            }
            protocol::write(out, &Request::ReadPart { offset, length })?;
            saved.data.seek(SeekFrom::Start(offset))?;
            let mut packets = PacketReader::new(input, wire.maximum, length);
            let advanced = |n| progress.advanced(n);
            let (n, hash) = match wire.stream {
                Some(permit) => payload::copy_hashed(
                    &mut Hashed(&mut permit.receiver(&mut packets), &mut full),
                    &mut saved.data,
                    advanced,
                )?,
                None => payload::copy_hashed(
                    &mut Hashed(&mut packets, &mut full),
                    &mut saved.data,
                    advanced,
                )?,
            };
            let seal: Seal = control(input)?;
            if n != length || seal.offset != offset || seal.length != length || hash != seal.sha256
            {
                return Err(Error::Conflict("invalid object part receipt".into()));
            }
            saved.data.sync_data()?;
            saved
                .journal
                .seek(SeekFrom::Start(offset / PART * RECEIPT))?;
            saved.journal.write_all(hash.as_bytes())?;
            saved.journal.sync_data()?;
            received += n;
        }
        if saved.data.metadata()?.len() != object.length
            || format!("{:x}", full.finalize()) != object.sha256
        {
            saved.journal.set_len(0)?;
            return Err(Error::Conflict("reassembled object digest mismatch".into()));
        }
        saved.finish(self, object, permissions)?;
        protocol::write(out, &Request::PartsComplete)?;
        Ok(received)
    }
}

#[cfg(test)]
mod tests;
