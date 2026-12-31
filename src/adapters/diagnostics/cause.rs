//! Conservative, read-only interpretation of an individual failure summary.
//! No tool invocation or log access. Never copy a raw reason to an advisory.
use super::{identifier, sensitive};

pub(crate) const WRITE_FULL: &str = "runner storage write: ENOSPC";

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Cause<'a> {
    Storage,
    Namespace,
    Denied,
    Sandbox,
    Capacity,
    Program(&'a str),
    Library(&'a str),
    Module(&'a str),
}

impl Cause<'_> {
    pub(crate) fn advice(&self) -> String {
        match self {
            Self::Storage => "Runner write failed · no space left on device. Check free space and inodes on the runner.".into(),
            Self::Namespace => "Namespace creation failed · check namespace limits on the runner.".into(),
            Self::Denied => "Access denied · check permissions and isolation rules on the runner.".into(),
            Self::Sandbox => "Possible sandbox restriction · check the sandbox error in the attempt logs.".into(),
            Self::Capacity => "Resource limit reported · inspect the failing operation before assuming a full disk.".into(),
            Self::Program(name) => format!("Missing executable {name} · check the runner PATH and installation."),
            Self::Library(name) => format!("Missing shared library {name} · check the runner library search path."),
            Self::Module(name) => format!("Missing Python module {name} · check the selected Python environment."),
        }
    }
}

pub(crate) fn classify(reason: &str) -> Option<Cause<'_>> {
    if reason.is_empty()
        || reason.chars().take(crate::pytest::REASON_LIMIT).count() >= crate::pytest::REASON_LIMIT
    {
        return None;
    }
    let lower = reason.to_ascii_lowercase();
    let mentions = |words: &[&str]| words.iter().any(|w| lower.contains(w));
    let namespace = mentions(&["namespace", "unshare("]);
    if reason == WRITE_FULL {
        return Some(Cause::Storage);
    }
    if mentions(&[
        "permission denied",
        "operation not permitted",
        "no permissions to create",
        "read-only file system",
    ]) {
        return Some(Cause::Denied);
    }
    if mentions(&["enospc", "no space left on device"]) {
        return Some(if namespace {
            Cause::Namespace
        } else {
            Cause::Capacity
        });
    }
    if mentions(&[
        "bubblewrap support",
        "sandbox reported an error",
        "sandbox unavailable",
        "bwrap:",
    ]) {
        return Some(Cause::Sandbox);
    }
    if sensitive(reason) || reason.chars().any(char::is_control) {
        return None;
    }
    if let Some(name) = reason
        .strip_prefix("ModuleNotFoundError: No module named '")
        .and_then(|s| s.strip_suffix('\''))
        .filter(|n| identifier(n))
    {
        return Some(Cause::Module(name));
    }
    if let Some((_, tail)) = reason.split_once("error while loading shared libraries: ")
        && let Some(name) =
            tail.strip_suffix(": cannot open shared object file: No such file or directory")
        && identifier(name)
        && name.contains(".so")
    {
        return Some(Cause::Library(name));
    }
    if let Some(name) = reason
        .strip_suffix(": command not found")
        .and_then(|s| s.rsplit(": ").next())
        .filter(|n| identifier(n))
    {
        return Some(Cause::Program(name));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn enospc_needs_context() {
        for (text, expected) in [
            (WRITE_FULL, Cause::Storage),
            (
                "bwrap: Creating new namespace failed: ENOSPC",
                Cause::Namespace,
            ),
            (
                "unshare(CLONE_NEWUSER): No space left on device",
                Cause::Namespace,
            ),
            ("ENOSPC", Cause::Capacity),
            (
                "PermissionError: [Errno 13] Permission denied",
                Cause::Denied,
            ),
            (
                "Error: program or its sandbox reported an error",
                Cause::Sandbox,
            ),
        ] {
            assert_eq!(classify(text), Some(expected));
        }
    }

    #[test]
    fn components_come_from_specific_messages_only() {
        assert_eq!(
            classify("bash: render: command not found"),
            Some(Cause::Program("render"))
        );
        assert_eq!(
            classify("ModuleNotFoundError: No module named 'some.module'"),
            Some(Cause::Module("some.module"))
        );
        assert_eq!(
            classify(
                "tool: error while loading shared libraries: libimage.so.2: cannot open shared object file: No such file or directory"
            ),
            Some(Cause::Library("libimage.so.2"))
        );
        assert_eq!(
            classify("FileNotFoundError: [Errno 2] No such file or directory: 'input.txt'"),
            None
        );
    }
}
