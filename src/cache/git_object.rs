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
