pub mod adapter;
pub mod artifacts;
pub mod batch;
pub mod calibration;
pub mod cargo;
pub mod clean;
pub mod clock;
#[cfg(test)]
mod crash_test;
pub mod domain;
pub mod failfast;
pub mod flow;
pub mod history;
pub mod inspection;
pub mod learning;
pub mod monitor;
mod optional;
mod payload;
mod profile;
pub mod progress;
pub mod protocol;
pub mod pytest;
pub mod runner;
pub mod service;
pub mod snapshot;
pub mod store;
mod transfer;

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
