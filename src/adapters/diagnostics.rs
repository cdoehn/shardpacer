//! Summaries cross the CLI boundary. Only reproduce known structured facts,
//! never the original command, environment or free-form tool output.
pub(crate) mod cause;
mod compiler;
pub(crate) mod download;
mod git;
pub(crate) mod junit;
mod tools;
use super::android::components;

use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
const MAX_LINE: usize = 16 * 1024;

pub(crate) fn sensitive(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    let sensitive = [
        "token",
        "password",
        "secret",
        "authorization",
        "api_key",
        "api-key",
        "apikey",
        "passphrase",
        "passwd",
        "access_key",
        "cookie",
        "signature=",
        "basic ",
        "credential",
        "bearer ",
        "private key",
        "://",
        "?",
        "@",
    ];
    value.chars().any(|c| c.is_control() && c != '\t')
        || sensitive.iter().any(|needle| lower.contains(needle))
}

pub(crate) fn failed_test(
    outcome: Option<&str>,
    task_name: Option<&str>,
    hint: Option<&str>,
    observed: Option<&cause::Cause<'_>>,
) -> String {
    let label = match outcome {
        Some("setup_error") => "pytest setup failed",
        Some("teardown_error") => "pytest teardown failed",
        Some("xpass_strict") => "pytest unexpected pass (strict)",
        Some("failed") => "pytest test failed",
        _ => "Test failed",
    };
    if let Some(name) = task_name.filter(|v| task(v)) {
        return format!("{label} · task {name}");
    }
    if let Some(tool) = hint
        .and_then(|s| serde_json::from_str::<BuildHint>(s).ok())
        .and_then(|h| h.missing_formatter)
    {
        return format!("{label} · {}", tool.advice());
    }
    if let Some(cause) = observed {
        return format!("{label} · {}", cause.advice());
    }
    label.into()
}

pub(crate) fn summary(phase: Option<&str>, reason: Option<&str>, hint: Option<&str>) -> String {
    let text = basic(phase, reason);
    match hint.and_then(|s| serde_json::from_str::<BuildHint>(s).ok()) {
        Some(hint) => hint.render(text),
        None => text,
    }
}
fn basic(phase: Option<&str>, reason: Option<&str>) -> String {
    let phase = phase
        .filter(|p| {
            matches!(
                *p,
                "execution"
                    | "runner_execution"
                    | "runner_recovery"
                    | "prepare"
                    | "prepare_snapshot"
                    | "preparation"
                    | "build"
                    | "transfer"
                    | "collection"
            )
        })
        .unwrap_or("infrastructure");
    let reason = reason.unwrap_or_default();
    match reason {
        "Go: package build failed" => {
            return "build · Go package compilation or setup failed".into();
        }
        "Go: missing package start"
        | "Go: incomplete package event stream"
        | "Go: invalid test event JSON"
        | "Go: unexpected event after package result"
        | "Go: unexpected package in test events"
        | "Go: inconsistent package result"
        | "Go: unexpected test event" => {
            return "execution · incomplete or inconsistent Go test events".into();
        }
        _ => (),
    }
    for tool in [
        "pytest",
        "Android JVM",
        "Gradle JVM",
        "Cargo",
        "CTest",
        "Flutter",
        "Go",
        "Node",
        "script",
    ] {
        if let Some(code) = reason
            .strip_prefix(&format!("{tool} execution exit status: "))
            .and_then(|s| s.parse::<u8>().ok())
        {
            return format!("{phase} · {tool} exited with status {code}");
        }
    }
    if let Some(cause) = cause::infrastructure(Some(phase), reason) {
        return format!("{phase} · {}", cause.advice());
    }
    format!("{phase} · infrastructure error")
}

// This context is local to the reader. A stored result can never select an adapter.
#[derive(Default)]
enum Toolchain {
    #[default]
    Generic,
    Cargo,
    Android(components::Versions),
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct BuildHint {
    task: Option<String>,
    dependency: Option<String>,
    compiler: Option<compiler::Error>,
    #[serde(skip_serializing_if = "Option::is_none")]
    promotion: Option<compiler::Promotion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    missing_git: Option<git::Missing>,
    #[serde(skip)]
    revision: Option<Box<str>>,
    throttled: bool,
    missing_xml: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    junit: Option<Box<junit::Difference>>,
    #[serde(skip)]
    toolchain: Toolchain,
    #[serde(skip_serializing_if = "Option::is_none")]
    missing_formatter: Option<tools::Formatter>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sdk_issue: Option<components::Issue>,
}
pub(crate) fn identifier(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 96
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-+".contains(&b))
}
pub(crate) fn task(s: &str) -> bool {
    s.len() <= 160
        && !sensitive(s)
        && !s.contains("..")
        && s.strip_prefix(':')
            .is_some_and(|t| t.split(':').all(identifier))
}
fn coordinate(s: &str) -> bool {
    let mut parts = s.split(':');
    (0..3).all(|_| parts.next().is_some_and(identifier)) && parts.next().is_none()
}
fn plain(raw: &str) -> std::borrow::Cow<'_, str> {
    if !raw.contains('\x1b') {
        return raw.into();
    }
    let mut text = String::new();
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' && chars.next_if_eq(&'[').is_some() {
            chars.find(|v| ('@'..='~').contains(v));
        } else {
            text.push(c);
        }
    }
    text.into()
}

fn resolution(line: &str) -> bool {
    [
        "Could not resolve ",
        "Could not download ",
        "Could not GET ",
        "Could not HEAD ",
        "failed to download ",
        "failed to get ",
        "Resolving dependencies",
    ]
    .iter()
    .any(|token| line.contains(token))
}
fn throttled(line: &str) -> bool {
    let code = |s: &str| {
        s.strip_prefix("429")
            .is_some_and(|tail| tail.is_empty() || tail.starts_with([' ', ':', ',', ')']))
    };
    [
        "HTTP ",
        "HTTP/1.1 ",
        "HTTP/2 ",
        "status code ",
        "Received status code ",
    ]
    .iter()
    .any(|token| line.strip_prefix(token).is_some_and(code))
        || line
            .split_once("Received status code ")
            .is_some_and(|(_, s)| code(s))
        || (line.contains("HTTP response") && line.split_once("got ").is_some_and(|(_, s)| code(s)))
}

impl BuildHint {
    pub(crate) fn with_revision(mut self, revision: Option<&str>) -> Self {
        self.revision = revision.map(Into::into);
        self
    }
    pub(crate) fn android(profile: components::Versions) -> Self {
        Self {
            toolchain: Toolchain::Android(profile),
            ..Self::default()
        }
    }

    pub(crate) fn cargo() -> Self {
        Self {
            toolchain: Toolchain::Cargo,
            ..Default::default()
        }
    }
    // Both captured discovery output and sealed attempt logs pass through
    // this reader. Truncate an oversized line, never skip the next diagnostic.
    fn scan(&mut self, mut input: impl BufRead) {
        let mut compiler = compiler::Parser::default();
        let mut warnings = compiler::Warnings::default();
        let mut context = 0_u8;
        let mut bytes = Vec::new();
        loop {
            bytes.clear();
            match input
                .by_ref()
                .take(MAX_LINE as u64)
                .read_until(b'\n', &mut bytes)
            {
                Ok(0) | Err(_) => break,
                Ok(MAX_LINE) if bytes.last() != Some(&b'\n') => {
                    if input.skip_until(b'\n').is_err() {
                        break;
                    }
                }
                Ok(_) => {}
            }
            let raw = String::from_utf8_lossy(&bytes);
            let plain = plain(raw.trim_end_matches(['\r', '\n']));
            let line = plain.trim_start_matches([' ', '>', '\t']);
            if self.missing_git.is_none() {
                self.missing_git = git::Missing::detect(line, self.revision.as_deref());
            }
            if self.promotion.is_none()
                && let Some((promotion, owner)) = warnings.line(line)
            {
                self.promotion = Some(promotion);
                if owner.is_some() {
                    self.task = owner;
                }
            }
            match &self.toolchain {
                Toolchain::Android(profile) if self.sdk_issue.is_none() => {
                    self.sdk_issue = profile.detect(line);
                }
                Toolchain::Cargo if self.missing_formatter.is_none() => {
                    self.missing_formatter = tools::Formatter::missing(line);
                }
                _ => {}
            }
            if !self.throttled && self.compiler.is_none() {
                self.compiler = compiler.line(line);
                if resolution(line) {
                    context = 6;
                }
                if self.compiler.is_none() && context > 0 && throttled(line) {
                    self.throttled = true;
                }
                context = context.saturating_sub(1);
            }
            if self.task.is_none()
                && let Some(name) = line
                    .strip_prefix("Execution failed for task '")
                    .and_then(|s| s.split_once('\''))
                    .map(|(s, _)| s)
                && task(name)
            {
                self.task = Some(name.into());
            }
            if !self.throttled
                && self.compiler.is_none()
                && let Some(value) = line
                    .strip_prefix("Could not resolve ")
                    .or_else(|| line.strip_prefix("Could not find "))
            {
                let component = value.trim_end_matches('.');
                if coordinate(component) {
                    self.dependency = Some(component.into());
                }
            }
        }
    }
    pub(crate) fn read_logs(self, dir: &Path, selected: &str) -> Self {
        let mut hint = self;
        for name in ["stderr", "stdout"] {
            if let Ok(file) = std::fs::File::open(dir.join(name))
                .or_else(|_| std::fs::File::open(dir.join(format!("session-{name}"))))
            {
                hint.scan(BufReader::new(file));
            }
        }
        if hint.task.is_none() && hint.promotion.is_none() && task(selected) {
            hint.task = Some(selected.into());
        }
        hint
    }
    pub(crate) fn formatter_failure(self) -> Option<serde_json::Value> {
        self.missing_formatter
            .map(|fmt| serde_json::json!({"missing_formatter":fmt}))
    }

    fn has_cause(&self) -> bool {
        self.sdk_issue.is_some()
            || self.missing_formatter.is_some()
            || self.missing_xml
            || self.junit.is_some()
            || self.compiler.is_some()
            || self.promotion.is_some()
            || self.missing_git.is_some()
            || self.throttled
    }

    pub(crate) fn report(self) -> Option<serde_json::Value> {
        (self.has_cause() || self.task.is_some() || self.dependency.is_some())
            .then(|| serde_json::json!({"build_failure":self}))
    }
    pub(crate) fn junit(name: &str, difference: junit::Difference, missing_xml: bool) -> Self {
        Self {
            task: task(name).then(|| name.to_owned()),
            junit: Some(Box::new(difference.bounded())),
            missing_xml,
            ..Default::default()
        }
    }
    pub(crate) fn missing_xml(name: &str) -> Self {
        Self {
            task: task(name).then(|| name.into()),
            missing_xml: true,
            ..Default::default()
        }
    }
    pub(crate) fn render(&self, mut text: String) -> String {
        if self.missing_xml {
            text = "Gradle succeeded · missing JUnit XML report".into();
        } else if let Some(report) = self
            .compiler
            .as_ref()
            .filter(|e| !self.promotion.as_ref().is_some_and(|p| p.includes(e)))
            .and_then(compiler::Error::display)
        {
            text = format!("Compiler error · {report} · {text}");
        } else if self.throttled {
            text = format!(
                "HTTP 429 while resolving dependencies · use a prepared local cache · {text}"
            );
        }
        if let Some(report) = &self.junit {
            text = report.render(if self.missing_xml {
                text
            } else {
                String::new()
            });
        }
        if let Some(advice) = self.sdk_issue.as_ref().and_then(components::Issue::advice) {
            text = format!("{advice} · {text}");
        }
        if let Some(formatter) = self.missing_formatter {
            text = format!("{} · {text}", formatter.advice());
        }
        if let Some(git) = &self.missing_git {
            text = format!("{} · {text}", git.advice());
        }
        // Revalidate metadata from the runner when projecting a stored result.
        let owner = self.task.as_deref().filter(|t| task(t));
        if let Some(promotion) = &self.promotion {
            let mut first = promotion.display();
            if let Some(t) = owner {
                first.push_str(&format!(" · task {t}"));
            }
            text = format!("{first} · {text}");
        } else if let Some(t) = owner {
            text.push_str(&format!(" · task {t}"));
        }
        if let Some(d) = self.dependency.as_deref().filter(|d| coordinate(d)) {
            text.push_str(&format!(" · dependency {d}"));
        }
        text
    }
}

impl BuildHint {
    pub(crate) fn discovery(self, output: &std::process::Output, prefix: String) -> String {
        let mut hint = self;
        hint.scan(output.stderr.as_slice());
        hint.scan(output.stdout.as_slice());
        if hint.has_cause() {
            return hint.render(prefix);
        }
        // Keep adapter-specific context for unknown errors. Never copy a complete
        // unbounded stream or a line with credentials into a collection reply.
        let mut text = prefix;
        for stream in [&output.stderr, &output.stdout] {
            let mut left = 4096_usize;
            for raw in String::from_utf8_lossy(&stream[..stream.len().min(MAX_LINE)]).lines() {
                if left == 0 {
                    break;
                }
                let plain = plain(raw);
                let line = if sensitive(&plain) {
                    "[details withheld]"
                } else {
                    plain.as_ref()
                };
                text.push('\n');
                text.extend(line.chars().take(left));
                left = left.saturating_sub(line.len() + 1);
            }
        }
        text
    }
}

pub(crate) fn failed_build(
    dir: &Path,
    aborted: bool,
    revision: Option<&str>,
) -> Option<serde_json::Value> {
    if aborted {
        return None;
    }
    BuildHint::default()
        .with_revision(revision)
        .read_logs(dir, "")
        .report()
}

#[cfg(test)]
mod tests;
