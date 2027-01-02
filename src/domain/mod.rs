use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

macro_rules! id {
    ($name:ident) => {
        #[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(String);
        impl TryFrom<String> for $name {
            type Error = Error;
            fn try_from(value: String) -> Result<Self> {
                if value.trim().is_empty() {
                    return Err(Error::Invalid(concat!("empty ", stringify!($name)).into()));
                }
                Ok(Self(value))
            }
        }
        impl From<$name> for String {
            fn from(id: $name) -> Self {
                id.0
            }
        }
        impl $name {
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }
    };
}
id!(BatchId);
id!(SnapshotId);
id!(TestId);
id!(AttemptId);
id!(HostId);
id!(WorkerId);
id!(BlockId);
id!(OccupancyId);

pub fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
/// The v1 runtime key hashes exactly three length-delimited UTF-8 fields.
/// Its version tag is independent of the exact execution ID and snapshot.
pub fn runtime_key(source: &str, adapter: &str, node_id: &str) -> Result<String> {
    let mut hash = Sha256::new();
    for field in [source, adapter, node_id] {
        if field.trim().is_empty() {
            return Err(Error::Invalid("incomplete runtime identity".into()));
        }
        hash.update((field.len() as u64).to_be_bytes());
        hash.update(field.as_bytes());
    }
    Ok(format!("v1:{:x}", hash.finalize()))
}

pub fn is_digest(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Parameter {
    pub kind: String,
    pub value: serde_json::Value,
}
mod manifest;
pub use manifest::IdentityManifest;

/// Canonical source evidence. Checkout paths and submission IDs never enter the digest.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TestIdentity {
    pub source: String,
    pub manifest: IdentityManifest,
    pub adapter: String,
    pub logical_path: String,
    pub parameters: BTreeMap<String, Parameter>,
}
/// SHA-256 state after the common part of the v1 JSON identity. A large
/// repository manifest is validated, encoded and hashed once per plan.
#[derive(Clone)]
pub(crate) struct IdentityPrefix(Sha256);

impl IdentityPrefix {
    pub fn new(source: &str, manifest: &IdentityManifest, adapter: &str) -> Result<Self> {
        manifest.prefix(source, adapter)
    }
    fn build(source: &str, manifest: &BTreeMap<String, String>, adapter: &str) -> Result<Self> {
        if source.is_empty()
            || adapter.is_empty()
            || manifest.is_empty()
            || manifest.iter().any(|(path, hash)| {
                path.split('/')
                    .any(|p| p.is_empty() || p == "." || p == "..")
                    || !is_digest(hash)
            })
        {
            return Err(Error::Invalid(
                "incomplete test identity or invalid source manifest".into(),
            ));
        }
        let mut digest = Sha256::new();
        digest.update(br#"[1,{"source":"#);
        serde_json::to_writer(&mut digest, source)?;
        digest.update(br#","manifest":"#);
        serde_json::to_writer(&mut digest, manifest)?;
        digest.update(br#","adapter":"#);
        serde_json::to_writer(&mut digest, adapter)?;
        digest.update(br#","logical_path":"#);
        Ok(Self(digest))
    }

    pub fn id(&self, path: &str, parameters: &BTreeMap<String, Parameter>) -> Result<TestId> {
        if path.is_empty()
            || parameters
                .iter()
                .any(|(name, p)| name.is_empty() || p.kind.is_empty())
        {
            return Err(Error::Invalid(
                "incomplete test identity or invalid source manifest".into(),
            ));
        }
        let mut digest = self.0.clone();
        serde_json::to_writer(&mut digest, path)?;
        digest.update(br#","parameters":"#);
        serde_json::to_writer(&mut digest, parameters)?;
        digest.update(b"}]");
        format!("t1-{:x}", digest.finalize()).try_into()
    }
}
impl TestIdentity {
    pub fn id(&self) -> Result<TestId> {
        IdentityPrefix::new(&self.source, &self.manifest, &self.adapter)?
            .id(&self.logical_path, &self.parameters)
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AttemptKey {
    pub batch_id: BatchId,
    pub test_id: TestId,
    pub attempt_id: AttemptId,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Purpose {
    Regular,
    Calibration,
    Learning,
    Copy,
    Retry,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Start {
    #[serde(flatten)]
    pub key: AttemptKey,
    pub snapshot_id: SnapshotId,
    pub identity: TestIdentity,
    pub environment: String,
    pub host_id: HostId,
    pub worker_id: WorkerId,
    pub block_id: BlockId,
    pub occupancy_id: OccupancyId,
    pub purpose: Purpose,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generation: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selector: Option<String>,
    /// Names required for the normal test outcome; the finish binds each name to bytes.
    pub required: Vec<String>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Artifact {
    pub sha256: String,
    pub length: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Passed,
    Skipped,
    Failed,
    Aborted,
    InfrastructureError,
}

/// Disjoint native categories. A strict XPASS contributes to the effective failure count.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutcomeTotals {
    pub passed: usize,
    pub skipped: usize,
    pub xfail: usize,
    pub xpass: usize,
    pub xpass_strict: usize,
    pub failed: usize,
}
impl OutcomeTotals {
    pub(crate) fn record(&mut self, status: &str) {
        match status {
            "passed" | "Passed" => self.passed += 1,
            "skipped" | "Skipped" => self.skipped += 1,
            "xfail" | "XFail" => self.xfail += 1,
            "xpass" | "XPass" => self.xpass += 1,
            "xpass_strict" | "XPass (strict)" => self.xpass_strict += 1,
            "failed" | "Failed" | "infrastructure_error" => self.failed += 1,
            _ => (),
        }
    }
    pub fn failures(&self) -> usize {
        self.failed + self.xpass_strict
    }
}
impl<'a> FromIterator<&'a str> for OutcomeTotals {
    fn from_iter<I: IntoIterator<Item = &'a str>>(iter: I) -> Self {
        let mut totals = Self::default();
        for status in iter {
            totals.record(status);
        }
        totals
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "quality", rename_all = "snake_case", deny_unknown_fields)]
pub enum Runtime {
    Measured {
        nanos: u64,
    },
    Estimated {
        nanos: u64,
        reference_host: HostId,
        reference_nanos: u64,
        host_factor: f64,
        sample_size: u64,
        lower_bound_nanos: u64,
    },
    #[serde(rename = "incomplete/censored")]
    Incomplete {
        lower_bound_nanos: u64,
    },
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Finish {
    #[serde(flatten)]
    pub key: AttemptKey,
    pub outcome: Outcome,
    pub artifacts: BTreeMap<String, Artifact>,
    /// Optional sidecars are named in the immutable finish and bound to bytes separately.
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub optional_artifacts: std::collections::BTreeSet<String>,
    pub runtime: Runtime,
    #[serde(default)]
    pub phases: Vec<crate::clock::Interval>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adapter_report: Option<serde_json::Value>,
    pub reason: Option<String>,
    pub phase: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ack {
    #[serde(flatten)]
    pub key: AttemptKey,
    pub binding_sha256: String,
}

impl Runtime {
    /// A failed assertion can truncate a call. Preserve its duration as evidence only.
    pub(crate) fn measured_sample(&self, outcome: Outcome) -> Option<u64> {
        match self {
            Self::Measured { nanos } if outcome == Outcome::Passed => Some(*nanos),
            _ => None,
        }
    }

    pub fn validate(&self) -> Result<()> {
        if let Self::Estimated {
            nanos,
            host_factor,
            sample_size,
            lower_bound_nanos,
            ..
        } = self
            && (!host_factor.is_finite()
                || *host_factor < 0.0
                || *sample_size == 0
                || lower_bound_nanos > nanos)
        {
            return Err(Error::Invalid("invalid estimate or missing sample".into()));
        }
        Ok(())
    }
}

impl Outcome {
    pub fn is_test_result(self) -> bool {
        matches!(self, Self::Passed | Self::Failed | Self::Skipped)
    }
}
impl Finish {
    pub fn validate_for(&self, start: &Start) -> Result<()> {
        if self.key != start.key {
            return Err(Error::Conflict("result identity".into()));
        }
        for name in &self.optional_artifacts {
            optional_leaf(name)?;
            if self.artifacts.contains_key(name) || start.required.contains(name) {
                return Err(Error::Invalid(
                    "artifact declared as both required and optional".into(),
                ));
            }
        }
        let node = crate::adapter::Kind::from_id(&start.identity.adapter)
            .is_some_and(crate::adapter::Kind::is_node);
        if self.outcome == Outcome::Skipped && !node {
            if start.identity.adapter == crate::adapter::Kind::Pytest.id() {
                crate::pytest::validate_skip(start, self)?;
            } else {
                crate::adapter::flutter::validate_skip(start, self)?;
            }
        }
        if self.outcome.is_test_result() {
            if node {
                crate::adapter::node::validate(start, self)?;
            }
            if start.identity.adapter == crate::adapter::Kind::Go.id() {
                crate::adapter::go::validate(start, self)?;
            }
            if start.identity.adapter == crate::adapter::Kind::Script.id() {
                crate::adapter::script::validate(start, self)?;
            }
            if start
                .required
                .iter()
                .any(|name| !self.artifacts.contains_key(name))
            {
                return Err(Error::Invalid("required artifact missing".into()));
            }
        } else if self.reason.as_deref().is_none_or(str::is_empty)
            || self.phase.as_deref().is_none_or(str::is_empty)
        {
            return Err(Error::Invalid(
                "non-test outcome requires phase and reason".into(),
            ));
        }
        self.runtime.validate()?;
        if self.outcome == Outcome::Aborted && matches!(self.runtime, Runtime::Measured { .. }) {
            return Err(Error::Invalid(
                "aborted test has no complete measured runtime".into(),
            ));
        }
        for interval in &self.phases {
            interval.validate()?;
        }
        Ok(())
    }
}

pub(crate) fn optional_leaf(name: &str) -> Result<&str> {
    let leaf = name.strip_prefix("optional/").unwrap_or("");
    if leaf.is_empty() || leaf == "." || leaf == ".." || leaf.contains(['/', '\0']) {
        return Err(Error::Invalid("invalid optional artifact name".into()));
    }
    Ok(leaf)
}

pub mod clock;
