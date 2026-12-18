//! One private log per occupancy. Gate appends events. The SSH driver appends
//! a reply only where Gate actually waits. Reconnecting drivers start at zero
//! and must agree with every previously published reply.
use crate::{Error, Result, domain::digest};
use serde::{Serialize, de::DeserializeOwned};
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, ErrorKind, Seek, SeekFrom, Write};
use std::path::Path;

pub(super) const NAME: &str = "events-v1.log";

pub(super) struct Journal {
    file: File,
    offset: u64,
}

struct Lock<'a>(&'a File);

impl Drop for Lock<'_> {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

impl Journal {
    pub(super) fn create(dir: &Path) -> Result<Self> {
        let file = OpenOptions::new()
            .read(true)
            .append(true)
            .create_new(true)
            .open(dir.join(NAME))?;
        File::open(dir)?.sync_all()?;
        Ok(Self { file, offset: 0 })
    }

    pub(super) fn open(path: &Path) -> Result<Option<Self>> {
        match OpenOptions::new().read(true).append(true).open(path) {
            Ok(file) => Ok(Some(Self { file, offset: 0 })),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    // Always seek to the record boundary. Buffered read-ahead cannot consume
    // the next decision and an incomplete terminal write stays unconsumed.
    fn line(&self) -> Result<Vec<u8>> {
        let mut input = &self.file;
        input.seek(SeekFrom::Start(self.offset))?;
        let mut bytes = Vec::new();
        BufReader::new(input).read_until(b'\n', &mut bytes)?;
        Ok(bytes)
    }

    pub(super) fn read<T: DeserializeOwned>(&mut self, ended: bool) -> Result<Option<T>> {
        self.file.lock_shared()?;
        let _lock = Lock(&self.file);
        let line = self.line()?;
        if line.is_empty() {
            return Ok(None);
        }
        if !line.ends_with(b"\n") {
            if ended {
                return Err(Error::Conflict("truncated boundary journal".into()));
            }
            return Ok(None);
        }
        let Some((hash, body)) = line[..line.len() - 1].split_at_checked(64) else {
            return Err(Error::Conflict("short boundary journal record".into()));
        };
        if hash != digest(body).as_bytes() {
            return Err(Error::Conflict("corrupt boundary journal record".into()));
        }
        let value = serde_json::from_slice(body)?;
        // A killed publisher may have released its lock before sync_data.
        self.file.sync_data()?;
        self.offset += line.len() as u64;
        Ok(Some(value))
    }

    pub(super) fn publish(&mut self, value: &impl Serialize) -> Result<()> {
        let body = serde_json::to_vec(value)?;
        let mut record = digest(&body).into_bytes();
        record.extend_from_slice(&body);
        record.push(b'\n');
        self.file.lock()?;
        let _lock = Lock(&self.file);
        let previous = self.line()?;
        if previous != record {
            // Complete an interrupted append only at the tail and only with
            // the same prefix. Never overwrite another driver's decision.
            if !record.starts_with(&previous) {
                return Err(Error::Conflict(
                    "conflicting boundary journal replay".into(),
                ));
            }
            (&self.file).write_all(&record[previous.len()..])?;
        }
        self.file.sync_data()?;
        self.offset += record.len() as u64;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Decision, Event, Notice, StoredEvent, next_event, persist};
    use super::*;

    fn event(number: u64, notice: Notice) -> StoredEvent {
        StoredEvent {
            event: Event {
                completed_test_ns: None,
                number,
                notice,
                key: serde_json::from_str(
                    r#"{"batch_id":"batch","attempt_id":"attempt","test_id":"case"}"#,
                )
                .unwrap(),
            },
            ready: None,
        }
    }
    fn reply(allow: bool) -> Decision {
        Decision::BoundaryDecision {
            number: 1,
            allow,
            deferred: false,
        }
    }
    #[test]
    fn reconnect_compares_decisions_and_skips_one_way_replies() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        let mut gate = Journal::create(base).unwrap();
        let mut driver = None;
        gate.publish(&event(1, Notice::Start { nodeid: "t".into() }))
            .unwrap();
        let first = next_event(base, &mut driver, 1, false).unwrap().unwrap();
        assert!(first.event.notice.needs_response());
        driver.unwrap().publish(&reply(true)).unwrap();
        assert!(gate.read::<Decision>(false).unwrap().unwrap().allow());
        gate.publish(&event(2, Notice::SharedTeardown { nodeid: "t".into() }))
            .unwrap();
        gate.publish(&event(
            3,
            Notice::Failures {
                nodeid: "t".into(),
                total: 1,
            },
        ))
        .unwrap();
        let path = base.join(NAME);
        let before = std::fs::read(&path).unwrap();
        let mut resumed = Journal::open(&path).unwrap().unwrap();
        assert_eq!(
            resumed
                .read::<StoredEvent>(true)
                .unwrap()
                .unwrap()
                .event
                .number,
            1
        );
        assert!(resumed.publish(&reply(false)).is_err());
        resumed.publish(&reply(true)).unwrap();
        for n in [2, 3] {
            let item = resumed.read::<StoredEvent>(true).unwrap().unwrap();
            assert_eq!(item.event.number, n);
            assert!(!item.event.notice.needs_response());
        }
        assert!(resumed.read::<StoredEvent>(true).unwrap().is_none());
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert_eq!(std::fs::read_dir(base).unwrap().count(), 1);
    }
    #[test]
    fn torn_tail_requires_a_matching_retry_and_corruption_fails_closed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(NAME);
        let mut gate = Journal::create(dir.path()).unwrap();
        gate.publish(&reply(true)).unwrap();
        let original = std::fs::read(&path).unwrap();
        let mut reader = Journal::open(&path).unwrap().unwrap();
        std::fs::write(&path, &original[..original.len() - 3]).unwrap();
        assert!(reader.read::<Decision>(false).unwrap().is_none());
        assert!(reader.read::<Decision>(true).is_err());
        let mut retry = Journal::open(&path).unwrap().unwrap();
        assert!(retry.publish(&reply(false)).is_err());
        retry.publish(&reply(true)).unwrap();
        assert!(reader.read::<Decision>(true).unwrap().unwrap().allow());
        assert_eq!(std::fs::read(&path).unwrap(), original);
        let mut corrupt = original;
        corrupt[0] ^= 1;
        std::fs::write(&path, &corrupt).unwrap();
        let mut retry = Journal::open(&path).unwrap().unwrap();
        assert!(retry.read::<Decision>(true).is_err());
        assert!(retry.publish(&reply(true)).is_err());
        assert_eq!(std::fs::read(path).unwrap(), corrupt);
    }
    #[test]
    fn old_occupancy_retains_its_individual_boundary_files() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        let mut driver = None;
        let first = event(
            1,
            Notice::Start {
                nodeid: "old".into(),
            },
        );
        persist(&base.join("event-1"), &serde_json::to_vec(&first).unwrap()).unwrap();
        let observed = next_event(base, &mut driver, 1, true).unwrap().unwrap();
        assert_eq!(observed.event.notice, first.event.notice);
        assert!(next_event(base, &mut driver, 2, true).unwrap().is_none());
        assert!(driver.is_none());
        assert!(!base.join(NAME).exists());
    }
}
