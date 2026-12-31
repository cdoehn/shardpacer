//! Optional capability probes have no snapshot, attempt, slot or scheduler side effects.
use super::sandbox;
use crate::{Error, Result};
use rustix::fs::{Access, access};
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Query {
    pub isolation: bool,
    pub programs: Vec<String>,
    pub libraries: Vec<String>,
    pub python: Option<PathBuf>,
}

impl Query {
    pub fn validate(&self) -> Result<()> {
        if self.programs.len() + self.libraries.len() > 64 {
            return Err(Error::Invalid(
                "at most 64 programs and libraries per preflight".into(),
            ));
        }
        for name in self.programs.iter().chain(&self.libraries) {
            if name.len() > 255
                || !name
                    .as_bytes()
                    .first()
                    .is_some_and(u8::is_ascii_alphanumeric)
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._+-".contains(&b))
            {
                return Err(Error::Invalid(
                    "expected a program name or library soname without a path".into(),
                ));
            }
        }
        if let Some(path) = &self.python {
            let valid = path.to_str().is_some_and(|s| {
                !s.is_empty()
                    && s.len() <= 1024
                    && !s.chars().any(char::is_control)
                    && !s.contains(':')
                    && !s.starts_with('-')
                    && (path.is_absolute() || !s.contains('/'))
            });
            if !valid
                || path.file_name().is_none()
                || path
                    .components()
                    .any(|c| !matches!(c, Component::RootDir | Component::Normal(_)))
            {
                return Err(Error::Invalid(
                    "expected a registered Python environment or an absolute path".into(),
                ));
            }
        }
        if self == &Self::default() {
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
pub struct Item {
    pub name: String,
    pub status: Finding,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Report {
    pub programs: Vec<Item>,
    pub libraries: Vec<Item>,
    pub python: Option<Finding>,
    pub isolation: Finding,
    pub nested_user_namespace: Option<Finding>,
}

impl Report {
    pub fn ready(&self) -> bool {
        self.isolation == Finding::Available
            && self
                .programs
                .iter()
                .chain(&self.libraries)
                .all(|item| item.status == Finding::Available)
            && self.python.is_none_or(|s| s == Finding::Available)
    }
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
        for (kind, items) in [("Program", &self.programs), ("Library", &self.libraries)] {
            for item in items {
                lines.push(format!("{kind} {} · {}", item.name, item.status.text()));
            }
        }
        if let Some(status) = self.python {
            lines.push(format!("Python launcher · {}", status.text()));
        }
        if !self.ready() {
            lines.push("Check the runner's PATH, shared library cache and selected Python environment before submission.".into());
        }
        lines
    }
}

pub(super) fn run(root: &Path, query: &Query) -> Result<Report> {
    query.validate()?;
    let data = sandbox::probe_with(root, Some(query))?;
    Ok(serde_json::from_slice(&data)?)
}

// Only the internal probe sees the resolved interpreter path.
#[derive(Serialize, Deserialize)]
pub(super) struct Inspection {
    query: Query,
    python: Option<PathBuf>,
}

pub(super) fn configure(cmd: &mut Command, root: &Path, query: &Query) -> Result<String> {
    let python = query
        .python
        .as_ref()
        .and_then(|env| super::session::resolve_python(root, env).ok());
    if let Some(path) = &python {
        sandbox::bind_interpreter(cmd, path)?;
    }
    Ok(serde_json::to_string(&Inspection {
        query: query.clone(),
        python,
    })?)
}

fn visible(path: &Path, flags: Access) -> bool {
    path.is_file() && access(path, flags).is_ok()
}
fn finding(found: bool) -> Finding {
    if found {
        Finding::Available
    } else {
        Finding::Unavailable
    }
}
fn programs(names: &[String]) -> Vec<Item> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    names
        .iter()
        .map(|name| Item {
            name: name.clone(),
            status: finding(
                std::env::split_paths(&path)
                    .any(|dir| dir.is_absolute() && visible(&dir.join(name), Access::EXEC_OK)),
            ),
        })
        .collect()
}

// Read the loader cache once. Never call ldd, open a library or execute a
// requested binary. A missing cache is different from a missing entry.
fn libraries(names: &[String]) -> Vec<Item> {
    if names.is_empty() {
        return vec![];
    }
    let cache = Command::new("/usr/sbin/ldconfig")
        .arg("-p")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output()
        .ok()
        .filter(|r| r.status.success())
        .map(|r| String::from_utf8_lossy(&r.stdout).into_owned());
    names
        .iter()
        .map(|name| Item {
            name: name.clone(),
            status: cache.as_deref().map_or(Finding::Unknown, |entries| {
                finding(entries.lines().any(|line| {
                    let Some((key, file)) = line.split_once(" => ") else {
                        return false;
                    };
                    key.split_whitespace().next() == Some(name)
                        && Path::new(file).is_absolute()
                        && visible(Path::new(file), Access::READ_OK)
                }))
            }),
        })
        .collect()
}

// The standard private disk and read-only checks have already succeeded in
// this process. A failure to run the optional command does not override them.
pub fn inside(input: &str) -> Result<()> {
    let Inspection { query: q, python } = serde_json::from_str(input)?;
    q.validate()?;
    let report = Report {
        programs: programs(&q.programs),
        libraries: libraries(&q.libraries),
        python: q.python.as_ref().map(|_| {
            finding(
                python
                    .as_deref()
                    .is_some_and(|p| visible(p, Access::EXEC_OK)),
            )
        }),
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
