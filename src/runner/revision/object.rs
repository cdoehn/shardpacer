//! Create exactly one loose commit in the new private view. Let Git verify
//! the object in the repository's own format before exposing the mount.
use super::*;
use std::io::Write;
use std::process::Stdio;

fn isolated_git(view: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.env_clear()
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .current_dir(view)
        .args(["--no-replace-objects", "--git-dir=."])
        .stderr(Stdio::null());
    cmd
}

pub(super) fn write(
    view: &Path,
    expected: &str,
    object: &crate::snapshot::CommitObject,
) -> Result<()> {
    let mut child = isolated_git(view)
        .args(["hash-object", "-t", "commit", "-w", "--stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let sent = child
        .stdin
        .take()
        .expect("piped commit")
        .write_all(&object.body);
    let output = child.wait_with_output()?;
    if sent.is_err()
        || !output.status.success()
        || output.stdout != format!("{expected}\n").as_bytes()
    {
        return Err(Error::Conflict(
            "Git commit object differs from bound snapshot".into(),
        ));
    }
    fs::write(view.join("shallow"), format!("{expected}\n"))?;
    if let Some(name) = &object.branch {
        let reference = format!("refs/heads/{name}");
        if !isolated_git(view)
            .args(["check-ref-format", &reference])
            .status()?
            .success()
        {
            return Err(Error::Invalid("invalid Git branch name".into()));
        }
        // Never interpret a branch name as a filesystem path.
        fs::write(
            view.join("packed-refs"),
            format!("{expected} {reference}\n"),
        )?;
        fs::write(view.join("HEAD"), format!("ref: {reference}\n"))?;
    }
    Ok(())
}
