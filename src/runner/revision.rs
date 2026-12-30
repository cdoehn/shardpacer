//! Opt-in Git metadata is generated outside the shared checkout. No Git
//! directory, credentials, hooks or unrelated objects are copied from the caller.
mod object;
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
        let dir = root.join("code-cache/snapshots").join(snapshot.as_str());
        if self.checkout != source_cache::tree(root, snapshot)?
            || !fs::symlink_metadata(&dir)?.is_dir()
            || !fs::symlink_metadata(&self.checkout)?.is_dir()
            || !fs::symlink_metadata(dir.join("manifest"))?.is_file()
        {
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
        create_view(&view, expected)?;
        if let Some(object) = &stored.manifest.commit_object {
            object::write(&view, expected, object)?;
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

// Start with an ID-only view in the snapshot's object format. Both modes
// use the same empty, private repository and the same read-only mount.
fn create_view(view: &Path, expected: &str) -> Result<()> {
    sandbox::create_private(view)?;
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
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        adapter::Kind,
        domain::digest,
        snapshot::{Manifest, Member},
    };
    use std::os::unix::fs::symlink;
    use std::path::PathBuf;

    fn fixture(root: &Path, commit: &str) -> (Job, Snapshot) {
        let manifest = Manifest {
            commit_object: None,
            source: "fixture".into(),
            revision: commit.into(),
            files: [(
                "build".into(),
                Member {
                    mode: 0o100644,
                    digest: digest(b"x"),
                    length: 1,
                },
            )]
            .into(),
        };
        let id = digest(&serde_json::to_vec(&manifest).unwrap())
            .try_into()
            .unwrap();
        let snapshot = Snapshot { id, manifest };
        let checkout = source_cache::tree(root, &snapshot.id).unwrap();
        fs::create_dir_all(&checkout).unwrap();
        fs::write(
            checkout.with_file_name("manifest"),
            serde_json::to_vec(&snapshot).unwrap(),
        )
        .unwrap();
        (
            Job {
                gradle_selection: None,
                git_revision: Some(commit.into()),
                adapter: Kind::Ctest,
                checkout,
                python: PathBuf::from("native"),
            },
            snapshot,
        )
    }

    #[test]
    fn wire_view_adds_only_the_commit_and_preserves_legacy_jobs() {
        let tmp = tempfile::tempdir().unwrap();
        let commit = "b".repeat(64);
        let (mut job, _) = fixture(tmp.path(), &commit);
        let mut enabled = serde_json::to_value(&job).unwrap();
        assert_eq!(
            enabled
                .as_object_mut()
                .unwrap()
                .remove("git_revision")
                .unwrap(),
            commit
        );
        job.git_revision = None;
        assert_eq!(enabled, serde_json::to_value(&job).unwrap());
        assert!(
            serde_json::from_value::<Job>(enabled)
                .unwrap()
                .git_revision
                .is_none()
        );
    }

    #[test]
    fn refuses_unbound_revision_and_tampered_snapshot_before_mount() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        for commit in [
            "WORKTREE",
            "0123456",
            &"0".repeat(40),
            &"z".repeat(40),
            &"a".repeat(40),
        ] {
            let (mut job, mut snapshot) = fixture(root, commit);
            let mut cmd = Command::new("bwrap");
            if commit.starts_with('a') {
                job.git_revision = Some("b".repeat(40).into());
                assert!(
                    job.mount_revision(&mut cmd, root, root, &snapshot.id)
                        .is_err()
                );
                snapshot.manifest.revision = "b".repeat(40);
                fs::write(
                    job.checkout.with_file_name("manifest"),
                    serde_json::to_vec(&snapshot).unwrap(),
                )
                .unwrap();
            }
            assert!(
                job.mount_revision(&mut cmd, root, root, &snapshot.id)
                    .is_err()
            );
            assert_eq!(cmd.get_args().len(), 0);
            assert!(!root.join("revision").exists());
        }
    }

    #[test]
    fn rejects_foreign_checkouts_and_metadata_links() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let (mut job, snapshot) = fixture(root, &"a".repeat(40));
        let reject = |job: &Job| {
            assert!(matches!(
                job.mount_revision(&mut Command::new("bwrap"), root, root, &snapshot.id),
                Err(Error::Conflict(_))
            ));
            assert!(!root.join("revision").exists());
        };
        let checkout = job.checkout.clone();
        job.checkout = root.to_owned();
        reject(&job);
        job.checkout = checkout.clone();
        for path in [
            checkout.join(".git"),
            checkout.with_file_name("manifest"),
            checkout.clone(),
            checkout.parent().unwrap().to_owned(),
        ] {
            let saved = root.join("saved");
            if path.exists() {
                fs::rename(&path, &saved).unwrap();
            }
            symlink(&saved, &path).unwrap();
            reject(&job);
            fs::remove_file(&path).unwrap();
            if saved.exists() {
                fs::rename(&saved, &path).unwrap();
            }
        }
    }

    #[test]
    fn git_object_view_rejects_another_commit_even_in_a_consistent_manifest() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let (mut job, mut snapshot) = fixture(root, &"a".repeat(40));
        snapshot.manifest.commit_object=Some(crate::snapshot::CommitObject{
            body:b"tree 1234567890123456789012345678901234567890\nauthor Test <test@example.invalid> 1700000000 +0000\ncommitter Test <test@example.invalid> 1700000000 +0000\n\nforeign\n".to_vec(),
            branch:None,
        });
        snapshot.id = digest(&serde_json::to_vec(&snapshot.manifest).unwrap())
            .try_into()
            .unwrap();
        job.checkout = source_cache::tree(root, &snapshot.id).unwrap();
        fs::create_dir_all(&job.checkout).unwrap();
        fs::write(
            job.checkout.with_file_name("manifest"),
            serde_json::to_vec(&snapshot).unwrap(),
        )
        .unwrap();
        snapshot.check().unwrap();
        let mut cmd = Command::new("bwrap");
        let failed = job
            .mount_revision(&mut cmd, root, root, &snapshot.id)
            .unwrap_err();
        assert!(
            failed.to_string().contains("Git commit object differs"),
            "{failed}"
        );
        assert_eq!(cmd.get_args().len(), 0);
    }
}
