//! Pytest owns discovery, parameter assignment, fixture ordering and reports on the runner.
mod configuration;
mod selection;
pub(crate) use selection::execution_selectors;
pub mod execution;
pub use crate::adapter::{Collected, Collection, CollectionError, Item};
use crate::clock::{Clock, Interval};
use crate::domain::{Outcome, Runtime, Start};
use crate::runner::{Job, sandbox};
use crate::{Error, Result, protocol};
pub use configuration::Configuration;
pub(crate) use configuration::{arguments, execute};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RetryPolicy {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub disabled: bool,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub excluded: BTreeSet<String>,
}

/// Parallel execution requires its own opt-in, independent of sequential retries.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ParallelPolicy {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub all: bool,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub tests: BTreeSet<String>,
}

impl ParallelPolicy {
    pub fn is_default(&self) -> bool {
        !self.all && self.tests.is_empty()
    }

    pub(crate) fn allows(&self, selector: &str) -> bool {
        self.all || self.tests.contains(selector)
    }
}

impl RetryPolicy {
    pub fn is_default(&self) -> bool {
        !self.disabled && self.excluded.is_empty()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Environment {
    /// Scope is one admission, never part of a cross-batch timing profile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash_seed: Option<std::num::NonZeroU32>,
    pub python: (u8, u8, u8),
    pub pytest: String,
    pub abi: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_sha256: Option<Box<str>>,
    /// A path-independent scheduling hint. Never authorizes execution.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comparison_sha256: Option<Box<str>>,
    pub platform: String,
    pub executable: String,
    #[serde(default)]
    pub maxfail: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub configuration: Option<Box<Configuration>>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Report {
    pub nodeid: String,
    pub when: String,
    pub outcome: String,
    pub duration: Option<f64>,
    #[serde(default, skip_serializing)]
    observed: Option<[u64; 2]>,
    pub monotonic_ns: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wasxfail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtest: Option<Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<(String, String)>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SessionExit {
    pub code: i32,
    pub reason: String,
}
impl SessionExit {
    pub fn from_finish(finish: &crate::domain::Finish) -> Result<Option<Self>> {
        finish
            .adapter_report
            .as_ref()
            .and_then(|report| report.get("session_exit"))
            .map(|value| Ok(serde_json::from_value(value.clone())?))
            .transpose()
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TestReport {
    pub nodeid: String,
    pub outcome: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_exit: Option<SessionExit>,
    pub environment: Environment,
    pub reports: Vec<Report>,
}
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Event {
    Environment(Environment),
    ProfileInterval {
        nodeid: String,
        phase: String,
        start: u64,
        end: u64,
    },
    ProfileMarker {
        phase: String,
        nanos: u64,
    },
    SnapshotImport(crate::runner::bytecode::Import),
    Item(Item),
    Report {
        #[serde(flatten)]
        report: Report,
    },
    CollectionError {
        origin: String,
        diagnostic: String,
    },
    Started {
        nodeid: String,
        #[serde(default)]
        nanos: Option<u64>,
        #[serde(default)]
        raw_start: Option<[u64; 2]>,
    },
    MemberClosed {
        nodeid: String,
    },
    RawOutputEnd {
        nodeid: String,
        end: [u64; 2],
    },
    ExplicitExit(SessionExit),
    InterruptedOutput {
        nodeid: String,
        sections: Vec<(String, String, String)>,
    },
    Sessionfinish {
        code: i32,
        #[serde(default)]
        stopped_at_limit: bool,
        #[serde(default)]
        deferred: bool,
    },
}
#[derive(Debug)]
pub(crate) struct OutputSpan {
    pub start: [u64; 2],
    pub end: Option<[u64; 2]>,
}
#[derive(Default, Debug)]
pub struct Session {
    observed_phases: BTreeMap<(String, String), Vec<(u64, u64)>>,
    markers: BTreeMap<String, u64>,
    starts: BTreeMap<String, u64>,
    pub(crate) imports: Vec<crate::runner::bytecode::Import>,
    closed_members: BTreeSet<String>,
    pub(crate) raw_output: BTreeMap<String, OutputSpan>,
    pub environment: Option<Environment>,
    pub items: Vec<Item>,
    pub reports: Vec<Report>,
    pub collection_errors: Vec<(String, String)>,
    pub code: Option<i32>,
    pub started: std::collections::BTreeSet<String>,
    pub explicit_exit: Option<SessionExit>,
    pub interrupted_output: BTreeMap<String, Vec<(String, String, String)>>,
    pub stopped_at_limit: bool,
    pub deferred: bool,
}
pub(crate) fn profile_marker(path: &Path, phase: &str, nanos: u64) -> Result<()> {
    let mut file = std::fs::OpenOptions::new().append(true).open(path)?;
    protocol::write(
        &mut file,
        &serde_json::json!({"type":"profile_marker","phase":phase,"nanos":nanos}),
    )
}

impl Session {
    pub(crate) fn invocation_timing(
        &self,
        process_start: Option<u64>,
    ) -> crate::monitor::InvocationTiming {
        let at = |name: &str| self.markers.get(name).copied();
        let elapsed = |start: Option<u64>, end: Option<u64>| end?.checked_sub(start?);
        let ready = at("python_ready");
        let collect = at("collect");
        let valid_order = !matches!((ready,collect),(Some(a),Some(b)) if a>b);
        crate::monitor::InvocationTiming {
            native: None,
            preparation_ns: elapsed(
                process_start.or_else(|| at("workspace_materialized")),
                ready,
            ),
            selection_ns: if valid_order {
                elapsed(collect, at("collection_finished"))
            } else {
                None
            },
        }
    }

    pub(crate) fn execution_intervals(&self, selector: &str) -> Result<Vec<Interval>> {
        let clock = Clock::linux()?;
        let mut spans = Vec::new();
        for name in ["setup", "call", "teardown"] {
            if let Some(times) = self.observed_phases.get(&(selector.into(), name.into())) {
                for &(a, b) in times {
                    spans.push(Interval {
                        phase: name.into(),
                        start: clock.at(a),
                        end: clock.at(b),
                    });
                }
            }
        }
        Ok(spans)
    }

    pub(crate) fn profile_intervals(&self, selector: &str, leader: bool) -> Result<Vec<Interval>> {
        let mut spans = Vec::new();
        if self.markers.is_empty() && self.starts.is_empty() {
            return Ok(spans);
        }
        let clock = Clock::linux()?;
        let mut add = |phase: &str, from: Option<&u64>, to: Option<&u64>| {
            if let (Some(a), Some(b)) = (from, to)
                && a <= b
            {
                spans.push(Interval {
                    phase: phase.into(),
                    start: clock.at(*a),
                    end: clock.at(*b),
                });
            }
        };
        if leader {
            if let Some(imports) = self.observed_phases.get(&(String::new(), "import".into())) {
                for (a, b) in imports {
                    add("import", Some(a), Some(b));
                }
            }
            let at = |k: &str| self.markers.get(k);
            let ready = at("workspace_materialized");
            add("materialize", at("materialize"), ready);
            add("workspace_materialized", ready, ready);
            add("python_preparation_started", ready, ready);
            add("python_start", ready, at("python_ready"));
            add("collect", at("collect"), at("collection_finished"));
            add(
                "python_preparation_finished",
                at("collection_finished"),
                at("collection_finished"),
            );
        }
        let started = self.starts.get(selector);
        add("test_started", started, started);
        Ok(spans)
    }
}

pub fn read_events(file: &Path) -> Result<Session> {
    let mut reader = BufReader::new(File::open(file)?);
    let mut session = Session::default();
    while let Some(event) = protocol::read(&mut reader)? {
        session.observe(event);
    }
    Ok(session)
}

impl Session {
    fn observe(&mut self, event: Event) {
        match event {
            Event::ProfileInterval {
                nodeid,
                phase,
                start,
                end,
            } => {
                if start <= end
                    && matches!(phase.as_str(), "setup" | "call" | "teardown" | "import")
                {
                    self.observed_phases
                        .entry((nodeid, phase))
                        .or_default()
                        .push((start, end));
                }
            }
            Event::SnapshotImport(import) => self.imports.push(import),
            Event::MemberClosed { nodeid } => {
                self.closed_members.insert(nodeid);
            }
            Event::Environment(e) => self.environment = Some(e),
            Event::Item(i) => self.items.push(i),
            Event::Report { report } => {
                if let Some([a, b]) = report.observed
                    && a <= b
                    && report.subtest.is_none()
                    && matches!(report.when.as_str(), "setup" | "call" | "teardown")
                {
                    self.observed_phases
                        .entry((report.nodeid.clone(), report.when.clone()))
                        .or_default()
                        .push((a, b));
                }
                self.reports.push(report);
            }
            Event::CollectionError { origin, diagnostic } => {
                self.collection_errors.push((origin, diagnostic))
            }
            Event::InterruptedOutput { nodeid, sections } => {
                self.interrupted_output.insert(nodeid, sections);
            }
            Event::ExplicitExit(exit) => self.explicit_exit = Some(exit),
            Event::ProfileMarker { phase, nanos } => {
                self.markers.entry(phase).or_insert(nanos);
            }
            Event::Started {
                nodeid,
                raw_start,
                nanos,
            } => {
                if let Some(nanos) = nanos {
                    self.starts.insert(nodeid.clone(), nanos);
                }
                if let Some(start) = raw_start {
                    self.raw_output
                        .insert(nodeid.clone(), OutputSpan { start, end: None });
                }
                self.started.insert(nodeid);
            }
            Event::RawOutputEnd { nodeid, end } => {
                if let Some(span) = self.raw_output.get_mut(&nodeid) {
                    span.end = Some(end);
                }
            }
            Event::Sessionfinish {
                code,
                stopped_at_limit,
                deferred,
            } => {
                self.code = Some(code);
                self.stopped_at_limit = stopped_at_limit;
                self.deferred = deferred;
            }
        }
    }
}

/// Each test boundary consumes only the events written since the previous one.
/// Collection metadata is read once for the lifetime of the Pytest process.
pub(crate) struct MemberJournal {
    input: BufReader<File>,
    environment: Option<Environment>,
    items: BTreeMap<String, Item>,
    markers: BTreeMap<String, u64>,
    collection_failed: bool,
}

impl MemberJournal {
    pub(crate) fn open(path: &Path) -> Result<Self> {
        Ok(Self {
            input: BufReader::new(File::open(path)?),
            environment: None,
            items: BTreeMap::new(),
            markers: BTreeMap::new(),
            collection_failed: false,
        })
    }

    pub(crate) fn completed(&mut self, nodeid: &str) -> Result<Option<Session>> {
        let mut session = Session::default();
        while let Some(event) = protocol::read(&mut self.input)? {
            match event {
                Event::Environment(env) => self.environment = Some(env),
                Event::ProfileMarker { phase, nanos } => {
                    self.markers.entry(phase).or_insert(nanos);
                }
                Event::Item(item) => {
                    self.items.insert(item.nodeid.clone(), item);
                }
                Event::CollectionError { .. } => self.collection_failed = true,
                Event::SnapshotImport(_) => (),
                event => session.observe(event),
            }
        }
        let item = self.items.remove(nodeid);
        if self.collection_failed
            || !session.closed_members.contains(nodeid)
            || !session.started.contains(nodeid)
            || session.explicit_exit.is_some()
        {
            return Ok(None);
        }
        let Some(item) = item else { return Ok(None) };
        session.environment = self.environment.clone();
        session.markers.clone_from(&self.markers);
        session.items.push(item);
        Ok(Some(session))
    }
}

pub fn plugin_path() -> Result<PathBuf> {
    let executable = std::env::current_exe()?;
    let bin = executable
        .parent()
        .ok_or_else(|| Error::Invalid("runner binary directory".into()))?;
    [
        bin.join("deps/libshardpacer_pytest.so"),
        bin.join("libshardpacer_pytest.so"),
        bin.join("../lib/shardpacer/_shardpacer_pytest.so"),
    ]
    .into_iter()
    .find(|p| p.is_file())
    .ok_or_else(|| Error::Missing("installed native pytest adapter".into()))
}
/// The report stream is independent of test output and of repository files.
pub fn mount_hook(command: &mut Command, area: &Path) -> Result<()> {
    let events = area.join("pytest-events.jsonl");
    File::create(&events)?;
    command
        .args([
            "--dir",
            "/run",
            "--dir",
            "/run/shardpacer",
            "--dir",
            "/run/shardpacer/hooks",
            "--ro-bind",
        ])
        .arg(plugin_path()?)
        .arg("/run/shardpacer/hooks/_shardpacer_pytest.so")
        .arg("--bind")
        .arg(events)
        .arg("/run/shardpacer/events")
        .args([
            "--setenv",
            "PYTHONPATH",
            "/run/shardpacer/hooks",
            "--setenv",
            "SHARDPACER_EVENT_FILE",
            "/run/shardpacer/events",
        ]);
    Ok(())
}
pub(crate) fn artifact_path(count: usize, index: usize) -> String {
    if count == 1 {
        "/artifacts".into()
    } else {
        format!("/run/shardpacer/member-{index}")
    }
}
// All inputs belong to the leader's private attempt area. A partial write
// never reaches bubblewrap, and cleanup follows the session, not a member ACK.
fn private_input(path: &Path) -> Result<std::io::BufWriter<File>> {
    use std::os::unix::fs::OpenOptionsExt;
    let file = File::options()
        .write(true)
        .create_new(true)
        .mode(0o400)
        .open(path)?;
    Ok(std::io::BufWriter::new(file))
}

fn bind_json(
    cmd: &mut Command,
    area: &Path,
    name: &str,
    key: &str,
    value: &impl Serialize,
) -> Result<()> {
    use std::io::Write;
    let file = area.join(name);
    let mut out = private_input(&file)?;
    serde_json::to_writer(&mut out, value)?;
    out.flush()?;
    let inside = format!("/run/shardpacer/{name}");
    cmd.arg("--ro-bind")
        .arg(file)
        .arg(&inside)
        .args(["--setenv", key, &inside]);
    Ok(())
}

pub fn bind_selection(command: &mut Command, area: &Path, grants: &[Start]) -> Result<()> {
    bind_inputs(command, area, grants, true)
}

pub(crate) fn bind_inputs(
    command: &mut Command,
    area: &Path,
    grants: &[Start],
    bound: bool,
) -> Result<()> {
    if grants.is_empty() {
        return Err(Error::Invalid("empty artifact selection".into()));
    }
    let mut paths = BTreeMap::new();
    let mut expected = BTreeMap::new();
    for (index, grant) in grants.iter().enumerate() {
        let selector = grant
            .selector
            .as_deref()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| Error::Invalid("missing artifact selector".into()))?;
        let path = artifact_path(grants.len(), index);
        if bound {
            let mut parameters = grant.identity.parameters.clone();
            for param in parameters.values_mut() {
                if param.kind == "opaque" {
                    param.value = Value::Null;
                }
            }
            expected.insert(
                selector,
                serde_json::json!({"logical_path":grant.identity.logical_path,
                "parameters":parameters,"artifact_dir":path}),
            );
        }
        if paths.insert(selector, path).is_some() {
            return Err(Error::Conflict("duplicate artifact selector".into()));
        }
    }
    if bound {
        bind_json(
            command,
            area,
            "expected-tests.json",
            "SHARDPACER_EXPECT_TESTS",
            &expected,
        )?;
    }
    bind_json(
        command,
        area,
        "artifact-paths.json",
        "SHARDPACER_ARTIFACT_MAP_FILE",
        &paths,
    )
}

pub(crate) fn set_hash_seed(cmd: &mut Command, seed: Option<std::num::NonZeroU32>) {
    if let Some(value) = seed {
        cmd.args(["--setenv", "PYTHONHASHSEED"])
            .arg(value.to_string());
    }
}

pub(crate) fn new_hash_seed() -> Result<std::num::NonZeroU32> {
    use std::io::Read;
    let mut random = File::open("/dev/urandom")?;
    loop {
        let mut bytes = [0; 4];
        random.read_exact(&mut bytes)?;
        if let Some(seed) = std::num::NonZeroU32::new(u32::from_ne_bytes(bytes)) {
            return Ok(seed);
        }
    }
}

pub fn mount_environment(command: &mut Command, area: &Path, python: &Path) -> Result<()> {
    sandbox::bind_interpreter(command, python)?;
    mount_hook(command, area)
}
#[derive(Clone, Copy)]
pub enum Mode {
    Collect,
    Execute,
}
/// Pytest expands one UTF-8 argument per line. A private read-only file avoids Linux execve argv limits.
pub(crate) fn selector_file<'a>(
    cmd: &mut Command,
    area: &Path,
    selectors: &'a [String],
) -> Result<std::borrow::Cow<'a, [String]>> {
    if selectors
        .iter()
        .map(|s| s.len() + 1 + std::mem::size_of::<usize>())
        .sum::<usize>()
        < 96 * 1024
    {
        return Ok(std::borrow::Cow::Borrowed(selectors));
    }
    if selectors.iter().any(|s| s.contains(['\n', '\r'])) {
        return Err(Error::Invalid(
            "multiline selectors cannot be represented in a pytest argument file".into(),
        ));
    }
    let file = area.join("pytest-arguments");
    let mut out = private_input(&file)?;
    use std::io::Write;
    for arg in selectors {
        writeln!(out, "{arg}")?;
    }
    out.flush()?;
    cmd.arg("--ro-bind")
        .arg(&file)
        .arg("/run/shardpacer/arguments");
    Ok(std::borrow::Cow::Owned(vec![
        "@/run/shardpacer/arguments".into(),
    ]))
}
pub fn invocation(python: &Path, mode: Mode, selectors: &[String]) -> Command {
    configuration::command(python, mode, selectors, None)
}

pub(crate) struct CollectionSettings<'a> {
    pub shared_bytecode: bool,
    pub hash_seed: Option<std::num::NonZeroU32>,
    pub configuration: Option<&'a Configuration>,
}
pub fn collect(
    root: &Path,
    job: &Job,
    collection_id: &str,
    snapshot_id: &crate::domain::SnapshotId,
    selectors: &[String],
) -> Result<Collected> {
    collect_with_cache(
        root,
        job,
        collection_id,
        snapshot_id,
        selectors,
        CollectionSettings {
            shared_bytecode: true,
            hash_seed: Some(new_hash_seed()?),
            configuration: None,
        },
    )
}
pub(crate) fn collect_with_cache(
    root: &Path,
    job: &Job,
    collection_id: &str,
    snapshot_id: &crate::domain::SnapshotId,
    selectors: &[String],
    settings: CollectionSettings<'_>,
) -> Result<Collected> {
    let CollectionSettings {
        shared_bytecode,
        hash_seed,
        configuration,
    } = settings;
    sandbox::with_collection(root, |area| {
        let mut cmd = sandbox::command(&area, &job.checkout)?;
        mount_environment(&mut cmd, &area, &job.python)?;
        set_hash_seed(&mut cmd, hash_seed);
        let cache = if shared_bytecode {
            crate::runner::bytecode::Cache::mount(root, &job.checkout, snapshot_id, &mut cmd)?
        } else {
            None
        };
        let selected = arguments(&mut cmd, selectors, configuration)?;
        let args = selector_file(&mut cmd, &area, &selected)?;
        let process = configuration::command(&job.python, Mode::Collect, &args, configuration);
        let started = crate::clock::monotonic_nanos();
        let output = cmd
            .args(["--remount-ro", "/", "--"])
            .arg(process.get_program())
            .args(process.get_args())
            .stdin(Stdio::null())
            .output()?;
        let session = read_events(&area.join("pytest-events.jsonl"))?;
        let timing = session.invocation_timing(Some(started));
        if let Some(cache) = cache
            && let Err(error) = cache.finish(&area, &job.python, &session.imports)
        {
            eprintln!("optional snapshot bytecode: {error}");
        }
        if session.collection_errors.is_empty()
            && matches!(output.status.code(), Some(0 | 5))
            && session.code == output.status.code()
            && let Some(environment) = session.environment
        {
            return Ok(Collected::Ready(Collection {
                timing,
                required_groups: Vec::new(),
                items: session.items,
                environment: environment.into(),
            }));
        }
        let (origin, diagnostic) =
            session
                .collection_errors
                .into_iter()
                .next()
                .unwrap_or_else(|| {
                    let mut diagnostic = [output.stderr.as_slice(),output.stdout.as_slice()].into_iter()
                        .map(|bytes|String::from_utf8_lossy(bytes).trim().to_owned())
                        .filter(|text| !text.is_empty()).collect::<Vec<_>>().join("\n");
                    if diagnostic.contains("unrecognized arguments:") && diagnostic.split_whitespace().any(|w| w == "-n" || w.starts_with("--numprocesses") || w.starts_with("--dist=")) {
                        diagnostic.push_str("\nThe requested pytest-xdist scheduling requires xdist workers; ShardPacer assigns the tests on its own runner slots.");
                    }
                    ("pytest startup".into(), diagnostic)
                });
        Ok(Collected::Failed(CollectionError {
            timing,
            collection_id: collection_id.into(),
            snapshot_id: snapshot_id.clone(),
            origin,
            diagnostic,
        }))
    })
}
impl Session {
    pub fn for_grant(
        &self,
        grant: &Start,
    ) -> Result<(TestReport, Outcome, Vec<Interval>, Runtime)> {
        let selector = grant
            .selector
            .as_deref()
            .ok_or_else(|| Error::Invalid("missing node ID".into()))?;
        if !self
            .items
            .iter()
            .any(|i| i.nodeid == selector && i.logical_path == grant.identity.logical_path)
        {
            return Err(Error::Conflict(format!(
                "pytest did not collect the bound test {selector}"
            )));
        }
        if (self.code.is_none() && !self.closed_members.contains(selector))
            || !self.collection_errors.is_empty()
        {
            return Err(Error::Conflict("pytest session incomplete".into()));
        }
        let environment = self
            .environment
            .clone()
            .ok_or_else(|| Error::Conflict("missing interpreter fingerprint".into()))?;
        let reports: Vec<_> = self
            .reports
            .iter()
            .filter(|r| r.nodeid == selector)
            .cloned()
            .collect();
        let complete = reports
            .iter()
            .any(|r| r.when == "teardown" && r.subtest.is_none());
        let interrupted = self
            .explicit_exit
            .as_ref()
            .filter(|_| !complete && self.started.contains(selector));
        let label = if complete {
            outcome(&reports)
        } else if interrupted.is_some() {
            "aborted"
        } else {
            return Err(Error::Conflict(format!(
                "teardown not reported for {selector}"
            )));
        };
        let outcome = match label {
            "aborted" => Outcome::Aborted,
            "skipped" | "xfail" => Outcome::Skipped,
            "failed" | "setup_error" | "teardown_error" | "xpass_strict" => Outcome::Failed,
            _ => Outcome::Passed,
        };
        let mut timing = Vec::new();
        let clock = Clock::linux()?;
        let mut total = 0u64;
        let mut valid = interrupted.is_none();
        for report in reports.iter().filter(|r| r.subtest.is_none()) {
            let Some(nanos) = report.duration_ns() else {
                // A timing anomaly does not invalidate a completed setup/call/teardown.
                valid = false;
                continue;
            };
            let [begin, finish] = report.observed.unwrap_or([
                report.monotonic_ns.saturating_sub(nanos),
                report.monotonic_ns,
            ]);
            timing.push(Interval {
                phase: format!("pytest_{}", report.when),
                start: clock.at(begin),
                end: clock.at(finish),
            });
            if let Some(sum) = total.checked_add(nanos) {
                total = sum;
            } else {
                valid = false;
            }
        }
        let runtime = if outcome == Outcome::Skipped {
            Runtime::Incomplete {
                lower_bound_nanos: 0,
            }
        } else if valid {
            Runtime::Measured { nanos: total }
        } else {
            Runtime::Incomplete {
                lower_bound_nanos: total,
            }
        };
        Ok((
            TestReport {
                nodeid: selector.into(),
                outcome: label.into(),
                session_exit: interrupted.cloned(),
                environment,
                reports,
            },
            outcome,
            timing,
            runtime,
        ))
    }
}
impl Report {
    pub(crate) fn duration_ns(&self) -> Option<u64> {
        // Only legacy events lack hook intervals. Invalid pytest evidence must
        // never replace the last valid measurement, even with a native interval.
        let duration = std::time::Duration::try_from_secs_f64(self.duration?).ok()?;
        let reported = u64::try_from(duration.as_nanos()).ok()?;
        match self.observed {
            Some([start, end]) => end.checked_sub(start),
            None => Some(reported),
        }
    }
}
fn outcome(reports: &[Report]) -> &'static str {
    if reports
        .iter()
        .any(|r| r.outcome == "failed" && r.when == "teardown")
    {
        return "teardown_error";
    }
    if reports
        .iter()
        .any(|r| r.outcome == "failed" && r.when == "setup")
    {
        return "setup_error";
    }
    if reports.iter().any(|r| {
        r.outcome == "failed"
            && r.details
                .as_ref()
                .is_some_and(|s| s.starts_with("[XPASS(strict)]"))
    }) {
        return "xpass_strict";
    }
    if reports.iter().any(|r| r.outcome == "failed") {
        return "failed";
    }
    if reports
        .iter()
        .any(|r| r.outcome == "skipped" && r.wasxfail.is_some())
    {
        return "xfail";
    }
    if reports
        .iter()
        .any(|r| r.outcome == "skipped" && r.subtest.is_none())
    {
        return "skipped";
    }
    if reports
        .iter()
        .any(|r| r.outcome == "passed" && r.wasxfail.is_some())
    {
        return "xpass";
    }
    "passed"
}

/// Retain the public pytest API for callers with a borrowed collection.
pub fn units(items: &[Item], groups: &[Vec<String>], single: bool) -> Result<Vec<Vec<Item>>> {
    crate::adapter::execution_units(items.to_vec(), groups, single)
}

/// Preserve the original pairing entry point for callers that request pairs.
pub fn compatible_pairs(
    units: Vec<Vec<Item>>,
    enabled: bool,
) -> (Vec<Vec<Item>>, std::collections::BTreeSet<usize>) {
    compatible_sessions(units, enabled, 2)
}

/// Only the adapter's positive proof permits an independent test to join a session.
pub(crate) fn compatible_sessions(
    units: Vec<Vec<Item>>,
    enabled: bool,
    maximum: usize,
) -> (Vec<Vec<Item>>, std::collections::BTreeSet<usize>) {
    let mut result = Vec::with_capacity(units.len());
    let mut optional = std::collections::BTreeSet::new();
    let mut waiting = units.into_iter().peekable();
    while let Some(mut first) = waiting.next() {
        if enabled && first.len() == 1 && first[0].compatible_module.is_some() {
            while first.len() < maximum
                && waiting.peek().is_some_and(|next| {
                    next.len() == 1 && next[0].compatible_module == first[0].compatible_module
                })
            {
                first.extend(waiting.next().expect("peeked unit"));
            }
            if first.len() > 1 {
                optional.insert(result.len());
            }
        }
        result.push(first);
    }
    (result, optional)
}

/// Preserve historical pytest reports that stored all non-failing outcomes as passed.
pub(crate) fn public_status<'a>(stored: &'a str, native: Option<&str>) -> &'a str {
    match (stored, native) {
        ("skipped" | "passed", Some("xfail" | "xfailed")) => "xfail",
        ("passed", Some("skipped")) => "skipped",
        ("passed", Some("xpass")) => "xpass",
        ("failed", Some("xpass_strict")) => "xpass_strict",
        _ => stored,
    }
}

pub(crate) const REASON_LIMIT: usize = 512;

impl TestReport {
    pub(crate) fn reason(&self) -> Option<String> {
        match self.outcome.as_str() {
            "xfail" | "xpass" => self.reports.iter().find_map(|r| r.wasxfail.clone()),
            "skipped" => self
                .reports
                .iter()
                .find(|r| r.outcome == "skipped" && r.subtest.is_none())
                .and_then(|r| r.details.clone()),
            "failed" | "setup_error" | "teardown_error" => {
                let phase = match self.outcome.as_str() {
                    "setup_error" => "setup",
                    "teardown_error" => "teardown",
                    _ => "call",
                };
                // Keep list responses small. The native report retains the full traceback.
                let details = self
                    .reports
                    .iter()
                    .find(|r| r.when == phase && r.outcome == "failed")?
                    .details
                    .as_deref()?;
                let summary = details
                    .lines()
                    .rev()
                    .find_map(|l| {
                        l.strip_prefix("E ")
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                    })
                    .or_else(|| details.lines().rev().map(str::trim).find(|s| !s.is_empty()))?;
                Some(summary.chars().take(REASON_LIMIT).collect())
            }
            "xpass_strict" => self.reports.iter().find_map(|r| {
                r.details
                    .as_ref()
                    .filter(|s| s.starts_with("[XPASS(strict)]"))
                    .cloned()
            }),
            _ => None,
        }
    }
}

pub(crate) fn validate_skip(start: &Start, finish: &crate::domain::Finish) -> Result<()> {
    let data = finish
        .adapter_report
        .as_ref()
        .ok_or_else(|| Error::Invalid("missing pytest skip report".into()))?;
    let report = TestReport::deserialize(data)?;
    if start.selector.as_deref() != Some(&report.nodeid)
        || !matches!(report.outcome.as_str(), "skipped" | "xfail")
        || outcome(&report.reports) != report.outcome
        || !report
            .reports
            .iter()
            .any(|r| r.when == "teardown" && r.subtest.is_none())
        || report.reports.iter().any(|r| r.nodeid != report.nodeid)
        || finish.reason != report.reason()
        || !matches!(
            finish.runtime,
            Runtime::Incomplete {
                lower_bound_nanos: 0
            }
        )
    {
        return Err(Error::Invalid("inconsistent skipped pytest report".into()));
    }
    Ok(())
}

#[cfg(test)]
mod private_tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn private_inputs_refuse_replacement_and_symlinks() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let existing = dir.path().join("file");
        drop(private_input(&existing)?);
        assert_eq!(existing.metadata()?.permissions().mode() & 0o777, 0o400);
        assert!(private_input(&existing).is_err());
        let target = dir.path().join("foreign");
        let link = dir.path().join("link");
        symlink(&target, &link)?;
        assert!(private_input(&link).is_err());
        assert!(!target.exists());
        Ok(())
    }
}

#[cfg(test)]
mod timing_tests {
    use super::*;
    #[test]
    fn monotonic_boundaries_preserve_zero_and_reject_missing_or_reversed_intervals() {
        let mut session = Session::default();
        for (phase, nanos) in [
            ("workspace_materialized", 20),
            ("python_ready", 50),
            ("collect", 70),
            ("collection_finished", 110),
        ] {
            session.observe(Event::ProfileMarker {
                phase: phase.into(),
                nanos,
            });
        }
        let timing = session.invocation_timing(None);
        assert_eq!(
            (timing.preparation_ns, timing.selection_ns),
            (Some(30), Some(40))
        );
        assert_eq!(session.invocation_timing(Some(50)).preparation_ns, Some(0));
        assert_eq!(session.invocation_timing(Some(51)).preparation_ns, None);
        session.markers.remove("collection_finished");
        assert_eq!(session.invocation_timing(None).selection_ns, None);
        session.markers.insert("collection_finished".into(), 69);
        assert_eq!(session.invocation_timing(None).selection_ns, None);
        session.markers.insert("collection_finished".into(), 70);
        assert_eq!(session.invocation_timing(None).selection_ns, Some(0));
        session.markers.insert("collect".into(), 49);
        assert_eq!(session.invocation_timing(None).selection_ns, None);
        assert_eq!(
            Session::default().invocation_timing(None),
            Default::default()
        );
    }
}
