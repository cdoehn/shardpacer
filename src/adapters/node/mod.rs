//! One local test file is one runner grant, report and scheduling sample.
mod jest;
mod packages;
mod report;
mod tools;
mod vitest;

use super::{Collected, Collection, CollectionError, Environment, Item, Kind, MemberResult};
use crate::domain::{Outcome, Runtime, SnapshotId, Start, digest};
use crate::runner::{Job, sandbox};
use crate::{Error, Result};
pub(crate) use report::validate;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};

const NODE: &str = "/tools/bin/node";
const REQUEST: &str = "/run/node-request.json";
const RESULT: &str = "/run/node-result.json";
const REPORT: &str = "node-result.json";
const EVENTS: &str = "/run/shardpacer-events";

/// Local package and project files used to fingerprint the toolchain.
struct Framework {
    package: &'static str,
    config_prefixes: &'static [&'static str],
}

fn framework(kind: Kind) -> Result<&'static Framework> {
    match kind {
        Kind::Vitest => Ok(&vitest::FRAMEWORK),
        Kind::Jest => Ok(&jest::FRAMEWORK),
        _ => Err(invalid("not a Node test adapter")),
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Build {
    pub(crate) adapter: Kind,
    node: String,
    manager: Option<packages::Manager>,
    prepared: bool,
    package_version: String,
    tool_digest: String,
    configuration: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    jest_failure_code: Option<i32>,
}

#[derive(Serialize, Deserialize)]
enum Task {
    Probe(Option<Build>),
    Discover,
    Run { build: Build, file: String },
}
#[derive(Serialize, Deserialize)]
struct Request {
    adapter: Kind,
    prepared: bool,
    offline: bool,
    task: Task,
}
#[derive(Serialize, Deserialize)]
struct Discovery {
    build: Build,
    files: Vec<String>,
}
#[derive(Serialize, Deserialize)]
struct Receipt {
    build: Build,
    file: String,
    exit_code: i32,
    node: report::Native,
}

fn invalid(message: impl std::fmt::Display) -> Error {
    Error::Invalid(format!("Node: {message}"))
}

fn selector(start: &Start) -> Result<&str> {
    let path = &start.identity.logical_path;
    if start.selector.as_ref() != Some(path) {
        return Err(invalid("missing or changed test file"));
    }
    relative(path)?;
    Ok(path)
}

fn relative(value: &str) -> Result<&str> {
    if value.chars().any(char::is_control)
        || value.contains('\\')
        || value.split('/').any(|p| matches!(p, "" | "." | ".."))
    {
        return Err(invalid("expected a relative test file inside the snapshot"));
    }
    Ok(value)
}

/// Both native file lists refer to absolute paths in the same private mount.
/// Reject duplicate entries before converting the list to a scheduling unit.
fn listed_files(label: &str, paths: impl IntoIterator<Item = String>) -> Result<BTreeSet<String>> {
    let mut files = BTreeSet::new();
    for path in paths {
        let path = path
            .strip_prefix("/work/")
            .ok_or_else(|| invalid(format!("{label} file outside the snapshot")))?;
        if !files.insert(relative(path)?.to_owned()) {
            return Err(invalid(format!(
                "ambiguous {label} file in multiple projects: {path}"
            )));
        }
    }
    Ok(files)
}

fn require_file(root: &Path, file: &str) -> Result<()> {
    let p = root.join(relative(file)?);
    if !p.is_file() || p.canonicalize()? != p {
        return Err(invalid("test file is missing or follows a symbolic link"));
    }
    Ok(())
}

pub(crate) fn probe(
    cmd: &mut Command,
    root: &Path,
    area: &Path,
    job: &Job,
    expected: Option<&Build>,
) -> Result<()> {
    tools::mount(cmd, root, area, job, Task::Probe(expected.cloned()))
}

pub(crate) fn collect(root: &Path, job: &Job, id: &str, snapshot: &SnapshotId) -> Collected {
    let start = std::time::Instant::now();
    let result = sandbox::with_collection(root, |area| {
        let mut cmd = sandbox::command(&area, &job.checkout)?;
        job.mount_revision(&mut cmd, root, &area, snapshot)?;
        tools::mount(&mut cmd, root, &area, job, Task::Discover)?;
        let output = cmd.stdin(Stdio::null()).output()?;
        if !output.status.success() {
            return Err(invalid(
                super::diagnostics::BuildHint::default()
                    .with_revision(job.git_revision.as_deref())
                    .discovery(&output, format!("file discovery {}", output.status)),
            ));
        }
        let discovery: Discovery = serde_json::from_reader(File::open(area.join(REPORT))?)?;
        if discovery.build.adapter != job.adapter {
            return Err(invalid("unexpected discovery adapter"));
        }
        let checkout = job.checkout.canonicalize()?;
        let mut items = Vec::new();
        for path in discovery.files {
            require_file(&checkout, &path)?;
            items.push(Item {
                logical_path: path.clone(),
                nodeid: path,
                compatible_module: None,
                parameters: Default::default(),
            });
        }
        Ok(Collection {
            timing: crate::monitor::InvocationTiming::selection(start),
            environment: Environment::Node(Box::new(discovery.build)),
            required_groups: vec![],
            items,
        })
    });
    match result {
        Ok(collection) => Collected::Ready(collection),
        Err(e) => Collected::Failed(CollectionError {
            timing: Default::default(),
            collection_id: id.into(),
            snapshot_id: snapshot.clone(),
            origin: job.adapter.id().into(),
            diagnostic: e.to_string(),
        }),
    }
}

pub(crate) fn prepare(
    cmd: &mut Command,
    root: &Path,
    dir: &Path,
    job: &Job,
    build: &Build,
    grant: &Start,
) -> Result<()> {
    if job.adapter != build.adapter || grant.identity.adapter != job.adapter.id() {
        return Err(invalid("inconsistent adapter"));
    }
    tools::mount(
        cmd,
        root,
        dir,
        job,
        Task::Run {
            build: build.clone(),
            file: selector(grant)?.into(),
        },
    )
}

pub(crate) fn result(
    dir: &Path,
    grant: &Start,
    build: &Build,
    revision: Option<&str>,
    child: (ExitStatus, Option<String>, u64),
) -> Result<MemberResult> {
    let (status, aborted, elapsed) = child;
    let incomplete = |reason, outcome| MemberResult {
        outcome,
        reason: Some(reason),
        runtime: Runtime::Incomplete {
            lower_bound_nanos: 0,
        },
        phases: vec![],
        adapter_report: super::diagnostics::failed_build(
            dir,
            outcome == Outcome::Aborted,
            revision,
        ),
    };
    if let Some(reason) = aborted {
        return Ok(incomplete(reason, Outcome::Aborted));
    }
    if !status.success() {
        return Ok(incomplete(
            format!("Node execution {status}"),
            Outcome::InfrastructureError,
        ));
    }
    Ok(report::read(dir, grant, build, elapsed)
        .unwrap_or_else(|e| incomplete(e.to_string(), Outcome::InfrastructureError)))
}

/// Runs only after the runner has installed the private mount namespace.
pub fn inside() -> Result<()> {
    if !Path::new(RESULT).is_file() || std::env::current_dir()? != Path::new("/work") {
        return Err(invalid("missing runner namespace"));
    }
    let req: Request = serde_json::from_reader(File::open(REQUEST)?)?;
    let framework = framework(req.adapter)?;
    if let Task::Probe(expected) = &req.task {
        if !crate::runner::tools::probing() {
            return Err(invalid("missing probe flag"));
        }
        return packages::probe(&req, framework, expected.as_ref());
    }
    let (mut build, tool) = packages::prepare(&req, framework)?;
    let projects = (req.adapter == Kind::Jest)
        .then(|| jest::resolve(&tool, &mut build))
        .transpose()?;
    let file = match req.task {
        Task::Discover => {
            let files = match &projects {
                Some(settings) => settings.discover(&tool)?,
                None => vitest::discover(&tool)?,
            };
            serde_json::to_writer(File::create(RESULT)?, &Discovery { build, files })?;
            return Ok(());
        }
        Task::Run {
            build: expected,
            file,
        } if build == expected => file,
        _ => return Err(invalid("toolchain or configuration differs from discovery")),
    };
    require_file(Path::new("/work"), &file)?;
    let scratch = tempfile::tempdir()?;
    let output = scratch.path().join("report.json");
    let mut command = match &projects {
        Some(settings) => settings.exact(&tool, &file, &output)?,
        None => vitest::exact(&tool, &file, &output)?,
    };
    let mut events = File::create(EVENTS)?;
    let mut note =
        |kind: &str| writeln!(events, "{}", json!({"version":1,"type":kind,"nodeid":file}));
    let mut child = command.stdin(Stdio::null()).spawn()?;
    note("started")?;
    let status = child.wait()?;
    note("member_closed")?;
    let exit_code = status
        .code()
        .ok_or_else(|| invalid("test tool terminated by signal"))?;
    let node = report::native(&output, build.adapter)?;
    serde_json::to_writer(
        File::create(RESULT)?,
        &Receipt {
            build,
            file,
            exit_code,
            node,
        },
    )?;
    Ok(())
}
