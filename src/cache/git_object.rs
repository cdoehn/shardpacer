//! An opt-in commit body belongs to a single immutable source snapshot.
//! No checkout, local configuration or parent object is transferred with it.
use super::{Deserialize, Path, Result, Serialize, digest, git};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct CommitObject {
    pub body: Vec<u8>,
    pub branch: Option<String>,
}

impl CommitObject {
    pub(super) fn capture(repo: &Path, revision: &str) -> Result<Self> {
        let body = git(repo, &["cat-file", "commit", revision])?;
        let heads = git(
            repo,
            &[
                "for-each-ref",
                "--format=%(objectname)%09%(refname)",
                "refs/heads/",
            ],
        )?;
        let mut matches = heads.split(|b| *b == b'\n').filter_map(|line| {
            line.strip_prefix(revision.as_bytes())?
                .strip_prefix(b"\trefs/heads/")
        });
        // A detached checkout can still have exactly one local branch pointing
        // at the object. Never infer a name from HEAD, a tag or a remote ref.
        let branch = match (matches.next(), matches.next()) {
            (Some(name), None) => std::str::from_utf8(name).ok().map(str::to_owned),
            _ => None,
        };
        Ok(Self { body, branch })
    }

    pub(super) fn cache_key(&self, source: &str, revision: &str) -> Result<String> {
        Ok(digest(&serde_json::to_vec(&(
            "git-object/v1",
            source,
            revision,
            self,
        ))?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::capture_build;
    use std::fs;

    #[test]
    fn git_object_view_is_a_separate_immutable_binding() {
        let d = tempfile::tempdir().unwrap();
        let repo = d.path().join("repo");
        let store = d.path().join("store");
        fs::create_dir(&repo).unwrap();
        git(&repo, &["init", "-b", "main", "-q"]).unwrap();
        fs::write(repo.join("file"), "same source").unwrap();
        git(&repo, &["add", "file"]).unwrap();
        git(
            &repo,
            &[
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@localhost",
                "commit",
                "-qm",
                "sample",
            ],
        )
        .unwrap();
        let capture = |enabled| capture_build(&store, &repo, "HEAD", enabled).unwrap();
        let plain = capture(false);
        let object = capture(true);
        assert!(plain.manifest.commit_object.is_none());
        assert_ne!(plain.id, object.id);
        assert_eq!(plain.commit().unwrap(), object.commit().unwrap());
        assert_eq!(
            object.manifest.commit_object.as_ref().unwrap().body,
            git(&repo, &["cat-file", "commit", "HEAD"]).unwrap()
        );
        let keys = object.manifest.revision_keys().unwrap();
        assert_eq!(keys.len(), 1);
        assert!(store.join("revisions").join(&keys[0]).is_file());
        assert!(!plain.manifest.revision_keys().unwrap().contains(&keys[0]));
        git(&repo, &["branch", "-m", "next"]).unwrap();
        let fresh = capture(true);
        assert_ne!(fresh.id, object.id);
        assert_eq!(
            fresh
                .manifest
                .commit_object
                .as_ref()
                .unwrap()
                .branch
                .as_deref(),
            Some("next")
        );
        assert_eq!(
            object
                .manifest
                .commit_object
                .as_ref()
                .unwrap()
                .branch
                .as_deref(),
            Some("main")
        );
        assert_eq!(plain.id, capture(false).id);
        for tamper_body in [true, false] {
            let mut changed = object.clone();
            let metadata = changed.manifest.commit_object.as_mut().unwrap();
            if tamper_body {
                metadata.body.push(b'X');
            } else {
                metadata.branch = Some("next".into());
            }
            assert!(changed.check().is_err());
        }
    }
}
