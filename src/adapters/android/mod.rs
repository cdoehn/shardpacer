//! Select a local test by Gradle task and JVM class/method. Device tasks are outside this adapter.
mod binding;
pub(super) mod components;
mod destinations;
mod maven;
mod native;
mod report;
mod sdk;
mod selection;
mod tools;
pub(crate) use tools::mount as check_tools;

use super::{Collected, Collection, CollectionError, Environment, Item, Kind, MemberResult};
use crate::domain::{Outcome, Runtime, SnapshotId, Start};
use crate::runner::{Job, sandbox};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};

const REQUEST: &str = "/run/android-request.json";
const RESULT: &str = "/run/android-result.json";
const EVENTS: &str = "/run/shardpacer-events";
const REPORT: &str = "android-result.json";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Build {
    task: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    additional_tasks: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    maven_sha256: Option<String>,
    wrapper_sha256: String,
    jdk_sha256: String,
    platform: sdk::Platform,
    android_jar_sha256: String,
    build_tools: String,
    build_tools_sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ndk: Option<sdk::Ndk>,
}

impl Build {
    fn tasks(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.task.as_str()).chain(self.additional_tasks.iter().map(String::as_str))
    }

    fn selected_task<'a>(&self, selector: &'a str) -> Result<&'a str> {
        let (task, _) = selector
            .split_once('#')
            .filter(|(task, _)| self.tasks().any(|bound| bound == *task))
            .ok_or_else(|| invalid("invalid selection for the bound task"))?;
        selection::name(task, selector)?;
        Ok(task)
    }

    // The batch is bound to the entire selection. A native receipt describes
    // just the task that actually ran, including for a legacy single task.
    fn for_selector(&self, selector: &str) -> Result<Self> {
        let task = self.selected_task(selector)?;
        Ok(Self {
            task: task.to_owned(),
            additional_tasks: vec![],
            ..self.clone()
        })
    }
}

#[derive(Serialize, Deserialize)]
struct Request {
    profile: selection::Context,
    offline: bool,
    maven: bool,
    run: Option<(String, Build)>,
}

#[derive(Serialize, Deserialize)]
struct Discovery {
    build: Build,
    tests: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct Receipt {
    selector: String,
    build: Build,
    exit_code: i32,
    case: report::Case,
    nanos: u64,
}

#[derive(Serialize, Deserialize)]
struct MissingReport {
    missing_report_for: String,
}
fn missing_report(dir: &Path) -> Option<super::diagnostics::BuildHint> {
    use std::io::Read;
    let file = File::open(dir.join(REPORT)).ok()?;
    let marker: MissingReport = serde_json::from_reader(file.take(1024)).ok()?;
    Some(super::diagnostics::BuildHint::missing_xml(
        &marker.missing_report_for,
    ))
}

fn invalid(message: impl std::fmt::Display) -> Error {
    Error::Invalid(format!("Android JVM: {message}"))
}

pub(crate) fn collect(root: &Path, job: &Job, id: &str, snapshot: &SnapshotId) -> Collected {
    let start = std::time::Instant::now();
    let result = sandbox::with_collection(root, |area| {
        let mut cmd = sandbox::command(&area, &job.checkout)?;
        job.mount_revision(&mut cmd, root, &area, snapshot)?;
        let request = tools::configure(&mut cmd, root, &area, job, None)?;
        let output = cmd.stdin(Stdio::null()).output()?;
        if !output.status.success() {
            if let Some(hint) = missing_report(&area) {
                return Err(invalid(hint.render("discovery".into())));
            }
            let profile = request.profile;
            let hint = super::diagnostics::BuildHint::android(components::Versions {
                platform: profile.platform.to_string(),
                build_tools: profile.build_tools,
                ndk: profile.ndk,
            });
            return Err(invalid(
                hint.discovery(&output, format!("discovery {}", output.status)),
            ));
        }
        let discovery: Discovery = serde_json::from_reader(File::open(area.join(REPORT))?)?;
        Ok(Collection {
            timing: crate::monitor::InvocationTiming::selection(start),
            environment: Environment::AndroidJvm(Box::new(discovery.build)),
            required_groups: vec![],
            items: discovery
                .tests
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
            origin: "android".into(),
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
            job.adapter == Kind::AndroidJvm
                && grant.identity.adapter == Kind::AndroidJvm.id()
                && **s == grant.identity.logical_path
        })
        .ok_or_else(|| invalid("missing or changed test selection"))?;
    build.selected_task(name)?;
    tools::mount(cmd, root, dir, job, Some((name.clone(), build.clone())))?;
    Ok(name.clone())
}

pub(crate) fn result(
    dir: &Path,
    file: String,
    build: &Build,
    child: (ExitStatus, Option<String>, u64),
) -> Result<MemberResult> {
    let (status, aborted, elapsed) = child;
    if aborted.is_some() || !status.success() {
        let hint = if aborted.is_none() {
            let task = build.selected_task(&file)?;
            let failure = missing_report(dir).unwrap_or_else(|| {
                super::diagnostics::BuildHint::android(components::Versions {
                    platform: build.platform.to_string(),
                    build_tools: build.build_tools.clone(),
                    ndk: build.ndk.as_ref().map(|n| n.revision.clone()),
                })
                .read_logs(dir, task)
            });
            failure.report()
        } else {
            None
        };
        return Ok(MemberResult {
            outcome: if aborted.is_some() {
                Outcome::Aborted
            } else {
                Outcome::InfrastructureError
            },
            reason: Some(aborted.unwrap_or_else(|| format!("Android JVM execution {status}"))),
            runtime: Runtime::Incomplete {
                lower_bound_nanos: 0,
            },
            phases: vec![],
            adapter_report: hint,
        });
    }
    let receipt: Receipt = serde_json::from_reader(File::open(dir.join(REPORT))?)?;
    if receipt.selector != file
        || receipt.build != build.for_selector(&file)?
        || receipt.nanos > elapsed
    {
        return Err(invalid("unexpected result binding or duration"));
    }
    report::result(receipt)
}

/// Internal command, invoked in the isolated checkout for both phases.
pub fn inside() -> Result<()> {
    native::run(inside_request()?)
}

/// Private Gradle callback, confined to this invocation's runner namespace.
pub fn before_report(task: String, dir: std::path::PathBuf) -> Result<()> {
    destinations::register(&inside_request()?, task, dir)
}

fn inside_request() -> Result<Request> {
    if !Path::new(RESULT).is_file() || std::env::current_dir()? != Path::new("/work") {
        return Err(invalid("missing runner namespace"));
    }
    Ok(serde_json::from_reader(File::open(REQUEST)?)?)
}
