//! Evidence from the Gradle wrapper and from persisted Android test failures.
use super::{coordinate, sensitive};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::Path;

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Maven {
    pub(crate) coordinate: String,
    pub(crate) status: Option<u16>,
}

impl Maven {
    pub(crate) fn failure(reason: &str) -> Option<Self> {
        // A truncated JUnit message cannot establish an exact version.
        if reason.chars().count() >= 2048 {
            return None;
        }
        let line = reason.lines().next()?.trim();
        let cause = line
            .strip_prefix("java.lang.AssertionError: ")
            .unwrap_or(line);
        let id = cause
            .strip_prefix("Failed to fetch maven artifact ")?
            .split_whitespace()
            .next()?
            .trim_end_matches('.');
        if !coordinate(id) || sensitive(id) {
            return None;
        }
        let status = reason.lines().find_map(|line| {
            let code = line
                .trim()
                .strip_prefix("HTTP ")
                .or_else(|| {
                    line.split_once("Server returned HTTP response code: ")
                        .map(|v| v.1)
                })?
                .split_whitespace()
                .next()?
                .parse::<u16>()
                .ok()?;
            (400..600).contains(&code).then_some(code)
        });
        Some(Self {
            coordinate: id.to_owned(),
            status,
        })
    }
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Distribution {
    filename: String,
    prepared: bool,
}

impl Distribution {
    fn valid(name: &str) -> bool {
        let Some(version) = name.strip_prefix("gradle-").and_then(|v| {
            v.strip_suffix("-bin.zip")
                .or_else(|| v.strip_suffix("-all.zip"))
        }) else {
            return false;
        };
        let version = version.split_once("-rc-").map_or(version, |(v, rc)| {
            if !rc.is_empty() && rc.bytes().all(|b| b.is_ascii_digit()) {
                v
            } else {
                ""
            }
        });
        name.len() <= 96
            && version.contains('.')
            && version
                .split('.')
                .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    }

    pub(crate) fn detect(log: &[u8], prepared: bool) -> Option<Self> {
        String::from_utf8_lossy(log).lines().find_map(|line| {
            let url = line.trim().strip_prefix("Downloading ")?;
            let path = url
                .strip_prefix("https://")
                .or_else(|| url.strip_prefix("http://"))?;
            let path = path.split(['?', '#']).next()?;
            let (base, file) = path.rsplit_once('/')?;
            if base.is_empty() || base.chars().any(char::is_whitespace) || !Self::valid(file) {
                return None;
            }
            Some(Self {
                filename: file.to_owned(),
                prepared,
            })
        })
    }

    /// The wrapper starts before the build. Inspect its bounded preamble once per invocation.
    pub(crate) fn from_logs(dir: &Path, prepared: bool) -> Option<Self> {
        ["stdout", "stderr"].into_iter().find_map(|name| {
            let mut data = Vec::new();
            std::fs::File::open(dir.join(name))
                .or_else(|_| std::fs::File::open(dir.join(format!("session-{name}"))))
                .ok()?
                .take(65536)
                .read_to_end(&mut data)
                .ok()?;
            Self::detect(&data, prepared)
        })
    }
    pub(crate) fn advice(&self) -> Option<String> {
        if !Self::valid(&self.filename) {
            return None;
        }
        let hint = if self.prepared {
            "Check gradle_user_home on each runner for the matching distribution and dependencies."
        } else {
            "Each invocation starts with a fresh Gradle home. Prepare a dedicated gradle_user_home with the matching distribution and dependencies on each runner."
        };
        Some(format!(
            "Gradle wrapper download observed for {}. {hint}",
            self.filename
        ))
    }
}
