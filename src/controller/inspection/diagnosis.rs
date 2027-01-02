//! A requested point-in-time view. Never read artifact contents or update a batch.
mod jvm;
use crate::adapter::Kind;
use crate::adapter::diagnostics::{self, cause};
use crate::domain::BatchId;
use crate::store::Store;
use crate::store::history::PROCESS_TRACE;
use crate::{Error, Result};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Serialize, Deserialize)]
pub struct Report {
    pub batch_id: BatchId,
    pub exit_code: Option<i32>,
    pub selected_tests: usize,
    pub confirmed_tests: usize,
    pub cleaned_attempts: usize,
    pub groups: Vec<Group>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Group {
    pub outcome: String,
    pub phase: String,
    pub evidence: String,
    pub diagnosis: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub example: Option<String>,
    pub tests: usize,
    pub runners: Vec<Runner>,
    pub attempts: Vec<Member>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Runner {
    pub host_id: Option<String>,
    pub tests: usize,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Member {
    pub test_id: String,
    pub attempt_id: String,
    pub host_id: Option<String>,
}

impl Report {
    pub fn heading(&self) -> String {
        let state = match self.exit_code {
            Some(code) => format!("finished (exit {code})"),
            None => "in progress · partial results".into(),
        };
        format!(
            "Batch {} · {state} · {}/{} confirmed · {} cleaned attempts",
            self.batch_id.as_str(),
            self.confirmed_tests,
            self.selected_tests,
            self.cleaned_attempts
        )
    }

    pub fn summary(&self) -> Vec<String> {
        let mut lines = vec![self.heading()];
        if self.groups.is_empty() {
            lines.push("No confirmed failures available.".into());
        } else {
            lines.push(
                "Runner counts show affected tests. They do not prove a runner fault.".into(),
            );
        }
        for (i, group) in self.groups.iter().enumerate() {
            let runners = group
                .runners
                .iter()
                .map(|r| {
                    format!(
                        "{} ({})",
                        r.host_id.as_deref().unwrap_or("unknown"),
                        r.tests
                    )
                })
                .collect::<Vec<_>>()
                .join(", ");
            lines.push(format!(
                "{}. {} · {} · {} test{} · {} attempt{} · {}",
                i + 1,
                group.outcome,
                group.phase,
                group.tests,
                if group.tests == 1 { "" } else { "s" },
                group.attempts.len(),
                if group.attempts.len() == 1 { "" } else { "s" },
                group.evidence
            ));
            if let Some(name) = &group.example {
                lines.push(format!("Example · {name}"));
            }
            lines.push(group.diagnosis.clone());
            lines.push(format!("Runners · {runners}"));
        }
        lines
    }
}

// Keep the original text solely in the transient grouping key. It must not
// enter either rendering or the serialized response.
#[derive(Ord, PartialOrd, PartialEq, Eq)]
struct Key {
    outcome: String,
    phase: String,
    diagnosis: String,
    evidence: &'static str,
    matching_reason: Option<String>,
    original_phase: Option<String>,
    hidden_task: Option<String>,
    separate_attempt: Option<String>,
    check_isolation: bool,
}

#[derive(Default)]
struct Members {
    attempts: Vec<Member>,
    example: Option<String>,
    reported: Option<&'static str>,
    empty_logs: bool,
}

// Keep the test name, never a path, argument list or parametrized value.
fn example(selector: &str) -> Option<String> {
    let name = selector.split(['[', '(']).next()?.rsplit('/').next()?;
    (name.len() <= 160
        && !diagnostics::sensitive(name)
        && name
            .split("::")
            .all(|part| diagnostics::identifier(part) && !part.contains("..")))
    .then(|| name.to_owned())
}

fn command_arg(value: &str) -> bool {
    diagnostics::identifier(value) && !value.starts_with('-') && !diagnostics::sensitive(value)
}

impl Key {
    fn group(self, members: Members) -> Group {
        let Members {
            attempts,
            example,
            reported,
            empty_logs,
        } = members;
        let mut by_host = BTreeMap::<_, BTreeSet<_>>::new();
        let mut tests = BTreeSet::new();
        for m in &attempts {
            by_host
                .entry(m.host_id.clone())
                .or_default()
                .insert(&m.test_id);
            tests.insert(&m.test_id);
        }
        let runners = by_host
            .into_iter()
            .map(|(host_id, ids)| Runner {
                host_id,
                tests: ids.len(),
            })
            .collect();
        let mut diagnosis = self.diagnosis;
        if let Some(label) = reported {
            diagnosis.push_str(" · reported ");
            diagnosis.push_str(label);
        }
        if self.check_isolation {
            let host = attempts
                .iter()
                .filter_map(|m| m.host_id.as_deref())
                .find(|h| command_arg(h))
                .unwrap_or("HOST");
            diagnosis.push_str(&format!(
                " Check nested isolation with shardpacer runner check {host} --isolation"
            ));
        }
        if empty_logs {
            let attempt = attempts
                .first()
                .map(|m| m.attempt_id.as_str())
                .filter(|id| command_arg(id))
                .unwrap_or("ATTEMPT");
            diagnosis.push_str(&format!(" · First attempt has no log output. Inspect shardpacer --json attempt show {attempt}"));
        } else if matches!(self.evidence, "message only" | "insufficient detail") {
            diagnosis.push_str(" · inspect the attempt logs for the failing operation.");
        }
        Group {
            outcome: self.outcome,
            phase: self.phase,
            diagnosis,
            example,
            evidence: self.evidence.to_owned(),
            tests: tests.len(),
            runners,
            attempts,
        }
    }
}

fn phase(value: Option<&str>) -> &'static str {
    match value {
        Some("failed") => "call",
        Some("setup_error") => "setup",
        Some("teardown_error") => "teardown",
        Some("xpass_strict") => "strict xpass",
        Some("prepare" | "prepare_snapshot" | "preparation") => "preparation",
        Some("execution" | "runner_execution") => "execution",
        Some("runner_start") => "runner start",
        Some("runner_recovery") => "runner recovery",
        Some("build") => "build",
        Some("collection") => "collection",
        Some("transfer") => "transfer",
        _ => "unknown",
    }
}

impl Store {
    pub fn diagnose(&self, batch: &BatchId) -> Result<Report> {
        let mut db = self.read()?;
        let tx = db.transaction()?;
        let id = batch.as_str();
        let (exit_code,selected_tests,confirmed_tests,cleaned_attempts)=tx.query_row(
            "SELECT t.exit_code,
                (SELECT count(*) FROM batch_members WHERE batch_id=?1),
                (SELECT count(*) FROM winners WHERE batch_id=?1),
                (SELECT count(*) FROM attempts a JOIN cleaned_attempts z ON z.attempt=a.attempt_id WHERE a.batch_id=?1)
             FROM batches b LEFT JOIN batch_terminal t USING(batch_id) WHERE b.batch_id=?1",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        ).optional()?.ok_or_else(|| Error::Missing("batch".into()))?;
        let mut statement = tx.prepare(&format!(
            "SELECT a.test_id,a.attempt_id,json_extract(a.start,'$.host_id'),
             json_extract(r.delivery,'$.outcome'),json_extract(r.delivery,'$.reason'),
             json_extract(r.delivery,'$.phase'),json_extract(r.delivery,'$.adapter_report.outcome'),
             json_extract(r.delivery,'$.adapter_report.build.task'),
             json_extract(r.delivery,'$.adapter_report.build_failure'),
             json_extract(a.start,'$.identity.adapter'),{PROCESS_TRACE},
             json_extract(a.start,'$.selector'),
             NOT EXISTS(SELECT 1 FROM artifact_refs ar WHERE ar.attempt_id=a.attempt_id
               AND ar.name IN ('stdout','stderr') AND ar.length>0)
             FROM attempts a JOIN results r USING(attempt_id)
             LEFT JOIN winners w USING(attempt_id,batch_id,test_id)
             WHERE a.batch_id=?1 AND r.durable IS NOT NULL
             AND NOT EXISTS(SELECT 1 FROM cleaned_attempts z WHERE z.attempt=a.attempt_id)
             AND (json_extract(r.delivery,'$.outcome')='infrastructure_error'
               OR (w.attempt_id IS NOT NULL AND (json_extract(r.delivery,'$.outcome')='failed'
                  OR json_type(r.delivery,'$.adapter_report.invocation_failed')='true')))
             ORDER BY a.test_id,a.attempt_id"
        ))?;
        let mut groups = BTreeMap::<Key, Members>::new();
        let mut rows = statement.query([id])?;
        while let Some(row) = rows.next()? {
            let member = Member {
                test_id: row.get(0)?,
                attempt_id: row.get(1)?,
                host_id: row.get::<_, Option<String>>(2)?.filter(|s| !s.is_empty()),
            };
            let outcome: String = row.get(3)?;
            let reason: Option<String> = row.get(4)?;
            let raw_phase: Option<String> = row.get(5)?;
            let native: Option<String> = row.get(6)?;
            let task: Option<String> = row.get(7)?;
            let hint: Option<String> = row.get(8)?;
            let adapter: Option<String> = row.get(9)?;
            let text = reason.as_deref().unwrap_or_default();
            let (outcome, stage, diagnosis, observed) = match outcome.as_str() {
                "infrastructure_error" => (
                    "infrastructure_error",
                    phase(raw_phase.as_deref()),
                    diagnostics::summary(raw_phase.as_deref(), reason.as_deref(), hint.as_deref()),
                    cause::infrastructure(raw_phase.as_deref(), text),
                ),
                "failed" => {
                    let pytest = adapter.as_deref() == Some(crate::adapter::Kind::Pytest.id());
                    let native = native.as_deref().filter(|_| pytest);
                    let stage = if pytest { phase(native) } else { "execution" };
                    let trace: Option<String> = row.get(10)?;
                    let cause = cause::pytest(text, trace.as_deref().filter(|_| pytest));
                    (
                        "failed",
                        stage,
                        diagnostics::failed_test(
                            native,
                            task.as_deref(),
                            hint.as_deref(),
                            cause.as_ref(),
                        ),
                        cause,
                    )
                }
                _ => (
                    "invocation_failed",
                    "invocation",
                    "Invocation failed".into(),
                    None,
                ),
            };
            let complete = cause::complete(text) && stage != "unknown";
            let evidence = match observed {
                Some(cause::Cause::Sandbox) => "possible cause",
                Some(_) => "reported condition",
                None if complete => "message only",
                None => "insufficient detail",
            };
            let jvm = outcome == "failed"
                && adapter
                    .as_deref()
                    .and_then(Kind::from_id)
                    .is_some_and(Kind::is_gradle);
            let reported = if jvm { jvm::reported(text) } else { None };
            let key = Key {
                hidden_task: task
                    .as_ref()
                    .filter(|name| jvm && !diagnostics::task(name))
                    .cloned(),
                check_isolation: matches!(
                    observed,
                    Some(cause::Cause::Sandbox | cause::Cause::Namespace)
                ),
                outcome: outcome.to_owned(),
                phase: stage.to_owned(),
                diagnosis,
                evidence,
                matching_reason: reason.filter(|_| complete),
                original_phase: raw_phase,
                separate_attempt: (!complete).then(|| member.attempt_id.clone()),
            };
            let members = groups.entry(key).or_default();
            if members.attempts.is_empty() {
                members.empty_logs = row.get(12)?;
                members.reported = reported;
            }
            if members.example.is_none() && (jvm || members.attempts.is_empty()) {
                let selector: Option<String> = row.get(11)?;
                members.example = selector.as_deref().and_then(|s| {
                    if jvm {
                        jvm::example(task.as_deref(), s)
                    } else {
                        example(s)
                    }
                });
            }
            members.attempts.push(member);
        }
        Ok(Report {
            batch_id: batch.clone(),
            exit_code,
            selected_tests,
            confirmed_tests,
            cleaned_attempts,
            groups: groups.into_iter().map(|(key, m)| key.group(m)).collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn examples_retain_test_names_without_paths_values_or_terminal_controls() {
        assert_eq!(
            example("path/to/test_api.py::Foo::test_get[secret/1]").as_deref(),
            Some("test_api.py::Foo::test_get")
        );
        assert_eq!(example("foo::case(password)").as_deref(), Some("foo::case"));
        for bad in [
            "\x1b[31mcase",
            "foo::test_token",
            "foo::test\u{202e}abc",
            "a\nb",
            "",
            &"long".repeat(90),
        ] {
            assert!(example(bad).is_none());
        }
    }
}
