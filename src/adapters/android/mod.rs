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
    #[serde(flatten)]
    tools: BuildTools,
}

// Android keeps its v1 wire representation. A plain JVM build must declare
// its own marker, so a truncated Android fingerprint cannot change adapters.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(untagged, deny_unknown_fields)]
enum BuildTools {
    Android {
        platform: sdk::Platform,
        android_jar_sha256: String,
        build_tools: String,
        build_tools_sha256: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ndk: Option<sdk::Ndk>,
    },
    Jvm {
        gradle_jvm: JavaProfile,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
enum JavaProfile {
    #[serde(rename = "v1")]
    V1,
}

impl Build {
    pub(crate) fn kind(&self) -> Kind {
        match self.tools {
            BuildTools::Android { .. } => Kind::AndroidJvm,
            BuildTools::Jvm { .. } => Kind::GradleJvm,
        }
    }

    fn hint(&self) -> super::diagnostics::BuildHint {
        match &self.tools {
            BuildTools::Android {
                platform,
                build_tools,
                ndk,
                ..
            } => super::diagnostics::BuildHint::android(components::Versions {
                platform: platform.to_string(),
                build_tools: build_tools.clone(),
                ndk: ndk.as_ref().map(|n| n.revision.clone()),
            }),
            BuildTools::Jvm { .. } => Default::default(),
        }
    }
    fn tasks(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.task.as_str()).chain(self.additional_tasks.iter().map(String::as_str))
    }

    /// Module affinity alone is not proof that two methods can share a task.
    pub(crate) fn task_index(&self, item: &Item) -> Option<usize> {
        let task = self.selected_task(&item.nodeid).ok()?;
        if item.logical_path != item.nodeid || item.compatible_module.as_deref() != Some(task) {
            return None;
        }
        self.tasks().position(|bound| bound == task)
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    gradle_selection: Option<Box<FullSelection>>,
    profile: selection::Project,
    offline: bool,
    maven: bool,
    run: Option<(Vec<String>, Build)>,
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

#[derive(Serialize, Deserialize, Default)]
struct Mismatches {
    mismatches: std::collections::BTreeMap<String, TaskMismatch>,
}
#[derive(Serialize, Deserialize)]
struct TaskMismatch {
    difference: super::diagnostics::junit::Difference,
    missing_xml: bool,
}

impl Mismatches {
    /// Match the report to the original task at the sandbox boundary. A
    /// valid sibling still belongs to the failed invocation, with no receipt.
    fn hints(
        dir: &Path,
        tasks: &std::collections::BTreeMap<&str, Vec<&str>>,
    ) -> std::collections::BTreeMap<String, serde_json::Value> {
        use std::io::Read;
        let mut hints = std::collections::BTreeMap::new();
        let data = File::open(dir.join(REPORT))
            .ok()
            .and_then(|f| serde_json::from_reader::<_, Self>(f.take(4 * 1024 * 1024)).ok());
        if let Some(data) = data {
            for (name, entry) in data.mismatches {
                if tasks
                    .get(name.as_str())
                    .is_some_and(|methods| methods.len() == entry.difference.expected)
                    && let Some(hint) = super::diagnostics::BuildHint::junit(
                        &name,
                        entry.difference,
                        entry.missing_xml,
                    )
                    .report()
                {
                    hints.insert(name, hint);
                }
            }
        }
        hints
    }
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
    Error::Invalid(format!("Gradle JVM: {message}"))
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
            let hint = request
                .profile
                .hint()
                .with_revision(job.git_revision.as_deref());
            let mut message = hint.discovery(&output, format!("discovery {}", output.status));
            if let Some(advice) = [&output.stdout, &output.stderr]
                .into_iter()
                .find_map(|stream| {
                    super::diagnostics::download::Distribution::detect(stream, request.offline)
                })
                .and_then(|d| d.advice())
            {
                message.push(' ');
                message.push_str(&advice);
            }
            return Err(invalid(message));
        }
        let discovery: Discovery = serde_json::from_reader(File::open(area.join(REPORT))?)?;
        if discovery.build.kind() != job.adapter
            || discovery
                .build
                .tasks()
                .ne(request.profile.tasks()?.iter().map(String::as_str))
        {
            return Err(invalid("unexpected Gradle project or task"));
        }
        Ok(Collection {
            timing: crate::monitor::InvocationTiming::selection(start),
            environment: Environment::Gradle(Box::new(discovery.build)),
            required_groups: vec![],
            items: discovery
                .tests
                .into_iter()
                .map(|nodeid| Item {
                    logical_path: nodeid.clone(),
                    compatible_module: nodeid.split_once('#').map(|(task, _)| task.to_owned()),
                    nodeid,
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
            origin: if job.adapter == Kind::GradleJvm {
                "gradle-jvm"
            } else {
                "android"
            }
            .into(),
            diagnostic: e.to_string(),
        }),
    }
}

/// Preserve each task's own filters, including identical class/method
/// names in different modules. Gradle receives no unselected task.
fn by_task<'a>(
    build: &Build,
    selectors: impl IntoIterator<Item = &'a str>,
) -> Result<std::collections::BTreeMap<&'a str, Vec<&'a str>>> {
    let mut tasks = std::collections::BTreeMap::<_, Vec<_>>::new();
    let mut seen = std::collections::BTreeSet::new();
    for selector in selectors {
        let task = build.selected_task(selector)?;
        if !seen.insert(selector) {
            return Err(invalid("duplicate Gradle method in selection"));
        }
        tasks
            .entry(task)
            .or_default()
            .push(selection::name(task, selector)?);
    }
    if tasks.is_empty() {
        return Err(invalid("empty Gradle selection"));
    }
    Ok(tasks)
}

pub use selection::FullSelection;

pub(super) fn check_session(
    build: &Build,
    items: &[Item],
    all: bool,
) -> Result<Option<Box<FullSelection>>> {
    let tasks = by_task(build, items.iter().map(|i| i.nodeid.as_str()))?;
    if items.iter().any(|item| build.task_index(item).is_none()) {
        return Err(invalid(
            "single-session methods must belong to this verified Gradle build",
        ));
    }
    if !all {
        return Ok(None);
    }
    Ok(Some(Box::new(FullSelection::capture(tasks)?)))
}

/// The controller checks membership separately. In explicit mode distinct
/// selectors must cover that entire selection. Automatic starts stay task-local.
pub(crate) fn check_scope(grants: &[Start], session_size: Option<usize>) -> Result<()> {
    fn task(grant: &Start) -> Option<&str> {
        grant
            .selector
            .as_deref()?
            .split_once('#')
            .map(|(name, _)| name)
    }
    if let Some(size) = session_size {
        let distinct = grants
            .iter()
            .filter_map(|g| g.selector.as_deref())
            .collect::<std::collections::HashSet<_>>();
        if grants.len() != size || distinct.len() != size {
            return Err(Error::Conflict(
                "start requires the full Gradle selection".into(),
            ));
        }
    } else if grants.len() > 1 {
        let expected = task(&grants[0]);
        if expected.is_none() || grants.iter().any(|g| task(g) != expected) {
            return Err(Error::Conflict(
                "multiple Gradle tasks require --single-session".into(),
            ));
        }
    }
    Ok(())
}

/// Check the exact unit before reservation on the runner and again from
/// the persisted grants when a supervisor is (re)started.
pub(crate) fn validate_grants(build: &Build, grants: &[Start]) -> Result<Vec<String>> {
    let leader = grants
        .first()
        .ok_or_else(|| invalid("empty Gradle selection"))?;
    let names = grants
        .iter()
        .map(|grant| {
            grant
                .selector
                .as_ref()
                .filter(|s| {
                    grant.key.batch_id == leader.key.batch_id
                        && grant.occupancy_id == leader.occupancy_id
                        && grant.snapshot_id == leader.snapshot_id
                        && grant.host_id == leader.host_id
                        && grant.worker_id == leader.worker_id
                        && grant.environment == leader.environment
                        && grant.identity.adapter == build.kind().id()
                        && **s == grant.identity.logical_path
                })
                .cloned()
                .ok_or_else(|| invalid("missing or changed test selection"))
        })
        .collect::<Result<Vec<_>>>()?;
    by_task(build, names.iter().map(String::as_str))?;
    Ok(names)
}

pub(crate) struct Invocation {
    names: Vec<String>,
    prepared: bool,
    revision: Option<Box<str>>,
}

pub(crate) fn prepare(
    cmd: &mut Command,
    root: &Path,
    dir: &Path,
    job: &Job,
    build: &Build,
    grants: &[Start],
) -> Result<Invocation> {
    let names = validate_grants(build, grants)?;
    let request = tools::configure(cmd, root, dir, job, Some((names.clone(), build.clone())))?;
    Ok(Invocation {
        names,
        prepared: request.offline,
        revision: job.git_revision.clone(),
    })
}

pub(crate) fn results(
    dir: &Path,
    invocation: &Invocation,
    build: &Build,
    child: (ExitStatus, Option<String>, u64),
) -> Result<Vec<MemberResult>> {
    let mut results = execution_results(dir, invocation, build, child)?;
    if let Some(first) = results.first_mut()
        && first.outcome != Outcome::Aborted
        && let Some(download) =
            super::diagnostics::download::Distribution::from_logs(dir, invocation.prepared)
    {
        let report = first
            .adapter_report
            .get_or_insert_with(|| serde_json::json!({}));
        report["gradle_distribution"] = serde_json::to_value(download)?;
    }
    Ok(results)
}

fn execution_results(
    dir: &Path,
    invocation: &Invocation,
    build: &Build,
    child: (ExitStatus, Option<String>, u64),
) -> Result<Vec<MemberResult>> {
    let names = &invocation.names;
    let (status, aborted, elapsed) = child;
    if aborted.is_some() || !status.success() {
        let tasks = by_task(build, names.iter().map(String::as_str))?;
        let differences = if aborted.is_none() {
            Mismatches::hints(dir, &tasks)
        } else {
            Default::default()
        };
        let hint = if let Some((_, first)) = differences.first_key_value() {
            Some(first.clone())
        } else if aborted.is_none() {
            let task = if tasks.len() == 1 {
                *tasks.first_key_value().unwrap().0
            } else {
                ""
            };
            let failure = missing_report(dir).unwrap_or_else(|| {
                build
                    .hint()
                    .with_revision(invocation.revision.as_deref())
                    .read_logs(dir, task)
            });
            failure.report()
        } else {
            None
        };
        return Ok(names
            .iter()
            .map(|name| MemberResult {
                outcome: if aborted.is_some() {
                    Outcome::Aborted
                } else {
                    Outcome::InfrastructureError
                },
                reason: Some(
                    aborted
                        .clone()
                        .unwrap_or_else(|| format!("Gradle JVM execution {status}")),
                ),
                runtime: Runtime::Incomplete {
                    lower_bound_nanos: 0,
                },
                phases: vec![],
                adapter_report: name
                    .split_once('#')
                    .and_then(|(task, _)| differences.get(task))
                    .or(hint.as_ref())
                    .cloned(),
            })
            .collect());
    }
    let receipts: Vec<Receipt> = serde_json::from_reader(File::open(dir.join(REPORT))?)?;
    report::results(receipts, names, build, elapsed)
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
