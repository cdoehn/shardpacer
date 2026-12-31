use crate::store::RunnerReceipt;
mod capacity;
mod optional;
pub use capacity::{CapacityStatus, SshCapacity};
pub(crate) mod packets;
mod preloading;
pub(crate) use preloading::{
    binding as preview_binding, expected as expected_preview, selection as preview_selection,
};
mod reservation;
mod telemetry;
use crate::clock::{Clock, Stamp};
use crate::domain::{AttemptId, HostId, OccupancyId, Start, digest};
use crate::runner::{AgentReply, HostStatus, Job, Operation, Registration};
use crate::store::Store;
use crate::{Error, Result, protocol};
use rusqlite::{OptionalExtension, params};
use std::collections::BTreeMap;
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
pub use telemetry::{ActiveTest, RunnerView};

pub(crate) enum Discovery<'a> {
    Initial,
    Calibration(&'a str),
    Replacement(&'a crate::pytest::Environment),
}

pub const SCHEMA:&str="
CREATE TABLE IF NOT EXISTS runner_hosts(host TEXT PRIMARY KEY, registration TEXT NOT NULL, pins TEXT NOT NULL,
    mode TEXT NOT NULL,reason TEXT);
CREATE TABLE IF NOT EXISTS runner_bookings(attempt TEXT PRIMARY KEY,host TEXT NOT NULL,slot TEXT NOT NULL,
    occupancy TEXT NOT NULL UNIQUE, job TEXT NOT NULL, active INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS runner_source_offers(token TEXT PRIMARY KEY,host TEXT NOT NULL,snapshot TEXT NOT NULL,releasing INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS outstanding_source_offers ON runner_source_offers(host,releasing);
CREATE TABLE IF NOT EXISTS runner_waits(attempt TEXT PRIMARY KEY,reason TEXT NOT NULL);
CREATE UNIQUE INDEX IF NOT EXISTS runner_active_slot ON runner_bookings(host,slot) WHERE active=1;
-- Existing databases keep their inventory view. Its truth predicate also
-- covers old nonzero flags and cannot use the unique active=1 slot index.
CREATE INDEX IF NOT EXISTS runner_live ON runner_bookings(host,slot,attempt) WHERE active;
CREATE VIEW IF NOT EXISTS runner_inventory AS
    SELECT h.host,json_extract(h.registration,'$.slots') slots,h.mode,
        (SELECT count(*) FROM runner_bookings b WHERE b.host=h.host AND b.active)
        +(SELECT count(*) FROM collection_slots c WHERE c.host=h.host)
        +(SELECT count(*) FROM learning_replacements x WHERE x.host=h.host AND NOT EXISTS(
            SELECT 1 FROM collection_slots c WHERE c.host=x.host AND c.slot=x.slot)) occupied,
        coalesce((SELECT w.reason FROM runner_waits w JOIN runner_bookings b USING(attempt)
                    WHERE b.host=h.host AND b.active ORDER BY b.slot LIMIT 1),
                 (SELECT 'start_unconfirmed' FROM runner_bookings b JOIN attempts a ON a.attempt_id=b.attempt
                    WHERE b.host=h.host AND b.active AND a.grant_sent IS NULL LIMIT 1),h.reason) reason
    FROM runner_hosts h;";

fn settings(config: &Registration) -> Result<String> {
    if config.ssh.is_empty()
        || config.ssh.starts_with('-')
        || !config
            .ssh
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.@:/[]%".contains(&c))
    {
        return Err(Error::Invalid("invalid SSH target".into()));
    }
    let expanded = Command::new("ssh")
        .args(["-G", "--", &config.ssh])
        .output()?;
    if !expanded.status.success() {
        return Err(Error::Invalid("invalid SSH configuration".into()));
    }
    let cfg = String::from_utf8_lossy(&expanded.stdout);
    let option = |key: &str| {
        cfg.lines().find_map(|line| {
            line.split_once(' ')
                .filter(|(k, _)| *k == key)
                .map(|(_, v)| v)
        })
    };
    let hostname =
        option("hostname").ok_or_else(|| Error::Invalid("missing resolved SSH hostname".into()))?;
    let port = option("port").unwrap_or("22");
    let key = match option("hostkeyalias").filter(|v| *v != "none") {
        Some(alias) => alias.to_string(),
        None if port == "22" => hostname.to_string(),
        None => format!("[{hostname}]:{port}"),
    };
    let roots: Vec<PathBuf> = if config.known_hosts.as_os_str().is_empty() {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default();
        [option("userknownhostsfile"), option("globalknownhostsfile")]
            .into_iter()
            .flatten()
            .flat_map(str::split_ascii_whitespace)
            .map(|s| {
                s.strip_prefix("~/")
                    .map_or_else(|| PathBuf::from(s), |p| home.join(p))
            })
            .collect()
    } else {
        vec![config.known_hosts.clone()]
    };
    let mut pins = String::new();
    for file in roots.into_iter().filter(|p| p.is_file()) {
        let output = Command::new("ssh-keygen")
            .args(["-F", &key, "-f"])
            .arg(file)
            .output()?;
        if output.status.code() == Some(1) {
            continue;
        }
        if !output.status.success() {
            return Err(Error::Invalid("SSH host key lookup failed".into()));
        }
        for line in String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter(|s| !s.starts_with('#') && !s.trim().is_empty())
        {
            pins.push_str(line);
            pins.push('\n');
        }
    }
    if pins.is_empty() {
        return Err(Error::Invalid(format!("no registered host key for {key}")));
    }
    Ok(pins)
}

fn remote_arg(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\"'\"'"))
}

/// Owned by one result consumer. A lost reply, final release or different
/// occupancy invalidates the channel before the next confirmation.
#[derive(Default)]
pub(crate) struct Confirmations(Option<(HostId, OccupancyId, Channel)>);

impl Confirmations {
    fn take_for(&mut self, host: &HostId, occupancy: &OccupancyId) -> Option<Channel> {
        self.0
            .take()
            .filter(|(h, o, _)| h == host && o == occupancy)
            .map(|(_, _, channel)| channel)
    }
}

// Source delivery happens before the durable start grant. A disconnected
// channel can be retried without invoking the submitted process twice.
fn source_error(error: Error) -> Error {
    use std::io::ErrorKind;
    match error {
        Error::Io(e)
            if matches!(
                e.kind(),
                ErrorKind::BrokenPipe
                    | ErrorKind::ConnectionReset
                    | ErrorKind::ConnectionAborted
                    | ErrorKind::UnexpectedEof
            ) =>
        {
            Error::SshRetry(e.to_string())
        }
        other => other,
    }
}
struct Channel {
    observation: Option<capacity::Session>,
    resource_observation: bool,
    live_profile: bool,
    start_observation: bool,
    member_observation: bool,
    block_delivery: bool,
    reusable_block_sessions: bool,
    tool_profiles: bool,
    child: Child,
    mux: Arc<tempfile::TempDir>,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}
pub(crate) struct PreparedSource {
    pub path: PathBuf,
    channel: Channel,
    offer: reservation::Offer,
}

impl Drop for PreparedSource {
    fn drop(&mut self) {
        self.offer.release(&mut self.channel);
    }
}
impl Drop for Channel {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        self.observed();
    }
}
fn ssh_command(
    reg: &Registration,
    pins: &Path,
    mux: &Path,
    master: bool,
    log: Option<&Path>,
) -> Command {
    let mut cmd = Command::new("ssh");
    if let Some(log) = log {
        cmd.arg("-E")
            .arg(log)
            .args(["-o", "LogLevel=ERROR"])
            .env("LC_ALL", "C");
    }
    cmd.args([
        "-T",
        "-a",
        "-x",
        "-o",
        "BatchMode=yes",
        "-o",
        "PreferredAuthentications=publickey",
        "-o",
        "PasswordAuthentication=no",
        "-o",
        "KbdInteractiveAuthentication=no",
        "-o",
        "StrictHostKeyChecking=yes",
        "-o",
        "UpdateHostKeys=no",
        "-o",
        "GlobalKnownHostsFile=/dev/null",
        "-o",
        "KnownHostsCommand=none",
        "-o",
        "VerifyHostKeyDNS=no",
        "-o",
        "ConnectTimeout=5",
        "-o",
        "ServerAliveInterval=5",
        "-o",
        "ServerAliveCountMax=2",
        "-o",
        "ClearAllForwardings=yes",
        "-o",
        "PermitLocalCommand=no",
        "-o",
    ])
    .arg(format!("UserKnownHostsFile=\"{}\"", pins.display()))
    .arg("-S")
    .arg(mux.join("ctl"))
    .args([
        "-o",
        if master {
            "ControlMaster=yes"
        } else {
            "ControlMaster=no"
        },
        "-o",
        "ControlPersist=no",
    ])
    .arg("--")
    .arg(&reg.ssh);
    cmd
}
impl Channel {
    fn observed(&mut self) {
        if let Some(session) = self.observation.take() {
            session.finish();
        }
    }
    fn open(
        reg: &Registration,
        pins: &Path,
        existing: Option<Arc<tempfile::TempDir>>,
        counts: &crate::storage::ssh::Recorder,
        batch: Option<&str>,
    ) -> Result<Self> {
        let master = existing.is_none();
        let mux = match existing {
            Some(dir) => dir,
            None => Arc::new(
                tempfile::Builder::new()
                    .prefix("sp-ssh-")
                    .tempdir_in("/tmp")?,
            ),
        };

        let observation = if master {
            None
        } else {
            Some(capacity::Session::new(&reg.host, batch, counts)?)
        };
        let log = observation.as_ref().map(capacity::Session::path);
        let mut cmd = ssh_command(reg, pins, mux.path(), master, log.as_deref());
        let mut remote = format!("exec {} runner-agent", remote_arg(&reg.binary));
        if let Some(state) = &reg.state {
            remote.push_str(" --state ");
            remote.push_str(&remote_arg(
                state
                    .to_str()
                    .ok_or_else(|| Error::Invalid("runner state path encoding".into()))?,
            ));
        }
        let mut child = cmd
            .arg(remote)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()?;
        Ok(Self {
            observation,
            resource_observation: false,
            live_profile: false,
            start_observation: false,
            member_observation: false,
            block_delivery: false,
            reusable_block_sessions: false,
            tool_profiles: false,
            mux,
            input: child.stdin.take().unwrap(),
            output: BufReader::new(child.stdout.take().unwrap()),
            child,
        })
    }
    fn set_profile(&mut self, policy: crate::profile::Policy) -> Result<()> {
        if self.live_profile
            && !matches!(
                self.exchange(&Operation::ProfilePolicy { policy })?,
                AgentReply::ProfilePolicySet
            )
        {
            return Err(Error::Conflict(
                "runner did not confirm trace setting".into(),
            ));
        }
        Ok(())
    }

    fn source_reply(&mut self) -> Result<AgentReply> {
        self.input.flush().map_err(|e| source_error(e.into()))?;
        protocol::read(&mut self.output)
            .map_err(source_error)?
            .ok_or_else(|| Error::SshRetry("source transfer interrupted".into()))
    }

    fn send_manifest(&mut self, manifest: &mut std::fs::File) -> Result<()> {
        std::io::copy(manifest, &mut self.input).map_err(|e| source_error(e.into()))?;
        Ok(())
    }

    fn exchange(&mut self, operation: &Operation) -> Result<AgentReply> {
        self.exchange_after_write(operation, || {})
    }
    fn exchange_after_write(
        &mut self,
        operation: &Operation,
        after: impl FnOnce(),
    ) -> Result<AgentReply> {
        protocol::write(&mut self.input, operation)?;
        after();
        let reply = protocol::read(&mut self.output)?.ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "SSH channel closed before runner reply",
            )
        })?;
        self.observed();
        if let AgentReply::Capacity {
            resource_observation,
            block_delivery,
            reusable_block_sessions,
            tool_profiles,
            live_profile,
            start_observation,
            member_observation,
            ..
        } = &reply
        {
            self.resource_observation = *resource_observation;
            self.live_profile = *live_profile;
            self.start_observation = *start_observation;
            self.member_observation = *member_observation;
            self.block_delivery = *block_delivery;
            self.reusable_block_sessions = *reusable_block_sessions;
            self.tool_profiles = *tool_profiles;
        }
        Ok(reply)
    }
}
struct Link {
    store: Store,
    channel: Option<Channel>,
    // At most one idle start stream per authenticated master. Concurrent
    // starts open their own stream and never wait for a busy one.
    idle_start: Option<Channel>,
    retry_at: Option<Instant>,
}
impl Link {
    fn save_hardware(store: &Store, host: &HostId, reply: &AgentReply) -> Result<()> {
        let AgentReply::Capacity {
            hardware,
            copy_boundary,
            ..
        } = reply
        else {
            return Ok(());
        };
        let (host, key, gate) = (host.as_str().to_owned(), hardware.clone(), *copy_boundary);
        store.write(move |db|{
            db.execute("INSERT INTO end_copy_agents VALUES(?,?) ON CONFLICT(host) DO UPDATE SET can_gate=excluded.can_gate WHERE can_gate<>excluded.can_gate",params![host,gate])?;
            if let Some(key)=key.filter(|s| crate::domain::is_digest(s)) {
                db.execute("INSERT INTO learning_hosts VALUES(?,?) ON CONFLICT(host) DO UPDATE SET hardware=excluded.hardware
                    WHERE hardware<>excluded.hardware",params![host,key])?;
            } else {
                db.execute("DELETE FROM learning_hosts WHERE host=?",[host])?;
            }
            Ok(())
        })
    }

    fn call<T>(
        &mut self,
        reg: &Registration,
        pins: &Path,
        op: &Operation,
        read: impl FnOnce(AgentReply, &mut BufReader<ChildStdout>) -> Result<T>,
    ) -> Result<T> {
        let handshake = if self.channel.is_none() {
            if self.retry_at.is_some_and(|t| t > Instant::now()) {
                return Err(Error::SshRetry("waiting to reconnect".into()));
            }
            let mut channel = Channel::open(reg, pins, None, &self.store.ssh, None)?;
            // A new connection negotiates capabilities before its first operation body.
            let capacity = match channel.exchange(&Operation::Check) {
                Ok(AgentReply::Capacity {
                    isolation: false,
                    reason,
                    ..
                }) if matches!(op, Operation::Start { .. } | Operation::Disk { .. }) => {
                    return Err(Error::Conflict(
                        reason.unwrap_or_else(|| "isolation_unavailable".into()),
                    ));
                }
                Ok(reply @ AgentReply::Capacity { .. }) => reply,
                Ok(AgentReply::Failure { message }) => return Err(Error::Conflict(message)),
                Ok(_) => return Err(Error::Conflict("unexpected reconnect response".into())),
                // Only the capability probe was sent. A failed handshake cannot
                // have started a test or a collection on this runner.
                Err(Error::Io(e)) => {
                    self.retry_at = Some(Instant::now() + Duration::from_secs(1));
                    return Err(Error::SshRetry(e.to_string()));
                }
                Err(e) => return Err(e),
            };
            if channel.live_profile
                && let Err(error) = channel.set_profile(self.store.profile.policy())
            {
                eprintln!("optional runner profile synchronization: {error}");
            }
            Self::save_hardware(&self.store, &reg.host, &capacity)?;
            self.idle_start = None;
            self.channel = Some(channel);
            Some(capacity)
        } else {
            None
        };
        let channel = self.channel.as_mut().unwrap();
        let checking_existing = handshake.is_none() && matches!(op, Operation::Check);
        let reply = handshake
            .filter(|_| matches!(op, Operation::Check))
            .map_or_else(|| channel.exchange(op), Ok);
        let reply = match reply {
            Ok(AgentReply::Failure { message }) => return Err(Error::Conflict(message)),
            Ok(r) => r,
            Err(e) => {
                self.idle_start = None;
                self.channel = None;
                self.retry_at = Some(Instant::now() + Duration::from_secs(1));
                return Err(e);
            }
        };
        if checking_existing {
            Self::save_hardware(&self.store, &reg.host, &reply)?;
        }
        let res = read(reply, &mut channel.output);
        if res.is_err() {
            self.idle_start = None;
            self.channel = None;
        }
        res
    }
}
type Links = Mutex<BTreeMap<HostId, Arc<Mutex<Link>>>>;
#[derive(Default)]
struct Preparation {
    latest: Option<crate::domain::SnapshotId>,
    lookup_ns: Option<u64>,
    transferred: Option<(u64, u64)>,
}

enum GrantStatus {
    Revoked,
    Pending,
    Started,
}

fn pending_start(reply: &AgentReply) -> bool {
    matches!(reply,AgentReply::Attempt{state,result:None}
        if matches!(state.as_str(),"accepted" | "start_uncertain" | "revoking"))
}

pub struct Runners {
    probes: telemetry::Probes,
    last_acks: Mutex<BTreeMap<HostId, u64>>,
    capacity: capacity::Checks,
    optional: optional::Wake,
    store: Store,
    pins: PathBuf,
    links: Links,
    previews: Mutex<BTreeMap<HostId, preloading::Pending>>,
    recent_sources: Mutex<BTreeMap<HostId, Preparation>>,
}
impl Runners {
    pub fn new(state: &Path, store: Store) -> Result<Self> {
        let pins = state.join("host-keys");
        crate::service::create_state(&pins)?;
        // A new controller holds the service lock. In-flight durable bookings still
        // protect their snapshot when pending releases are selected for replay.
        store.write(|db| {
            db.execute(
                "UPDATE runner_source_offers SET releasing=1 WHERE releasing=0",
                [],
            )?;
            Ok(())
        })?;
        Ok(Self {
            capacity: capacity::Checks::new(store.ssh.clone()),
            store,
            pins,
            links: Mutex::default(),
            previews: Mutex::default(),
            recent_sources: Default::default(),
            probes: Default::default(),
            last_acks: Default::default(),

            optional: Default::default(),
        })
    }
    pub(crate) fn stop_capacity(&self) {
        self.capacity.stop();
    }
    fn link(&self, id: &HostId) -> Arc<Mutex<Link>> {
        Arc::clone(
            self.links
                .lock()
                .unwrap()
                .entry(id.clone())
                .or_insert_with(|| {
                    Arc::new(Mutex::new(Link {
                        store: self.store.clone(),
                        channel: None,
                        idle_start: None,
                        retry_at: None,
                    }))
                }),
        )
    }
    fn channel(
        &self,
        id: &HostId,
        needs_isolation: bool,
        batch: Option<&str>,
    ) -> Result<(Registration, Channel)> {
        let holder = self.link(id);
        let mut link = holder.lock().unwrap();
        let (reg, _, _) = self.config(id)?;
        let path = self.key_path(id);
        if link.channel.is_none() {
            link.call(&reg, &path, &Operation::Check, |r, _| match r {
                AgentReply::Capacity { isolation, .. } if isolation || !needs_isolation => Ok(()),
                _ => Err(Error::Conflict("runner isolation unavailable".into())),
            })?;
        }
        let master = link.channel.as_ref().unwrap();
        let mut channel = Channel::open(
            &reg,
            &path,
            Some(master.mux.clone()),
            &self.store.ssh,
            batch,
        )?;
        channel.block_delivery = master.block_delivery;
        channel.tool_profiles = master.tool_profiles;
        channel.live_profile = master.live_profile;
        channel.start_observation = master.start_observation;
        channel.member_observation = master.member_observation;
        Ok((reg, channel))
    }
    pub(crate) fn preflight(
        &self,
        host: &HostId,
        query: crate::runner::preflight::Query,
    ) -> Result<crate::runner::preflight::Report> {
        query.validate()?;
        let (reg, mode, _) = self.config(host)?;
        if matches!(mode.as_str(), "removed" | "draining") {
            return Err(Error::Conflict("runner is removed or draining".into()));
        }
        // Reuse the SSH master if idle. Keep a stalled diagnostic off the
        // scheduling channel and negotiate with the actual runner process.
        let mux = self
            .link(host)
            .try_lock()
            .ok()
            .and_then(|link| link.channel.as_ref().map(|c| c.mux.clone()));
        let mut channel = Channel::open(&reg, &self.key_path(host), mux, &self.store.ssh, None)?;
        let deadline = crate::runner::preflight::Deadline::for_child(&mut channel.child)?;
        deadline.run(Duration::from_secs(15), || {
            match channel.exchange(&Operation::Check)? {
                AgentReply::Capacity {
                    preflight: false, ..
                } => {
                    return Err(Error::Conflict(
                        "runner does not support diagnostic preflight. Upgrade the runner.".into(),
                    ));
                }
                AgentReply::Capacity {
                    isolation: false, ..
                } => {
                    return Err(Error::Conflict(
                        "standard runner isolation unavailable".into(),
                    ));
                }
                AgentReply::Capacity { .. } => (),
                AgentReply::Failure { message } => return Err(Error::Conflict(message)),
                _ => return Err(Error::Conflict("unexpected runner handshake".into())),
            }
            match channel.exchange(&Operation::Preflight {
                query: query.clone(),
            })? {
                AgentReply::Preflight { report } if report.matches(&query) => Ok(report),
                AgentReply::Failure { message } => Err(Error::Conflict(message)),
                _ => Err(Error::Conflict(
                    "unexpected runner preflight response".into(),
                )),
            }
        })
    }
    pub(crate) fn check_tools(
        &self,
        host: &HostId,
        adapter: crate::adapter::Kind,
        environment: PathBuf,
        expected: Option<Box<crate::adapter::Environment>>,
    ) -> Result<Option<String>> {
        let (_, mut channel) = self.channel(host, true, None)?;
        if !channel.tool_profiles {
            return Ok(Some(
                "runner does not support tool profile validation".to_owned(),
            ));
        }
        match channel.exchange(&Operation::ToolProfile {
            adapter,
            environment,
            expected,
        })? {
            AgentReply::ToolProfile { reason } => Ok(reason),
            AgentReply::Failure { message } => Err(Error::Conflict(message)),
            _ => Err(Error::Conflict("unexpected tool profile response".into())),
        }
    }
    pub(crate) fn script_profile(
        &self,
        host: &HostId,
        environment: &Path,
    ) -> Result<Option<crate::adapter::script::Profile>> {
        let (reg, _, _) = self.config(host)?;
        let path = self.key_path(host);
        self.link(host).lock().unwrap().call(
            &reg,
            &path,
            &Operation::ScriptProfile {
                environment: environment.to_owned(),
            },
            |reply, _| match reply {
                AgentReply::ScriptProfile { profile } => Ok(profile),
                _ => Err(Error::Conflict("script profile probe failed".into())),
            },
        )
    }

    pub(crate) fn member_executing(&self, start: &Start) -> Result<bool> {
        let (_, mut channel) =
            self.channel(&start.host_id, false, Some(start.key.batch_id.as_str()))?;
        if !channel.member_observation {
            return Ok(false);
        }
        match channel.exchange(&Operation::MemberExecuting {
            key: start.key.clone(),
        })? {
            AgentReply::MemberExecution { key, executing } if key == start.key => Ok(executing),
            AgentReply::Failure { message } => Err(Error::Conflict(message)),
            _ => Err(Error::Conflict("unexpected member observation".into())),
        }
    }
    pub(crate) fn observe_unit_start(&self, start: &Start, indivisible: bool) -> Result<bool> {
        let (_, mut channel) =
            self.channel(&start.host_id, false, Some(start.key.batch_id.as_str()))?;
        if !channel.start_observation {
            return Ok(false);
        }
        match channel.exchange(&Operation::ObserveUnitStart {
            leader: start.key.clone(),
            indivisible,
        })? {
            AgentReply::UnitStart { leader, entered } if leader == start.key => Ok(entered),
            AgentReply::Failure { message } => Err(Error::Conflict(message)),
            _ => Err(Error::Conflict("unexpected execution observation".into())),
        }
    }

    pub fn prepare(
        &self,
        host: &HostId,
        source: &crate::snapshot::Snapshot,
        root: &Path,
    ) -> Result<PathBuf> {
        Ok(self
            .reserve_source(host, source, root, source.distinct_source_bytes()?, None)?
            .path
            .clone())
    }

    /// Successful source reservations measure preparation before the execution
    /// grant. The cache and its free-space checks remain authoritative at use.
    pub(crate) fn source_hint(
        &self,
        host: &HostId,
        source: &crate::domain::SnapshotId,
        bytes: u64,
    ) -> (bool, u64, u64) {
        let recent = self.recent_sources.lock().unwrap();
        let Some(p) = recent.get(host) else {
            return (false, 0, 0);
        };
        let warm = p.latest.as_ref() == Some(source);
        let lookup = p.lookup_ns.unwrap_or(0);
        let estimate = if warm {
            lookup
        } else {
            p.transferred.map_or(lookup, |(n, elapsed)| {
                let wire = elapsed.saturating_sub(lookup);
                let scaled = u128::from(wire) * u128::from(bytes) / u128::from(n);
                lookup.saturating_add(u64::try_from(scaled).unwrap_or(u64::MAX))
            })
        };
        (warm, estimate, lookup)
    }

    pub(crate) fn reserve_source(
        &self,
        host: &HostId,
        source: &crate::snapshot::Snapshot,
        root: &Path,
        distinct_bytes: u64,
        target: Option<crate::profile::Target<'_>>,
    ) -> Result<PreparedSource> {
        let began = Instant::now();
        let (reg, mut channel) = self.channel(host, true, target.as_ref().map(|t| t.batch))?;
        let dir = root.join(source.id.as_str());
        let mut raw = std::fs::File::open(dir.join("manifest"))?;
        let mut bytes = std::fs::File::open(dir.join("bytes"))?;
        let mut lease =
            reservation::Offer::new(&self.store, host, &source.id, &source.manifest.source)?;
        let maximum = self.store.transfers.block_limits().max_bytes;
        let offer = Operation::Source {
            snapshot: source.id.clone(),
            metadata_length: raw.metadata()?.len(),
            length: bytes.metadata()?.len(),
            incremental: true,
            parts: true,
            reserve: reg.min_free_bytes,
            max_payload: Some(maximum),
            reservation: Some(lease.message.clone()),
        };
        let mut transferred = 0;
        let lookup = target.map(|_| self.store.span());
        let mut reply = channel.exchange(&offer).map_err(source_error)?;
        let mut streamed = None;
        if matches!(reply, AgentReply::SendManifest) {
            let stream = self.store.transfers.stream();
            channel.send_manifest(&mut raw)?;
            reply = channel.source_reply()?;
            if let AgentReply::MissingParts { members }
            | AgentReply::MissingPackets { members }
            | AgentReply::MissingSource { members } = &reply
            {
                if let (Some(span), Some(t)) = (&lookup, target) {
                    span.record(&self.store, t, "cache_lookup", Default::default());
                }
                streamed = target.map(|_| self.store.span());
                transferred = if matches!(reply, AgentReply::MissingParts { .. }) {
                    let wire = crate::artifacts::parts::Wire {
                        maximum,
                        stream: Some(&stream),
                    };
                    source.send_selected(&mut bytes, members, |member, file| {
                        if member.length > crate::artifacts::parts::PART {
                            let object = crate::domain::Artifact {
                                length: member.length,
                                sha256: member.digest.clone(),
                            };
                            wire.send(&object, file, &mut channel.output, &mut channel.input)
                        } else {
                            let mut packets =
                                packets::PacketWriter::new(&mut channel.input, maximum);
                            member.send(file, &mut stream.sender(&mut packets))
                        }
                    })
                } else if matches!(reply, AgentReply::MissingPackets { .. }) {
                    let mut packets = packets::PacketWriter::new(&mut channel.input, maximum);
                    source.send_members(&mut bytes, members, &mut stream.sender(&mut packets))
                } else {
                    source.send_members(&mut bytes, members, &mut stream.sender(&mut channel.input))
                }
                .map_err(source_error)?;
                reply = channel.source_reply()?;
            }
        } else if matches!(reply, AgentReply::SendSource) {
            let stream = self.store.transfers.stream();
            if let (Some(span), Some(t)) = (&lookup, target) {
                span.record(&self.store, t, "cache_lookup", Default::default());
            }
            streamed = target.map(|_| self.store.span());
            channel.send_manifest(&mut raw)?;
            let all = (0..source.manifest.files.len()).collect::<Vec<_>>();
            transferred = source
                .send_members(&mut bytes, &all, &mut stream.sender(&mut channel.input))
                .map_err(source_error)?;
            reply = channel.source_reply()?;
        }
        match reply {
            AgentReply::Source {
                path,
                reservation,
                bytes,
            } => {
                if bytes.is_some_and(|b| {
                    b.transferred != transferred
                        || b.transferred.checked_add(b.reused) != Some(distinct_bytes)
                }) {
                    return Err(Error::Conflict(
                        "source byte receipt differs from SSH payload".into(),
                    ));
                }
                if let Some(t) = target {
                    if let Some(span) = streamed {
                        span.record(
                            &self.store,
                            t,
                            "transfer",
                            crate::profile::Detail {
                                bytes: Some(transferred),
                                ..Default::default()
                            },
                        );
                    } else if let Some(span) = lookup {
                        span.record(
                            &self.store,
                            t,
                            "cache_lookup",
                            crate::profile::Detail {
                                bytes: Some(0),
                                ..Default::default()
                            },
                        );
                    }
                }
                lease.acknowledged(reservation.as_deref())?;
                let elapsed = u64::try_from(began.elapsed().as_nanos()).unwrap_or(u64::MAX);
                {
                    let mut recent = self.recent_sources.lock().unwrap();
                    let p = recent.entry(host.clone()).or_default();
                    p.latest = Some(source.id.clone());
                    if transferred == 0 {
                        p.lookup_ns = Some(elapsed);
                    } else if distinct_bytes > 0 {
                        p.transferred = Some((distinct_bytes, elapsed));
                    }
                }
                Ok(PreparedSource {
                    path,
                    channel,
                    offer: lease,
                })
            }
            AgentReply::Failure { message } => {
                if message == "conflict: disk_reserve" {
                    self.disk_status(host, false)?;
                }
                Err(Error::Conflict(message))
            }
            _ => Err(Error::Conflict("invalid snapshot response".into())),
        }
    }

    fn disk_status(&self, host: &HostId, available: bool) -> Result<()> {
        let host = host.as_str().to_owned();
        self.store.write(move|db|{
            if available {
                db.execute("UPDATE runner_hosts SET mode='ready',reason=NULL WHERE host=? AND mode='disk_reserve'",[host])?;
            } else {
                db.execute("UPDATE runner_hosts SET mode='disk_reserve',reason='disk_reserve' WHERE host=? AND mode='ready'",[host])?;
            }
            Ok(())
        })
    }

    pub fn collect(
        &self,
        host: &HostId,
        job: Job,
        collection_id: String,
        snapshot: crate::domain::SnapshotId,
        selectors: Vec<String>,
    ) -> Result<crate::pytest::Collected> {
        self.collect_on(
            host,
            job,
            collection_id,
            snapshot,
            selectors,
            Discovery::Initial,
        )
    }
    pub(crate) fn clean_call(&self, host: &HostId, op: &Operation) -> Result<AgentReply> {
        let (_, mut channel) = self.channel(host, false, None)?;
        channel.exchange(op)
    }
    pub(crate) fn fence_collection(&self, host: &HostId, id: String) -> Result<()> {
        let (_, mut channel) = self.channel(host, false, None)?;
        match channel.exchange(&Operation::FenceCollection {
            collection_id: id.clone(),
        })? {
            AgentReply::CollectionDrained { collection_id } if collection_id == id => Ok(()),
            AgentReply::Failure { message } => Err(Error::Conflict(message)),
            _ => Err(Error::Conflict(
                "runner did not confirm collection cleanup".into(),
            )),
        }
    }
    pub(crate) fn collect_on(
        &self,
        host: &HostId,
        job: Job,
        collection_id: String,
        snapshot: crate::domain::SnapshotId,
        selectors: Vec<String>,
        discovery: Discovery<'_>,
    ) -> Result<crate::pytest::Collected> {
        let calibration = matches!(discovery, Discovery::Calibration(_));
        let hash_seed = match discovery {
            Discovery::Replacement(env) => env.hash_seed,
            // All worker counts in one calibration need identical inputs, even
            // after restart. Each calibration already has a random series ID.
            Discovery::Calibration(series) => {
                use sha2::{Digest, Sha256};
                let hash = Sha256::digest(series.as_bytes());
                let seed = u32::from_be_bytes(hash[..4].try_into().unwrap());
                Some(std::num::NonZeroU32::new(seed).unwrap_or(std::num::NonZeroU32::MIN))
            }
            _ if job.adapter.is_pytest() => Some(crate::pytest::new_hash_seed()?),
            _ => None,
        };
        let (reg, mut channel) = self.channel(host, true, None)?;
        if calibration {
            let observed = channel.exchange(&Operation::Check)?;
            if !matches!(
                &observed,
                AgentReply::Capacity {
                    calibration: true,
                    calibration_recovery: true,
                    isolation: true,
                    ..
                }
            ) {
                return Err(Error::Conflict(
                    "runner does not support isolated calibration".into(),
                ));
            }
            Link::save_hardware(&self.store, host, &observed)?;
        }
        let op = Operation::Collect {
            calibration,
            configuration: match discovery {
                Discovery::Replacement(env) => env.configuration.clone(),
                _ => None,
            },
            hash_seed,
            job,
            collection_id,
            snapshot,
            selectors,
            reserve: reg.min_free_bytes,
            slots: reg.slots,
        };
        match channel.exchange(&op)? {
            AgentReply::Collected(c) => {
                if let crate::pytest::Collected::Ready(collection) = &*c
                    && let crate::adapter::Environment::Pytest(env) = &collection.environment
                    && env.hash_seed != hash_seed
                {
                    return Err(Error::Conflict(
                        "runner did not confirm the requested Python hash seed".into(),
                    ));
                }
                if self.config(host)?.1 == "disk_reserve" {
                    self.disk_status(host, true)?;
                }
                Ok(*c)
            }
            AgentReply::Failure { message } if message == "conflict: disk_reserve" => {
                self.disk_status(host, false)?;
                Err(Error::Conflict("disk_reserve".into()))
            }
            AgentReply::Failure { message } => Err(Error::Conflict(message)),
            _ => Err(Error::Conflict("invalid collection response".into())),
        }
    }
    pub(crate) fn drive_boundaries(
        self: &Arc<Self>,
        grants: &[Start],
        mut report: impl FnMut(crate::domain::Finish) -> Result<()>,
    ) -> Result<()> {
        let grant = grants
            .first()
            .ok_or_else(|| Error::Invalid("empty session".into()))?;
        let blocks = grants
            .chunk_by(|a, b| a.block_id == b.block_id)
            .collect::<Vec<_>>();
        let starts: BTreeMap<_, _> = blocks
            .iter()
            .enumerate()
            .map(|(i, b)| (&b[0].key.attempt_id, i))
            .collect();
        let fingerprint = if blocks.len() > 1 {
            let raw: String = self.store.read()?.query_row(
                "SELECT program FROM prepared_batches WHERE batch_id=?",
                [grant.key.batch_id.as_str()],
                |r| r.get(0),
            )?;
            let program: crate::flow::Program = serde_json::from_str(&raw)?;
            digest(&serde_json::to_vec(&program.fingerprint)?)
        } else {
            String::new()
        };
        let preview = |block: &[Start]| -> Result<_> {
            let first = &block[0];
            let names = block
                .iter()
                .map(|g| {
                    g.selector
                        .as_deref()
                        .ok_or_else(|| Error::Invalid("unbound selection".into()))
                })
                .collect::<Result<Vec<_>>>()?;
            let bytes = serde_json::to_vec(&names)?;
            let limits = self.store.transfers.block_limits();
            let binding = crate::runner::prefetch::Binding {
                batch: first.key.batch_id.clone(),
                host: first.host_id.clone(),
                block: first.block_id.clone(),
                snapshot: first.snapshot_id.clone(),
                adapter: first.identity.adapter.clone(),
                repository: first.identity.source.clone(),
                environment: fingerprint.clone(),
                focus_generation: self.store.focus()?.generation,
                plan_generation: limits.plan_generation,
                selection_sha256: digest(&bytes),
            };
            Ok((binding, bytes))
        };
        let (_, mut channel) =
            self.channel(&grant.host_id, false, Some(grant.key.batch_id.as_str()))?;
        protocol::write(
            &mut channel.input,
            &Operation::Boundaries {
                leader: grant.key.clone(),
            },
        )?;
        loop {
            let frame = protocol::read::<AgentReply>(&mut channel.output)?.ok_or(Error::Closed)?;
            channel.observed();
            match frame {
                AgentReply::Boundary { event, completed } => {
                    let entering =
                        if matches!(event.notice, crate::runner::boundary::Notice::Start { .. }) {
                            starts.get(&event.key.attempt_id).copied()
                        } else {
                            None
                        };
                    let decision = self.store.boundary(grant.key.attempt_id.clone(), event)?;
                    let mut delivery = None;
                    let mut claimed = None;
                    if decision.allow()
                        && let Some(i) = entering
                    {
                        if i > 0 {
                            let (binding, _) = preview(blocks[i])?;
                            claimed = self.claim_preview(&binding).unwrap_or(None);
                            let mut manifest = crate::runner::blocks::Manifest::from_grants(
                                blocks[i],
                                &fingerprint,
                            )?;
                            if claimed.is_some() {
                                manifest.omit_selectors();
                            }
                            delivery = Some(manifest);
                        }
                        if let Some(next) = blocks.get(i + 1) {
                            let (binding, bytes) = preview(next)?;
                            self.offer_preview(
                                binding,
                                bytes,
                                None,
                                self.pins.with_file_name("snapshots"),
                            );
                        }
                    }
                    let continued = delivery.is_some();
                    let sending = continued.then(|| self.store.span());
                    protocol::write(
                        &mut channel.input,
                        &crate::runner::boundary::WireDecision {
                            decision,
                            delivery,
                            claimed,
                        },
                    )?;
                    if let (Some(span), Some(i)) = (sending, entering) {
                        span.record(
                            &self.store,
                            (&blocks[i][0]).into(),
                            "followup_sent",
                            Default::default(),
                        );
                    }
                    if let Some(finish) = completed {
                        report(*finish)?;
                    }
                }
                AgentReply::BoundariesEnded => return Ok(()),
                AgentReply::Failure { message } => return Err(Error::Conflict(message)),
                _ => return Err(Error::Conflict("unexpected boundary message".into())),
            }
        }
    }
    pub(crate) fn unit_results(
        &self,
        grants: &[Start],
        mut accept: impl FnMut(&Start, AgentReply) -> Result<()>,
    ) -> Result<()> {
        let leader = grants
            .first()
            .ok_or_else(|| Error::Invalid("empty result stream".into()))?;
        if grants.len() == 1 {
            return accept(leader, self.wait_result(leader)?);
        }
        let (_, mut channel) =
            self.channel(&leader.host_id, false, Some(leader.key.batch_id.as_str()))?;
        protocol::write(
            &mut channel.input,
            &Operation::UnitResults {
                leader: leader.key.clone(),
            },
        )?;
        let mut received = 0;
        loop {
            let frame = protocol::read::<AgentReply>(&mut channel.output)?.ok_or(Error::Closed)?;
            channel.observed();
            match frame {
                AgentReply::UnitResultsEnd { count }
                    if count == received && count == grants.len() =>
                {
                    return Ok(());
                }
                // A runner upgraded after the controller can still replay its old durable members.
                AgentReply::Failure { message }
                    if received == 0 && message.contains("unknown variant `unit_results`") =>
                {
                    drop(channel);
                    for grant in grants {
                        accept(grant, self.wait_result(grant)?)?;
                    }
                    return Ok(());
                }
                AgentReply::Failure { message } => return Err(Error::Conflict(message)),
                frame => {
                    let grant = grants
                        .get(received)
                        .ok_or_else(|| Error::Conflict("unexpected result stream member".into()))?;
                    match &frame {
                        AgentReply::Attempt {
                            result: Some(finish),
                            ..
                        } if finish.key == grant.key => (),
                        AgentReply::Omitted(omitted) if omitted.key == grant.key => (),
                        AgentReply::MemberReceipt { ack, occupancy }
                            if ack.key == grant.key && *occupancy == grant.occupancy_id => {}
                        _ => {
                            return Err(Error::Conflict(
                                "incomplete or out-of-order result stream".into(),
                            ));
                        }
                    }
                    accept(grant, frame)?;
                    received += 1;
                }
            }
        }
    }
    pub fn wait_result(&self, grant: &Start) -> Result<AgentReply> {
        let (_, mut channel) =
            self.channel(&grant.host_id, false, Some(grant.key.batch_id.as_str()))?;
        match channel.exchange(&Operation::Inspect {
            key: grant.key.clone(),
            wait: true,
        })? {
            AgentReply::Failure { message } => Err(Error::Conflict(message)),
            r => Ok(r),
        }
    }
    fn key_path(&self, host: &HostId) -> PathBuf {
        self.pins.join(digest(host.as_str().as_bytes()))
    }
    fn config(&self, id: &HostId) -> Result<(Registration, String, String)> {
        let row: Option<(String, String, String)> = self
            .store
            .read()?
            .query_row(
                "SELECT registration,mode,pins FROM runner_hosts WHERE host=?",
                [id.as_str()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let (config, mode, pins) = row.ok_or_else(|| Error::Missing("runner".into()))?;
        Ok((serde_json::from_str(&config)?, mode, pins))
    }
    fn recorded(&self, host: &HostId, mode: &str, reason: Option<String>) -> Result<()> {
        let (host, mode) = (host.as_str().to_string(), mode.to_string());
        self.store.write(move |db| {
            let tx = db.transaction()?;
            if mode == "draining"
                && let Some(r) = crate::calibration::reservation(&tx, &host)?
            {
                crate::calibration::cancel(&tx, &r.calibration_id)?;
            }
            tx.execute(
                "UPDATE runner_hosts SET mode=?,reason=? WHERE host=?",
                params![mode, reason, host],
            )?;
            tx.commit()?;
            Ok(())
        })
    }
    pub fn add(&self, reg: Registration) -> Result<HostStatus> {
        self.register(reg, false)
    }
    fn register(&self, reg: Registration, manual: bool) -> Result<HostStatus> {
        if reg.slots == 0
            || reg.binary.is_empty()
            || reg.binary.bytes().any(|b| b.is_ascii_control())
        {
            return Err(Error::Invalid("invalid runner registration".into()));
        }
        let link = self.link(&reg.host);
        let mut held = link.lock().unwrap();
        let stored = self.config(&reg.host);
        let pins = match stored {
            Ok((previous, mode, pins)) if mode != "removed" => {
                if previous != reg {
                    return Err(Error::Conflict(
                        "runner already registered with different configuration".into(),
                    ));
                }
                if mode == "draining" {
                    return Err(Error::Conflict("runner_draining".into()));
                }
                pins
            }
            Ok(_) | Err(Error::Missing(_)) => settings(&reg)?,
            Err(e) => return Err(e),
        };
        let path = self.key_path(&reg.host);
        let mut temp = tempfile::NamedTempFile::new_in(&self.pins)?;
        temp.write_all(pins.as_bytes())?;
        temp.as_file().sync_all()?;
        temp.persist(&path).map_err(|e| e.error)?;
        let host = reg.host.as_str().to_owned();
        let cfg = serde_json::to_string(&reg)?;
        let configure=self.store.write(move |db|{
            let tx=db.transaction()?;
            let current:Option<(String,String)>=tx.query_row("SELECT registration,mode FROM runner_hosts WHERE host=?",[&host],
                |r|Ok((r.get(0)?,r.get(1)?))).optional()?;
            if let Some((stored,mode))=current {
                if mode=="removed" {
                    tx.execute("DELETE FROM runner_calibration_limits WHERE host=?",[&host])?;
                } else {
                    if serde_json::from_str::<Registration>(&stored)?!=serde_json::from_str::<Registration>(&cfg)? {
                        return Err(Error::Conflict("runner already registered with different configuration".into()));
                    }
                    if crate::calibration::reservation(&tx,&host)?.is_some() {return Ok(false);}
                }
            }
            tx.execute("INSERT INTO runner_hosts(host,registration,pins,mode,reason) VALUES(?,?,?,'checking',NULL)
                ON CONFLICT(host) DO UPDATE SET registration=excluded.registration,pins=excluded.pins,mode='checking',reason=NULL",
                params![host,cfg,pins])?;
            tx.commit()?;Ok(true)
        })?;
        if !configure {
            return self.show(&reg.host);
        }
        let reply = held.call(&reg, &path, &Operation::Check, |r, _| Ok(r));
        match reply {
            Ok(AgentReply::Capacity {
                isolation: true, ..
            }) => {
                held.call(&reg, &path, &Operation::Enable, |r, _| Ok(r))?;
                self.recorded(&reg.host, "ready", None)?;
            }
            Ok(AgentReply::Capacity { reason, .. }) => {
                self.recorded(&reg.host, "ineligible", reason)?
            }
            Err(e) => {
                self.recorded(&reg.host, "unreachable", Some(e.to_string()))?;
                return Err(e);
            }
            _ => {
                return Err(Error::Conflict(
                    "unexpected runner capability response".into(),
                ));
            }
        }
        let measurement = self.capacity.request(&reg, path);
        drop(held);
        if manual {
            measurement.wait();
        }
        self.show(&reg.host)
    }
    // Called after committing a permanent limit or in the startup observer.
    // The scheduler never waits for a network operation here.
    pub(crate) fn refresh_capacity(&self, id: &HostId, old: Option<u32>) -> Result<()> {
        let (reg, mode, _) = self.config(id)?;
        if matches!(mode.as_str(), "ready" | "disk_reserve" | "checking") {
            if old.is_none_or(|slots| reg.slots > slots) {
                self.capacity.request(&reg, self.key_path(id));
            } else if old != Some(reg.slots) {
                self.capacity.invalidate(id);
            }
        }
        Ok(())
    }

    pub(crate) fn observe_performance(&self, host: &HostId) -> Result<()> {
        let (reg, mode, _) = self.config(host)?;
        if mode == "ready" || mode == "disk_reserve" {
            self.link(host).lock().unwrap().call(
                &reg,
                &self.key_path(host),
                &Operation::Check,
                |reply, _| {
                    if matches!(reply, AgentReply::Capacity { .. }) {
                        Ok(())
                    } else {
                        Err(Error::Conflict("missing runner capacity".into()))
                    }
                },
            )?;
        }
        Ok(())
    }
    pub fn check(&self, id: &HostId) -> Result<HostStatus> {
        let (reg, mode, _) = self.config(id)?;
        if mode == "draining" || mode == "removed" {
            return self.show(id);
        }
        if crate::calibration::reservation(&self.store.read()?, id.as_str())?.is_some() {
            self.observe_performance(id)?;
            self.capacity.request(&reg, self.key_path(id)).wait();
            return self.show(id);
        }
        self.register(reg, true)
    }
    pub fn show(&self, id: &HostId) -> Result<HostStatus> {
        Self::inventory(&self.store.read()?, Some(id))?
            .pop()
            .map(|h| self.capacity.attach(h))
            .ok_or_else(|| Error::Missing("runner".into()))
    }
    pub fn list(&self) -> Result<Vec<HostStatus>> {
        Ok(Self::inventory(&self.store.read()?, None)?
            .into_iter()
            .map(|h| self.capacity.attach(h))
            .collect())
    }

    /// The CLI and scheduler see the same coherent registration, occupancy and
    /// wait reasons. A replacement performing collection owns only one slot.
    pub(crate) fn inventory(
        db: &rusqlite::Connection,
        host: Option<&HostId>,
    ) -> Result<Vec<HostStatus>> {
        let select="SELECT v.host,v.slots,v.mode,v.occupied,v.reason,s.id,s.permanent_slots,s.workers,chosen.series
            FROM runner_inventory v LEFT JOIN calibration_reservations s ON s.host=v.host
            LEFT JOIN runner_calibration_limits chosen ON chosen.host=v.host";
        let scope = if host.is_some() {
            " WHERE v.host=?"
        } else {
            " ORDER BY v.host"
        };
        let mut query = db.prepare_cached(&format!("{select}{scope}"))?;
        let mut rows = query.query(rusqlite::params_from_iter(host.map(HostId::as_str)))?;
        let mut hosts = Vec::new();
        while let Some(row) = rows.next()? {
            let mut mode: String = row.get(2)?;
            let host: String = row.get(0)?;
            let calibration = match row.get::<_, Option<String>>(5)? {
                Some(calibration_id) => Some(crate::calibration::Reservation {
                    calibration_id,
                    permanent_slots: row.get(6)?,
                    candidate_slots: row.get(7)?,
                }),
                None => None,
            };
            if calibration.is_some() && matches!(mode.as_str(), "ready" | "disk_reserve") {
                mode = "calibrating".into();
            }
            let slots: u32 = row.get(1)?;
            let occupied: u32 = row.get(3)?;
            hosts.push(HostStatus {
                ssh_capacity: None,
                ssh_rejections: Default::default(),
                selected_calibration: row.get(8)?,
                calibration,
                host: host.try_into()?,
                slots,
                occupied,
                free_slots: if mode == "ready" {
                    slots.saturating_sub(occupied)
                } else {
                    0
                },
                status: mode,
                reason: row.get(4)?,
            });
        }
        Ok(hosts)
    }
    pub(crate) fn settings(
        &self,
        id: &HostId,
        key: Option<&str>,
        value: Option<&str>,
    ) -> Result<std::collections::BTreeMap<String, u64>> {
        if key.is_some_and(|k| !matches!(k, "slots" | "min_free_bytes")) {
            return Err(Error::Invalid("unknown runner setting".into()));
        }
        if let Some(raw) = value {
            let number = raw
                .parse::<u64>()
                .map_err(|_| Error::Invalid("expected an unsigned integer".into()))?;
            match key {
                Some("slots") => {
                    self.slots(
                        id,
                        u32::try_from(number)
                            .map_err(|_| Error::Invalid("invalid slots".into()))?,
                    )?;
                }
                Some("min_free_bytes") => {
                    let bytes = i64::try_from(number)
                        .map_err(|_| Error::Invalid("disk reserve out of range".into()))?;
                    let holder = self.link(id);
                    let _guard = holder.lock().unwrap();
                    self.config(id)?;
                    let host = id.as_str().to_owned();
                    self.store.write(move |db|{
                        db.execute("UPDATE runner_hosts SET registration=json_set(registration,'$.min_free_bytes',?) WHERE host=?",params![bytes,host])?;
                        Ok(())
                    })?;
                }
                _ => return Err(Error::Invalid("setting requires a key".into())),
            }
        }
        let (reg, _, _) = self.config(id)?;
        let mut values = std::collections::BTreeMap::from([
            ("slots".into(), u64::from(reg.slots)),
            ("min_free_bytes".into(), reg.min_free_bytes),
        ]);
        if let Some(key) = key {
            values.retain(|name, _| name == key);
        }
        Ok(values)
    }
    pub fn slots(&self, id: &HostId, slots: u32) -> Result<HostStatus> {
        if slots == 0 {
            return Err(Error::Invalid("slot limit must be positive".into()));
        }
        let holder = self.link(id);
        let _guard = holder.lock().unwrap();
        let previous = self.config(id)?.0.slots;
        let host = id.as_str().to_owned();
        self.store.write(move |db| {
            let tx=db.transaction()?;
            crate::calibration::ensure_free(&tx,&host)?;
            tx.execute("UPDATE runner_hosts SET registration=json_set(registration,'$.slots',?) WHERE host=?",params![slots,host])?;
            tx.execute("DELETE FROM runner_calibration_limits WHERE host=?",[host])?;
            Ok(tx.commit()?)
        })?;
        self.refresh_capacity(id, Some(previous))?;
        self.show(id)
    }
    fn fence(&self, link: &mut Link, reg: &Registration, grant: &Start) -> Result<GrantStatus> {
        let reply = link.call(
            reg,
            &self.key_path(&grant.host_id),
            &Operation::Fence {
                grant: Box::new(grant.clone()),
            },
            |r, _| Ok(r),
        )?;
        match reply {
            AgentReply::Revoked { key, occupancy }
                if key == grant.key && occupancy == grant.occupancy_id =>
            {
                let (id, occ) = (
                    key.attempt_id.as_str().to_string(),
                    occupancy.as_str().to_string(),
                );
                let closed=self.store.write(move |db| {
                    let tx = db.transaction()?;
                    // A unit is accepted atomically by its leader. Revoking the leader
                    // prevents a late delivery of every block in that session.
                    tx.execute("DELETE FROM reservations WHERE attempt_id=?1 OR attempt_id IN
                        (SELECT attempt FROM runner_parts WHERE leader=?1)", [&id])?;
                    let copy=tx.execute("UPDATE end_copy_orders SET revoked=1 WHERE attempt=?", [&id])?!=0;
                    tx.execute("INSERT OR REPLACE INTO runner_waits(attempt,reason) VALUES(?,'unused_start_revoked')", [&id])?;
                    tx.execute(
                        "UPDATE runner_bookings SET active=0 WHERE attempt=? AND occupancy=?",
                        params![id, occ],
                    )?;
                    let closed = copy && crate::flow::retry::released(&tx,&id)?;
                    tx.commit()?;
                    Ok(closed)
                })?;
                if closed {
                    self.store.wake_waiters();
                }
                Ok(GrantStatus::Revoked)
            }
            ref response if pending_start(response) => {
                self.wait_reason(&grant.key.attempt_id, "start_uncertain")?;
                Ok(GrantStatus::Pending)
            }
            AgentReply::Attempt { .. } => Ok(GrantStatus::Started),
            _ => Err(Error::Conflict("unconfirmed runner fence".into())),
        }
    }
    /// Reconcile the original acceptance before waiting for a session whose
    /// start reply may have been lost. Fence and acceptance serialize on the
    /// runner, even when the previous SSH stream is still in flight.
    pub(crate) fn resume_unit(&self, grants: &[Start], clock: &Clock) -> Result<()> {
        let first = grants
            .first()
            .ok_or_else(|| Error::Conflict("missing stored grants".into()))?;
        let (acknowledged, revoked): (Option<String>, bool) = self.store.read()?.query_row(
            // Older servers could record a sent timestamp for an unconfirmed admission.
            "SELECT CASE WHEN w.reason='start_uncertain' THEN NULL ELSE a.grant_sent END,
                    coalesce(w.reason='unused_start_revoked',0)
             FROM attempts a LEFT JOIN runner_waits w ON w.attempt=a.attempt_id WHERE a.attempt_id=?",
            [first.key.attempt_id.as_str()], |row| Ok((row.get(0)?,row.get(1)?)))?;
        if revoked {
            return Err(Error::Conflict("unused_start_revoked".into()));
        }
        let sent = if let Some(raw) = acknowledged {
            if grants.len() == 1 {
                return Ok(());
            }
            // Older controllers could crash after recording only the leader.
            // Retain the proven send instant for any remaining members.
            serde_json::from_str(&raw)?
        } else {
            let holder = self.link(&first.host_id);
            let mut link = holder.lock().unwrap();
            let (reg, _, _) = self.config(&first.host_id)?;
            match self.fence(&mut link, &reg, first)? {
                GrantStatus::Revoked => return Err(Error::Conflict("unused_start_revoked".into())),
                GrantStatus::Pending => return Err(Error::Conflict("start_uncertain".into())),
                GrantStatus::Started => clock.now(),
            }
        };
        self.store.sent_group(
            grants.iter().map(|m| m.key.attempt_id.clone()).collect(),
            sent,
        )
    }
    pub fn remove(&self, id: &HostId) -> Result<HostStatus> {
        let holder = self.link(id);
        let mut link = holder.lock().unwrap();
        let (reg, mode, _) = self.config(id)?;
        if mode != "removed" {
            self.recorded(id, "draining", None)?;
            self.capacity.invalidate(id);
            // The local durable gate closes before contacting the runner.
            let reply = link.call(&reg, &self.key_path(id), &Operation::Drain, |r, _| Ok(r))?;
            let pending = {
                let db = self.store.read()?;
                let mut stmt=db.prepare("SELECT full_attempts.original FROM runner_bookings JOIN full_attempts ON attempt_id=attempt WHERE host=? AND active=1")?;
                stmt.query_map([id.as_str()], |r| r.get::<_, String>(0))?
                    .collect::<rusqlite::Result<Vec<_>>>()?
            };
            for raw in pending {
                self.fence(&mut link, &reg, &serde_json::from_str(&raw)?)?;
            }
            if matches!(reply, AgentReply::Capacity { occupied: 0, .. })
                && self.show(id)?.occupied == 0
            {
                self.recorded(id, "removed", None)?;
                link.idle_start = None;
                link.channel = None;
            }
        }
        self.show(id)
    }
    pub fn start(
        &self,
        grant: Start,
        job: Job,
        received: Stamp,
        clock: &Clock,
    ) -> Result<AgentReply> {
        self.start_unit(vec![grant], job, received, clock, None)
    }
    pub(crate) fn bind_blocks(
        &self,
        grants: &mut [Start],
        unit: i64,
        environment: &crate::adapter::Environment,
        planned: Option<&BTreeMap<String, u64>>,
    ) -> Result<()> {
        let Some(first) = grants.first() else {
            return Ok(());
        };
        let db = self.store.read()?;
        let mut query = db.prepare(
            "SELECT test FROM learning_claims WHERE batch=? AND unit=? AND host=? AND learning=1",
        )?;
        let learning = query
            .query_map(
                params![first.key.batch_id.as_str(), unit, first.host_id.as_str()],
                |r| r.get::<_, String>(0),
            )?
            .collect::<rusqlite::Result<std::collections::BTreeSet<_>>>()?;
        for grant in grants.iter_mut() {
            if grant.purpose == crate::domain::Purpose::Regular
                && learning.contains(grant.key.test_id.as_str())
            {
                grant.purpose = crate::domain::Purpose::Learning;
            }
        }
        let limits = self.store.transfers.block_limits();
        let windows = usize::try_from(limits.max_tests).unwrap_or(usize::MAX);
        let mut elapsed = 0u64;
        let mut size = 0usize;
        let mut number = 0usize;
        let measured;
        let estimates = if limits.target_ms == 0 || grants.len() <= 1 {
            None
        } else if planned.is_some() {
            planned
        } else {
            measured = crate::learning::block_runtimes(&db, grants, environment)?;
            Some(&measured)
        };
        let target = limits.target_ms.saturating_mul(1_000_000);
        for grant in grants {
            let nanos = estimates
                .and_then(|values| values.get(grant.key.test_id.as_str()))
                .copied()
                .unwrap_or(0);
            if size == windows
                || (target > 0 && size != 0 && elapsed.saturating_add(nanos) > target)
            {
                size = 0;
                elapsed = 0;
                number += 1;
            }
            if number != 0 {
                grant.block_id = format!("{}-{number}", grant.block_id.as_str()).try_into()?;
            }
            size += 1;
            elapsed = elapsed.saturating_add(nanos);
        }
        Ok(())
    }

    pub fn start_unit(
        &self,
        grants: Vec<Start>,
        job: Job,
        received: Stamp,
        clock: &Clock,
        unit: Option<(i64, crate::adapter::Environment)>,
    ) -> Result<AgentReply> {
        self.start_deliveries(
            grants,
            job,
            received,
            clock,
            unit.map(|(i, e)| (i, e, None)),
        )
    }
    pub(crate) fn start_deliveries(
        &self,
        grants: Vec<Start>,
        job: Job,
        received: Stamp,
        clock: &Clock,
        unit: Option<(i64, crate::adapter::Environment, Option<String>)>,
    ) -> Result<AgentReply> {
        let grant = grants
            .first()
            .ok_or_else(|| Error::Invalid("empty start unit".into()))?
            .clone();
        let holder = self.link(&grant.host_id);
        let mut link = holder.lock().unwrap();
        let (mut reg, mode, _) = self.config(&grant.host_id)?;
        let path = self.key_path(&grant.host_id);
        let raw = serde_json::to_string(&job)?;
        let known: Option<String> = self
            .store
            .read()?
            .query_row(
                "SELECT job FROM runner_bookings WHERE attempt=?",
                [grant.key.attempt_id.as_str()],
                |r| r.get(0),
            )
            .optional()?;
        if known.as_ref().is_some_and(|s| s != &raw) {
            return Err(Error::Conflict("runner request changed".into()));
        }
        if known.is_none() {
            if mode != "ready" && mode != "disk_reserve" {
                return Err(Error::Conflict(format!("runner_{mode}")));
            }
            let candidate = crate::calibration::grant_limit(&self.store.read()?, &grant)?;
            if let Some(limit) = candidate {
                reg.slots = limit;
            }
            if candidate.is_none()
                && self.show(&grant.host_id)?.occupied >= reg.slots
                && !crate::learning::replacement::owner(
                    &self.store.read()?,
                    &grant.host_id,
                    grant.worker_id.as_str(),
                )?
                .is_some_and(|(batch, n)| {
                    n.is_some()
                        && batch == grant.key.batch_id.as_str()
                        && n == unit.as_ref().map(|v| v.0)
                })
            {
                return Err(Error::Conflict("slot_limit".into()));
            }
            let disk = link.call(
                &reg,
                &path,
                &Operation::Disk {
                    reserve: reg.min_free_bytes,
                    release: reservation::pending(&self.store, &grant.host_id)?,
                },
                |r, _| Ok(r),
            )?;
            if !matches!(disk,AgentReply::Disk{free_bytes} if free_bytes>=reg.min_free_bytes) {
                self.disk_status(&grant.host_id, false)?;
                return Err(Error::Conflict("disk_reserve".into()));
            }
            if mode == "disk_reserve" {
                self.disk_status(&grant.host_id, true)?;
            }
            self.store.record_grants(
                grants.clone(),
                received.clone(),
                if unit.is_some() {
                    received
                } else {
                    clock.now()
                },
                Some(raw),
                unit.as_ref().map(|v| v.0),
            )?;
        } else if self.store.attempt(&grant.key.attempt_id)?.start != grant {
            return Err(Error::Conflict("start differs from original grant".into()));
        } else if mode != "ready" {
            return link.call(
                &reg,
                &path,
                &Operation::Inspect {
                    key: grant.key.clone(),
                    wait: false,
                },
                |r, _| Ok(r),
            );
        }
        let mux = link.channel.as_ref().map(|ch| ch.mux.clone());
        let block_delivery = link.channel.as_ref().is_some_and(|c| c.block_delivery);
        let live_profile = link.channel.as_ref().is_some_and(|c| c.live_profile);
        let reuse = unit.is_some()
            && block_delivery
            && link
                .channel
                .as_ref()
                .is_some_and(|c| c.reusable_block_sessions);
        let cached = if reuse { link.idle_start.take() } else { None };
        drop(link);
        let mut sent_at = None;
        let response = if let Some((_, expected, claimed)) = unit {
            let mut data = match cached.and_then(|mut data| {
                (mux.as_ref().is_some_and(|m| Arc::ptr_eq(m, &data.mux))
                    && matches!(data.child.try_wait(), Ok(None)))
                .then_some(data)
            }) {
                Some(data) => data,
                _ => Channel::open(
                    &reg,
                    &path,
                    mux,
                    &self.store.ssh,
                    Some(grant.key.batch_id.as_str()),
                )?,
            };
            let reply = if !block_delivery {
                // Older v1 agents already implement the session, member receipts and boundary grants.
                match data.exchange_after_write(
                    &Operation::Unit {
                        grants: grants.clone(),
                        job,
                        slots: reg.slots,
                        reserve: reg.min_free_bytes,
                        expected,
                    },
                    || sent_at = Some(clock.now()),
                )? {
                    AgentReply::Failure { message } => Err(Error::Conflict(message)),
                    reply => Ok(reply),
                }
            } else {
                let fingerprint = digest(&serde_json::to_vec(&expected)?);
                let session = Operation::BlockSession {
                    profile: live_profile.then(|| self.store.profile.policy()),
                    claimed: claimed.clone(),
                    template: Box::new(grant.clone()),
                    count: grants.len(),
                    job,
                    slots: reg.slots,
                    reserve: reg.min_free_bytes,
                    expected,
                };
                match data.exchange(&session)? {
                    AgentReply::SendBlocks => {
                        let transfer = self.store.span();
                        for block in grants.chunk_by(|a, b| a.block_id == b.block_id) {
                            let packing = self.store.span();
                            let mut manifest =
                                crate::runner::blocks::Manifest::from_grants(block, &fingerprint)?;
                            if claimed.is_some() && block[0].block_id == grant.block_id {
                                manifest.omit_selectors();
                            }
                            packing.record(
                                &self.store,
                                (&block[0]).into(),
                                "block_package",
                                Default::default(),
                            );
                            protocol::write(&mut data.input, &manifest)?;
                        }
                        sent_at = Some(clock.now());
                        self.store.span().mark(
                            &self.store,
                            (&grant).into(),
                            "scheduler_grant_sent",
                            Default::default(),
                        );
                        let response = protocol::read(&mut data.output)?.ok_or(Error::Closed)?;
                        transfer.record(
                            &self.store,
                            (&grant).into(),
                            "block_session_transfer",
                            Default::default(),
                        );
                        match response {
                            AgentReply::Failure { message } => Err(Error::Conflict(message)),
                            response => Ok(response),
                        }
                    }
                    AgentReply::Failure { message } => Err(Error::Conflict(message)),
                    _ => Err(Error::Conflict(
                        "runner did not accept transport blocks".into(),
                    )),
                }
            };
            // Only reuse a complete, successful session on the same live master.
            // Never replay an ambiguous delivery if a stream breaks.
            if reuse
                && matches!(reply, Ok(AgentReply::Attempt { .. }))
                && let Ok(mut link) = holder.try_lock()
                && link.idle_start.is_none()
                && link.channel.as_ref().is_some_and(|master| {
                    master.reusable_block_sessions && Arc::ptr_eq(&master.mux, &data.mux)
                })
            {
                link.idle_start = Some(data);
            }
            reply
        } else {
            let op = Operation::Start {
                grant: Box::new(grant.clone()),
                job,
                slots: reg.slots,
                reserve: reg.min_free_bytes,
            };
            holder.lock().unwrap().call(&reg, &path, &op, |r, _| Ok(r))
        };
        let response = match response {
            Ok(r) => r,
            Err(Error::Conflict(reason))
                if reason == "disk_reserve" || reason == "runner_capacity_or_draining" =>
            {
                self.fence(&mut holder.lock().unwrap(), &reg, &grant)?;
                return Err(Error::Conflict(reason));
            }
            Err(e) => return Err(e),
        };
        if pending_start(&response) {
            self.wait_reason(&grant.key.attempt_id, "start_uncertain")?;
            return Err(Error::Conflict("start_uncertain".into()));
        }
        let sent_at = sent_at.unwrap_or_else(|| clock.now());
        self.store.sent_group(
            grants.into_iter().map(|m| m.key.attempt_id).collect(),
            sent_at,
        )?;
        Ok(response)
    }
    pub fn abort(&self, id: &AttemptId, reason: String) -> Result<AgentReply> {
        let grant = self.store.attempt(id)?.start;
        let mut _replacement_source = None;
        if reason == crate::learning::stops::TIMEOUT {
            if let Some(slot) = crate::learning::replacement::target(&self.store.read()?, &grant)? {
                let engine = self
                    .store
                    .scheduler
                    .get()
                    .and_then(std::sync::Weak::upgrade)
                    .ok_or_else(|| Error::Conflict("scheduler unavailable".into()))?;
                let check = engine.verify_replacement(&grant, &slot).and_then(|pin| {
                    self.store.issue_learning_stop(
                        &grant,
                        self.store.clock.now(),
                        Some(slot.clone()),
                    )?;
                    Ok(pin)
                });
                match check {
                    Ok(pin) => _replacement_source = Some(pin),
                    Err(e) => {
                        let error = Error::Conflict(format!(
                            "replacement check on {}: {e}",
                            slot.0.as_str()
                        ));
                        let id = id.clone();
                        self.store.write(move |db| {
                            crate::learning::replacement::failed_check(db, id.as_str(), &slot)
                        })?;
                        return Err(error);
                    }
                }
            } else {
                self.store
                    .permit_learning_stop(&grant, self.store.clock.now())?;
            }
        }
        let holder = self.link(&grant.host_id);
        let mut link = holder.lock().unwrap();
        let (reg, _, _) = self.config(&grant.host_id)?;
        link.call(
            &reg,
            &self.key_path(&grant.host_id),
            &Operation::Abort {
                key: grant.key,
                occupancy: grant.occupancy_id,
                reason,
            },
            |r, _| Ok(r),
        )
    }
    fn wait_reason(&self, id: &AttemptId, reason: &str) -> Result<()> {
        let (attempt, reason) = (id.as_str().to_string(), reason.to_owned());
        self.store.write(move|db|{
            db.execute("INSERT INTO runner_waits VALUES(?,?) ON CONFLICT(attempt) DO UPDATE SET reason=excluded.reason",params![attempt,reason])?;
            Ok(())
        })
    }
    pub fn reconcile(&self, id: &AttemptId) -> Result<AgentReply> {
        let grant = self.store.attempt(id)?.start;
        let observed = {
            let holder = self.link(&grant.host_id);
            let mut link = holder.lock().unwrap();
            let (reg, _, _) = self.config(&grant.host_id)?;
            let observed = link.call(
                &reg,
                &self.key_path(&grant.host_id),
                &Operation::Inspect {
                    key: grant.key.clone(),
                    wait: false,
                },
                |r, _| Ok(r),
            )?;
            if pending_start(&observed)
                && matches!(self.fence(&mut link, &reg, &grant)?, GrantStatus::Revoked)
            {
                return Ok(AgentReply::Revoked {
                    key: grant.key,
                    occupancy: grant.occupancy_id,
                });
            }
            observed
        };
        self.complete_observation(&grant, observed)
    }
    fn receive_artifacts(
        &self,
        grant: &Start,
        finish: &crate::domain::Finish,
        channel: &mut Option<Channel>,
    ) -> Result<()> {
        let objects = self.store.objects();
        for (name, object) in &finish.artifacts {
            if objects.require(object).is_ok() {
                continue;
            }
            if channel.is_none() {
                *channel = Some(
                    self.channel(&grant.host_id, false, Some(grant.key.batch_id.as_str()))?
                        .1,
                );
            }
            let data = channel.as_mut().unwrap();
            self.fetch_object(data, &grant.key, name, Some(object))?;
        }
        Ok(())
    }

    fn fetch_object(
        &self,
        data: &mut Channel,
        key: &crate::domain::AttemptKey,
        name: &str,
        expected: Option<&crate::domain::Artifact>,
    ) -> Result<crate::domain::Artifact> {
        let stream = self.store.transfers.stream();
        let maximum = self.store.transfers.block_limits().max_bytes;
        let response = data.exchange(&Operation::Fetch {
            key: key.clone(),
            name: name.to_owned(),
            part_limit: Some(maximum),
        })?;
        let (object, parts) = match response {
            AgentReply::Bytes(object) => (object, false),
            AgentReply::FileParts(object) if object.length > crate::artifacts::parts::PART => {
                (object, true)
            }
            AgentReply::Failure { message } => return Err(Error::Conflict(message)),
            _ => return Err(Error::Conflict("unexpected runner artifact".into())),
        };
        if expected.is_some_and(|meta| meta != &object) {
            return Err(Error::Conflict("unexpected runner artifact binding".into()));
        }
        let objects = self.store.objects();
        if parts {
            let wire = crate::artifacts::parts::Wire {
                maximum,
                stream: Some(&stream),
            };
            objects.receive_parts(&object, &wire, &mut data.output, &mut data.input, None)?;
        } else {
            objects.receive(&object, &mut stream.receiver(&mut data.output))?;
        }
        Ok(object)
    }
    pub fn complete_observation(&self, grant: &Start, observed: AgentReply) -> Result<AgentReply> {
        self.complete_member(grant, observed, &mut Confirmations::default())
    }

    pub(crate) fn complete_member(
        &self,
        grant: &Start,
        observed: AgentReply,
        saved: &mut Confirmations,
    ) -> Result<AgentReply> {
        let has_optional = matches!(&observed, AgentReply::Attempt{result:Some(finish),..} if !finish.optional_artifacts.is_empty());
        let id = &grant.key.attempt_id;
        let mut channel = saved.take_for(&grant.host_id, &grant.occupancy_id);
        let ack = match observed {
            AgentReply::Omitted(ref omission) if omission.key == grant.key => {
                self.store.confirm_omission(omission.clone())?
            }
            AgentReply::MemberReceipt { ack, occupancy }
                if ack.key == grant.key && occupancy == grant.occupancy_id =>
            {
                self.store
                    .attempt(id)?
                    .ack
                    .filter(|a| *a == ack)
                    .ok_or_else(|| Error::Conflict("receipt differs from durable binding".into()))?
            }
            // The runner may have removed the payload after our ACK while the
            // reply was lost. Re-send the durable binding, never infer an ACK
            // from a phase name or free another occupancy.
            AgentReply::Attempt {
                ref state,
                result: None,
            } if state == "released" => {
                let record = self.store.attempt(id)?;
                record
                    .ack
                    .filter(|a| a.key == grant.key)
                    .ok_or_else(|| Error::Conflict("released without durable binding".into()))?
            }
            AgentReply::Attempt {
                ref state,
                result: Some(finish),
            } if finish.key == grant.key => {
                self.store
                    .finish_after(*finish, |finish, start, already_committed| {
                        if !already_committed
                            && finish.outcome == crate::domain::Outcome::Aborted
                            && let Some(exit) = crate::pytest::SessionExit::from_finish(finish)?
                        {
                            self.store.observe_interrupted_test(finish, start, exit)?;
                        }
                        let missing = state != "released"
                            && finish
                                .artifacts
                                .values()
                                .any(|object| self.store.objects().require(object).is_err());
                        let permit = missing.then(|| self.store.transfers.acquire());
                        if missing {
                            let upload = self.store.span();
                            self.receive_artifacts(start, finish, &mut channel)?;
                            upload.record(
                                &self.store,
                                start.into(),
                                "result_upload",
                                Default::default(),
                            );
                        }
                        Ok(permit)
                    })?
            }
            AgentReply::Attempt {
                ref state,
                result: None,
            } => {
                if matches!(
                    state.as_str(),
                    "start_uncertain" | "process_outcome_unknown"
                ) {
                    self.wait_reason(id, state)?;
                }
                return Ok(observed);
            }
            _ => return Err(Error::Conflict("unrecognized runner observation".into())),
        };
        self.store.wake_waiters();
        self.confirm(
            RunnerReceipt {
                ack,
                host: grant.host_id.clone(),
                occupancy: grant.occupancy_id.clone(),
                has_optional,
            },
            channel,
            saved,
        )
    }

    pub(crate) fn confirm_member(
        &self,
        receipt: RunnerReceipt,
        saved: &mut Confirmations,
    ) -> Result<AgentReply> {
        let channel = saved.take_for(&receipt.host, &receipt.occupancy);
        self.confirm(receipt, channel, saved)
    }

    fn confirm(
        &self,
        receipt: RunnerReceipt,
        channel: Option<Channel>,
        saved: &mut Confirmations,
    ) -> Result<AgentReply> {
        let RunnerReceipt {
            ack,
            host,
            occupancy,
            has_optional,
        } = receipt;
        let attempt = ack.key.attempt_id.clone();
        // Cleanup can block on this occupancy. Keep the host control channel available.
        let cleanup = self.store.span();
        let released = (|| {
            let mut channel = match channel {
                Some(channel) => channel,
                None => {
                    self.channel(&host, false, Some(ack.key.batch_id.as_str()))?
                        .1
                }
            };
            match channel.exchange(&Operation::Confirm {
                ack,
                occupancy: occupancy.clone(),
            })? {
                AgentReply::Failure { message } => Err(Error::Conflict(message)),
                reply => Ok((reply, channel)),
            }
        })();
        let (released, channel) = match released {
            Ok(reply) => reply,
            Err(error) => {
                self.wait_reason(&attempt, &error.to_string())?;
                return Err(error);
            }
        };
        let fully_released = match &released {
            AgentReply::Confirmed { occupancy: remote } if *remote == occupancy => false,
            AgentReply::Released { occupancy: remote } if *remote == occupancy => true,
            _ => return Err(Error::Conflict("runner cleanup unconfirmed".into())),
        };
        // A durable result is not yet a confirmed ACK. Only the matching
        // reply from this runner counts, including intermediate group ACKs.
        self.record_ack(&host);
        if cleanup.observed(&self.store)
            && let Ok(record) = self.store.attempt(&attempt)
        {
            cleanup.record(
                &self.store,
                (&record.start).into(),
                if fully_released {
                    "cleanup"
                } else {
                    "member_ack"
                },
                Default::default(),
            );
        }
        if has_optional {
            self.optional_ready(&attempt)?;
        }
        if !fully_released {
            saved.0 = Some((host, occupancy, channel));
            return Ok(released);
        }
        drop(channel);
        let (attempt, occ, host) = (
            attempt.as_str().to_owned(),
            occupancy.as_str().to_owned(),
            host.as_str().to_owned(),
        );
        let closed=self.store.write(move |db|{
            let tx=db.transaction()?;
            let leader: Option<String> = tx.query_row("UPDATE runner_bookings SET active=0 WHERE active=1 AND (attempt=?1 OR attempt=(SELECT leader FROM runner_parts WHERE attempt=?1)) AND occupancy=?2 RETURNING attempt",params![attempt,occ],|row|row.get(0)).optional()?;
            let closed=match leader { Some(leader)=>crate::flow::retry::released(&tx,&leader)?, None=>false };
            tx.execute("DELETE FROM runner_waits WHERE attempt=?",[attempt])?;
            tx.execute("UPDATE runner_hosts SET mode='removed',reason=NULL WHERE host=?1 AND mode='draining' AND NOT EXISTS(SELECT 1 FROM runner_bookings WHERE host=?1 AND active=1)",[host])?;
            tx.commit()?;Ok(closed)
        })?;
        if closed {
            self.store.wake_waiters();
        }
        Ok(released)
    }
}

pub(crate) mod payload;
pub(crate) mod transfer;
