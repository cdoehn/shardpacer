//! Optional capability probes have no snapshot, attempt, slot or scheduler side effects.
use super::sandbox;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Query {
    pub isolation: bool,
}

impl Query {
    pub fn validate(&self) -> Result<()> {
        if !self.isolation {
            return Err(Error::Invalid("empty runner preflight".into()));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Finding {
    Available,
    Unavailable,
    Unknown,
}

impl Finding {
    fn text(self) -> &'static str {
        match self {
            Self::Available => "available",
            Self::Unavailable => "unavailable",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Report {
    pub isolation: Finding,
    pub nested_user_namespace: Option<Finding>,
}

impl Report {
    pub fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!("Standard isolation · {}", self.isolation.text())];
        if let Some(state) = self.nested_user_namespace {
            lines.push(format!(
                "Nested user namespace · {} (optional)",
                state.text()
            ));
            match state {
                Finding::Unavailable => lines.push("Check whether the tests require nested isolation. Ordinary tests remain eligible.".into()),
                Finding::Unknown => lines.push("Could not verify the optional capability. Check the runner's unshare utility.".into()),
                _=>()
            }
        }
        lines
    }
}

pub(super) fn run(root: &Path, query: &Query) -> Result<Report> {
    query.validate()?;
    let data = sandbox::probe_with(root, Some(query))?;
    Ok(serde_json::from_slice(&data)?)
}

// The standard private disk and read-only checks have already succeeded in
// this process. A failure to run the optional command does not override them.
pub fn inside(input: &str) -> Result<()> {
    let q: Query = serde_json::from_str(input)?;
    q.validate()?;
    let report = Report {
        isolation: Finding::Available,
        nested_user_namespace: q.isolation.then(nested),
    };
    println!("{}", serde_json::to_string(&report)?);
    Ok(())
}

fn nested() -> Finding {
    let out = Command::new("/usr/bin/unshare")
        .args(["--user", "--", "/usr/bin/true"])
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output();
    match out {
        Ok(v) if v.status.success() => Finding::Available,
        Ok(v) if v.stderr.starts_with(b"unshare: unshare failed:") => Finding::Unavailable,
        _ => Finding::Unknown,
    }
}
