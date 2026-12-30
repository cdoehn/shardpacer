//! Structured evidence from one Gradle task. Never copy a stack trace,
//! response body, repository address or the original failure text here.
use super::{coordinate, sensitive};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const SAMPLE: usize = 3;

fn examples<'a>(names: impl Iterator<Item = &'a str>) -> Vec<String> {
    names
        .filter(|s| {
            !sensitive(s) && !s.contains(['/', '\\', ':', '=']) && !s.chars().any(char::is_control)
        })
        .take(SAMPLE)
        .map(|name| name.chars().take(96).collect())
        .collect()
}

#[derive(Default, Debug, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Difference {
    pub(crate) expected: usize,
    reported: usize,
    missing: Vec<String>,
    extra: Vec<String>,
    duplicates: Vec<String>,
    failed_classes: usize,
    maven_fetch: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    dependency: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    http_status: Option<u16>,
}

#[derive(Default)]
pub(crate) struct Setup {
    maven: bool,
    package: Option<String>,
    status: Option<u16>,
}

impl Setup {
    pub(crate) fn read(message: &str, trace: &str) -> Self {
        let lines = || message.lines().chain(trace.lines()).map(str::trim);
        let package = lines().find_map(|line| {
            let value = line
                .split_once("Failed to fetch maven artifact ")?
                .1
                .split_whitespace()
                .next()?
                .trim_end_matches('.');
            (coordinate(value) && !sensitive(value)).then(|| value.to_owned())
        });
        let maven = package.is_some()
            || (lines().any(|line| line.contains("MavenArtifactFetcher"))
                && lines().any(|line| line.contains("java.io.IOException")));
        if !maven {
            return Self::default();
        }
        let status = lines().find_map(|line| {
            [
                "Server returned HTTP response code: ",
                "Received status code ",
                "HTTP/1.1 ",
                "HTTP/2 ",
                "HTTP ",
            ]
            .into_iter()
            .find_map(|prefix| {
                let (context, code) = line.split_once(prefix)?;
                if !context.is_empty()
                    && !context.ends_with("IOException: ")
                    && !context.ends_with("HttpResponseException: ")
                {
                    return None;
                }
                let digits = code.split([' ', ':', ',', ')']).next()?;
                if digits.len() != 3 {
                    return None;
                }
                digits
                    .parse::<u16>()
                    .ok()
                    .filter(|n| (400..600).contains(n))
            })
        });
        Self {
            maven,
            package,
            status,
        }
    }
}

impl Difference {
    pub(crate) fn compare<T>(
        names: &[&str],
        cases: &BTreeMap<String, T>,
        reported: usize,
        duplicates: &BTreeSet<String>,
        setup: &BTreeMap<String, Setup>,
    ) -> Self {
        let expected = names.iter().copied().collect::<BTreeSet<_>>();
        let missing = expected.iter().copied().filter(|n| !cases.contains_key(*n));
        let classes = missing
            .clone()
            .filter_map(|s| s.rsplit_once('.').map(|(class, _)| class))
            .collect::<BTreeSet<_>>();
        let mut diff = Self {
            expected: names.len(),
            reported,
            missing: examples(missing),
            extra: examples(
                cases
                    .keys()
                    .map(String::as_str)
                    .filter(|n| !expected.contains(n)),
            ),
            duplicates: examples(duplicates.iter().map(String::as_str)),
            ..Default::default()
        };
        let mut failed = BTreeSet::new();
        let mut packages = BTreeSet::new();
        let mut statuses = BTreeSet::new();
        for (name, reason) in setup {
            let Some((class, _)) = name.rsplit_once('.') else {
                continue;
            };
            if expected.contains(name.as_str()) || !classes.contains(class) {
                continue;
            }
            failed.insert(class);
            diff.maven_fetch |= reason.maven;
            packages.extend(reason.package.as_ref());
            statuses.extend(reason.status);
        }
        diff.failed_classes = failed.len();
        if packages.len() == 1 {
            diff.dependency = packages.pop_first().cloned();
        }
        if statuses.len() == 1 {
            diff.http_status = statuses.pop_first();
        }
        diff
    }

    /// The status file lives in the test sandbox. Reapply both length and
    /// disclosure limits to it before the runner persists the failure.
    pub(crate) fn bounded(mut self) -> Self {
        for sample in [&mut self.missing, &mut self.extra, &mut self.duplicates] {
            *sample = examples(sample.iter().map(String::as_str));
        }
        self.dependency = self.dependency.filter(|d| coordinate(d) && !sensitive(d));
        self.http_status = self.http_status.filter(|c| (400..600).contains(c));
        if self.failed_classes > self.expected.min(self.reported) {
            self.failed_classes = 0;
        }
        if self.failed_classes == 0 {
            self.maven_fetch = false;
        }
        if !self.maven_fetch {
            self.dependency = None;
            self.http_status = None;
        }
        self
    }

    pub(crate) fn render(&self, mut text: String) -> String {
        if text.is_empty() {
            text = "JUnit selection mismatch".into();
        }
        text.push_str(&format!(
            " · expected {}, reported {}",
            self.expected, self.reported
        ));
        for (label, entries) in [
            ("missing", &self.missing),
            ("extra", &self.extra),
            ("duplicate", &self.duplicates),
        ] {
            let sample = examples(entries.iter().map(String::as_str));
            if !sample.is_empty() {
                text.push_str(&format!(" · {label} {}", sample.join(", ")));
            }
        }
        if self.failed_classes > 0 {
            let unit = if self.failed_classes == 1 {
                "class"
            } else {
                "classes"
            };
            text.push_str(&format!(
                " · class setup failed in {} {unit}",
                self.failed_classes
            ));
            if self.maven_fetch {
                text.push_str(" · Maven artifact fetch failed");
                if let Some(id) = self
                    .dependency
                    .as_deref()
                    .filter(|d| coordinate(d) && !sensitive(d))
                {
                    text.push_str(&format!(" · dependency {id}"));
                }
                if let Some(code @ 400..=599) = self.http_status {
                    text.push_str(&format!(" · HTTP {code}"));
                }
                text.push_str(" · check maven_repository for test artifacts and gradle_user_home for Gradle dependencies");
            }
        }
        text
    }
}
