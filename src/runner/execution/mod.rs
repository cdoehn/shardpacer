//! Replayable test-boundary events. Only the listening socket is visible to pytest.
mod journal;
use super::{AgentReply, agent};
use crate::{
    Error, Result,
    domain::{AttemptKey, Start},
    protocol,
};
use journal::Journal;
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
    fn needs_response(&self) -> bool {
        !matches!(self, Self::Failures { .. } | Self::SharedTeardown { .. })
    }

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
    /// Sum of finished Pytest phases before this start, excluding nested reports.
    /// Older journals and the first start have no accumulated time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_test_ns: Option<u64>,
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
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct WireDecision {
    #[serde(flatten)]
    pub decision: Decision,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivery: Option<super::blocks::Manifest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claimed: Option<String>,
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
pub(super) fn until_journal<T>(
    dir: &Path,
    lease: Option<&Path>,
    journal: Option<&Path>,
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
    let mut reader = inotify::Reader::new(&fd, &mut buffer);
    let mut watch_file = journal;
    loop {
        if let Some(path) = watch_file {
            match inotify::add_watch(
                &fd,
                path,
                inotify::WatchFlags::MODIFY | inotify::WatchFlags::DELETE_SELF,
            ) {
                Ok(_) => watch_file = None,
                Err(rustix::io::Errno::NOENT) => (),
                Err(e) => return Err(std::io::Error::from(e).into()),
            }
        }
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
#[derive(Serialize, Deserialize)]
struct StoredEvent {
    #[serde(flatten)]
    event: Event,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ready: Option<AttemptKey>,
}

pub struct Gate {
    dir: PathBuf,
    directory: File,
    thread: Option<std::thread::JoinHandle<Result<()>>>,
}
impl Gate {
    pub fn open(root: &Path, area: &Path, grants: std::sync::Arc<Vec<Start>>) -> Result<Self> {
        let dir = area.join("boundaries");
        fs::create_dir(&dir)?;
        let directory = File::open(&dir)?;
        let mut records = Journal::create(&dir)?;
        File::open(area)?.sync_all()?;
        let listener = UnixListener::bind(socket_path(&directory))?;
        let members: BTreeMap<_, _> = grants
            .iter()
            .enumerate()
            .filter_map(|(i, s)| Some((s.selector.clone()?, i)))
            .collect();
        let root = root.to_path_buf();
        let log = area.join("pytest-events.jsonl");
        let base = dir.clone();
        let thread = std::thread::spawn(move || -> Result<()> {
            let mut number = 1u64;
            let db = agent::database(&root)?;
            let mut previous: Option<usize> = None;
            let mut journal = None;
            let mut elapsed = 0u64;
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
                let index = *members
                    .get(notice.selector())
                    .ok_or_else(|| Error::Conflict("unknown session selector".into()))?;
                let key = grants[index].key.clone();
                let mut ready = None;
                let mut completed_test_ns = None;
                if grants.len() > 1 && matches!(notice, Notice::Start { .. }) {
                    if let Some(prior) = previous {
                        let member = &grants[prior];
                        let selector = member.selector.as_deref().expect("bound member");
                        if journal.is_none() {
                            journal = Some(crate::pytest::MemberJournal::open(&log)?);
                        }
                        let state = journal
                            .as_mut()
                            .expect("opened event reader")
                            .completed(selector)?;
                        if let Some(state) = state
                            && super::control::reason(&db, &member.key)?.is_none()
                        {
                            // Use the journal delta even if early artifact delivery fails.
                            for report in state
                                .reports
                                .iter()
                                .filter(|r| r.nodeid == selector && r.subtest.is_none())
                            {
                                if let Some(nanos) = report.duration_ns() {
                                    elapsed = elapsed.saturating_add(nanos);
                                }
                            }
                            // Failures in optional early delivery leave normal session completion available.
                            match agent::save_member(
                                &root,
                                &db,
                                &grants,
                                member,
                                &state,
                                agent::MemberEnd::AtBoundary,
                            ) {
                                Ok(()) => ready = Some(member.key.clone()),
                                Err(error) => eprintln!("deferred member outcome: {error}"),
                            }
                        }
                        completed_test_ns = Some(elapsed);
                    }
                    previous = Some(index);
                }
                let needs_response = notice.needs_response();
                records.publish(&StoredEvent {
                    event: Event {
                        number,
                        key,
                        notice,
                        completed_test_ns,
                    },
                    ready,
                })?;
                let decision = if needs_response {
                    until_journal(&base, None, Some(&base.join(journal::NAME)), || {
                        if let Some(reply) = records.read::<Decision>(false)? {
                            let Decision::BoundaryDecision {
                                number: observed, ..
                            } = reply;
                            if observed != number {
                                return Err(Error::Conflict("misordered boundary reply".into()));
                            }
                            Ok(Some(reply))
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
fn next_event(
    dir: &Path,
    records: &mut Option<Journal>,
    number: u64,
    ended: bool,
) -> Result<Option<StoredEvent>> {
    if records.is_none() {
        *records = Journal::open(&dir.join(journal::NAME))?;
    }
    if let Some(log) = records {
        return log.read(ended);
    }
    // In-flight occupancies created before the journal upgrade.
    match fs::read(dir.join(format!("event-{number}"))) {
        Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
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
    let grants = super::session::grants(&db, leader.attempt_id.as_str())?;
    let blocks = grants
        .chunk_by(|a, b| a.block_id == b.block_id)
        .collect::<Vec<_>>();
    let next_blocks = blocks
        .iter()
        .skip(1)
        .map(|b| (&b[0].key.attempt_id, *b))
        .collect::<BTreeMap<_, _>>();
    let fingerprint = if next_blocks.is_empty() {
        String::new()
    } else {
        let env = super::session::environment(&db, leader.attempt_id.as_str())?
            .ok_or_else(|| Error::Conflict("missing session fingerprint".into()))?;
        crate::domain::digest(&serde_json::to_vec(&env)?)
    };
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
    let path = dir.join(journal::NAME);
    let mut records = None;
    for number in 1u64.. {
        let event = until_journal(
            &dir,
            lease.as_ref().map(|_| lease_path.as_path()),
            Some(&path),
            || {
                // Check the final state before reading so publication immediately
                // before shutdown cannot be mistaken for an empty journal.
                let ended = dir.join("done").try_exists()?
                    || match &lease {
                        Some(file) => match file.try_lock_shared() {
                            Ok(()) => true,
                            Err(std::fs::TryLockError::WouldBlock) => false,
                            Err(std::fs::TryLockError::Error(e)) => return Err(e.into()),
                        },
                        None => false,
                    };
                let event = next_event(&dir, &mut records, number, ended)?;
                Ok((ended || event.is_some()).then_some(event))
            },
        )?;
        let Some(event) = event else {
            break;
        };
        if event.event.number != number {
            return Err(Error::Conflict("misordered boundary event".into()));
        }
        let needs_response = event.event.notice.needs_response();
        let completed = event
            .ready
            .as_ref()
            .map(|key| agent::record(&db, key))
            .transpose()?
            .and_then(|(_, finish)| finish)
            .map(Box::new);
        let entering = if matches!(event.event.notice, Notice::Start { .. }) {
            next_blocks.get(&event.event.key.attempt_id).copied()
        } else {
            None
        };
        protocol::write(
            out,
            &AgentReply::Boundary {
                event: event.event,
                completed,
            },
        )?;
        let wire = protocol::read::<WireDecision>(input)?.ok_or(Error::Closed)?;
        let decision = wire.decision;
        let Decision::BoundaryDecision {
            number: observed, ..
        } = decision;
        if observed != number {
            return Err(Error::Conflict("unexpected boundary response".into()));
        }
        if let Some(block) = entering
            && decision.allow()
        {
            let mut delivered = wire
                .delivery
                .ok_or_else(|| Error::Conflict("missing follow-up transport block".into()))?;
            if let Some(token) = wire.claimed {
                delivered.use_claim(&db, &token)?;
            }
            let expected = super::blocks::Manifest::from_grants(block, &fingerprint)?;
            if delivered != expected {
                return Err(Error::Conflict(
                    "follow-up delivery differs from session selection".into(),
                ));
            }
            persist(
                &dir.join(format!("block-{}", block[0].key.attempt_id.as_str())),
                &serde_json::to_vec(&delivered)?,
            )?;
        }
        if needs_response {
            if let Some(log) = &mut records {
                log.publish(&decision)?;
            } else {
                persist(
                    &dir.join(format!("reply-{number}")),
                    &serde_json::to_vec(&decision)?,
                )?;
            }
        }
    }
    protocol::write(out, &AgentReply::BoundariesEnded)
}
