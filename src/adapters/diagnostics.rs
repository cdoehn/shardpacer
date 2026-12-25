//! Summaries cross the CLI boundary. Only reproduce known structured facts,
//! never the original command, environment or free-form tool output.
mod compiler;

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
                    | "preparation"
                    | "build"
                    | "transfer"
                    | "collection"
            )
        })
        .unwrap_or("infrastructure");
    let reason = reason.unwrap_or_default();
    for tool in [
        "pytest",
        "Android JVM",
        "Cargo",
        "CTest",
        "Flutter",
        "script",
    ] {
        if let Some(code) = reason
            .strip_prefix(&format!("{tool} execution exit status: "))
            .and_then(|s| s.parse::<u8>().ok())
        {
            return format!("{phase} · {tool} exited with status {code}");
        }
    }
    if reason.contains("No space left on device") || reason.contains("ENOSPC") {
        return format!("{phase} · no space left on device");
    }
    format!("{phase} · infrastructure error")
}

use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::Path;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct BuildHint {
    task: Option<String>,
    dependency: Option<String>,
    compiler: Option<compiler::Error>,
    throttled: bool,
}
fn identifier(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 96
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-+".contains(&b))
}
fn task(s: &str) -> bool {
    s.len() <= 160
        && s.strip_prefix(':')
            .is_some_and(|t| t.split(':').all(identifier))
}
fn coordinate(s: &str) -> bool {
    let mut parts = s.split(':');
    (0..3).all(|_| parts.next().is_some_and(identifier)) && parts.next().is_none()
}
impl BuildHint {
    fn scan(&mut self, bytes: &[u8]) {
        let mut compiler = compiler::Parser::default();
        let mut resolving = false;
        for raw in String::from_utf8_lossy(&bytes[..bytes.len().min(256 * 1024)]).lines() {
            let line = raw.trim_start_matches([' ', '>', '\t']);
            if !self.throttled && self.compiler.is_none() {
                self.compiler = compiler.line(line);
                resolving |= [
                    "Could not resolve ",
                    "Could not download ",
                    "Could not GET ",
                    "Could not HEAD ",
                    "failed to download ",
                    "failed to get ",
                    "Resolving dependencies",
                ]
                .iter()
                .any(|token| line.contains(token));
                if self.compiler.is_none()
                    && resolving
                    && [
                        "HTTP 429",
                        "HTTP/1.1 429",
                        "HTTP/2 429",
                        "status code 429",
                        "response: 429",
                        "status 429",
                    ]
                    .iter()
                    .any(|token| {
                        line.split_once(token).is_some_and(|(_, tail)| {
                            !tail.starts_with(|c: char| c.is_ascii_digit())
                        })
                    })
                {
                    self.throttled = true;
                }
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
            if self.dependency.is_none()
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
    pub(crate) fn from_logs(dir: &Path, selected: &str) -> Self {
        let mut hint = Self::default();
        for name in ["stderr", "stdout"] {
            if let Ok(file) = std::fs::File::open(dir.join(name)) {
                let mut bytes = Vec::new();
                if file.take(256 * 1024).read_to_end(&mut bytes).is_ok() {
                    hint.scan(&bytes);
                }
            }
        }
        if hint.task.is_none() && task(selected) {
            hint.task = Some(selected.into());
        }
        hint
    }
    fn render(&self, mut text: String) -> String {
        if let Some(report) = self.compiler.as_ref().and_then(compiler::Error::display) {
            text = format!("Compiler error · {report} · {text}");
        } else if self.throttled {
            text = format!(
                "HTTP 429 while resolving dependencies · use a prepared local cache · {text}"
            );
        }
        // Revalidate metadata from the runner when projecting a stored result.
        if let Some(t) = self.task.as_deref().filter(|t| task(t)) {
            text.push_str(&format!(" · task {t}"));
        }
        if let Some(d) = self.dependency.as_deref().filter(|d| coordinate(d)) {
            text.push_str(&format!(" · dependency {d}"));
        }
        text
    }
}

pub(crate) fn discovery(output: &std::process::Output, prefix: String) -> String {
    let mut hint = BuildHint::default();
    hint.scan(&output.stderr);
    hint.scan(&output.stdout);
    if hint.compiler.is_some() || hint.throttled {
        return hint.render(prefix);
    }
    format!(
        "{prefix}: {}\n{}",
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout)
    )
}

#[test]
fn build_diagnoses_only_copy_known_task_and_coordinate_syntax() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("stdout"),b"> Execution failed for task ':app:compileDebugKotlin'.\n> Could not resolve org.sample:lib:1.0.\n> GET https://user:pw@example/?token=k").unwrap();
    let hint = BuildHint::from_logs(root.path(), ":app:testDebugUnitTest");
    assert_eq!(
        hint.render("build".into()),
        "build · task :app:compileDebugKotlin · dependency org.sample:lib:1.0"
    );
    assert_eq!(
        summary(Some("secret"), Some("password=abc"), None),
        "infrastructure · infrastructure error"
    );
}
