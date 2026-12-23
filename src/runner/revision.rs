//! Opt-in Git metadata is generated outside the shared checkout. No Git
//! directory, refs, credentials, hooks or objects are copied from the caller.
use super::{Job, sandbox, source_cache};
use crate::{Error, Result, domain::SnapshotId, snapshot::Snapshot};
use std::fs;
use std::path::Path;
use std::process::Command;

impl Job {
    pub(crate) fn mount_revision(
        &self,
        cmd: &mut Command,
        root: &Path,
        area: &Path,
        snapshot: &SnapshotId,
    ) -> Result<()> {
        let Some(expected) = self.git_revision.as_deref() else {
            return Ok(());
        };
        if self.checkout != source_cache::tree(root, snapshot)? {
            return Err(Error::Conflict(
                "Git view needs the verified snapshot checkout".into(),
            ));
        }
        let stored = Snapshot::load(&root.join("code-cache/snapshots"), snapshot)?;
        if stored.commit()? != expected {
            return Err(Error::Conflict(
                "Git revision differs from bound snapshot".into(),
            ));
        }
        match fs::symlink_metadata(self.checkout.join(".git")) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
            Ok(_) => return Err(Error::Conflict("snapshot already contains .git".into())),
        }
        let view = area.join("revision");
        sandbox::create_private(&view)?;
        for dir in ["objects", "refs"] {
            sandbox::create_private(&view.join(dir))?;
        }
        fs::write(view.join("HEAD"), format!("{expected}\n"))?;
        if expected.len() == 64 {
            fs::write(
                view.join("config"),
                "[core]\n\trepositoryformatversion = 1\n[extensions]\n\tobjectFormat = sha256\n",
            )?;
        }
        cmd.arg("--ro-bind").arg(view).arg("/work/.git").args([
            "--setenv",
            "GIT_CONFIG_NOSYSTEM",
            "1",
            "--setenv",
            "GIT_CONFIG_GLOBAL",
            "/dev/null",
        ]);
        Ok(())
    }
}
