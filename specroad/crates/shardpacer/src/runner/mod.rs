//! Runner control travels over an authenticated OpenSSH connection.
pub mod agent;
mod control;
pub mod recovery;
pub mod sandbox;
pub mod transport;

use crate::domain::{Ack, Artifact, AttemptKey, Finish, HostId, OccupancyId, Start};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const DEFAULT_RESERVE: u64 = 10_000_000_000;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Job {
    pub checkout: PathBuf,
    pub python: PathBuf,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Operation {
    Check,
    Disk {
        reserve: u64,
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
    Capacity {
        occupied: u32,
        free_bytes: u64,
        isolation: bool,
        reason: Option<String>,
    },
    Attempt {
        state: String,
        result: Option<Box<Finish>>,
    },
    Bytes(Artifact),
    Disk {
        free_bytes: u64,
    },
    Revoked {
        key: AttemptKey,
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
    pub host: HostId,
    pub slots: u32,
    pub occupied: u32,
    pub free_slots: u32,
    pub status: String,
    pub reason: Option<String>,
}
