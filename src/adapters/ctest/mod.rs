//! Only CTest interprets a project's test registrations and fixture expansion.
//! Both discovery and execution build in a fresh, isolated namespace.
mod native;
mod options;
mod preset;
mod probe;
mod report;
mod tools;
use super::native_timing;
use crate::monitor::{InvocationTiming, NativeCalls, PhaseTotal};
use options::Options;

use super::{Collected, Collection, CollectionError, Environment, Item, Kind, MemberResult};
use crate::domain::{Outcome, Runtime, SnapshotId, Start};
use crate::runner::{Job, sandbox};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};

pub(super) const EMPTY_REGISTRY_HINT: &str = concat!(
    "CTest found no registered tests. Check whether the project enables testing. ",
    "Review the boolean CMake flags in definitions and the configure_preset ",
    "in the runner's ctest.json profile.",
);

const REQUEST: &str = "/run/ctest-request.json";
const RESULT: &str = "/run/ctest-result.json";
const EVENTS: &str = "/run/shardpacer-events";
const BUILD: &str = "/cache/build";
const SELECTION: &str = "/cache/indices";
const JUNIT: &str = "/cache/ctest.xml";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Build {
    ctest: String,
    cmake: String,
    configuration: String,
    #[serde(default, skip_serializing_if = "Options::is_empty")]
    options: Options,
    toolchain: BTreeMap<String, String>,
    registry_sha256: String,
}

#[derive(Serialize, Deserialize)]
struct Request {
    configuration: String,
    ninja: bool,
    options: Options,
    selection: Vec<String>,
    expected: Option<Build>,
}

#[derive(Serialize, Deserialize)]
struct Discovery {
    build: Build,
    names: Vec<String>,
    groups: Vec<Vec<String>>,
}

fn invalid(message: impl Into<String>) -> Error {
    Error::Invalid(format!("CTest: {}", message.into()))
}

pub(crate) fn check_tools(
    cmd: &mut Command,
    root: &Path,
    area: &Path,
    job: &Job,
    expected: Option<&Build>,
) -> Result<()> {
    tools::mount(cmd, root, area, job, vec![], expected.cloned())?;
    Ok(())
}

pub(crate) fn collect(
    root: &Path,
    job: &Job,
    id: &str,
    snapshot: &SnapshotId,
    selectors: Vec<String>,
) -> Collected {
    let start = std::time::Instant::now();
    let mut timing = InvocationTiming::default();
    let result = sandbox::with_collection(root, |area| {
        let mut cmd = sandbox::command(&area, &job.checkout)?;
        job.mount_revision(&mut cmd, root, &area, snapshot)?;
        let request = tools::mount(&mut cmd, root, &area, job, selectors, None)?;
        let output = cmd.stdin(Stdio::null()).output()?;
        timing = InvocationTiming::selection(start);
        timing.native = native_timing::read(&area, timing.selection_ns.unwrap_or_default());
        if !output.status.success() {
            return Err(invalid(
                super::diagnostics::BuildHint::default()
                    .with_revision(job.git_revision.as_deref())
                    .discovery(
                        &output,
                        format!("{} discovery {}", request.configuration, output.status),
                    ),
            ));
        }
        let discovery: Discovery =
            serde_json::from_reader(File::open(area.join("ctest-result.json"))?)?;
        if !request.matches_profile(&discovery.build) {
            return Err(invalid("unexpected configuration in discovery"));
        }
        Ok(Collection {
            timing: std::mem::take(&mut timing),
            environment: Environment::Ctest(Box::new(discovery.build)),
            required_groups: discovery.groups,
            items: discovery
                .names
                .into_iter()
                .map(|nodeid| Item {
                    compatible_module: None,
                    logical_path: nodeid.clone(),
                    nodeid,
                    parameters: Default::default(),
                })
                .collect(),
        })
    });
    match result {
        Ok(collection) => Collected::Ready(collection),
        Err(e) => Collected::Failed(CollectionError {
            timing,
            collection_id: id.into(),
            snapshot_id: snapshot.clone(),
            origin: "ctest".into(),
            diagnostic: e.to_string(),
        }),
    }
}

pub(crate) fn prepare(
    cmd: &mut Command,
    root: &Path,
    area: &Path,
    job: &Job,
    build: &Build,
    grants: &[Start],
) -> Result<()> {
    let selection = grants
        .iter()
        .map(|g| {
            g.selector
                .clone()
                .filter(|s| g.identity.adapter == Kind::Ctest.id() && *s == g.identity.logical_path)
                .ok_or_else(|| invalid("missing or changed selector"))
        })
        .collect::<Result<Vec<_>>>()?;
    if grants.is_empty() || job.adapter != Kind::Ctest {
        return Err(invalid("empty or inconsistent grant"));
    }
    tools::mount(cmd, root, area, job, selection, Some(build.clone()))?;
    Ok(())
}

pub(crate) fn results(
    dir: &Path,
    grants: &[Start],
    build: &Build,
    revision: Option<&str>,
    child: (ExitStatus, Option<String>, u64),
) -> Result<Vec<MemberResult>> {
    let (status, aborted, elapsed) = child;
    if aborted.is_some() || !status.success() {
        let outcome = if aborted.is_some() {
            Outcome::Aborted
        } else {
            Outcome::InfrastructureError
        };
        let hint = super::diagnostics::failed_build(dir, aborted.is_some(), revision);
        let reason = aborted.unwrap_or_else(|| format!("CTest execution {status}"));
        let mut results: Vec<_> = grants
            .iter()
            .map(|_| MemberResult {
                outcome,
                reason: Some(reason.clone()),
                runtime: Runtime::Incomplete {
                    lower_bound_nanos: 0,
                },
                phases: Vec::new(),
                adapter_report: hint.clone(),
            })
            .collect();
        if let Some(first) = results.first_mut() {
            native_timing::attach(dir, elapsed, first)?;
        }
        return Ok(results);
    }
    let report: report::Run = serde_json::from_reader(File::open(dir.join("ctest-result.json"))?)?;
    let mut results = report.bind(grants, build, elapsed)?;
    if let Some(first) = results.first_mut() {
        native_timing::attach(dir, elapsed, first)?;
    }
    Ok(results)
}

/// Internal entry point for the sandbox. Never execute project commands during
/// a host-side profile lookup, even for discovery.
pub fn inside() -> Result<()> {
    if !Path::new(RESULT).is_file() || std::env::current_dir()? != Path::new("/work") {
        return Err(invalid("missing runner namespace"));
    }
    let request: Request = serde_json::from_reader(File::open(REQUEST)?)?;
    if crate::runner::tools::probing() {
        return probe::check(request);
    }
    native_timing::capture(|calls| native::run(request, calls))
}
