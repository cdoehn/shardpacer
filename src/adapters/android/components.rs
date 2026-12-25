//! Gradle can request a different SDK than the one mounted for the runner.
//! Retain only validated versions, never repository output or local paths.
use super::{Deserialize, Serialize, sdk};

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Field {
    Platform,
    BuildTools,
    Ndk,
}

impl Field {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Platform => "platform",
            Self::BuildTools => "build_tools",
            Self::Ndk => "ndk",
        }
    }

    pub(super) fn mismatch(self, configured: &str, installed: &str) -> crate::Error {
        let label = match self {
            Self::Platform => "Android platform version",
            Self::BuildTools => "build tools revision",
            Self::Ndk => "NDK revision",
        };
        let field = self.name();
        let actual = if self.valid(installed) {
            installed
        } else {
            "unknown"
        };
        super::invalid(format!(
            "unexpected {label} · profile {field}={configured} · installed {actual} · check android_sdk"
        ))
    }

    fn valid(self, version: &str) -> bool {
        match self {
            Self::Platform => sdk::platform_version(version),
            Self::BuildTools | Self::Ndk => sdk::revision(version),
        }
    }
}

pub(crate) struct Versions {
    pub platform: String,
    pub build_tools: String,
    pub ndk: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Issue {
    field: Field,
    configured: Option<String>,
    requested: Option<String>,
    preferred: bool,
}

impl Versions {
    fn issue(&self, field: Field, version: Option<&str>, preferred: bool) -> Issue {
        let configured = match field {
            Field::Platform => Some(self.platform.clone()),
            Field::BuildTools => Some(self.build_tools.clone()),
            Field::Ndk => self.ndk.clone(),
        };
        Issue {
            field,
            configured,
            preferred,
            requested: version.filter(|s| field.valid(s)).map(str::to_owned),
        }
    }

    pub(crate) fn detect(&self, line: &str) -> Option<Issue> {
        fn quoted(s: &str) -> Option<&str> {
            Some(s.split_once('\'')?.0)
        }
        if let Some(api) = line.strip_prefix("Failed to find target with hash string 'android-") {
            return Some(self.issue(Field::Platform, quoted(api), false));
        }
        if let Some(rev) = line.strip_prefix("Failed to find Build Tools revision") {
            return Some(self.issue(Field::BuildTools, rev.split_whitespace().next(), false));
        }
        if line.starts_with("NDK not configured.") || line.starts_with("NDK is not installed") {
            let preferred = line
                .split_once("Preferred NDK version is '")
                .and_then(|(_, s)| quoted(s));
            return Some(self.issue(Field::Ndk, preferred, preferred.is_some()));
        }
        const PACKAGE_ERRORS: [&str; 3] = [
            "Failed to install the following SDK components:",
            "Failed to install the following Android SDK packages as some licences have not been accepted:",
            "Missing SDK packages:",
        ];
        if let Some(packages) = PACKAGE_ERRORS
            .iter()
            .find_map(|prefix| line.strip_prefix(prefix))
        {
            for package in packages.split_whitespace() {
                for (prefix, field) in [
                    ("platforms;android-", Field::Platform),
                    ("build-tools;", Field::BuildTools),
                    ("ndk;", Field::Ndk),
                ] {
                    if let Some(version) = package.strip_prefix(prefix) {
                        return Some(self.issue(field, Some(version), false));
                    }
                }
            }
        }
        None
    }
}

impl Issue {
    pub(crate) fn advice(&self) -> Option<String> {
        let field = self.field;
        if self
            .configured
            .iter()
            .chain(&self.requested)
            .any(|s| !field.valid(s))
        {
            return None;
        }
        let name = field.name();
        let current = self.configured.as_deref().unwrap_or("unset");
        let problem = match self.requested.as_deref() {
            Some(value) if self.preferred => {
                format!("missing SDK component · Gradle prefers {value}")
            }
            Some(value) if self.configured.is_some() && current != value => {
                format!("SDK version mismatch · Gradle requires {value}")
            }
            Some(value) => format!("missing SDK component · Gradle requires {value}"),
            None => "missing SDK component · required version unknown".to_owned(),
        };
        Some(format!(
            "{problem} · profile {name}={current} · check {name} and android_sdk"
        ))
    }
}
