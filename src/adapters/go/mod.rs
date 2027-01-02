//! The native Go process owns TestMain, parallel tests and dynamic subtests.
//! One package is one grant, one event stream and one duration.
mod native;
mod report;
mod tools;

use super::{Collected, Collection, CollectionError, Environment, Item, Kind, MemberResult};
use crate::domain::{Outcome, Runtime, SnapshotId, Start};
use crate::runner::{Job, sandbox};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};

const GO: &str = "/tools/go/bin/go";
const REQUEST: &str = "/run/go-request.json";
const RESULT: &str = "/run/go-result.json";
const REPORT: &str = "go-result.json";
const EVENTS: &str = "/run/shardpacer-events";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Build {
    go: Toolchain,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "UPPERCASE")]
struct Toolchain {
    goversion: String,
    goos: String,
    goarch: String,
    cgo_enabled: String,
}

#[derive(Serialize, Deserialize)]
enum Request {
    Probe(Option<Build>),
    Discover,
    Run {
        build: Build,
        package: String,
        directory: String,
    },
}

#[derive(Serialize, Deserialize)]
struct Discovery {
    build: Build,
    items: Vec<Item>,
}

#[derive(Serialize, Deserialize)]
struct Receipt {
    build: Build,
    package: String,
    exit_code: i32,
}

fn invalid(message: impl std::fmt::Display) -> Error {
    Error::Invalid(format!("Go: {message}"))
}

pub(crate) fn probe(
    cmd: &mut Command,
    root: &Path,
    area: &Path,
    job: &Job,
    expected: Option<&Build>,
) -> Result<()> {
    tools::mount(cmd, root, area, job, Request::Probe(expected.cloned()))
}

pub(crate) fn collect(root: &Path, job: &Job, id: &str, snapshot: &SnapshotId) -> Collected {
    let start = std::time::Instant::now();
    let result = sandbox::with_collection(root, |area| {
        let mut cmd = sandbox::command(&area, &job.checkout)?;
        job.mount_revision(&mut cmd, root, &area, snapshot)?;
        tools::mount(&mut cmd, root, &area, job, Request::Discover)?;
        let output = cmd.stdin(Stdio::null()).output()?;
        if !output.status.success() {
            return Err(invalid(
                super::diagnostics::BuildHint::default()
                    .with_revision(job.git_revision.as_deref())
                    .discovery(&output, format!("package discovery {}", output.status)),
            ));
        }
        let discovery: Discovery = serde_json::from_reader(File::open(area.join(REPORT))?)?;
        Ok(Collection {
            timing: crate::monitor::InvocationTiming::selection(start),
            environment: Environment::Go(discovery.build),
            required_groups: vec![],
            items: discovery.items,
        })
    });
    match result {
        Ok(collection) => Collected::Ready(collection),
        Err(e) => Collected::Failed(CollectionError {
            timing: Default::default(),
            collection_id: id.into(),
            snapshot_id: snapshot.clone(),
            origin: "go".into(),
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
    let package = &grant.identity.logical_path;
    if job.adapter != Kind::Go
        || grant.identity.adapter != Kind::Go.id()
        || grant.selector.as_ref() != Some(package)
    {
        return Err(invalid("missing or changed package selection"));
    }
    let directory = grant
        .identity
        .parameters
        .get("directory")
        .filter(|p| p.kind == "go_directory")
        .and_then(|p| p.value.as_str())
        .ok_or_else(|| invalid("missing bound package directory"))?;
    tools::mount(
        cmd,
        root,
        dir,
        job,
        Request::Run {
            build: build.clone(),
            package: package.clone(),
            directory: directory.into(),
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
            format!("Go execution {status}"),
            Outcome::InfrastructureError,
        ));
    }
    // Seal the raw log even for malformed or interrupted output.
    match report::read(dir, &grant.identity.logical_path, build, elapsed) {
        Ok(report) => Ok(report),
        Err(e) => Ok(incomplete(e.to_string(), Outcome::InfrastructureError)),
    }
}

/// Internal entry point for the isolated runner command.
pub fn inside() -> Result<()> {
    if !Path::new(RESULT).is_file() || std::env::current_dir()? != Path::new("/work") {
        return Err(invalid("missing runner namespace"));
    }
    native::run(serde_json::from_reader(File::open(REQUEST)?)?)
}
