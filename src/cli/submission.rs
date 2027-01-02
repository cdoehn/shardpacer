use clap::{ArgGroup, Args, Subcommand};
use shardpacer::{Error, Result, flow::Inquiry};
use std::io::{BufRead, BufReader};
use std::path::PathBuf;

#[derive(Subcommand)]
pub enum Test {
    /// Print one exact test selector per line.
    List(Discovery),
}
#[derive(Args)]
struct Location {
    /// Repository on the submitting computer.
    #[arg(long)]
    repo: PathBuf,
    /// Git revision or WORKTREE for a working directory.
    #[arg(long)]
    snapshot: String,
}
#[derive(Args)]
pub struct Source {
    #[command(flatten)]
    location: Location,
    /// Runner interpreter, toolchain, virtual environment or registered profile name.
    #[arg(long)]
    env: String,
}
impl Source {
    pub fn query(self) -> Result<Inquiry> {
        let repo = self.location.repo.canonicalize().map_err(|e| {
            Error::Invalid(format!("repository {}: {e}", self.location.repo.display()))
        })?;
        Ok(Inquiry {
            git_revision: false,
            git_commit_object: false,
            adapter: Default::default(),
            repo,
            revision: self.location.snapshot,
            environment: self.env,
            selection: None,
            script: None,
            priority: None,
            groups: Vec::new(),
            single_session: false,
            request_id: None,
            pytest_retry: Default::default(),
            pytest_parallel: Default::default(),
        })
    }
}
#[derive(Args)]
#[command(group(ArgGroup::new("execution").required(true).args(["env","profile"])))]
pub struct Discovery {
    /// Expose the pinned Git commit to isolated builds as a read-only HEAD.
    #[arg(long)]
    git_revision: bool,
    /// Also expose the verified commit object and any uniquely matching local branch.
    #[arg(long, requires = "git_revision")]
    git_commit_object: bool,
    #[command(flatten)]
    location: Location,
    /// Runner interpreter, toolchain, virtual environment or registered profile name.
    #[arg(long)]
    env: Option<String>,
    /// Use a saved batch profile and validate its settings for this snapshot.
    #[arg(long,conflicts_with_all=["adapter","git_revision","git_commit_object"])]
    pub(super) profile: Option<String>,
    /// Use pytest (default), cargo, ctest, flutter, go, vitest, jest, android-jvm, gradle-jvm or script (submit only). For Vitest or Jest select complete files with project-relative paths and use --env node, an absolute Node.js path or a node.json profile. For Go use --env go, an absolute bin/go path or a runner profile. Select whole packages by import path. Each JVM adapter needs a named --env profile. CTest and Flutter accept --env ctest or --env flutter respectively, a tool path or a runner profile.
    #[arg(long, value_enum, default_value = "pytest")]
    adapter: shardpacer::adapter::Kind,
}
impl Discovery {
    pub fn query(self, profile: Option<&shardpacer::batch::SavedProfile>) -> Result<Inquiry> {
        let env = match (self.env, profile) {
            (Some(env), None) => env,
            (None, Some(p)) if self.profile.as_deref() == Some(&p.name) => p.environment.clone(),
            _ => return Err(Error::Invalid("choose --env or --profile".into())),
        };
        let mut query = Source {
            location: self.location,
            env,
        }
        .query()?;
        query.adapter = profile.map_or(self.adapter, |p| p.adapter);
        query.git_revision = profile.map_or(self.git_revision, |p| p.git_revision);
        query.git_commit_object = profile.map_or(self.git_commit_object, |p| p.git_commit_object);
        Ok(query)
    }
}
#[derive(Args)]
#[command(group(ArgGroup::new("selection").required(true).args(["all","test","tests_from","job_from"])))]
pub struct Submit {
    #[command(flatten)]
    source: Discovery,
    /// Select all collected tests.
    #[arg(long)]
    all: bool,
    /// Select an exact test selector. Repeat to select more tests.
    #[arg(long)]
    test: Vec<String>,
    /// Read one exact selector per line, or use - for standard input.
    #[arg(long)]
    tests_from: Option<PathBuf>,
    /// Read a version 1 script job from JSON, or use - for standard input. Requires --adapter script.
    #[arg(long)]
    job_from: Option<PathBuf>,
    /// Higher priority gets the next eligible slot.
    #[arg(long, default_value_t = 0, allow_negative_numbers = true)]
    priority: i64,
    /// Run these node IDs together. Repeat for a separate group.
    #[arg(long,action=clap::ArgAction::Append,num_args=1..)]
    group: Vec<Vec<String>>,
    /// Read a JSON array of groups outside the repository.
    #[arg(long)]
    groups_from: Option<PathBuf>,
    /// Run the selected tests in one pytest process or one Gradle invocation for a Gradle JVM or local Android JVM build.
    #[arg(long)]
    single_session: bool,
    /// Disable automatic replacement attempts for this batch.
    #[arg(long, conflicts_with = "no_retry_test")]
    no_retry: bool,
    /// Exclude this exact pytest node ID from automatic replacement attempts. Repeatable.
    #[arg(long)]
    no_retry_test: Vec<String>,
    /// Allow a parallel end-of-batch copy for every independently runnable pytest test.
    #[arg(long, conflicts_with = "allow_copy_test")]
    allow_copies: bool,
    /// Allow a parallel end-of-batch copy for this exact pytest node ID. Repeatable.
    #[arg(long)]
    allow_copy_test: Vec<String>,
    /// Recover the same batch ID on an identical retry.
    #[arg(long)]
    request_id: Option<String>,
}
fn lines(reader: impl BufRead) -> Result<Vec<String>> {
    reader
        .lines()
        .map(|line| {
            let line = line?;
            if line.is_empty() {
                Err(Error::Invalid("empty node ID".into()))
            } else {
                Ok(line)
            }
        })
        .collect()
}
pub(crate) fn selection_file(path: &std::path::Path) -> Result<Vec<String>> {
    if path.as_os_str() == "-" {
        lines(std::io::stdin().lock())
    } else {
        lines(BufReader::new(std::fs::File::open(path)?))
    }
}
impl Submit {
    pub fn profile(&self) -> Option<&str> {
        self.source.profile.as_deref()
    }
    pub fn query(self, profile: Option<&shardpacer::batch::SavedProfile>) -> Result<Inquiry> {
        let mut query = self.source.query(profile)?;
        if (query.adapter == shardpacer::adapter::Kind::Script) != self.job_from.is_some() {
            return Err(Error::Invalid(
                "use --adapter script and --job-from together".into(),
            ));
        }
        query.selection = if let Some(path) = self.job_from {
            query.script = Some(shardpacer::adapter::script::Submission::read(&path)?);
            None
        } else if self.all {
            None
        } else if let Some(path) = self.tests_from {
            Some(selection_file(&path)?)
        } else {
            Some(self.test)
        };
        if query.selection.as_ref().is_some_and(Vec::is_empty) {
            return Err(Error::Invalid("empty selection".into()));
        }
        query.groups = self.group;
        if let Some(path) = self.groups_from {
            let extra: Vec<Vec<String>> =
                serde_json::from_reader(BufReader::new(std::fs::File::open(path)?))?;
            query.groups.extend(extra);
        }
        query.priority = Some(self.priority);
        query.single_session = self.single_session || profile.is_some_and(|p| p.single_session);
        query.pytest_retry.disabled = self.no_retry || profile.is_some_and(|p| p.no_retry);
        if query.pytest_retry.disabled && !self.no_retry_test.is_empty() {
            return Err(Error::Invalid(
                "--no-retry-test conflicts with the saved batch-wide retry policy".into(),
            ));
        }
        if query.single_session && !query.groups.is_empty() && profile.is_some() {
            return Err(Error::Invalid(
                "explicit groups conflict with single-session profile execution".into(),
            ));
        }
        query.pytest_retry.excluded = self.no_retry_test.into_iter().collect();
        query.pytest_parallel.all = self.allow_copies;
        query.pytest_parallel.tests = self.allow_copy_test.into_iter().collect();
        query.request_id = self.request_id;
        Ok(query)
    }
}
