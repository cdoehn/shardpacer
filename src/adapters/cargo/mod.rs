//! Cargo and each libtest harness run inside the same disposable runner namespace.
//! Never trust an executable path reported by the build on the host side.
mod harness;
use super::native_timing;
use crate::monitor::{InvocationTiming, NativeCalls, PhaseTotal};

use crate::adapter::{
    Collected, Collection, CollectionError, Environment, Item, Kind, MemberResult,
};
use crate::domain::{Outcome, Runtime, SnapshotId, Start, digest};
use crate::runner::{Job, sandbox};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Build {
    cargo: String,
    rustc: String,
    target: String,
    profile: String,
    lock_sha256: Option<String>,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
struct Target {
    package: String,
    kind: Vec<String>,
    target: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct Selector {
    #[serde(flatten)]
    target: Target,
    test: String,
}

#[derive(Serialize, Deserialize)]
struct Report {
    selector: String,
    outcome: Outcome,
    nanos: u64,
    build: Build,
}

const RESULT: &str = "/run/shardpacer-cargo.json";
const EVENTS: &str = "/run/shardpacer-events";
const CARGO: &str = "/toolchain/bin/cargo";
const RUSTC: &str = "/toolchain/bin/rustc";

/// Only resolve the runner's installed toolchain here. No project commands, hooks or
/// toolchain downloads are allowed outside the namespace.
fn toolchain(env: &Path) -> Result<PathBuf> {
    let invalid = || Error::Invalid(format!("unavailable Cargo toolchain {}", env.display()));
    let name = env.to_str().ok_or_else(invalid)?;
    let shim = PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cargo/bin");
    let path = if env.is_absolute() && env != shim.join("cargo") {
        env.to_owned()
    } else {
        let rustup = shim.join("rustup");
        if !rustup.is_file() && name == "cargo" {
            PathBuf::from("/usr/bin/cargo")
        } else {
            let mut cmd = Command::new(rustup);
            cmd.current_dir("/").arg("which");
            if name != "cargo" && env != shim.join("cargo") {
                if name.is_empty()
                    || !name
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
                {
                    return Err(invalid());
                }
                cmd.args(["--toolchain", name]);
            }
            let out = cmd.arg("cargo").output()?;
            if !out.status.success() {
                return Err(invalid());
            }
            PathBuf::from(String::from_utf8_lossy(&out.stdout).trim())
        }
    };
    let path = path.canonicalize()?;
    let prefix = path.parent().and_then(Path::parent).ok_or_else(invalid)?;
    if path != prefix.join("bin/cargo")
        || !prefix.join("bin/rustc").is_file()
        || !prefix.join("lib/rustlib").is_dir()
    {
        return Err(invalid());
    }
    Ok(prefix.to_owned())
}

/// Bind exactly one test before starting the sandbox. Never silently drop group members.
pub(crate) fn prepare<'a>(
    cmd: &mut Command,
    area: &Path,
    job: &Job,
    build: &Build,
    grants: &'a [Start],
) -> Result<&'a str> {
    let [grant] = grants else {
        return Err(Error::Conflict(
            "Cargo requires a single start grant".into(),
        ));
    };
    if job.adapter != Kind::Cargo || grant.identity.adapter != Kind::Cargo.id() {
        return Err(Error::Conflict("Cargo adapter binding changed".into()));
    }
    let selector = grant
        .selector
        .as_deref()
        .ok_or_else(|| Error::Conflict("missing Cargo selector".into()))?;
    mount(cmd, area, job, Some((build, selector)))?;
    Ok(selector)
}

fn mount_formatters(cmd: &mut Command, prefix: &Path) -> Result<()> {
    for name in ["rustfmt", "cargo-fmt"] {
        let path = prefix.join("bin").join(name);
        if !path.try_exists()? {
            continue;
        }
        let source = path.canonicalize()?;
        if !source.starts_with(prefix) || !source.is_file() {
            return Err(Error::Invalid(format!(
                "invalid {name} in the Cargo toolchain"
            )));
        }
        cmd.arg("--ro-bind")
            .arg(source)
            .arg(Path::new("/toolchain/bin").join(name));
    }
    Ok(())
}

pub(crate) fn mount(
    cmd: &mut Command,
    area: &Path,
    job: &Job,
    test: Option<(&Build, &str)>,
) -> Result<()> {
    let prefix = toolchain(&job.python)?;
    for path in ["bin/cargo", "bin/rustc", "lib"] {
        cmd.arg("--ro-bind")
            .arg(prefix.join(path))
            .arg(Path::new("/toolchain").join(path));
    }
    mount_formatters(cmd, &prefix)?;
    for (name, key) in [
        ("PATH", "/toolchain/bin:/usr/bin:/bin"),
        ("CARGO_HOME", "/cache/cargo"),
        ("CARGO_TARGET_DIR", "/cache/target"),
        ("RUSTC", RUSTC),
    ] {
        cmd.args(["--setenv", name, key]);
    }
    for (file, mount) in [
        ("cargo.json", RESULT),
        ("pytest-events.jsonl", EVENTS),
        native_timing::MOUNT,
    ] {
        let path = area.join(file);
        File::create(&path)?;
        cmd.arg("--bind").arg(path).arg(mount);
    }
    cmd.arg("--ro-bind").arg(std::env::current_exe()?).args([
        "/shardpacer",
        "--remount-ro",
        "/",
        "--",
        "/shardpacer",
        "runner-cargo",
    ]);
    if let Some((build, selector)) = test {
        cmd.arg(serde_json::to_string(build)?).arg(selector);
    }
    Ok(())
}

pub(crate) fn result(
    dir: &Path,
    selector: &str,
    build: &Build,
    revision: Option<&str>,
    child: (std::process::ExitStatus, Option<String>, u64),
) -> Result<MemberResult> {
    let elapsed = child.2;
    let mut result = bind(dir, selector, build, revision, child)?;
    native_timing::attach(dir, elapsed, &mut result)?;
    Ok(result)
}

fn bind(
    dir: &Path,
    selector: &str,
    build: &Build,
    revision: Option<&str>,
    child: (std::process::ExitStatus, Option<String>, u64),
) -> Result<MemberResult> {
    let (status, aborted, nanos) = child;
    if aborted.is_some() || !status.success() {
        let outcome = if aborted.is_some() {
            Outcome::Aborted
        } else {
            Outcome::InfrastructureError
        };
        let hint = if aborted.is_some() {
            None
        } else {
            super::diagnostics::BuildHint::cargo()
                .with_revision(revision)
                .read_logs(dir, "")
                .report()
        };
        return Ok(MemberResult {
            outcome,
            reason: Some(aborted.unwrap_or_else(|| format!("Cargo execution {status}"))),
            runtime: Runtime::Incomplete {
                lower_bound_nanos: 0,
            },
            phases: Vec::new(),
            adapter_report: hint,
        });
    }
    let report: Report = serde_json::from_reader(File::open(dir.join("cargo.json"))?)?;
    if selector != report.selector
        || &report.build != build
        || !report.outcome.is_test_result()
        || report.nanos > nanos
    {
        return Err(Error::Conflict("invalid Cargo harness result".into()));
    }
    let mut details = serde_json::to_value(&report)?;
    if report.outcome == Outcome::Failed
        && let Some(hint) = super::diagnostics::BuildHint::cargo()
            .read_logs(dir, "")
            .formatter_failure()
    {
        details["build_failure"] = hint;
    }
    Ok(MemberResult {
        outcome: report.outcome,
        reason: None,
        runtime: Runtime::Measured {
            nanos: report.nanos,
        },
        phases: Vec::new(),
        adapter_report: Some(details),
    })
}

pub(crate) fn collect(root: &Path, job: &Job, id: &str, snapshot: &SnapshotId) -> Collected {
    let start = std::time::Instant::now();
    let mut timing = InvocationTiming::default();
    let result = sandbox::with_collection(root, |area| {
        let mut cmd = sandbox::command(&area, &job.checkout)?;
        job.mount_revision(&mut cmd, root, &area, snapshot)?;
        mount(&mut cmd, &area, job, None)?;
        let out = cmd.stdin(Stdio::null()).output()?;
        timing = native_timing::discovery(&area, start);
        if !out.status.success() {
            return Err(Error::Invalid(
                super::diagnostics::BuildHint::cargo()
                    .with_revision(job.git_revision.as_deref())
                    .discovery(&out, format!("Cargo discovery {}", out.status)),
            ));
        }
        let (build, selectors): (Build, Vec<String>) =
            serde_json::from_reader(File::open(area.join("cargo.json"))?)?;
        Ok(Collection {
            timing: std::mem::take(&mut timing),
            required_groups: Vec::new(),
            environment: Environment::Cargo(build),
            items: selectors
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
        Ok(c) => Collected::Ready(c),
        Err(e) => Collected::Failed(CollectionError {
            timing,
            collection_id: id.into(),
            snapshot_id: snapshot.clone(),
            origin: "cargo".into(),
            diagnostic: e.to_string(),
        }),
    }
}

/// Internal namespace entry point. The caller collects diagnostics separately.
pub fn inside(build: Option<String>, selector: Option<String>) -> Result<()> {
    if !Path::new(RESULT).is_file() || std::env::current_dir()? != Path::new("/work") {
        return Err(Error::Invalid("missing Cargo runner namespace".into()));
    }
    let expected = build
        .as_deref()
        .map(serde_json::from_str::<Build>)
        .transpose()?;
    if crate::runner::tools::probing() {
        harness::tools(expected.as_ref())?;
        return Ok(());
    }
    native_timing::capture(|calls| run(expected, selector, calls))
}

fn run(expected: Option<Build>, selector: Option<String>, calls: &mut NativeCalls) -> Result<()> {
    let (build, targets) = harness::compile(expected.as_ref(), &mut calls.build)?;
    if let Some(selector) = selector {
        if expected.as_ref() != Some(&build) {
            return Err(Error::Conflict("Cargo build fingerprint changed".into()));
        }
        let selected: Selector = serde_json::from_str(&selector)?;
        let executable = targets
            .get(&selected.target)
            .ok_or_else(|| Error::Conflict("Cargo test target disappeared".into()))?;
        let (outcome, nanos) = executable.run(&selected.test, &selector, calls)?;
        serde_json::to_writer(
            File::create(RESULT)?,
            &Report {
                selector,
                outcome,
                nanos,
                build,
            },
        )?;
    } else {
        let mut names = Vec::new();
        for (target, exe) in targets {
            for test in exe.tests(&mut calls.discovery)? {
                names.push(serde_json::to_string(&Selector {
                    target: target.clone(),
                    test,
                })?);
            }
        }
        serde_json::to_writer(File::create(RESULT)?, &(build, names))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::process::ExitStatusExt;
    use std::process::ExitStatus;

    #[test]
    fn formatters_are_optional_and_cannot_expose_another_toolchain() {
        let root = tempfile::tempdir().unwrap();
        let prefix = root.path().join("selected");
        let bin = prefix.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let mut cmd = Command::new("bwrap");
        mount_formatters(&mut cmd, &prefix).unwrap();
        assert_eq!(cmd.get_args().len(), 0);

        let other = root.path().join("unrelated");
        std::fs::write(&other, "not part of this toolchain").unwrap();
        std::os::unix::fs::symlink(other, bin.join("cargo-fmt")).unwrap();
        assert!(mount_formatters(&mut cmd, &prefix).is_err());
        assert_eq!(cmd.get_args().len(), 0);
    }

    #[test]
    fn only_a_matching_complete_harness_result_can_confirm_a_grant() {
        let dir = tempfile::tempdir().unwrap();
        let build = Build {
            cargo: "cargo".into(),
            rustc: "rustc".into(),
            target: "x86_64-unknown-linux-gnu".into(),
            profile: "test".into(),
            lock_sha256: None,
        };
        let report = Report {
            selector: "selected".into(),
            outcome: Outcome::Passed,
            nanos: 5,
            build: build.clone(),
        };
        let read = |selector, build: &Build, elapsed| {
            result(
                dir.path(),
                selector,
                build,
                None,
                (ExitStatus::from_raw(0), None, elapsed),
            )
        };
        assert!(read("selected", &build, 7).is_err());
        let write = |report: &Report| {
            std::fs::write(
                dir.path().join("cargo.json"),
                serde_json::to_vec(report).unwrap(),
            )
            .unwrap();
        };
        write(&report);
        assert!(read("other", &build, 7).is_err());
        assert!(
            read(
                "selected",
                &Build {
                    profile: "release".into(),
                    ..build.clone()
                },
                7
            )
            .is_err()
        );
        for incompatible in [
            Build {
                cargo: "other".into(),
                ..build.clone()
            },
            Build {
                rustc: "changed".into(),
                ..build.clone()
            },
            Build {
                target: "aarch64-unknown-linux-gnu".into(),
                ..build.clone()
            },
            Build {
                lock_sha256: Some("d".repeat(64)),
                ..build.clone()
            },
        ] {
            assert!(read("selected", &incompatible, 7).is_err());
        }
        assert!(read("selected", &build, 4).is_err());
        assert_eq!(
            read("selected", &build, 7).unwrap().outcome,
            Outcome::Passed
        );
        let revision = "a".repeat(40);
        std::fs::write(
            dir.path().join("stderr"),
            format!("fatal: bad object {revision}"),
        )
        .unwrap();
        let aborted = result(
            dir.path(),
            "selected",
            &build,
            Some(&revision),
            (ExitStatus::from_raw(0), Some("stopped".into()), 7),
        )
        .unwrap();
        assert_eq!(aborted.outcome, Outcome::Aborted);
        assert!(aborted.adapter_report.is_none());
        let failed = result(
            dir.path(),
            "selected",
            &build,
            Some(&revision),
            (ExitStatus::from_raw(1 << 8), None, 7),
        )
        .unwrap();
        assert_eq!(failed.outcome, Outcome::InfrastructureError);
        assert_eq!(
            failed.adapter_report.unwrap()["build_failure"]["missing_git"],
            "commit"
        );
        write(&Report {
            outcome: Outcome::Aborted,
            ..report
        });
        assert!(read("selected", &build, 7).is_err());
    }
}
