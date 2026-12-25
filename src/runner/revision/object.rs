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
        .spawn()
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                Error::Missing("git is required on the runner for --git-commit-object".into())
            } else {
                error.into()
            }
        })?;
    let sent = child
        .stdin
        .take()
        .expect("piped commit")
        .write_all(&object.body);
    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err(Error::Conflict(
            "Git could not store the private commit object on the runner".into(),
        ));
    }
    sent?;
    if output.stdout != format!("{expected}\n").as_bytes() {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::CommitObject;

    #[test]
    fn git_object_view_rejects_bad_names_before_publishing_a_ref() {
        let d = tempfile::tempdir().unwrap();
        let body = b"tree 1234567890123456789012345678901234567890\nauthor Test <test@example.invalid> 1700000000 +0000\ncommitter Test <test@example.invalid> 1700000000 +0000\n\nexample\n".to_vec();
        let input = d.path().join("input");
        fs::write(&input, &body).unwrap();
        let view = d.path().join("view");
        fs::create_dir(&view).unwrap();
        for path in ["refs", "objects"] {
            fs::create_dir(view.join(path)).unwrap();
        }
        fs::write(view.join("HEAD"), format!("{}\n", "1".repeat(40))).unwrap();
        let raw = isolated_git(&view)
            .args(["hash-object", "-t", "commit"])
            .arg(input)
            .output()
            .unwrap();
        assert!(raw.status.success());
        let id = String::from_utf8(raw.stdout).unwrap();
        fs::write(view.join("HEAD"), &id).unwrap();
        for name in ["../outside", "main\nrefs/heads/extra", "main.lock"] {
            let metadata = CommitObject {
                body: body.clone(),
                branch: Some(name.into()),
            };
            assert!(matches!(
                write(&view, id.trim(), &metadata),
                Err(Error::Invalid(_))
            ));
            assert!(!view.join("packed-refs").exists());
            assert_eq!(fs::read_to_string(view.join("HEAD")).unwrap(), id);
        }
        let broken = CommitObject {
            body: b"invalid".to_vec(),
            branch: None,
        };
        let error = write(&view, id.trim(), &broken).unwrap_err();
        assert!(error.to_string().contains("could not store"), "{error}");
    }
}
