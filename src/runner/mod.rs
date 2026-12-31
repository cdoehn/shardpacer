//! Runner control travels over an authenticated OpenSSH connection.
pub mod agent;
pub mod blocks;
pub mod execution;
pub use execution as boundary;
pub(crate) mod bytecode;
pub(crate) use crate::cache::space as cache_space;
mod clean;
mod control;
mod discovery;
pub mod prefetch;
pub mod preflight;
mod profiling;
pub use crate::profile::Policy as TracePolicy;
pub use profiling::BufferSample;
pub mod isolation;
pub mod recovery;
pub mod resources;
mod revision;
pub use isolation as sandbox;
mod session;
mod sidecar;
pub(crate) mod tools;
pub(crate) use crate::cache::source_cache;
pub use crate::transport;

use crate::domain::{Ack, Artifact, AttemptKey, Finish, HostId, OccupancyId, Start};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const DEFAULT_RESERVE: u64 = 10_000_000_000;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Job {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_revision: Option<Box<str>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gradle_selection: Option<Box<crate::adapter::android::FullSelection>>,
    #[serde(default, skip_serializing_if = "crate::adapter::Kind::is_pytest")]
    pub adapter: crate::adapter::Kind,
    pub checkout: PathBuf,
    pub python: PathBuf,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SourceBytes {
    #[serde(default)]
    pub hits: u64,
    #[serde(default)]
    pub misses: u64,
    pub transferred: u64,
    pub reused: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SourceReservation {
    pub token: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub release: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Operation {
    CleanInventory {
        scope: crate::clean::Scope,
        candidates: crate::clean::Items,
    },
    CleanLocation {
        order: String,
        kind: crate::clean::Kind,
        items: crate::clean::Items,
        blocked: Vec<String>,
    },
    Check,
    Preflight {
        query: preflight::Query,
    },
    ToolProfile {
        adapter: crate::adapter::Kind,
        environment: PathBuf,
        expected: Option<Box<crate::adapter::Environment>>,
    },
    ScriptProfile {
        environment: PathBuf,
    },
    Resources,
    ProfilePolicy {
        policy: crate::profile::Policy,
    },
    Source {
        snapshot: crate::domain::SnapshotId,
        metadata_length: u64,
        length: u64,
        #[serde(default)]
        incremental: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        parts: bool,
        #[serde(default)]
        reserve: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_payload: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reservation: Option<SourceReservation>,
    },
    ReleaseSource {
        token: String,
    },
    Collect {
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        calibration: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hash_seed: Option<std::num::NonZeroU32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        configuration: Option<Box<crate::pytest::Configuration>>,
        job: Job,
        collection_id: String,
        snapshot: crate::domain::SnapshotId,
        selectors: Vec<String>,
        reserve: u64,
        slots: u32,
    },
    PrefetchInventory {
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        manifest_at_handoff: bool,
        snapshot: crate::domain::SnapshotId,
    },
    PrefetchReceipt {
        controller: String,
        token: String,
    },
    Prefetch {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        profile_owner: Option<String>,
        offer: Box<prefetch::Offer>,
    },
    PrefetchPolicy {
        policy: prefetch::Policy,
    },
    PrefetchState,
    ClaimPrefetch {
        binding: prefetch::Binding,
        token: String,
        reserve: u64,
    },
    MemberExecuting {
        key: AttemptKey,
    },
    ObserveUnitStart {
        leader: AttemptKey,
        indivisible: bool,
    },
    UnitResults {
        leader: AttemptKey,
    },
    Boundaries {
        leader: AttemptKey,
    },
    Disk {
        reserve: u64,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        release: Vec<String>,
    },
    FenceCollection {
        collection_id: String,
    },
    Fence {
        grant: Box<Start>,
    },
    Start {
        grant: Box<Start>,
        job: Job,
        slots: u32,
        reserve: u64,
    },
    BlockSession {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        profile: Option<crate::profile::Policy>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        claimed: Option<String>,
        template: Box<Start>,
        count: usize,
        job: Job,
        slots: u32,
        reserve: u64,
        expected: crate::adapter::Environment,
    },
    Unit {
        grants: Vec<Start>,
        job: Job,
        slots: u32,
        reserve: u64,
        expected: crate::adapter::Environment,
    },
    Abort {
        key: AttemptKey,
        occupancy: OccupancyId,
        reason: String,
    },
    Inspect {
        key: AttemptKey,
        wait: bool,
    },
    Fetch {
        key: AttemptKey,
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        part_limit: Option<u64>,
    },
    ConfirmOptional {
        key: AttemptKey,
        name: String,
        object: Artifact,
    },
    Confirm {
        ack: Ack,
        occupancy: OccupancyId,
    },
    Drain,
    Enable,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AgentReply {
    CleanInventory {
        items: crate::clean::Items,
        protected: usize,
    },
    Cleaned {
        order: String,
        counts: crate::clean::Counts,
    },
    Resources(Box<resources::Resources>),
    ProfilePolicySet,
    Preflight {
        report: preflight::Report,
    },
    ToolProfile {
        reason: Option<String>,
    },
    ScriptProfile {
        profile: Option<crate::adapter::script::Profile>,
    },
    Boundary {
        #[serde(flatten)]
        event: boundary::Event,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        completed: Option<Box<Finish>>,
    },
    MemberExecution {
        key: AttemptKey,
        executing: bool,
    },
    UnitStart {
        leader: AttemptKey,
        entered: bool,
    },
    BoundariesEnded,
    UnitResultsEnd {
        count: usize,
    },
    Omitted(crate::failfast::Omission),
    PrefetchMissing {
        members: Vec<usize>,
    },
    PrefetchData,
    Buffered {
        bytes: u64,
    },
    PrefetchClaimed {
        selectors: String,
        bytes: u64,
    },
    PrefetchStatus {
        reservation: Option<prefetch::Reservation>,
    },
    PrefetchSkipped,
    PrefetchPolicySet,
    PrefetchReceipt {
        samples: Vec<BufferSample>,
    },
    SendBlocks,
    SendSource,
    SendManifest,
    MissingParts {
        members: Vec<usize>,
    },
    MissingPackets {
        members: Vec<usize>,
    },
    MissingSource {
        members: Vec<usize>,
    },
    Source {
        path: PathBuf,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reservation: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bytes: Option<SourceBytes>,
    },
    CollectionDrained {
        collection_id: String,
    },
    SourceReleased {
        token: String,
    },
    Collected(Box<crate::pytest::Collected>),
    Capacity {
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        resource_observation: bool,
        #[serde(default)]
        calibration: bool,
        #[serde(default)]
        calibration_recovery: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hardware: Option<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        live_profile: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        start_observation: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        member_observation: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        copy_boundary: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        block_delivery: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        reusable_block_sessions: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        tool_profiles: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        preflight: bool,
        occupied: u32,
        free_bytes: u64,
        isolation: bool,
        reason: Option<String>,
    },
    Attempt {
        state: String,
        result: Option<Box<Finish>>,
    },
    FileParts(Artifact),
    Bytes(Artifact),
    OptionalStored {
        key: AttemptKey,
        name: String,
        object: Artifact,
    },
    Disk {
        free_bytes: u64,
    },
    Revoked {
        key: AttemptKey,
        occupancy: OccupancyId,
    },
    /// Durable ACK retained after releasing all payloads in a group.
    MemberReceipt {
        ack: Ack,
        occupancy: OccupancyId,
    },
    Confirmed {
        occupancy: OccupancyId,
    },
    Released {
        occupancy: OccupancyId,
    },
    Failure {
        message: String,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Registration {
    pub host: HostId,
    pub ssh: String,
    pub slots: u32,
    pub min_free_bytes: u64,
    pub known_hosts: PathBuf,
    pub binary: String,
    pub state: Option<PathBuf>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HostStatus {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ssh_capacity: Option<transport::SshCapacity>,
    #[serde(default)]
    pub ssh_rejections: crate::storage::ssh::Summary,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_calibration: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calibration: Option<crate::calibration::Reservation>,
    pub host: HostId,
    pub slots: u32,
    pub occupied: u32,
    pub free_slots: u32,
    pub status: String,
    pub reason: Option<String>,
}

pub mod writer;
