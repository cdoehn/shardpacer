//! ShardPacer controller, scheduling engine and runner.
pub mod adapters;
pub mod cache;
pub mod calibration;
pub mod cleanup;
pub mod controller;
pub mod domain;
pub mod learning;
pub mod monitoring;
pub mod protocol;
pub mod runner;
pub mod scheduler;
pub mod storage;
pub mod transport;

// Keep the library paths used by existing clients and integration tests.
pub use adapters as adapter;
pub use adapters::{cargo, pytest};
pub use cache as snapshot;
pub use cleanup as clean;
pub use controller as service;
pub use controller::{batch, failfast, inspection};
pub use domain::clock;
pub use monitoring as monitor;
pub(crate) use monitoring::profile;
pub use monitoring::progress;
pub use scheduler as flow;
pub use storage as store;
pub(crate) use storage::optional;
pub use storage::{artifacts, history};
pub(crate) use transport::{payload, transfer};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Invalid(String),
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("not found: {0}")]
    Missing(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Sql(#[from] rusqlite::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    /// The SSH peer has yet to accept a command on this connection.
    #[error("ssh_retry_pending: {0}")]
    SshRetry(String),
    #[error("database writer stopped")]
    Closed,
}
impl Error {
    pub fn code(&self) -> i32 {
        match self {
            Self::Invalid(_) | Self::Conflict(_) | Self::Missing(_) | Self::Json(_) => 2,
            _ => 3,
        }
    }
}
pub type Result<T> = std::result::Result<T, Error>;
