//! Summaries cross the CLI boundary. Only reproduce known structured facts,
//! never the original command, environment or free-form tool output.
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
        for raw in String::from_utf8_lossy(bytes).lines() {
            let line = raw.trim_start_matches([' ', '>', '\t']);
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
    pub(crate) fn gradle(dir: &Path, selected: &str) -> Self {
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

#[test]
fn build_diagnoses_only_copy_known_task_and_coordinate_syntax() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("stdout"),b"> Execution failed for task ':app:compileDebugKotlin'.\n> Could not resolve org.sample:lib:1.0.\n> GET https://user:pw@example/?token=k").unwrap();
    let hint = BuildHint::gradle(root.path(), ":app:testDebugUnitTest");
    assert_eq!(
        hint.render("build".into()),
        "build · task :app:compileDebugKotlin · dependency org.sample:lib:1.0"
    );
    assert_eq!(
        summary(Some("secret"), Some("password=abc"), None),
        "infrastructure · infrastructure error"
    );
}
