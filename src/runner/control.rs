//! Only a live attempt supervisor holds the kernel handle that can end its own namespace.
use crate::domain::{AttemptKey, OccupancyId};
use crate::{Error, Result};
use rusqlite::{Connection, OptionalExtension, params};
use rustix::process::{Pid, PidfdFlags, Signal, pidfd_open, pidfd_send_signal};
use std::fs::File;
use std::io::ErrorKind;
use std::os::fd::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Child, ExitStatus};

pub const SCHEMA: &str =
    "CREATE TABLE IF NOT EXISTS abort_requests(attempt TEXT PRIMARY KEY, reason TEXT NOT NULL);";
fn address(area: &Path) -> Result<(File, PathBuf)> {
    let dir = File::open(area)?;
    let address = PathBuf::from(format!("/proc/self/fd/{}/abort.sock", dir.as_raw_fd()));
    Ok((dir, address))
}
pub fn reason(db: &Connection, key: &AttemptKey) -> Result<Option<String>> {
    Ok(db
        .query_row(
            "SELECT reason FROM abort_requests WHERE attempt=?",
            [key.attempt_id.as_str()],
            |r| r.get(0),
        )
        .optional()?)
}
pub fn request(
    root: &Path,
    db: &mut Connection,
    key: &AttemptKey,
    occupancy: &OccupancyId,
    why: &str,
) -> Result<super::AgentReply> {
    if why.trim().is_empty() {
        return Err(Error::Invalid("missing abort reason".into()));
    }
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let (state, result) = super::agent::record(&tx, key)?;
    let current: String = tx.query_row(
        "SELECT occupancy FROM jobs WHERE attempt=?",
        [key.attempt_id.as_str()],
        |r| r.get(0),
    )?;
    if current != occupancy.as_str() {
        return Err(Error::Conflict("stale occupancy".into()));
    }
    if result.is_some() {
        return super::agent::inspect(&tx, key);
    }
    let leader = super::session::leader_key(&tx, key)?;
    tx.execute(
        "INSERT OR IGNORE INTO abort_requests VALUES(?,?)",
        params![leader.attempt_id.as_str(), why],
    )?;
    tx.commit()?;
    let notified = (|| -> Result<()> {
        let (_dir, path) = address(&super::agent::area(root, &leader))?;
        UnixStream::connect(path)?;
        Ok(())
    })();
    match notified {
        Ok(()) => (),
        Err(Error::Io(e))
            if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::ConnectionRefused) => {}
        Err(e) => return Err(e),
    }
    Ok(super::AgentReply::Attempt {
        state,
        result: None,
    })
}

pub struct AbortListener(UnixListener);
impl AbortListener {
    pub fn bind(area: &Path) -> Result<Self> {
        let (_dir, addr) = address(area)?;
        Ok(Self(UnixListener::bind(addr)?))
    }
    pub fn wait(self, mut child: Child, already_cancelled: bool) -> Result<ExitStatus> {
        let fd = match pidfd_open(Pid::from_child(&child), PidfdFlags::empty()) {
            Ok(fd) => fd,
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(std::io::Error::from(e).into());
            }
        };
        // The supervisor exits with the attempt. A request persisted during setup wakes
        // this listener even before accept(), and a late signal cannot reach a reused PID.
        std::thread::spawn(move || {
            if already_cancelled || self.0.accept().is_ok() {
                let _ = pidfd_send_signal(&fd, Signal::KILL);
            }
        });
        Ok(child.wait()?)
    }
}
