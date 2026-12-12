use clap::{Parser, Subcommand};
use shardpacer::protocol::{Reply, Request};
use shardpacer::{Error, Result, service};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

#[derive(Parser)]
#[command(version, about = "ShardPacer Linux test controller")]
struct Cli {
    /// Local controller socket.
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
    /// Start, inspect or stop the controller.
    Server {
        #[command(subcommand)]
        command: Server,
    },
    /// Inspect a batch or change its priority.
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
enum Server {
    Start,
    Status,
    Stop,
    #[command(hide = true)]
    Serve,
}
#[derive(Subcommand)]
enum BatchCommand {
    Show {
        batch: String,
    },
    SetPriority {
        batch: String,
        #[arg(allow_negative_numbers = true)]
        priority: i64,
    },
}
#[derive(Subcommand)]
enum Attempt {
    Show { attempt: String },
}
#[derive(Subcommand)]
enum Artifact {
    Get {
        artifact: String,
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
fn run(cli: Cli) -> Result<i32> {
    let root = state()?;
    let socket = cli.server.unwrap_or_else(|| root.join("controller.sock"));
    let reply = match cli.action {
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
    let code = match &reply {
        Reply::Error { code, .. } => *code,
        _ => 0,
    };
    if cli.json {
        if let Reply::Batch { batch } = &reply {
            println!("{}", serde_json::to_string(batch)?);
        } else {
            println!("{}", serde_json::to_string(&reply)?);
        }
    } else {
        match &reply {
            Reply::Status { running: true } => println!("running"),
            Reply::Stopped => println!("stopped"),
            Reply::Error { message, .. } => eprintln!("{message}"),
            _ => println!("{}", serde_json::to_string_pretty(&reply)?),
        }
    }
    Ok(code)
}
fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(e.code() as u8)
        }
    }
}
