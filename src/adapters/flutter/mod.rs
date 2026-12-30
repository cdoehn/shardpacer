//! Flutter distributes whole files. The SDK owns the native groups, test
//! lifecycle, diagnostic messages and per-case outcomes within each file.
mod native;
mod report;
mod selection;
mod tools;
pub(crate) use tools::mount as check_tools;

pub(crate) use report::validate_skip;

use super::{Collected, Collection, CollectionError, Environment, Item, Kind, MemberResult};
use crate::domain::{Outcome, Runtime, SnapshotId, Start};
use crate::runner::{Job, sandbox};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};

const REQUEST: &str = "/run/flutter-request.json";
const RESULT: &str = "/run/flutter-result.json";
const EVENTS: &str = "/run/shardpacer-events";
const SDK: &str = "/tools/flutter/bin/flutter";
const REPORT: &str = "flutter-result.json";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct Version {
    framework_version: String,
    framework_revision: String,
    engine_revision: String,
    dart_sdk_version: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Build {
    flutter: Version,
    lock_sha256: String,
}

#[derive(Serialize, Deserialize)]
struct Request {
    offline: bool,
    run: Option<(String, Build)>,
}

#[derive(Serialize, Deserialize)]
struct Discovery {
    build: Build,
    files: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct Receipt {
    selector: String,
    build: Build,
    exit_code: i32,
    nanos: u64,
}

fn invalid(message: impl std::fmt::Display) -> Error {
    Error::Invalid(format!("Flutter: {message}"))
}

pub(crate) fn collect(root: &Path, job: &Job, id: &str, snapshot: &SnapshotId) -> Collected {
    let start = std::time::Instant::now();
    let result = sandbox::with_collection(root, |area| {
        let mut cmd = sandbox::command(&area, &job.checkout)?;
        job.mount_revision(&mut cmd, root, &area, snapshot)?;
        tools::mount(&mut cmd, root, &area, job, None)?;
        let output = cmd.stdin(Stdio::null()).output()?;
        if !output.status.success() {
            return Err(invalid(
                super::diagnostics::BuildHint::default()
                    .with_revision(job.git_revision.as_deref())
                    .discovery(&output, format!("discovery {}", output.status)),
            ));
        }
        let discovery: Discovery = serde_json::from_reader(File::open(area.join(REPORT))?)?;
        Ok(Collection {
            timing: crate::monitor::InvocationTiming::selection(start),
            environment: Environment::Flutter(discovery.build),
            required_groups: vec![],
            items: discovery
                .files
                .into_iter()
                .map(|nodeid| Item {
                    logical_path: nodeid.clone(),
                    nodeid,
                    compatible_module: None,
                    parameters: Default::default(),
                })
                .collect(),
        })
    });
    match result {
        Ok(collection) => Collected::Ready(collection),
        Err(e) => Collected::Failed(CollectionError {
            timing: Default::default(),
            collection_id: id.into(),
            snapshot_id: snapshot.clone(),
            origin: "flutter".into(),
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
) -> Result<String> {
    let name = grant
        .selector
        .as_ref()
        .filter(|s| {
            job.adapter == Kind::Flutter
                && grant.identity.adapter == Kind::Flutter.id()
                && **s == grant.identity.logical_path
        })
        .ok_or_else(|| invalid("missing or changed file selection"))?;
    tools::mount(cmd, root, dir, job, Some((name.clone(), build.clone())))?;
    Ok(name.clone())
}

pub(crate) fn result(
    dir: &Path,
    file: String,
    build: &Build,
    revision: Option<&str>,
    child: (ExitStatus, Option<String>, u64),
) -> Result<MemberResult> {
    let (status, aborted, elapsed) = child;
    if aborted.is_some() || !status.success() {
        let hint = super::diagnostics::failed_build(dir, aborted.is_some(), revision);
        return Ok(MemberResult {
            outcome: if aborted.is_some() {
                Outcome::Aborted
            } else {
                Outcome::InfrastructureError
            },
            reason: Some(aborted.unwrap_or_else(|| format!("Flutter execution {status}"))),
            runtime: Runtime::Incomplete {
                lower_bound_nanos: 0,
            },
            phases: vec![],
            adapter_report: hint,
        });
    }
    let receipt: Receipt = serde_json::from_reader(File::open(dir.join(REPORT))?)?;
    if receipt.selector != file || &receipt.build != build || receipt.nanos > elapsed {
        return Err(invalid("unexpected result binding or duration"));
    }
    report::read(File::open(dir.join("stdout"))?, receipt)
}

/// Internal command, invoked in the isolated checkout for both phases.
pub fn inside() -> Result<()> {
    if !Path::new(RESULT).is_file() || std::env::current_dir()? != Path::new("/work") {
        return Err(invalid("missing runner namespace"));
    }
    native::run(serde_json::from_reader(File::open(REQUEST)?)?)
}
