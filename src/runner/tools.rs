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
            gradle_selection: None,
            git_revision: None,
            adapter,
            checkout,
            python,
        };
        if adapter.is_pytest() {
            let interpreter = super::session::resolve_python(root, &job.python)?;
            if let Some(Environment::Pytest(bound)) = expected
                && interpreter != Path::new(&bound.executable)
            {
                return Err(Error::Conflict(
                    "Python interpreter differs from discovery".into(),
                ));
            }
            return Ok(());
        }
        let mut cmd = sandbox::command(&area, &job.checkout)?;
        cmd.args(["--setenv", PROBE, "1"]);
        match (adapter, expected) {
            (Kind::Ctest, None) => {
                crate::adapter::ctest::check_tools(&mut cmd, root, &area, &job, None)?
            }
            (Kind::Ctest, Some(Environment::Ctest(build))) => {
                crate::adapter::ctest::check_tools(&mut cmd, root, &area, &job, Some(build))?
            }
            (Kind::Cargo, None) => crate::cargo::mount(&mut cmd, &area, &job, None)?,
            (Kind::Cargo, Some(Environment::Cargo(build))) => {
                crate::cargo::mount(&mut cmd, &area, &job, Some((build, "")))?
            }
            (Kind::AndroidJvm | Kind::GradleJvm, None) => {
                crate::adapter::android::check_tools(&mut cmd, root, &area, &job, None)?
            }
            (Kind::AndroidJvm | Kind::GradleJvm, Some(Environment::Gradle(build))) => {
                crate::adapter::android::check_tools(
                    &mut cmd,
                    root,
                    &area,
                    &job,
                    Some((vec![], *build.clone())),
                )?
            }
            (kind, None) if kind.is_node() => {
                crate::adapter::node::probe(&mut cmd, root, &area, &job, None)?
            }
            (kind, Some(Environment::Node(build))) if kind.is_node() && kind == build.adapter => {
                crate::adapter::node::probe(&mut cmd, root, &area, &job, Some(build))?
            }
            (Kind::Go, None) => crate::adapter::go::probe(&mut cmd, root, &area, &job, None)?,
            (Kind::Go, Some(Environment::Go(build))) => {
                crate::adapter::go::probe(&mut cmd, root, &area, &job, Some(build))?
            }
            (Kind::Flutter, None) => {
                crate::adapter::flutter::check_tools(&mut cmd, root, &area, &job, None)?
            }
            (Kind::Flutter, Some(Environment::Flutter(build))) => {
                crate::adapter::flutter::check_tools(
                    &mut cmd,
                    root,
                    &area,
                    &job,
                    Some((String::new(), build.clone())),
                )?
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
