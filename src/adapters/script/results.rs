//! Only declared files are mandatory. Their receipts use the normal delivery
//! path, even when the process failed or another required output is absent.
use super::{Task, parse, relative};
use crate::adapter::MemberResult;
use crate::domain::{Finish, Outcome, Runtime, Start};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    exit_code: u8,
    missing: Vec<String>,
    outputs: BTreeMap<String, Vec<String>>,
}

impl Report {
    fn outcome(&self) -> Outcome {
        if self.exit_code == 0 && self.missing.is_empty() {
            Outcome::Passed
        } else {
            Outcome::Failed
        }
    }
}

// The process and its namespace are gone before collection. Check every
// component again on delivery. Opening a symlink or FIFO is never necessary.
fn checked(root: &Path, relative_path: &str) -> Result<Option<(PathBuf, fs::Metadata)>> {
    relative(relative_path)?;
    let mut path = root.to_path_buf();
    let mut meta = fs::symlink_metadata(root)?;
    for segment in relative_path.split('/') {
        if !meta.is_dir() {
            return Err(Error::Invalid("invalid script result parent".into()));
        }
        path.push(segment);
        meta = match fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        if !meta.is_dir() && !meta.is_file() {
            return Err(Error::Invalid(format!(
                "unsafe script result {relative_path}"
            )));
        }
    }
    Ok(Some((path, meta)))
}

pub(crate) fn artifact_path(area: &Path, relative_path: &str) -> Result<PathBuf> {
    checked(&area.join("results"), relative_path)?
        .filter(|(_, m)| m.is_file())
        .map(|(p, _)| p)
        .ok_or_else(|| Error::Missing(format!("script result {relative_path}")))
}

fn files(root: &Path, name: &str) -> Result<Option<Vec<String>>> {
    let Some((path, meta)) = checked(root, name)? else {
        return Ok(None);
    };
    if meta.is_file() {
        return Ok(Some(vec![format!("results/{name}")]));
    }
    let mut found = Vec::new();
    let mut dirs = vec![(path, name.to_owned())];
    while let Some((path, prefix)) = dirs.pop() {
        for entry in path.read_dir()? {
            let entry = entry?;
            let component = entry
                .file_name()
                .into_string()
                .map_err(|_| Error::Invalid("non-UTF8 script output".into()))?;
            let child = format!("{prefix}/{component}");
            let kind = entry.file_type()?;
            if kind.is_file() {
                found.push(format!("results/{child}"));
            } else if kind.is_dir() {
                dirs.push((entry.path(), child));
            } else {
                return Err(Error::Invalid(format!("unsafe script result {child}")));
            }
        }
    }
    found.sort();
    Ok(Some(found))
}

pub(crate) fn finish(
    area: &Path,
    task: &Task,
    child: (ExitStatus, Option<String>, u64),
) -> Result<(MemberResult, Vec<String>)> {
    let (status, aborted, nanos) = child;
    let report = fs::read_to_string(area.join("process-exit")).unwrap_or_default();
    if aborted.is_none() && report == "launch-error" {
        return Err(Error::Invalid("cannot launch script program".into()));
    }
    let signal = report
        .strip_prefix("signal ")
        .and_then(|s| s.parse::<i32>().ok());
    if aborted.is_some() || !status.success() || signal.is_some() {
        return Ok((
            MemberResult {
                outcome: if aborted.is_some() {
                    Outcome::Aborted
                } else {
                    Outcome::InfrastructureError
                },
                reason: Some(aborted.unwrap_or_else(|| match signal {
                    Some(n) => format!("script terminated by signal {n}"),
                    None => format!("script execution {status}"),
                })),
                runtime: Runtime::Incomplete {
                    lower_bound_nanos: nanos,
                },
                phases: Vec::new(),
                adapter_report: None,
            },
            Vec::new(),
        ));
    }
    let exit_code = report
        .parse::<u8>()
        .map_err(|_| Error::Conflict("missing script exit code".into()))?;
    let mut report = Report {
        exit_code,
        missing: Vec::new(),
        outputs: BTreeMap::new(),
    };
    for name in &task.required_results {
        match files(&area.join("results"), name)? {
            Some(entries) => {
                report.outputs.insert(name.clone(), entries);
            }
            None => report.missing.push(name.clone()),
        }
    }
    let artifacts = report.outputs.values().flatten().cloned().collect();
    let reason = (report.outcome() == Outcome::Failed).then(|| {
        format!(
            "script exit {exit_code}, missing outputs {:?}",
            report.missing
        )
    });
    Ok((
        MemberResult {
            outcome: report.outcome(),
            reason,
            runtime: Runtime::Measured { nanos },
            phases: Vec::new(),
            adapter_report: Some(serde_json::to_value(report)?),
        },
        artifacts,
    ))
}

pub(crate) fn validate(start: &Start, result: &Finish) -> Result<()> {
    let invalid = || Error::Conflict("script delivery differs from declared outputs".into());
    let task = parse(start.selector.as_deref().ok_or_else(invalid)?)?;
    let report: Report =
        serde_json::from_value(result.adapter_report.clone().ok_or_else(invalid)?)?;
    let mut required: BTreeSet<_> = task.required_results.iter().collect();
    let mut expected = BTreeSet::from(["stdout", "stderr"]);
    if result.outcome != report.outcome()
        || report.missing.iter().any(|name| !required.remove(name))
    {
        return Err(invalid());
    }
    for (name, entries) in &report.outputs {
        if !required.remove(name) {
            return Err(invalid());
        }
        for entry in entries {
            let path = entry.strip_prefix("results/").ok_or_else(invalid)?;
            relative(path)?;
            if !Path::new(path).starts_with(name) || !expected.insert(entry) {
                return Err(invalid());
            }
        }
    }
    if !required.is_empty()
        || !expected
            .into_iter()
            .eq(result.artifacts.keys().map(String::as_str))
    {
        return Err(invalid());
    }
    Ok(())
}
