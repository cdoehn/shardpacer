//! Pytest owns discovery, parameter assignment, fixture ordering and reports on the runner.
pub mod execution;
use crate::clock::{Clock, Interval, Stamp};
use crate::domain::{Outcome, Start, TestIdentity};
use crate::runner::{Job, sandbox};
use crate::{Error, Result, protocol};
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

impl RetryPolicy {
    pub fn is_default(&self) -> bool {
        !self.disabled && self.excluded.is_empty()
    }

    pub(crate) fn allows(&self, selector: &str) -> bool {
        !self.disabled && !self.excluded.contains(selector)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Item {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compatible_module: Option<String>,
    pub nodeid: String,
    pub logical_path: String,
    pub parameters: BTreeMap<String, crate::domain::Parameter>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Environment {
    pub python: (u8, u8, u8),
    pub pytest: String,
    pub abi: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_sha256: Option<String>,
    pub platform: String,
    pub executable: String,
    #[serde(default)]
    pub maxfail: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Report {
    pub nodeid: String,
    pub when: String,
    pub outcome: String,
    pub duration: f64,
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
    SnapshotImport(crate::runner::bytecode::Import),
    Item(Item),
    Report(Report),
    CollectionError {
        origin: String,
        diagnostic: String,
    },
    Started {
        nodeid: String,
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
            Event::SnapshotImport(import) => self.imports.push(import),
            Event::MemberClosed { nodeid } => {
                self.closed_members.insert(nodeid);
            }
            Event::Environment(e) => self.environment = Some(e),
            Event::Item(i) => self.items.push(i),
            Event::Report(r) => self.reports.push(r),
            Event::CollectionError { origin, diagnostic } => {
                self.collection_errors.push((origin, diagnostic))
            }
            Event::InterruptedOutput { nodeid, sections } => {
                self.interrupted_output.insert(nodeid, sections);
            }
            Event::ExplicitExit(exit) => self.explicit_exit = Some(exit),
            Event::Started { nodeid, raw_start } => {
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
    collection_failed: bool,
}

impl MemberJournal {
    pub(crate) fn open(path: &Path) -> Result<Self> {
        Ok(Self {
            input: BufReader::new(File::open(path)?),
            environment: None,
            items: BTreeMap::new(),
            collection_failed: false,
        })
    }

    pub(crate) fn completed(&mut self, nodeid: &str) -> Result<Option<Session>> {
        let mut session = Session::default();
        while let Some(event) = protocol::read(&mut self.input)? {
            match event {
                Event::Environment(env) => self.environment = Some(env),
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
pub fn bind_selection(command: &mut Command, area: &Path, grants: &[Start]) -> Result<()> {
    let mut members = BTreeMap::new();
    for grant in grants {
        let selector = grant
            .selector
            .as_deref()
            .ok_or_else(|| Error::Invalid("missing bound selector".into()))?;
        let mut parameters = grant.identity.parameters.clone();
        for param in parameters.values_mut() {
            if param.kind == "opaque" {
                param.value = Value::Null;
            }
        }
        members.insert(
            selector,
            serde_json::json!({"logical_path":grant.identity.logical_path,"parameters":parameters}),
        );
    }
    let file = area.join("expected-tests.json");
    serde_json::to_writer(File::create(&file)?, &members)?;
    command
        .arg("--ro-bind")
        .arg(file)
        .arg("/run/shardpacer/expected-tests.json")
        .args([
            "--setenv",
            "SHARDPACER_EXPECT_TESTS",
            "/run/shardpacer/expected-tests.json",
        ]);
    Ok(())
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
pub fn invocation(python: &Path, mode: Mode, selectors: &[String]) -> Command {
    let mut command = Command::new(python);
    command.args(["-m", "pytest", "-p", "_shardpacer_pytest"]);
    if matches!(mode, Mode::Collect) {
        command.arg("--collect-only");
    }
    command.arg("--").args(selectors);
    command
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Collection {
    pub items: Vec<Item>,
    pub environment: Environment,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CollectionError {
    pub collection_id: String,
    pub snapshot_id: crate::domain::SnapshotId,
    pub origin: String,
    pub diagnostic: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Collected {
    Ready(Collection),
    Failed(CollectionError),
}

pub fn collect(
    root: &Path,
    job: &Job,
    collection_id: &str,
    snapshot_id: &crate::domain::SnapshotId,
    selectors: &[String],
) -> Result<Collected> {
    sandbox::free_bytes(root)?;
    let temp = tempfile::Builder::new()
        .prefix("collect-")
        .tempdir_in(root)?;
    let area = temp.path().join("attempt");
    sandbox::create(&area)?;
    let run = (|| -> Result<Collected> {
        let mut cmd = sandbox::command(&area, &job.checkout)?;
        mount_environment(&mut cmd, &area, &job.python)?;
        let cache =
            crate::runner::bytecode::Cache::mount(root, &job.checkout, snapshot_id, &mut cmd)?;
        let process = invocation(&job.python, Mode::Collect, selectors);
        let output = cmd
            .args(["--remount-ro", "/", "--"])
            .arg(process.get_program())
            .args(process.get_args())
            .stdin(Stdio::null())
            .output()?;
        let session = read_events(&area.join("pytest-events.jsonl"))?;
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
                items: session.items,
                environment,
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
            collection_id: collection_id.into(),
            snapshot_id: snapshot_id.clone(),
            origin,
            diagnostic,
        }))
    })();
    sandbox::remove_tree(temp.path())?;
    run
}
impl Item {
    pub fn identity(
        &self,
        source: &str,
        manifest: &BTreeMap<String, String>,
        occurrence: &str,
    ) -> TestIdentity {
        let mut parameters = self.parameters.clone();
        for p in parameters.values_mut() {
            if p.kind == "opaque" {
                p.value = serde_json::json!([occurrence, self.nodeid]);
            }
        }
        TestIdentity {
            source: source.into(),
            manifest: manifest.clone(),
            adapter: "pytest/v1".into(),
            logical_path: self.logical_path.clone(),
            parameters,
        }
    }
}
impl Session {
    pub fn for_grant(&self, grant: &Start) -> Result<(TestReport, Outcome, Vec<Interval>, u64)> {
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
            "failed" | "setup_error" | "teardown_error" | "xpass_strict" => Outcome::Failed,
            _ => Outcome::Passed,
        };
        let mut timing = Vec::new();
        let clock = Clock::linux()?;
        let mut total = 0u64;
        for report in reports.iter().filter(|r| r.subtest.is_none()) {
            let nanos = std::time::Duration::try_from_secs_f64(report.duration)
                .map_err(|_| Error::Invalid("invalid pytest duration".into()))?
                .as_nanos()
                .min(u64::MAX as u128) as u64;
            let domain = clock.now().domain;
            let end = Stamp {
                domain: domain.clone(),
                nanos: report.monotonic_ns,
            };
            let start = Stamp {
                domain,
                nanos: end.nanos.saturating_sub(nanos),
            };
            timing.push(Interval {
                phase: format!("pytest_{}", report.when),
                start,
                end,
            });
            total = total.saturating_add(nanos);
        }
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
            total,
        ))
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

/// Merge explicit groups transitively and emit members in pytest collection order.
pub fn units(items: &[Item], groups: &[Vec<String>], single: bool) -> Result<Vec<Vec<Item>>> {
    let bound = crate::batch::normalized_groups(groups)?;
    let names: std::collections::BTreeSet<_> = items.iter().map(|i| i.nodeid.as_str()).collect();
    if bound
        .iter()
        .flatten()
        .any(|id| !names.contains(id.as_str()))
    {
        return Err(Error::Invalid("group member is outside collection".into()));
    }
    if single {
        return Ok(vec![items.to_vec()]);
    }
    let mut membership = BTreeMap::new();
    for (n, g) in bound.iter().enumerate() {
        for id in g {
            membership.insert(id.as_str(), n);
        }
    }
    let mut output: Vec<Vec<Item>> = vec![];
    let mut placed = BTreeMap::new();
    for item in items {
        if let Some(g) = membership.get(item.nodeid.as_str()) {
            let i = *placed.entry(*g).or_insert_with(|| {
                output.push(vec![]);
                output.len() - 1
            });
            output[i].push(item.clone());
        } else {
            output.push(vec![item.clone()]);
        }
    }
    Ok(output)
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
