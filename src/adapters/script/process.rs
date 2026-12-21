//! Process preparation, execution and observation share one marker format.
//! An unsuccessful spawn cannot confirm entry or make a tail copy eligible.
use super::{Profile, Task, parse, profile};
use crate::{Error, Result, adapter::Kind, domain::Start, runner::Job};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Read;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const INSIDE: &str = "/run/process-exit";
const RUNNING: &str = "running";
const LAUNCH_ERROR: &str = "launch-error";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Process {
    Pending,
    LaunchFailed,
    Running,
    Exited(u8),
    Signalled(i32),
}

impl Process {
    pub(crate) fn marker(area: &Path) -> PathBuf {
        area.join("process-exit")
    }

    pub(crate) fn observe(area: &Path) -> Self {
        // The marker is mounted in a writable namespace. Bound every read
        // and never take an empty, partial or malformed marker as a start.
        let mut text = String::new();
        if File::open(Self::marker(area))
            .and_then(|f| f.take(32).read_to_string(&mut text))
            .is_err()
        {
            return Self::Pending;
        }
        match text.as_str() {
            RUNNING => Self::Running,
            LAUNCH_ERROR => Self::LaunchFailed,
            s if let Ok(code) = s.parse::<u8>()
                && s == code.to_string() =>
            {
                Self::Exited(code)
            }
            s if let Some(raw) = s.strip_prefix("signal ")
                && let Ok(n) = raw.parse::<i32>()
                && n > 0
                && raw == n.to_string() =>
            {
                Self::Signalled(n)
            }
            _ => Self::Pending,
        }
    }

    pub(crate) fn entered(self) -> Option<bool> {
        match self {
            Self::Pending => None,
            Self::LaunchFailed => Some(false),
            Self::Running | Self::Signalled(_) | Self::Exited(_) => Some(true),
        }
    }
}

pub(crate) fn prepare(
    cmd: &mut Command,
    root: &Path,
    area: &Path,
    job: &Job,
    expected: &Profile,
    grants: &[Start],
) -> Result<Task> {
    let [grant] = grants else {
        return Err(Error::Conflict("script requires a single grant".into()));
    };
    let task = parse(
        grant
            .selector
            .as_deref()
            .ok_or_else(|| Error::Conflict("missing script job".into()))?,
    )?;
    let (observed, runtime) = profile(root, &job.python)?;
    let (repeat, parallel) = task.permissions();
    if (grant.purpose == crate::domain::Purpose::Retry && !repeat)
        || (grant.purpose == crate::domain::Purpose::Copy && !parallel)
        || job.adapter != Kind::Script
        || grant.identity.adapter != Kind::Script.id()
        || &observed != expected
        || task.logical_path(&grant.snapshot_id, &observed)? != grant.identity.logical_path
        || task
            .inputs
            .iter()
            .any(|(name, sha)| grant.identity.manifest.get(&format!("inputs/{name}")) != Some(sha))
    {
        return Err(Error::Conflict(
            "script runtime or job binding changed".into(),
        ));
    }
    runtime.mount(cmd, area)?;
    let status = Process::marker(area);
    File::create(&status)?;
    cmd.arg("--bind")
        .arg(status)
        .arg(INSIDE)
        .arg("--ro-bind")
        .arg(std::env::current_exe()?)
        .args([
            "/shardpacer",
            "--remount-ro",
            "/",
            "--",
            "/shardpacer",
            "runner-script",
            "--",
        ]);
    for arg in &task.argv {
        cmd.arg(
            arg.replace("{code}", "/code")
                .replace("{inputs}", "/inputs")
                .replace("{work}", "/work")
                .replace("{results}", "/results"),
        );
    }
    Ok(task)
}

/// Run inside the same PID and mount namespace. Only the child's normal exit
/// writes a status. Launcher or namespace failure cannot impersonate exit 1.
pub fn inside(argv: Vec<String>) -> Result<()> {
    let (program, args) = argv
        .split_first()
        .ok_or_else(|| Error::Invalid("missing script program".into()))?;
    let values: BTreeMap<String, String> =
        serde_json::from_reader(File::open("/run/script-env.json")?)?;
    let mut cmd = Command::new(program);
    cmd.args(args).envs(values);
    if Path::new("/runtime/lib").is_dir() {
        cmd.env("LD_LIBRARY_PATH", "/runtime/lib");
    }
    let mut child = cmd.spawn().inspect_err(|_| {
        let _ = fs::write(INSIDE, LAUNCH_ERROR);
    })?;
    fs::write(INSIDE, RUNNING)?;
    let status = child.wait()?;
    let report = match status.code() {
        Some(code) => code.to_string(),
        None => format!("signal {}", status.signal().unwrap_or_default()),
    };
    Ok(fs::write(INSIDE, report)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_started_process_can_confirm_entry() {
        let dir = tempfile::tempdir().unwrap();
        let marker = Process::marker(dir.path());
        assert_eq!(Process::observe(dir.path()).entered(), None);
        for (text, state, entered) in [
            ("", Process::Pending, None),
            ("unknown", Process::Pending, None),
            ("256", Process::Pending, None),
            ("signal 0", Process::Pending, None),
            ("launch-error", Process::LaunchFailed, Some(false)),
            ("running", Process::Running, Some(true)),
            ("255", Process::Exited(255), Some(true)),
            ("0", Process::Exited(0), Some(true)),
            ("signal 15", Process::Signalled(15), Some(true)),
        ] {
            fs::write(&marker, text).unwrap();
            let observed = Process::observe(dir.path());
            assert_eq!(observed, state);
            assert_eq!(observed.entered(), entered);
        }
    }
}
