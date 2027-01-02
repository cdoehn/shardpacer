//! Parse local CLI requests and dispatch the internal runner entry points.
mod clean_cli;
mod help;
mod submission;
mod timing;
use crate::tui;
use clap::{Parser, Subcommand};
use shardpacer::protocol::{Reply, Request};
use shardpacer::{Error, Result, service};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

#[derive(Parser)]
#[command(version, about = "ShardPacer Linux test controller")]
struct Cli {
    /// Disable terminal colours, including in help.
    #[arg(long, global = true)]
    no_color: bool,
    /// Local controller socket (also set by SHARDPACER_SERVER).
    #[arg(long, global = true)]
    server: Option<PathBuf>,
    /// Print machine-readable output.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    action: Action,
}
#[derive(Subcommand)]
enum Action {
    /// Show batch progress, predicted completion, focus and occupied slots.
    Status {
        /// Include one page of tests and their measurements for this batch.
        #[arg(long)]
        batch: Option<String>,
        /// Skip this many tests of the selected batch. Requires --batch. Defaults to 0.
        #[arg(long, default_value_t = 0, requires = "batch")]
        offset: u64,
        /// Show 1 to 64 tests for the selected batch. Requires --batch. Defaults to 16.
        #[arg(long,default_value_t=16,value_parser=clap::value_parser!(u16).range(1..=64),requires="batch")]
        limit: u16,
    },
    /// Follow the running controller in an interactive terminal.
    Monitor,
    /// Preview or submit scoped maintenance and inspect progress on every location.
    Clean {
        #[command(subcommand)]
        command: clean_cli::Clean,
    },
    /// Inspect or change the controller's effective settings.
    Config {
        /// Address a registered runner for host-scoped settings.
        #[arg(long, global = true)]
        runner: Option<String>,
        #[command(subcommand)]
        command: Config,
    },
    /// Inspect runtime history or request one measurement on a future first run.
    Timing {
        #[command(subcommand)]
        command: Timing,
    },
    /// Measure the same pytest selection at several worker limits on one runner.
    Calibration {
        #[command(subcommand)]
        command: Calibration,
    },
    /// Register and inspect authenticated SSH runners.
    Runner {
        #[command(subcommand)]
        command: Runner,
    },
    #[command(hide = true)]
    RunnerAgent {
        #[arg(long)]
        state: Option<PathBuf>,
    },
    #[command(hide = true)]
    RunnerSupervise { state: PathBuf, attempt: String },
    #[command(hide = true)]
    RunnerProbe {
        #[arg(long)]
        inspect: Option<String>,
    },
    #[command(hide = true)]
    RunnerScript {
        #[arg(required=true,num_args=1..)]
        argv: Vec<String>,
    },
    #[command(hide = true)]
    RunnerCtest,
    #[command(hide = true)]
    RunnerFlutter,
    #[command(hide = true)]
    RunnerGo,
    #[command(hide = true)]
    RunnerNode,
    #[command(hide = true)]
    RunnerAndroidJvm,
    #[command(hide = true)]
    RunnerAndroidReport { task: String, directory: PathBuf },
    #[command(hide = true)]
    RunnerCargo {
        build: Option<String>,
        selector: Option<String>,
    },
    #[command(hide = true)]
    RunnerExec {
        python: PathBuf,
        #[arg(required=true,num_args=1..)]
        selectors: Vec<String>,
    },
    /// Start, inspect or stop the controller.
    Server {
        #[command(subcommand)]
        command: Server,
    },
    /// Discover tests with the configured runner environment.
    Test {
        #[command(subcommand)]
        command: submission::Test,
    },
    /// Submit or inspect a batch and change its priority.
    Batch {
        #[command(subcommand)]
        command: BatchCommand,
    },
    /// Inspect a test attempt.
    Attempt {
        #[command(subcommand)]
        command: Attempt,
    },
    /// Retrieve a confirmed artifact.
    Artifact {
        #[command(subcommand)]
        command: Artifact,
    },
}
#[derive(Subcommand)]
enum Config {
    /// List the available settings and their effective values.
    List,
    /// Read the effective service setting or a setting of the selected runner.
    Get { key: String },
    /// Change a service setting or a registered runner setting while the controller is running.
    Set { key: String, value: String },
}
#[derive(Subcommand)]
enum Timing {
    /// List timings with learning eligibility, exclusion reasons and reported JUnit zeros.
    List {
        #[arg(long)]
        repo: PathBuf,
        #[arg(long)]
        test: Option<String>,
        #[arg(long)]
        runner: Option<String>,
    },
    /// Prefer this performance series once when the exact test is next submitted.
    Remeasure {
        #[arg(long)]
        repo: PathBuf,
        /// Use an exact test ID from the batch records.
        #[arg(long)]
        test_id: String,
        #[arg(long)]
        runner: String,
        #[arg(long)]
        worker: Option<String>,
        /// Choose the remote interpreter, virtual environment or registered environment name.
        #[arg(long)]
        env: String,
    },
}
#[derive(Subcommand)]
enum Calibration {
    /// Reserve a runner and measure each worker count against a fixed test selection.
    Run {
        host: String,
        #[command(flatten)]
        source: submission::Source,
        /// One exact pytest node ID per line. Use - for standard input.
        #[arg(long)]
        tests_from: PathBuf,
        /// Positive candidate worker counts in measurement order.
        #[arg(long, value_delimiter = ',', required = true)]
        workers: Vec<u32>,
    },
    /// Show candidate measurements and the host reservation.
    Show { id: String },
    /// List calibration runs in submission order.
    List,
    /// End the reservation after already-started work has drained.
    Cancel { id: String },
}
#[derive(Subcommand)]
enum Runner {
    /// Set a host or worker performance class. Omit --profile to clear the override.
    SetPerformance {
        host: String,
        #[arg(long)]
        worker: Option<String>,
        /// Assign a performance class. Omit this option to clear the override.
        #[arg(long)]
        profile: Option<String>,
    },
    /// Register a runner with a trusted SSH key and a slot limit.
    Add {
        host: String,
        /// SSH destination for public-key authentication, for example ci@worker-a.
        #[arg(long)]
        ssh: String,
        #[arg(long)]
        slots: u32,
        /// Previously trusted OpenSSH known_hosts file. Defaults to the SSH configuration.
        #[arg(long)]
        known_hosts: Option<PathBuf>,
        /// Installed ShardPacer executable on the runner.
        #[arg(long, default_value = "shardpacer")]
        binary: String,
        /// Store runner state in this remote directory.
        #[arg(long)]
        state_dir: Option<PathBuf>,
        /// Keep this many bytes free on the runner disk. Defaults to 10000000000 (10 GB).
        #[arg(long, default_value_t=shardpacer::runner::DEFAULT_RESERVE)]
        min_free_bytes: u64,
    },
    /// List registered and draining runners.
    List,
    /// Inspect one runner, its available slots and calibration.
    Show { host: String },
    /// Check the pinned SSH connection and runner capabilities.
    Check {
        host: String,
        /// Run a separate sandbox preflight and test nested user namespaces.
        #[arg(long)]
        isolation: bool,
        /// Find an executable on the sandbox PATH. Repeat for more names.
        #[arg(long = "program", value_name = "NAME")]
        programs: Vec<String>,
        /// Look up a shared library in the sandbox loader cache. Repeatable.
        #[arg(long = "library", value_name = "SONAME")]
        libraries: Vec<String>,
        /// Check a registered Python environment or an absolute interpreter path.
        #[arg(long, value_name = "ENV")]
        python: Option<PathBuf>,
    },
    /// Set the number of concurrent workers on one runner.
    SetSlots { host: String, slots: u32 },
    /// Drain a runner and release it after its outstanding work finishes.
    Remove { host: String },
}
#[derive(Subcommand)]
enum Server {
    /// Start the controller in the background.
    Start,
    /// Check if the selected controller is running.
    Status,
    /// Stop the controller and wait for its shutdown.
    Stop,
    #[command(hide = true)]
    Serve,
}
#[derive(Subcommand)]
enum BatchCommand {
    /// Find submitted batches in acceptance order.
    List {
        #[arg(long)]
        repo: Option<PathBuf>,
    },
    /// Abort a batch and report the first durable terminal decision.
    Cancel { batch: String },
    /// Show confirmed outcomes, reasons, totals and stored artifact hashes.
    Results {
        batch: String,
        #[arg(long)]
        test: Option<String>,
    },
    /// Group confirmed failures and infrastructure incidents by symptom and runner.
    Diagnose { batch: String },
    /// Preview confirmed failed tests, or explicitly submit a new batch for them.
    RerunFailed {
        batch: String,
        /// Original repository with the same snapshot.
        #[arg(long)]
        repo: PathBuf,
        /// Submit the exact preview selection as a new batch.
        #[arg(long, requires = "request_id")]
        submit: bool,
        /// Unique submission key. Reuse it for retries of the same request.
        #[arg(long, requires = "submit")]
        request_id: Option<String>,
    },
    /// List actual or prepared attempts, the winning result and copy decisions.
    Attempts {
        batch: String,
        /// Match an exact test ID or adapter selection key.
        #[arg(long)]
        test: Option<String>,
    },
    /// Show each selected test, its status, any reason and the outcome totals.
    Tests { batch: String },
    /// Wait for the durable batch result and return its exit code.
    Wait { batch: String },
    /// Submit a complete test selection for asynchronous execution.
    Submit(Box<submission::Submit>),
    /// Save a successful batch's reusable settings on this controller.
    SaveProfile {
        batch: String,
        /// New name. Existing profiles cannot be overwritten.
        name: String,
    },
    /// Show the effective settings of a saved batch profile.
    Profile {
        /// Name assigned by batch save-profile.
        name: String,
    },
    /// Show the submitted selection, priority and completion of a batch.
    Show { batch: String },
    /// Change this batch priority for future grants.
    SetPriority {
        batch: String,
        #[arg(allow_negative_numbers = true)]
        priority: i64,
    },
}
#[derive(Subcommand)]
enum Attempt {
    /// Fetch confirmed standard output and standard error, or list their hashes as JSON.
    Logs { attempt: String },
    /// List this attempt's durably stored files and their content hashes.
    Artifacts { attempt: String },
    /// Read the grant, outcome and acknowledgement of an attempt.
    Show { attempt: String },
}
#[derive(Subcommand)]
enum Artifact {
    /// Download the verified bytes of a stored artifact to a local file.
    Get {
        artifact: String,
        /// Write the verified artifact to this local file.
        #[arg(long)]
        output: PathBuf,
    },
}

fn state() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("SHARDPACER_STATE_DIR") {
        return Ok(path.into());
    }
    if let Some(xdg) = std::env::var_os("XDG_STATE_HOME") {
        return Ok(PathBuf::from(xdg).join("shardpacer"));
    }
    Ok(PathBuf::from(
        std::env::var_os("HOME")
            .ok_or_else(|| Error::Invalid("state directory unavailable".into()))?,
    )
    .join(".local/state/shardpacer"))
}
fn launch(root: &Path, socket: &Path) -> Result<Reply> {
    service::create_state(root)?;
    let mut child = Command::new(std::env::current_exe()?)
        .arg("--server")
        .arg(socket)
        .args(["server", "serve"])
        .stdin(Stdio::null())
        .stderr(service::log(root)?)
        .stdout(Stdio::piped())
        .spawn()?;
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut line)?;
    if line.trim_end() != "READY" {
        let status = child.wait()?;
        return Err(Error::Invalid(format!(
            "service start failed ({status}), see {}",
            root.join("service.log").display()
        )));
    }
    service::request(socket, &Request::Status)
}
fn print_calibration(run: &shardpacer::calibration::Report) {
    println!(
        "{}  {}  {}",
        run.calibration_id,
        run.inputs.host.as_str(),
        run.state
    );
    println!(
        "Snapshot {}  Environment {}",
        run.snapshot.as_str(),
        run.inputs.environment
    );
    println!(
        "Permanent slots at start {}  Current permanent slots {}",
        run.permanent_slots, run.effective_slots
    );
    if let Some(id) = &run.selected_calibration {
        println!("Current limit selected by {id}");
    }
    if let Some(workers) = run.winner {
        println!("Winning worker count {workers}");
    }
    println!("Selection ({} tests)", run.inputs.tests.len());
    for name in &run.inputs.tests {
        println!("  {name}");
    }
    for candidate in &run.candidates {
        let duration = candidate
            .duration_ns
            .map(crate::presentation::nanos)
            .unwrap_or_else(|| "—".into());
        println!(
            "{} workers  {}  {}",
            candidate.workers, candidate.state, duration
        );
        if let Some(reason) = &candidate.reason {
            println!("  {reason}");
        }
        if let Some(batch_id) = &candidate.batch_id {
            println!("  Results and timings — shardpacer batch attempts {batch_id}");
        }
        if let Some(attempt) = &candidate.last_result
            && let Some(id) = &attempt.attempt_id
        {
            println!("  Last durable result {id} ({})", attempt.test_id);
        }
    }
}

fn run(cli: Cli) -> Result<i32> {
    let root = state()?;
    let socket = cli
        .server
        .or_else(|| std::env::var_os("SHARDPACER_SERVER").map(PathBuf::from))
        .unwrap_or_else(|| root.join("controller.sock"));
    let name = match &cli.action {
        Action::Batch {
            command: BatchCommand::Submit(submit),
        } => submit.profile(),
        Action::Test {
            command: submission::Test::List(source),
        } => source.profile.as_deref(),
        _ => None,
    };
    let profile = if let Some(name) = name {
        match service::request(&socket, &Request::BatchProfile { name: name.into() })? {
            Reply::BatchProfile { profile } if profile.name == name => Some(profile),
            other @ Reply::Error { .. } => return display(&socket, cli.json, other, None),
            _ => return Err(Error::Conflict("invalid batch profile response".into())),
        }
    } else {
        None
    };
    let reply = match cli.action {
        Action::Status {
            batch,
            offset,
            limit,
        } => {
            let query = batch
                .map(|id| {
                    Ok::<_, Error>(shardpacer::monitor::PageRequest {
                        batch: id.try_into()?,
                        offset,
                        limit,
                    })
                })
                .transpose()?;
            tui::status(&socket, cli.json, query.as_ref())?;
            return Ok(0);
        }
        Action::Monitor => {
            tui::monitor(&socket, cli.no_color)?;
            return Ok(0);
        }
        Action::Clean { command } => service::request(&socket, &command.request()?)?,
        Action::Config { command, runner } => {
            let (key, value) = match command {
                Config::List => (None, None),
                Config::Get { key } => (Some(key), None),
                Config::Set { key, value } => (Some(key), Some(value)),
            };
            let request = match runner {
                Some(id) => Request::RunnerConfig {
                    host: id.try_into()?,
                    key,
                    value,
                },
                None => Request::Config { key, value },
            };
            service::request(&socket, &request)?
        }
        Action::RunnerAgent { state: explicit } => {
            shardpacer::runner::agent::serve(&explicit.unwrap_or_else(|| root.join("runner")))?;
            return Ok(0);
        }
        Action::RunnerSupervise { state, attempt } => {
            shardpacer::runner::agent::supervise(&state, &attempt)?;
            return Ok(0);
        }
        Action::RunnerExec { python, selectors } => {
            shardpacer::runner::agent::exec_pytest(&python, &selectors)?;
            return Ok(0);
        }
        Action::RunnerScript { argv } => {
            shardpacer::adapter::script::inside(argv)?;
            return Ok(0);
        }
        Action::RunnerAndroidReport { task, directory } => {
            shardpacer::adapter::android::before_report(task, directory)?;
            return Ok(0);
        }
        Action::RunnerAndroidJvm => {
            shardpacer::adapter::android::inside()?;
            return Ok(0);
        }
        Action::RunnerNode => {
            shardpacer::adapter::node::inside()?;
            return Ok(0);
        }
        Action::RunnerGo => {
            shardpacer::adapter::go::inside()?;
            return Ok(0);
        }
        Action::RunnerFlutter => {
            shardpacer::adapter::flutter::inside()?;
            return Ok(0);
        }
        Action::RunnerCtest => {
            shardpacer::adapter::ctest::inside()?;
            return Ok(0);
        }
        Action::RunnerCargo { build, selector } => {
            shardpacer::cargo::inside(build, selector)?;
            return Ok(0);
        }
        Action::RunnerProbe { inspect } => {
            shardpacer::runner::sandbox::inside_probe()?;
            if let Some(query) = inspect {
                shardpacer::runner::preflight::inside(&query)?;
            }
            return Ok(0);
        }
        Action::Timing { command } => {
            let request = match command {
                Timing::List { repo, test, runner } => Request::TimingList {
                    source: shardpacer::snapshot::source(&repo)?,
                    test,
                    runner: runner.map(TryInto::try_into).transpose()?,
                },
                Timing::Remeasure {
                    repo,
                    test_id,
                    runner,
                    worker,
                    env,
                } => Request::TimingRemeasure {
                    source: shardpacer::snapshot::source(&repo)?,
                    test: test_id.try_into()?,
                    runner: runner.try_into()?,
                    worker,
                    environment: env,
                },
            };
            service::request(&socket, &request)?
        }
        Action::Calibration { command } => {
            let req = match command {
                Calibration::Run {
                    host,
                    source,
                    tests_from,
                    workers,
                } => {
                    let query = source.query()?;
                    Request::CalibrationRun(shardpacer::calibration::Inputs {
                        host: host.try_into()?,
                        repo: query.repo,
                        revision: query.revision,
                        environment: query.environment,
                        tests: submission::selection_file(&tests_from)?,
                        workers,
                    })
                }
                Calibration::Show { id } => Request::CalibrationShow { calibration_id: id },
                Calibration::List => Request::CalibrationList,
                Calibration::Cancel { id } => Request::CalibrationCancel { calibration_id: id },
            };
            service::request(&socket, &req)?
        }
        Action::Runner { command } => {
            let request = match command {
                Runner::Add {
                    host,
                    ssh,
                    slots,
                    known_hosts,
                    binary,
                    state_dir,
                    min_free_bytes,
                } => Request::RunnerAdd(shardpacer::runner::Registration {
                    host: host.try_into()?,
                    ssh,
                    slots,
                    min_free_bytes,
                    known_hosts: known_hosts.unwrap_or_default(),
                    binary,
                    state: state_dir,
                }),
                Runner::SetPerformance {
                    host,
                    worker,
                    profile,
                } => Request::RunnerPerformance {
                    host: host.try_into()?,
                    worker,
                    class: profile,
                },
                Runner::Show { host } => Request::RunnerShow {
                    host: host.try_into()?,
                },
                Runner::Check {
                    host,
                    isolation,
                    programs,
                    libraries,
                    python,
                } => {
                    let host = host.try_into()?;
                    let query = shardpacer::runner::preflight::Query {
                        isolation,
                        programs,
                        libraries,
                        python,
                    };
                    if query != Default::default() {
                        query.validate()?;
                        Request::RunnerPreflight { host, query }
                    } else {
                        Request::RunnerCheck { host }
                    }
                }
                Runner::List => Request::RunnerList,
                Runner::Remove { host } => Request::RunnerRemove {
                    host: host.try_into()?,
                },
                Runner::SetSlots { host, slots } => Request::RunnerSlots {
                    host: host.try_into()?,
                    slots,
                },
            };
            service::request(&socket, &request)?
        }
        Action::Server {
            command: Server::Serve,
        } => {
            rustix::process::setsid().map_err(std::io::Error::from)?;
            service::serve(&root, &socket, || {
                println!("READY");
                std::io::stdout().flush()?;
                Ok(())
            })?;
            return Ok(0);
        }
        Action::Server {
            command: Server::Start,
        } => launch(&root, &socket)?,
        Action::Server {
            command: Server::Status,
        } => service::request(&socket, &Request::Status)?,
        Action::Server {
            command: Server::Stop,
        } => service::request(&socket, &Request::Stop)?,
        Action::Test {
            command: submission::Test::List(source),
        } => service::request(&socket, &Request::Inquire(source.query(profile.as_ref())?))?,
        Action::Batch {
            command: BatchCommand::Submit(submit),
        } => service::request(&socket, &Request::Inquire(submit.query(profile.as_ref())?))?,
        Action::Batch {
            command: BatchCommand::SaveProfile { batch, name },
        } => service::request(
            &socket,
            &Request::BatchSaveProfile {
                batch_id: batch.try_into()?,
                name,
            },
        )?,
        Action::Batch {
            command: BatchCommand::Profile { name },
        } => service::request(&socket, &Request::BatchProfile { name })?,
        Action::Batch {
            command: BatchCommand::List { repo },
        } => service::request(
            &socket,
            &Request::BatchList {
                source: repo
                    .as_deref()
                    .map(shardpacer::snapshot::source)
                    .transpose()?,
            },
        )?,
        Action::Batch {
            command: BatchCommand::Cancel { batch },
        } => service::request(
            &socket,
            &Request::BatchCancel {
                batch_id: batch.try_into()?,
            },
        )?,
        Action::Batch {
            command: BatchCommand::Results { batch, test },
        } => service::request(
            &socket,
            &Request::BatchResults {
                batch_id: batch.try_into()?,
                test,
            },
        )?,
        Action::Attempt {
            command: Attempt::Logs { attempt },
        } => service::request(
            &socket,
            &Request::AttemptLogs {
                attempt_id: attempt.try_into()?,
            },
        )?,
        Action::Batch {
            command:
                BatchCommand::RerunFailed {
                    batch,
                    repo,
                    submit,
                    request_id,
                },
        } => service::request(
            &socket,
            &Request::BatchRerunFailed {
                batch_id: batch.try_into()?,
                repo: repo.canonicalize()?,
                request_id: request_id.filter(|_| submit),
            },
        )?,
        Action::Batch {
            command: BatchCommand::Diagnose { batch },
        } => service::request(
            &socket,
            &Request::BatchDiagnose {
                batch_id: batch.try_into()?,
            },
        )?,
        Action::Batch {
            command: BatchCommand::Attempts { batch, test },
        } => service::request(
            &socket,
            &Request::BatchAttempts {
                batch_id: batch.try_into()?,
                test,
            },
        )?,
        Action::Batch {
            command: BatchCommand::Tests { batch },
        } => service::request(
            &socket,
            &Request::BatchTests {
                batch_id: batch.try_into()?,
            },
        )?,
        Action::Batch {
            command: BatchCommand::Wait { batch },
        } => service::request(
            &socket,
            &Request::BatchWait {
                batch_id: batch.try_into()?,
            },
        )?,
        Action::Batch {
            command: BatchCommand::Show { batch },
        } => service::request(
            &socket,
            &Request::BatchShow {
                batch_id: batch.try_into()?,
            },
        )?,
        Action::Batch {
            command: BatchCommand::SetPriority { batch, priority },
        } => service::request(
            &socket,
            &Request::BatchSetPriority {
                batch_id: batch.try_into()?,
                priority,
            },
        )?,
        Action::Attempt {
            command: Attempt::Artifacts { attempt },
        } => service::request(
            &socket,
            &Request::AttemptArtifacts {
                attempt_id: attempt.try_into()?,
            },
        )?,
        Action::Attempt {
            command: Attempt::Show { attempt },
        } => service::request(
            &socket,
            &Request::AttemptShow {
                attempt_id: attempt.try_into()?,
            },
        )?,
        Action::Artifact {
            command: Artifact::Get { artifact, output },
        } => {
            service::download(&socket, artifact, &output)?;
            return Ok(0);
        }
    };
    display(&socket, cli.json, reply, profile.as_ref())
}

fn display(
    socket: &Path,
    json: bool,
    reply: Reply,
    profile: Option<&shardpacer::batch::SavedProfile>,
) -> Result<i32> {
    let code = match &reply {
        Reply::RerunPreview { preview } if preview.blocked.is_some() => 1,
        Reply::Preflight { report, .. } if !report.ready() => 1,
        Reply::BatchFinished { exit_code, .. } => *exit_code,
        Reply::Error { code, .. } | Reply::CollectionFailed { code, .. } => *code,
        _ => 0,
    };
    if json {
        match &reply {
            Reply::Error { message, .. } => eprintln!("{message}"),
            Reply::CollectionFailed {
                origin, diagnosis, ..
            } => eprintln!("{origin}: {diagnosis}"),
            _ => (),
        }
        if let Some(selected) = profile {
            // Serialize large selector lists once, without an intermediate JSON tree.
            #[derive(serde::Serialize)]
            struct ProfileReply<'a> {
                #[serde(flatten)]
                reply: &'a Reply,
                profile: &'a shardpacer::batch::SavedProfile,
            }
            println!(
                "{}",
                serde_json::to_string(&ProfileReply {
                    reply: &reply,
                    profile: selected
                })?
            );
        } else if let Reply::Batch { batch } = &reply {
            println!("{}", serde_json::to_string(batch)?);
        } else {
            println!("{}", serde_json::to_string(&reply)?);
        }
    } else {
        if let Some(selected) = profile {
            eprintln!(
                "Using batch profile {} · {} · {}",
                selected.name,
                selected.adapter.id(),
                selected.environment
            );
        }
        match &reply {
            Reply::Preflight { host, report } => {
                println!("Runner {} · preflight", host.as_str());
                for line in report.lines() {
                    println!("{line}");
                }
            }
            Reply::RerunPreview { preview } => {
                for line in preview.lines() {
                    println!("{line}");
                }
            }
            Reply::Diagnosis { report } => {
                for line in report.summary() {
                    println!("{line}");
                }
                for (idx, group) in report.groups.iter().enumerate() {
                    for a in &group.attempts {
                        println!(
                            "{}. {} · {} · attempt {}",
                            idx + 1,
                            a.test_id,
                            a.host_id.as_deref().unwrap_or("unknown"),
                            a.attempt_id
                        );
                    }
                }
            }
            Reply::CleanedDetails { key } => println!("{}: cleaned", key.attempt_id.as_str()),
            Reply::Logs { key, logs } => {
                if logs.values().all(|artifact| artifact.length == 0) {
                    let id = key.attempt_id.as_str();
                    let arg = if !id.starts_with('-')
                        && id
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
                    {
                        id
                    } else {
                        "ATTEMPT"
                    };
                    eprintln!(
                        "No stdout or stderr. Inspect the stored result with shardpacer --json attempt show {arg}"
                    );
                }
                for (name, artifact) in logs {
                    let dir = tempfile::tempdir()?;
                    let path = dir.path().join(name);
                    service::download(socket, artifact.sha256.clone(), &path)?;
                    let mut file = std::fs::File::open(path)?;
                    if name == "stdout" {
                        std::io::copy(&mut file, &mut std::io::stdout().lock())?;
                    } else {
                        std::io::copy(&mut file, &mut std::io::stderr().lock())?;
                    }
                }
            }
            Reply::Settings { values } => {
                for (key, value) in values {
                    println!("{key} = {value}");
                }
            }
            Reply::Status { running: true } => println!("running"),
            Reply::Calibration { run } => print_calibration(run),
            Reply::Calibrations { runs } => {
                for run in runs {
                    println!(
                        "{}  {}  {}  winner {}",
                        run.calibration_id,
                        run.inputs.host.as_str(),
                        run.state,
                        run.winner
                            .map(|v| v.to_string())
                            .unwrap_or_else(|| "—".into())
                    );
                }
            }
            Reply::CalibrationStarted { calibration_id } => println!("{calibration_id}"),
            Reply::Accepted { batch_id } => println!("{}", batch_id.as_str()),
            Reply::Listed {
                selectors,
                diagnosis,
                ..
            } => {
                if let Some(hint) = diagnosis {
                    eprintln!("{hint}");
                }
                for id in selectors {
                    println!("{id}");
                }
            }
            Reply::CollectionFailed {
                collection_id,
                snapshot,
                origin,
                diagnosis,
                timing,
                ..
            } => {
                eprintln!("{collection_id:?} [{snapshot:?}] {origin}: {diagnosis}");
                eprintln!("Discovery · {}", timing::discovery(timing));
            }
            Reply::Runner(host) if host.ssh_capacity.is_some() => {
                println!("{}", serde_json::to_string_pretty(&reply)?);
                if let Some(measurement) = &host.ssh_capacity {
                    eprintln!("{}", measurement.message(&host.host));
                    for line in host.ssh_rejections.lines() {
                        eprintln!("{line}");
                    }
                }
            }
            Reply::Timings { entries } => println!("{}", timing::list(entries)?),
            Reply::Batch { batch } if batch.timing.is_some() => {
                let mut display = serde_json::to_value(&reply)?;
                if let Some(report) = &batch.timing {
                    display["batch"]["timing"] = timing::summary(report);
                }
                println!("{}", serde_json::to_string_pretty(&display)?);
            }
            Reply::Stopped => println!("stopped"),
            Reply::Error { message, .. } => eprintln!("{message}"),
            _ => println!("{}", serde_json::to_string_pretty(&reply)?),
        }
    }
    Ok(code)
}
// These exact envelopes are emitted by our SSH and supervisor code. Tests and grants never construct the public clap tree.
fn worker_entry(args: &[std::ffi::OsString]) -> Option<Action> {
    match args {
        [op] if op == "runner-agent" => Some(Action::RunnerAgent { state: None }),
        [op, flag, path] if op == "runner-agent" && flag == "--state" => {
            Some(Action::RunnerAgent {
                state: Some(path.into()),
            })
        }
        [op] if op == "runner-probe" => Some(Action::RunnerProbe { inspect: None }),
        [op, flag, q] if op == "runner-probe" && flag == "--inspect" => Some(Action::RunnerProbe {
            inspect: Some(q.to_str()?.into()),
        }),
        [op, state, flag, id] if op == "runner-supervise" && flag == "--" => {
            Some(Action::RunnerSupervise {
                state: state.into(),
                attempt: id.to_str()?.into(),
            })
        }
        [op, flag, python, selectors @ ..]
            if op == "runner-exec" && flag == "--" && !selectors.is_empty() =>
        {
            Some(Action::RunnerExec {
                python: python.into(),
                selectors: selectors
                    .iter()
                    .map(|s| s.to_str().map(str::to_owned))
                    .collect::<Option<_>>()?,
            })
        }
        _ => None,
    }
}
pub(super) fn execute() -> ExitCode {
    let args: Vec<_> = std::env::args_os().collect();
    let cli = match worker_entry(&args[1..]) {
        Some(action) => Cli {
            server: None,
            json: false,
            no_color: false,
            action,
        },
        None => help::parse(args),
    };
    match run(cli) {
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(e.code() as u8)
        }
    }
}
