//! A disposable SSH master measures the number of sessions that can coexist.
//! It owns no worker slot and never borrows a runner-agent channel.
use super::{HostId, Registration, ssh_command};
use crate::storage::ssh::Recorder;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{self, Read};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::{Arc, Condvar, Mutex};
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
        }
    }
    Err(Failure::Unclear("No verifiable SSH_CONNECTION"))
}

// Only local OpenSSH diagnostics can establish a rejected channel. A banner,
// remote stderr or a marker emitted by a remote command is not such evidence.
fn diagnostic(log: &Diagnostic) -> Result<(), Failure> {
    use std::os::unix::fs::FileExt;
    let mut bytes = [0; 8192];
    let len = log.0.read_at(&mut bytes, 0)?;
    let message = String::from_utf8_lossy(&bytes[..len]);
    // A real mux refusal can be followed by a failed fallback login.
    if message.contains("session request failed: Session open refused by peer") {
        return Err(Failure::Refused);
    }
    if message.contains("Host key verification failed")
        || message.contains("REMOTE HOST IDENTIFICATION HAS CHANGED")
    {
        return Err(Failure::Unclear("SSH host key verification failed"));
    }
    if message.contains("Permission denied") {
        return Err(Failure::Unclear("SSH authentication failed"));
    }
    Ok(())
}

// Only the SSH client writes here. Its diagnostics never enter a runner
// response or a persistent log. The descriptor stays in the controller.
struct Diagnostic(std::fs::File);
impl Diagnostic {
    fn new() -> io::Result<Self> {
        Ok(Self(
            rustix::fs::memfd_create("sp-ssh", rustix::fs::MemfdFlags::CLOEXEC)?.into(),
        ))
    }
    fn path(&self) -> PathBuf {
        use std::os::fd::AsRawFd;
        PathBuf::from(format!(
            "/proc/{}/fd/{}",
            std::process::id(),
            self.0.as_raw_fd()
        ))
    }
}
pub(super) struct Session {
    log: Diagnostic,
    host: HostId,
    batch: Option<String>,
    counts: Recorder,
}
impl Session {
    pub(super) fn new(host: &HostId, batch: Option<&str>, counts: &Recorder) -> io::Result<Self> {
        Ok(Self {
            log: Diagnostic::new()?,
            host: host.clone(),
            batch: batch.map(str::to_owned),
            counts: counts.clone(),
        })
    }
    pub(super) fn path(&self) -> PathBuf {
        self.log.path()
    }
    pub(super) fn finish(self) {
        if matches!(diagnostic(&self.log), Err(Failure::Refused)) {
            self.counts
                .runtime(self.host.as_str(), self.batch.as_deref());
        }
    }
}

fn probe(
    owner: &Cell,
    reg: &Registration,
    pins: &Path,
    out: &mut SshCapacity,
    deadline: Instant,
) -> Result<(), Failure> {
    let dir = tempfile::Builder::new()
        .prefix("sp-capacity-")
        .tempdir_in("/tmp")?;
    let memory = Diagnostic::new()?;
    let log = memory.path();
    let mut sessions = Sessions::default();
    let mut first = None;
    while out.observed < out.target {
        if Instant::now() >= deadline {
            return Err(Failure::Unclear("SSH capacity check timed out"));
        }
        let (mut input, output) = UnixStream::pair()?;
        {
            // Publish a cancellation handle before spawning, never hold the
            // state lock across SSH, a filesystem operation or a blocking read.
            let cancel = input.try_clone()?;
            let mut state = owner.state.lock().unwrap();
            if state.requested.as_ref() != Some(reg) {
                return Err(Failure::Unclear("Check cancelled"));
            }
            state.reader = Some(cancel);
        }
        let child = ssh_command(reg, pins, dir.path(), first.is_none(), Some(&log))
            .arg(HOLD)
            .stdin(Stdio::piped())
            .stdout(OwnedFd::from(output))
            .stderr(Stdio::null())
            .spawn()?;
        sessions.0.push(child);
        let outcome = tuple(&mut input, deadline);
        owner.state.lock().unwrap().reader = None;
        diagnostic(&memory)?;
        let connection = outcome?;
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

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn pending(reg: &Registration) -> SshCapacity {
    let target = u64::from(reg.slots) * 2 + 4;
    SshCapacity {
        workers: reg.slots,
        observed: 0,
        target,
        recommended_max_sessions: target.max(64).next_power_of_two(),
        measured_unix_ms: 0,
        status: CapacityStatus::Unknown,
        reason: None,
    }
}

fn measure(owner: &Cell, reg: &Registration, pins: &Path, counts: &Recorder) -> SshCapacity {
    let mut out = pending(reg);
    match probe(owner, reg, pins, &mut out, Instant::now() + LIMIT) {
        Ok(()) => out.status = CapacityStatus::Ok,
        Err(Failure::Refused) => {
            counts.probe(reg.host.as_str());
            if out.observed > 0 {
                out.status = CapacityStatus::Warning;
            } else {
                out.reason = Some("SSH control session unavailable".to_owned());
            }
        }
        Err(Failure::Unclear(message)) => out.reason = Some(message.to_owned()),
    }
    out.measured_unix_ms = now_ms();
    out
}

pub(super) struct Checks(Mutex<Registry>, Recorder);
#[derive(Default)]
struct Registry {
    closed: bool,
    runners: BTreeMap<HostId, Arc<Cell>>,
}

#[derive(Default)]
pub(super) struct Cell {
    state: Mutex<State>,
    complete: Condvar,
}
#[derive(Default)]
struct State {
    reader: Option<UnixStream>,
    generation: u64,
    running: bool,
    requested: Option<Registration>,
    latest: Option<SshCapacity>,
    repeated: u64,
}

impl Checks {
    pub(super) fn new(counts: Recorder) -> Self {
        Self(Mutex::default(), counts)
    }
    pub(super) fn request(&self, reg: &Registration, pins: PathBuf) -> Arc<Cell> {
        let mut registry = self.0.lock().unwrap();
        if registry.closed {
            return Arc::default();
        }
        let cell = registry
            .runners
            .entry(reg.host.clone())
            .or_default()
            .clone();
        let mut state = cell.state.lock().unwrap();
        if state.requested.as_ref() != Some(reg) {
            state.generation = state.generation.wrapping_add(1);
            state.requested = Some(reg.clone());
        }
        if state
            .latest
            .as_ref()
            .is_some_and(|last| last.workers != reg.slots)
        {
            state.latest = None;
            state.repeated = 0;
        }
        if !state.running {
            state.running = true;
            let worker = cell.clone();
            let counts = self.1.clone();
            if std::thread::Builder::new()
                .name("sp-capacity".into())
                .spawn(move || worker.run(pins, counts))
                .is_err()
            {
                let mut failed = pending(reg);
                failed.measured_unix_ms = now_ms();
                failed.reason = Some("Could not start SSH capacity check".into());
                eprintln!("{}", failed.message(&reg.host));
                state.latest = Some(failed);
                state.running = false;
                state.requested = None;
            }
        }
        drop(state);
        cell
    }

    pub(super) fn invalidate(&self, id: &HostId) {
        if let Some(cell) = self.0.lock().unwrap().runners.get(id) {
            cell.cancel();
        }
    }

    pub(super) fn stop(&self) {
        let cells = {
            let mut registry = self.0.lock().unwrap();
            registry.closed = true;
            std::mem::take(&mut registry.runners)
        };
        for (host, cell) in &cells {
            let repeated = cell.state.lock().unwrap().repeated;
            if repeated > 0 {
                eprintln!(
                    "SSH capacity {}: repeated warnings {repeated}",
                    host.as_str()
                );
            }
            cell.cancel();
        }
        for cell in cells.values() {
            cell.wait();
        }
    }

    pub(super) fn attach(&self, mut host: super::HostStatus) -> super::HostStatus {
        host.ssh_rejections = self.1.summary(host.host.as_str());
        if !matches!(host.status.as_str(), "removed" | "draining")
            && let Some(cell) = self.0.lock().unwrap().runners.get(&host.host)
            && let Some(result) = &cell.state.lock().unwrap().latest
            && host.slots == result.workers
        {
            host.ssh_capacity = Some(result.clone());
        }
        host
    }
}

impl Cell {
    fn cancel(&self) {
        let mut state = self.state.lock().unwrap();
        state.generation = state.generation.wrapping_add(1);
        state.requested = None;
        state.latest = None;
        state.repeated = 0;
        if let Some(socket) = state.reader.take() {
            let _ = socket.shutdown(std::net::Shutdown::Both);
        }
    }

    fn run(&self, pins: PathBuf, counts: Recorder) {
        loop {
            let mut state = self.state.lock().unwrap();
            let Some(reg) = state.requested.clone() else {
                state.running = false;
                self.complete.notify_all();
                return;
            };
            let generation = state.generation;
            drop(state);
            let result = measure(self, &reg, &pins, &counts);
            let mut state = self.state.lock().unwrap();
            state.reader = None;
            if state.generation != generation {
                continue;
            }
            let message = result.message(&reg.host);
            if result.status != CapacityStatus::Ok
                && state
                    .latest
                    .as_ref()
                    .is_some_and(|last| last.message(&reg.host) == message)
            {
                state.repeated += 1;
            } else {
                if state.repeated > 0 {
                    eprintln!(
                        "SSH capacity {}: repeated warnings {}",
                        reg.host.as_str(),
                        state.repeated
                    );
                }
                state.repeated = 0;
                eprintln!("{message}");
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    #[test]
    fn one_refusal_per_request_even_with_duplicate_diagnostics_and_a_failed_fallback() {
        let root = tempfile::tempdir().unwrap();
        let store = crate::storage::Store::open(root.path()).unwrap();
        let id: HostId = "runner".to_owned().try_into().unwrap();
        let denied =
            "mux_client_request_session: session request failed: Session open refused by peer";
        let auth = "user@192.0.2.1: Permission denied (publickey)";
        for (text, expected) in [
            (auth.to_string(), 0),
            ("Connection timed out".into(), 0),
            ("Connection reset by peer".into(), 0),
            ("Host key verification failed".into(), 0),
            (format!("{denied}\n{denied}\n{auth}"), 1),
            (denied.to_owned(), 2),
        ] {
            let mut session = Session::new(&id, Some("batch"), &store.ssh).unwrap();
            writeln!(session.log.0, "{text}").unwrap();
            session.finish();
            assert_eq!(store.ssh.summary("runner").runtime.count, expected);
        }
        store.flush_ssh().unwrap();
        let db = store.read().unwrap();
        let fields = db.prepare("SELECT * FROM ssh_rejections").unwrap();
        assert_eq!(
            fields.column_names().collect::<Vec<_>>(),
            [
                "host",
                "origin",
                "batch_id",
                "count",
                "first_utc_ms",
                "last_utc_ms"
            ]
        );
        let row: (String, String, String, u64) = db
            .query_row(
                "SELECT host,origin,batch_id,count FROM ssh_rejections",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert_eq!(
            row,
            (
                "runner".to_owned(),
                "runtime".to_owned(),
                "batch".to_owned(),
                2
            )
        );
    }
}
