//! Adapter output. Scheduling never parses a tool's selection keys.
use crate::Result;
use crate::domain::{Finish, HostId, Outcome, Runtime, TestIdentity};

#[derive(Clone, Debug)]
pub struct SelectedTest {
    pub selector: String,
    pub identity: TestIdentity,
}
#[derive(Clone, Debug)]
pub struct ExecutionUnit {
    pub tests: Vec<SelectedTest>,
    pub eligible_hosts: Vec<HostId>,
    pub repeat_safe: bool,
    pub parallel_safe: bool,
}

/// One adapter outcome. The runner binds the grant, seals the artifacts and
/// hands the same Finish to durable delivery for every adapter.
pub(crate) struct MemberResult {
    pub(crate) outcome: Outcome,
    pub(crate) reason: Option<String>,
    pub(crate) runtime: Runtime,
    pub(crate) phases: Vec<crate::clock::Interval>,
    pub(crate) adapter_report: Option<serde_json::Value>,
}

pub trait TestAdapter {
    fn resolve(&self, selectors: &[String]) -> Result<Vec<ExecutionUnit>>;
    fn execute(
        &self,
        unit: &ExecutionUnit,
        report: &mut dyn FnMut(Finish) -> Result<()>,
    ) -> Result<()>;
    /// Revalidate the exact dispatch binding at the common execution boundary.
    fn execute_on(
        &self,
        host: &HostId,
        selectors: &[String],
        report: &mut dyn FnMut(Finish) -> Result<()>,
    ) -> Result<()> {
        let units = self.resolve(selectors)?;
        let [unit] = units.as_slice() else {
            return Err(crate::Error::Conflict(
                "bound selection must resolve to one execution unit".into(),
            ));
        };
        if !unit.eligible_hosts.contains(host) {
            return Err(crate::Error::Conflict("ineligible runner".into()));
        }
        if selectors.is_empty() || !unit.tests.iter().map(|t| &t.selector).eq(selectors.iter()) {
            return Err(crate::Error::Conflict(
                "bound adapter selection changed".into(),
            ));
        }
        self.execute(unit, report)
    }
}

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
pub(crate) mod diagnostics;
pub(crate) mod execution;
mod native_timing;
mod selection;
pub(crate) use selection::execution_units;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Pytest,
    Cargo,
    Ctest,
    Flutter,
    Go,
    Vitest,
    Jest,
    #[serde(rename = "android-jvm")]
    AndroidJvm,
    #[serde(rename = "gradle-jvm")]
    GradleJvm,
    Script,
}
impl Kind {
    pub fn id(self) -> &'static str {
        match self {
            Self::Pytest => "pytest/v1",
            Self::Cargo => "cargo/v1",
            Self::Ctest => "ctest/v1",
            Self::Flutter => "flutter/v1",
            Self::Go => "go/v1",
            Self::Vitest => "vitest/v1",
            Self::Jest => "jest/v1",
            Self::AndroidJvm => "android-jvm/v1",
            Self::GradleJvm => "gradle-jvm/v1",
            Self::Script => "script/v1",
        }
    }
    pub(crate) fn from_id(id: &str) -> Option<Self> {
        <Self as clap::ValueEnum>::value_variants()
            .iter()
            .copied()
            .find(|kind| kind.id() == id)
    }
    pub(crate) fn infrastructure_stop(self) -> Option<&'static str> {
        match self {
            Self::Pytest => None,
            Self::Cargo => Some("cargo_infrastructure_error"),
            Self::Ctest => Some("ctest_infrastructure_error"),
            Self::Flutter => Some("flutter_infrastructure_error"),
            Self::Go => Some("go_infrastructure_error"),
            Self::Vitest => Some("vitest_infrastructure_error"),
            Self::Jest => Some("jest_infrastructure_error"),
            Self::AndroidJvm => Some("android_jvm_infrastructure_error"),
            Self::GradleJvm => Some("gradle_jvm_infrastructure_error"),
            Self::Script => Some("script_infrastructure_error"),
        }
    }
    pub(crate) fn is_node(self) -> bool {
        matches!(self, Self::Vitest | Self::Jest)
    }
    pub(crate) fn is_gradle(self) -> bool {
        matches!(self, Self::AndroidJvm | Self::GradleJvm)
    }
    pub(crate) fn supports_single_session(self) -> bool {
        self.is_pytest() || self.is_gradle()
    }
    pub fn is_pytest(&self) -> bool {
        *self == Self::Pytest
    }
}

// Execution fingerprints stay independent from the scheduling profile.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum Environment {
    Pytest(Box<crate::pytest::Environment>),
    Cargo(crate::cargo::Build),
    Ctest(Box<ctest::Build>),
    Flutter(flutter::Build),
    Go(go::Build),
    Node(Box<node::Build>),
    Gradle(Box<android::Build>),
    Script(script::Profile),
}
impl From<crate::pytest::Environment> for Environment {
    fn from(env: crate::pytest::Environment) -> Self {
        Self::Pytest(Box::new(env))
    }
}
impl Environment {
    pub fn adapter(&self) -> Kind {
        match self {
            Self::Pytest(_) => Kind::Pytest,
            Self::Cargo(_) => Kind::Cargo,
            Self::Ctest(_) => Kind::Ctest,
            Self::Flutter(_) => Kind::Flutter,
            Self::Go(_) => Kind::Go,
            Self::Node(build) => build.adapter,
            Self::Gradle(build) => build.kind(),
            Self::Script(_) => Kind::Script,
        }
    }
    pub fn maxfail(&self) -> u64 {
        match self {
            Self::Pytest(py) => py.maxfail,
            Self::Cargo(_)
            | Self::Ctest(_)
            | Self::Flutter(_)
            | Self::Go(_)
            | Self::Node(_)
            | Self::Gradle(_)
            | Self::Script(_) => 0,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Item {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compatible_module: Option<String>,
    pub nodeid: String,
    pub logical_path: String,
    pub parameters: BTreeMap<String, crate::domain::Parameter>,
}
impl Item {
    pub(crate) fn identity_parameters(
        &self,
        occurrence: &str,
    ) -> std::borrow::Cow<'_, BTreeMap<String, crate::domain::Parameter>> {
        if !self.parameters.values().any(|p| p.kind == "opaque") {
            return std::borrow::Cow::Borrowed(&self.parameters);
        }
        let mut parameters = self.parameters.clone();
        for p in parameters.values_mut() {
            if p.kind == "opaque" {
                p.value = serde_json::json!([occurrence, self.nodeid]);
            }
        }
        std::borrow::Cow::Owned(parameters)
    }
    pub fn identity(
        &self,
        source: &str,
        manifest: &crate::domain::IdentityManifest,
        occurrence: &str,
    ) -> TestIdentity {
        self.identity_for(Kind::Pytest, source, manifest, occurrence)
    }
    pub fn identity_for(
        &self,
        adapter: Kind,
        source: &str,
        manifest: &crate::domain::IdentityManifest,
        occurrence: &str,
    ) -> TestIdentity {
        let parameters = self.identity_parameters(occurrence).into_owned();
        TestIdentity {
            source: source.into(),
            manifest: manifest.clone(),
            adapter: adapter.id().into(),
            logical_path: self.logical_path.clone(),
            parameters,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Collection {
    #[serde(default)]
    pub timing: crate::monitor::InvocationTiming,
    pub items: Vec<Item>,
    /// Native constraints on this selection. Helpers outside the submitted
    /// set remain the responsibility of the test tool.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub required_groups: Vec<Vec<String>>,
    pub environment: Environment,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CollectionError {
    #[serde(default)]
    pub timing: crate::monitor::InvocationTiming,
    pub collection_id: String,
    pub snapshot_id: crate::domain::SnapshotId,
    pub origin: String,
    pub diagnostic: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Collected {
    Ready(Collection),
    Failed(CollectionError),
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn execution_ids_and_failure_policies_are_adapter_specific() {
        for &kind in <Kind as clap::ValueEnum>::value_variants() {
            assert_eq!(Kind::from_id(kind.id()), Some(kind));
        }
        assert_eq!(Kind::from_id("other/v1"), None);
        assert_eq!(Kind::Pytest.infrastructure_stop(), None);
        assert_eq!(
            Kind::Cargo.infrastructure_stop(),
            Some("cargo_infrastructure_error")
        );
    }

    #[test]
    fn legacy_pytest_fingerprint_and_submission_keep_their_serialized_keys() {
        let fingerprint = r#"{"python":[3,12,1],"pytest":"9.0.0","abi":"cp312","platform":"linux","executable":"python","maxfail":1}"#;
        let env: Environment = serde_json::from_str(fingerprint).unwrap();
        assert_eq!(env.adapter(), Kind::Pytest);
        assert_eq!(env.maxfail(), 1);
        assert_eq!(serde_json::to_string(&env).unwrap(), fingerprint);
        let header = r#"{"source":"repo","snapshot":"WORKTREE","environment":"python","priority":0,"request_id":"r","groups":[],"single_session":false}"#;
        let mut submission: crate::batch::Submission = serde_json::from_str(header).unwrap();
        assert_eq!(submission.adapter, Kind::Pytest);
        assert_eq!(serde_json::to_string(&submission).unwrap(), header);
        submission.adapter = Kind::Cargo;
        assert_eq!(
            serde_json::to_value(submission).unwrap()["adapter"],
            "cargo"
        );
    }
}

pub mod android;
pub mod cargo;
pub mod ctest;
pub mod flutter;
pub mod go;
pub mod node;
pub mod pytest;
pub mod script;
