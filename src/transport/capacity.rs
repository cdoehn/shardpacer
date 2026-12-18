//! A disposable SSH master measures the number of sessions that can coexist.
//! It owns no worker slot and never borrows a runner-agent channel.
use super::{HostId, Registration, ssh_command};
use serde::{Deserialize, Serialize};
use std::io::{self, Read};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Child, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const LIMIT: Duration = Duration::from_secs(10);
const HOLD: &str = r#"printf 'sp-capacity %s\n' "$SSH_CONNECTION"; IFS= read -r sp_done"#;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum CapacityStatus {
    #[serde(rename = "OK")]
    Ok,
    Warning,
    Unknown,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SshCapacity {
    pub measured_unix_ms: u64,
    pub status: CapacityStatus,
    pub workers: u32,
    pub target: u64,
    pub observed: u64,
    pub recommended_max_sessions: u64,
    pub reason: Option<String>,
}

impl SshCapacity {
    pub fn message(&self, host: &HostId) -> String {
        let name = host.as_str();
        let info = format!("{} workers, target {}", self.workers, self.target);
        match self.status {
            CapacityStatus::Ok => format!(
                "OK {name}: At least {} shared SSH sessions ({info})",
                self.observed
            ),
            CapacityStatus::Warning => format!(
                "Warning {name}: {} shared SSH sessions observed ({info}). Recommended MaxSessions {}",
                self.observed, self.recommended_max_sessions
            ),
            CapacityStatus::Unknown => format!(
                "Unknown {name}: {} ({info})",
                self.reason.as_deref().unwrap_or("SSH capacity unavailable")
            ),
        }
    }
}

#[derive(Debug)]
enum Failure {
    Refused,
    Unclear(&'static str),
}
impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        if matches!(
            error.kind(),
            io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
        ) {
            Self::Unclear("SSH capacity check timed out")
        } else {
            Self::Unclear("SSH capacity check failed")
        }
    }
}

#[derive(Default)]
struct Sessions(Vec<Child>);
impl Drop for Sessions {
    fn drop(&mut self) {
        // Drop the input pipes even if a session has not yet returned its tuple.
        for child in self.0.iter_mut().rev() {
            drop(child.stdin.take());
            let _ = child.kill();
        }
        for child in self.0.iter_mut().rev() {
            let _ = child.wait();
        }
    }
}

fn tuple(stream: &mut UnixStream, deadline: Instant) -> Result<String, Failure> {
    let mut buffer = [0; 8192];
    let mut n = 0;
    while n < buffer.len() {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(Failure::Unclear("SSH capacity check timed out"));
        }
        stream.set_read_timeout(Some(left))?;
        let read = stream.read(&mut buffer[n..])?;
        if read == 0 {
            break;
        }
        n += read;
        for row in buffer[..n]
            .split_inclusive(|&byte| byte == b'\n')
            .filter(|line| line.ends_with(b"\n"))
        {
            let line = String::from_utf8_lossy(row);
            if let Some(fields) = line.trim_end().strip_prefix("sp-capacity ") {
                let v: Vec<_> = fields.split_ascii_whitespace().collect();
                if let [a, p, b, q] = v.as_slice()
                    && [a, b].iter().all(|ip| {
                        ip.split('%')
                            .next()
                            .unwrap_or("")
                            .parse::<std::net::IpAddr>()
                            .is_ok()
                    })
                    && [p, q]
                        .iter()
                        .all(|port| port.parse::<u16>().is_ok_and(|value| value > 0))
                {
                    return Ok(fields.to_owned());
                }
                return Err(Failure::Unclear("Invalid SSH_CONNECTION"));
            }
            if line.contains("session request failed: Session open refused by peer") {
                return Err(Failure::Refused);
            }
            if line.contains("Host key verification failed")
                || line.contains("REMOTE HOST IDENTIFICATION HAS CHANGED")
            {
                return Err(Failure::Unclear("SSH host key verification failed"));
            }
            if line.contains("Permission denied") {
                return Err(Failure::Unclear("SSH authentication failed"));
            }
        }
    }
    Err(Failure::Unclear("No verifiable SSH_CONNECTION"))
}

fn probe(
    reg: &Registration,
    pins: &Path,
    out: &mut SshCapacity,
    deadline: Instant,
) -> Result<(), Failure> {
    let dir = tempfile::Builder::new()
        .prefix("sp-capacity-")
        .tempdir_in("/tmp")?;
    let mut sessions = Sessions::default();
    let mut first = None;
    while out.observed < out.target {
        if Instant::now() >= deadline {
            return Err(Failure::Unclear("SSH capacity check timed out"));
        }
        let (mut input, output) = UnixStream::pair()?;
        let child = ssh_command(reg, pins, dir.path(), first.is_none())
            .env("LC_ALL", "C")
            .arg(HOLD)
            .stdin(Stdio::piped())
            .stdout(OwnedFd::from(output.try_clone()?))
            .stderr(OwnedFd::from(output))
            .spawn()?;
        sessions.0.push(child);
        let connection = tuple(&mut input, deadline)?;
        if connection != *first.get_or_insert_with(|| connection.clone()) {
            return Err(Failure::Unclear("SSH opened a separate connection"));
        }
        if sessions
            .0
            .iter_mut()
            .any(|c| !matches!(c.try_wait(), Ok(None)))
        {
            return Err(Failure::Unclear("SSH session ended during check"));
        }
        out.observed += 1;
    }
    Ok(())
}

pub(super) fn measure(reg: &Registration, pins: &Path) -> SshCapacity {
    let target = u64::from(reg.slots) * 2 + 4;
    let mut out = SshCapacity {
        workers: reg.slots,
        observed: 0,
        target,
        recommended_max_sessions: target.max(64).next_power_of_two(),
        measured_unix_ms: 0,
        status: CapacityStatus::Unknown,
        reason: None,
    };
    match probe(reg, pins, &mut out, Instant::now() + LIMIT) {
        Ok(()) => out.status = CapacityStatus::Ok,
        Err(Failure::Refused) if out.observed > 0 => out.status = CapacityStatus::Warning,
        Err(Failure::Refused) => out.reason = Some("SSH control session unavailable".to_owned()),
        Err(Failure::Unclear(message)) => out.reason = Some(message.to_owned()),
    }
    out.measured_unix_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    out
}

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};

#[derive(Default)]
pub(super) struct Checks(Mutex<BTreeMap<HostId, Arc<Cell>>>);

#[derive(Default)]
pub(super) struct Cell {
    state: Mutex<State>,
    complete: Condvar,
}
#[derive(Default)]
struct State {
    generation: u64,
    running: bool,
    requested: Option<Registration>,
    latest: Option<SshCapacity>,
}

impl Checks {
    pub(super) fn request(&self, reg: &Registration, pins: PathBuf) -> Arc<Cell> {
        let cell = self
            .0
            .lock()
            .unwrap()
            .entry(reg.host.clone())
            .or_default()
            .clone();
        let mut state = cell.state.lock().unwrap();
        if state.requested.as_ref() != Some(reg) {
            state.generation = state.generation.wrapping_add(1);
            state.requested = Some(reg.clone());
        }
        state.latest = None;
        if !state.running {
            state.running = true;
            let worker = cell.clone();
            std::thread::spawn(move || worker.run(pins));
        }
        drop(state);
        cell
    }

    pub(super) fn invalidate(&self, id: &HostId) {
        if let Some(cell) = self.0.lock().unwrap().get(id) {
            let mut state = cell.state.lock().unwrap();
            state.generation = state.generation.wrapping_add(1);
            state.requested = None;
            state.latest = None;
        }
    }

    pub(super) fn attach(&self, mut host: super::HostStatus) -> super::HostStatus {
        if !matches!(host.status.as_str(), "removed" | "draining")
            && let Some(cell) = self.0.lock().unwrap().get(&host.host)
            && let Some(result) = &cell.state.lock().unwrap().latest
            && host.slots == result.workers
        {
            host.ssh_capacity = Some(result.clone());
        }
        host
    }
}

impl Cell {
    fn run(&self, pins: PathBuf) {
        loop {
            let mut state = self.state.lock().unwrap();
            let Some(reg) = state.requested.clone() else {
                state.running = false;
                self.complete.notify_all();
                return;
            };
            let generation = state.generation;
            drop(state);
            let result = measure(&reg, &pins);
            let mut state = self.state.lock().unwrap();
            if state.generation != generation {
                continue;
            }
            eprintln!("{}", result.message(&reg.host));
            state.latest = Some(result);
            state.running = false;
            state.requested = None;
            self.complete.notify_all();
            return;
        }
    }

    pub(super) fn wait(&self) {
        let _guard = self
            .complete
            .wait_while(self.state.lock().unwrap(), |s| s.running)
            .unwrap();
    }
}
