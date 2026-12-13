//! Replayable test-boundary events. Only the listening socket is visible to pytest.
use super::{AgentReply, agent};
use crate::{
    Error, Result,
    domain::{AttemptKey, Start},
    protocol,
};
use rustix::fs::inotify;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
use std::mem::MaybeUninit;
use std::os::fd::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Notice {
    Start {
        nodeid: String,
    },
    BeforeTeardown {
        nodeid: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        shared: bool,
    },
    SharedTeardown {
        nodeid: String,
    },
    Failures {
        nodeid: String,
        total: u64,
    },
    SessionExit {
        nodeid: String,
        code: i32,
        reason: String,
    },
}
impl Notice {
    pub fn selector(&self) -> &str {
        match self {
            Self::Start { nodeid }
            | Self::BeforeTeardown { nodeid, .. }
            | Self::SharedTeardown { nodeid }
            | Self::Failures { nodeid, .. }
            | Self::SessionExit { nodeid, .. } => nodeid,
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Event {
    pub number: u64,
    pub key: AttemptKey,
    pub notice: Notice,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Decision {
    BoundaryDecision {
        number: u64,
        allow: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        deferred: bool,
    },
}
impl Decision {
    pub fn allow(&self) -> bool {
        matches!(self, Self::BoundaryDecision { allow: true, .. })
    }
}
fn persist(path: &Path, data: &[u8]) -> Result<()> {
    let dir = path.parent().unwrap();
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(data)?;
    file.as_file().sync_data()?;
    match file.persist_noclobber(path) {
        Ok(_) => {
            File::open(dir)?.sync_all()?;
            Ok(())
        }
        Err(e)
            if e.error.kind() == std::io::ErrorKind::AlreadyExists && fs::read(path)? == data =>
        {
            Ok(())
        }
        Err(e) => Err(e.error.into()),
    }
}
fn until<T>(
    dir: &Path,
    lease: Option<&Path>,
    mut check: impl FnMut() -> Result<Option<T>>,
) -> Result<T> {
    if let Some(value) = check()? {
        return Ok(value);
    }
    let fd = inotify::init(inotify::CreateFlags::CLOEXEC).map_err(std::io::Error::from)?;
    inotify::add_watch(
        &fd,
        dir,
        inotify::WatchFlags::CREATE
            | inotify::WatchFlags::MOVED_TO
            | inotify::WatchFlags::CLOSE_WRITE
            | inotify::WatchFlags::DELETE_SELF,
    )
    .map_err(std::io::Error::from)?;
    if let Some(path) = lease {
        match inotify::add_watch(
            &fd,
            path,
            inotify::WatchFlags::CLOSE_WRITE | inotify::WatchFlags::DELETE_SELF,
        ) {
            Ok(_) | Err(rustix::io::Errno::NOENT) => (),
            Err(e) => return Err(std::io::Error::from(e).into()),
        }
    }
    let mut buffer = [MaybeUninit::uninit(); 1024];
    let mut reader = inotify::Reader::new(fd, &mut buffer);
    loop {
        if let Some(value) = check()? {
            return Ok(value);
        }
        if !dir.is_dir() {
            return Err(Error::Conflict("closed session journal".into()));
        }
        match reader.next() {
            Ok(_) => (),
            Err(rustix::io::Errno::INTR) => (),
            Err(e) => return Err(std::io::Error::from(e).into()),
        }
    }
}
fn socket_path(directory: &File) -> PathBuf {
    PathBuf::from(format!(
        "/proc/self/fd/{}/boundary.sock",
        directory.as_raw_fd()
    ))
}
pub struct Gate {
    dir: PathBuf,
    directory: File,
    thread: Option<std::thread::JoinHandle<Result<()>>>,
}
impl Gate {
    pub fn open(area: &Path, grants: &[Start]) -> Result<Self> {
        let dir = area.join("boundaries");
        fs::create_dir(&dir)?;
        let directory = File::open(&dir)?;
        let listener = UnixListener::bind(socket_path(&directory))?;
        let members: BTreeMap<_, _> = grants
            .iter()
            .filter_map(|s| Some((s.selector.clone()?, s.key.clone())))
            .collect();
        let base = dir.clone();
        let thread = std::thread::spawn(move || -> Result<()> {
            let mut number = 1u64;
            loop {
                let (mut client, _) = listener.accept()?;
                if base.join("done").exists() {
                    break;
                }
                let Some(notice) =
                    protocol::read::<Notice>(&mut BufReader::new(client.try_clone()?))?
                else {
                    continue;
                };
                let key = members
                    .get(notice.selector())
                    .ok_or_else(|| Error::Conflict("unknown session selector".into()))?
                    .clone();
                let needs_response = !matches!(
                    notice,
                    Notice::Failures { .. } | Notice::SharedTeardown { .. }
                );
                persist(
                    &base.join(format!("event-{number}")),
                    &serde_json::to_vec(&Event {
                        number,
                        key,
                        notice,
                    })?,
                )?;
                let decision = if needs_response {
                    let reply = base.join(format!("reply-{number}"));
                    until(&base, None, || {
                        if reply.exists() {
                            Ok(Some(serde_json::from_slice(&fs::read(&reply)?)?))
                        } else if base.join("done").exists() {
                            Ok(Some(Decision::BoundaryDecision {
                                number,
                                allow: false,
                                deferred: false,
                            }))
                        } else {
                            Ok(None)
                        }
                    })?
                } else {
                    Decision::BoundaryDecision {
                        number,
                        allow: true,
                        deferred: false,
                    }
                };
                let _ = protocol::write(&mut client, &decision);
                number += 1;
            }
            Ok(())
        });
        Ok(Self {
            dir,
            directory,
            thread: Some(thread),
        })
    }
    pub fn mount(&self, cmd: &mut Command) {
        cmd.arg("--ro-bind")
            .arg(self.dir.join("boundary.sock"))
            .arg("/run/shardpacer/boundary.sock")
            .args([
                "--setenv",
                "SHARDPACER_BOUNDARY_SOCKET",
                "/run/shardpacer/boundary.sock",
            ]);
    }
}
impl Drop for Gate {
    fn drop(&mut self) {
        let _ = persist(&self.dir.join("done"), b"done");
        let _ = UnixStream::connect(socket_path(&self.directory));
        if let Some(thread) = self.thread.take()
            && let Ok(Err(e)) = thread.join()
        {
            eprintln!("pytest boundary: {e}");
        }
    }
}
pub fn drive(
    root: &Path,
    leader: &AttemptKey,
    input: &mut impl BufRead,
    out: &mut impl Write,
) -> Result<()> {
    let dir = agent::area(root, leader).join("boundaries");
    let db = agent::database(root)?;
    let _ = agent::record(&db, leader)?;
    if super::session::leader_key(&db, leader)? != *leader {
        return Err(Error::Conflict("invalid session owner".into()));
    }
    if !dir.is_dir() {
        let observation = super::recovery::observe(root, &db, leader, false)?;
        if matches!(observation,AgentReply::Attempt{result:None,ref state} if matches!(state.as_str(),"running"|"accepted"|"start_uncertain"|"process_outcome_unknown"))
        {
            return Err(Error::Conflict("session journal unavailable".into()));
        }
        return protocol::write(out, &AgentReply::BoundariesEnded);
    }
    let area = agent::area(root, leader);
    let mut lease_path = area.join("execution.lock");
    if !lease_path.try_exists()? {
        lease_path = area.join("supervisor.lock");
    }
    let lease = match File::open(&lease_path) {
        Ok(file) => Some(file),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    for number in 1u64.. {
        let path = dir.join(format!("event-{number}"));
        let event = until(&dir, lease.as_ref().map(|_| lease_path.as_path()), || {
            if path.exists() {
                Ok(Some(Some(serde_json::from_slice::<Event>(&fs::read(
                    &path,
                )?)?)))
            } else if dir.join("done").exists() {
                Ok(Some(None))
            } else if let Some(file) = &lease {
                match file.try_lock_shared() {
                    Ok(()) => {
                        // A final event can be published between the first read and lock acquisition.
                        match fs::read(&path) {
                            Ok(bytes) => Ok(Some(Some(serde_json::from_slice::<Event>(&bytes)?))),
                            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Some(None)),
                            Err(e) => Err(e.into()),
                        }
                    }
                    Err(std::fs::TryLockError::WouldBlock) => Ok(None),
                    Err(std::fs::TryLockError::Error(e)) => Err(e.into()),
                }
            } else {
                Ok(None)
            }
        })?;
        let Some(event) = event else {
            break;
        };
        protocol::write(out, &AgentReply::Boundary(event))?;
        let decision = protocol::read::<Decision>(input)?.ok_or(Error::Closed)?;
        let Decision::BoundaryDecision {
            number: observed, ..
        } = decision;
        if observed != number {
            return Err(Error::Conflict("unexpected boundary response".into()));
        }
        persist(
            &dir.join(format!("reply-{number}")),
            &serde_json::to_vec(&decision)?,
        )?;
    }
    protocol::write(out, &AgentReply::BoundariesEnded)
}
