use clap::{Args, Subcommand};
use shardpacer::{
    Error, Result,
    clean::{Kind, Scope},
    protocol::Request,
};
use std::path::PathBuf;

#[derive(Subcommand)]
pub(super) enum Clean {
    /// Reclaim unused SQLite pages on idle hosts. Keep all test results and timings.
    Database(Database),
    /// Forget timing samples and learning requests, then rebuild affected predictions.
    Timings(Selection),
    /// Remove confirmed test details and unshared artifacts, retaining receipts and timing samples.
    Tests(Selection),
    /// Release managed cache data and retired workspaces on the selected hosts.
    Cache(Cache),
    /// Reset an idle service and its runners to a fresh generation.
    Reset(Reset),
    /// Read the durable per-location progress of an accepted cleanup order.
    Status { id: String },
}
#[derive(Args)]
struct Apply {
    /// Submit the operation. Without this option, print a read-only preview.
    #[arg(long)]
    apply: bool,
    /// Reuse this request ID when retrying the same operation.
    #[arg(long, requires = "apply")]
    request_id: Option<String>,
}
#[derive(Args)]
pub(super) struct Database {
    /// Compact the controller and every registered runner.
    #[arg(long, conflicts_with = "runner")]
    all: bool,
    /// Compact only this runner's database.
    #[arg(long)]
    runner: Option<String>,
    #[command(flatten)]
    action: Apply,
}
#[derive(Args)]
pub(super) struct Cache {
    /// Select all eligible data of this kind.
    #[arg(long,conflicts_with_all=["repo","runner","before"])]
    all: bool,
    /// Match this code source.
    #[arg(long)]
    repo: Option<PathBuf>,
    /// Select data associated with this registered runner.
    #[arg(long)]
    runner: Option<String>,
    /// Match observations strictly before this UTC RFC 3339 instant.
    #[arg(long)]
    before: Option<String>,
    #[command(flatten)]
    action: Apply,
}
#[derive(Args)]
pub(super) struct Selection {
    #[command(flatten)]
    filter: Cache,
    /// Match this exact batch.
    #[arg(long, conflicts_with = "all")]
    batch: Option<String>,
    /// Match this exact test identity across batches.
    #[arg(long, conflicts_with = "all")]
    test_id: Option<String>,
}
#[derive(Args)]
pub(super) struct Reset {
    /// Select the entire managed installation state.
    #[arg(long, required = true)]
    all: bool,
    #[command(flatten)]
    action: Apply,
}
fn utc_bound(s: &str) -> Result<(i64, u32)> {
    let d = chrono::DateTime::parse_from_rfc3339(s)
        .map_err(|_| Error::Invalid("expected RFC 3339 timestamp in UTC".into()))?;
    if d.offset().local_minus_utc() != 0 {
        return Err(Error::Invalid("expected UTC timestamp".into()));
    }
    let fraction = d.timestamp_subsec_nanos() % 1_000_000;
    let roundup = (1_000_000 - fraction) % 1_000_000;
    Ok((d.timestamp_millis() + i64::from(roundup != 0), roundup))
}
impl Clean {
    pub fn request(self) -> Result<Request> {
        let (kind, selection) = match self {
            Self::Database(d) => (
                Kind::Database,
                Selection {
                    filter: Cache {
                        all: d.all,
                        runner: d.runner,
                        repo: None,
                        before: None,
                        action: d.action,
                    },
                    batch: None,
                    test_id: None,
                },
            ),
            Self::Timings(s) => (Kind::Timings, s),
            Self::Tests(s) => (Kind::Tests, s),
            Self::Cache(filter) => (
                Kind::Cache,
                Selection {
                    filter,
                    batch: None,
                    test_id: None,
                },
            ),
            Self::Reset(s) => (
                Kind::Reset,
                Selection {
                    filter: Cache {
                        all: s.all,
                        repo: None,
                        runner: None,
                        before: None,
                        action: s.action,
                    },
                    batch: None,
                    test_id: None,
                },
            ),
            Self::Status { id } => return Ok(Request::CleanStatus { id }),
        };
        let f = selection.filter;
        let bound = f.before.as_deref().map(utc_bound).transpose()?;
        let scope = Scope {
            kind,
            all: f.all,
            source: f
                .repo
                .as_deref()
                .map(shardpacer::snapshot::source)
                .transpose()?,
            batch: selection.batch.map(TryInto::try_into).transpose()?,
            test_id: selection.test_id.map(TryInto::try_into).transpose()?,
            runner: f.runner.map(TryInto::try_into).transpose()?,
            before_ms: bound.map(|(ms, _)| ms),
            before_roundup_ns: bound.map_or(0, |(_, ns)| ns),
        };
        scope.validate()?;
        Ok(Request::Clean {
            scope,
            apply: f.action.apply,
            request_id: f.action.request_id,
        })
    }
}
