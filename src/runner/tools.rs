//! A profile check has no snapshot, selectors, start grant or writable toolchain.
use super::{Job, sandbox};
use crate::adapter::{Environment, Kind};
use crate::{Error, Result};
use std::path::{Path, PathBuf};
use std::process::Stdio;

const PROBE: &str = "SHARDPACER_TOOL_PROBE";
pub(crate) fn probing() -> bool {
    std::env::var_os(PROBE).is_some()
}

pub(super) fn check(
    root: &Path,
    adapter: Kind,
    python: PathBuf,
    expected: Option<&Environment>,
) -> Result<()> {
    sandbox::with_collection(root, |area| {
        let checkout = area.join("empty");
        std::fs::create_dir(&checkout)?;
        let job = Job {
            adapter,
            checkout,
            python,
        };
        let mut cmd = sandbox::command(&area, &job.checkout)?;
        cmd.args(["--setenv", PROBE, "1"]);
        match (adapter, expected) {
            (Kind::Ctest, None) => {
                crate::adapter::ctest::check_tools(&mut cmd, root, &area, &job, None)?
            }
            (Kind::Ctest, Some(Environment::Ctest(build))) => {
                crate::adapter::ctest::check_tools(&mut cmd, root, &area, &job, Some(build))?
            }
            _ => return Err(Error::Invalid("inconsistent tool profile".into())),
        }
        let output = cmd.stdin(Stdio::null()).stdout(Stdio::null()).output()?;
        if !output.status.success() {
            let text = String::from_utf8_lossy(&output.stderr);
            return Err(Error::Conflict(format!(
                "{} tool profile {}: {}",
                adapter.id(),
                output.status,
                text.chars().take(4096).collect::<String>()
            )));
        }
        Ok(())
    })
}
