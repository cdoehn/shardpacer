//! Explain missing build inputs. Never change which Git data is exposed.
use super::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Missing {
    Revision,
    Commit,
}

impl Missing {
    pub(super) fn detect(line: &str, revision: Option<&str>) -> Option<Self> {
        let line = line.trim();
        if matches!(
            line,
            "No .git directory found!"
                | "No .git directory found"
                | "fatal: not a git repository"
                | "fatal: not a git repository (or any of the parent directories): .git"
        ) || line.starts_with("fatal: not a git repository (or any parent up to mount point /")
        {
            return Some(Self::Revision);
        }
        // Some build tools only report the missing object's ID. It must
        // match the exact revision the runner exposed to this invocation.
        if matches!(
            line,
            "fatal: bad object HEAD"
                | "fatal: Not a valid object name HEAD"
                | "fatal: invalid object name 'HEAD'."
        ) || revision.is_some_and(|id| {
            matches!(id.len(), 40 | 64)
                && id.bytes().all(|c| c.is_ascii_hexdigit())
                && ["Missing unknown ", "Missing commit ", "fatal: bad object "]
                    .iter()
                    .any(|prefix| line.strip_prefix(prefix) == Some(id))
        }) {
            return Some(Self::Commit);
        }
        None
    }

    pub(super) fn advice(&self) -> &'static str {
        match self {
            Self::Revision => {
                "Git metadata missing. Use a pinned Git snapshot with --git-revision for test list and batch submit to expose only a read-only HEAD."
            }
            Self::Commit => {
                "Git commit unavailable. For test list and batch submit, --git-revision alone exposes a read-only HEAD. Add --git-commit-object only if the build needs the verified commit, including its author and message. This does not expose history or remotes."
            }
        }
    }
}
