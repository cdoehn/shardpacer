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
            Self::Sandbox => "Possible sandbox restriction · check whether the test needs nested isolation.".into(),
            Self::Capacity => "Resource limit reported · inspect the failing operation before assuming a full disk.".into(),
            Self::Program(name) => format!("Missing executable {name} · check the runner PATH and installation."),
            Self::Library(name) => format!("Missing shared library {name} · check the runner library search path."),
            Self::Module(name) => format!("Missing Python module {name} · check the selected Python environment."),
        }
    }
}

pub(crate) fn infrastructure<'a>(phase: Option<&str>, reason: &'a str) -> Option<Cause<'a>> {
    // Only the runner's storage preparation can attest to the failed operation.
    if reason == WRITE_FULL && matches!(phase, Some("prepare" | "prepare_snapshot")) {
        return Some(Cause::Storage);
    }
    classify(reason)
}

pub(crate) fn complete(reason: &str) -> bool {
    !reason.trim().is_empty()
        && reason.chars().take(crate::pytest::REASON_LIMIT).count() < crate::pytest::REASON_LIMIT
        && !reason.ends_with("...")
        && !reason.ends_with('…')
}

pub(crate) fn classify(reason: &str) -> Option<Cause<'_>> {
    if !complete(reason) {
        return None;
    }
    let lower = reason.to_ascii_lowercase();
    let mentions = |words: &[&str]| words.iter().any(|w| lower.contains(w));
    if mentions(&[
        "permission denied",
        "operation not permitted",
        "no permissions to create",
        "read-only file system",
    ]) {
        return Some(Cause::Denied);
    }
    if mentions(&["enospc", "no space left on device"]) {
        let namespace = mentions(&[
            "new namespace",
            "create namespace",
            "creating namespace",
            "namespace creation",
            "unshare(",
            "max_user_namespaces",
            "unshare failed",
        ]);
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
    component(reason)
}

/// A FileNotFoundError alone can describe a missing input or working directory.
/// Match the failed CPython launch frame, its executable and the exact exception.
/// Never return a string taken from the traceback.
pub(crate) fn pytest<'a>(reason: &'a str, details: Option<&str>) -> Option<Cause<'a>> {
    if let Some(cause) = classify(reason) {
        return Some(cause);
    }
    let name = reason
        .strip_prefix("FileNotFoundError: [Errno 2] No such file or directory: '")?
        .strip_suffix('\'')?;
    if !safe_component(name) || sensitive(reason) {
        return None;
    }
    let trace = details?;
    let mut lines = trace.lines().rev().map(str::trim).filter(|l| !l.is_empty());
    let last = lines.next()?.strip_suffix(": FileNotFoundError")?;
    let (path, number) = last.rsplit_once(':')?;
    if !path.ends_with("/subprocess.py")
        || number.parse::<u32>().is_err()
        || lines.next()?.strip_prefix("E ")?.trim() != reason
        || !lines
            .next()?
            .strip_prefix('>')?
            .trim()
            .starts_with("raise child_exception_type(")
    {
        return None;
    }
    // Only the final frame's argument list counts, never strings in the test source.
    let args = trace.rsplit_once("self = <Popen:")?.1;
    let (args, _) = args.split_once("def _execute_child(")?;
    let executable = format!("executable = b'{name}'");
    let matches = |field: &str| {
        args.lines().any(|line| {
            line.trim()
                .split(", ")
                .any(|s| s.trim_end_matches(',') == field)
        })
    };
    (matches(&executable) && matches("cwd = None")).then_some(Cause::Program(name))
}

fn safe_component(name: &str) -> bool {
    identifier(name)
        && name.as_bytes()[0].is_ascii_alphanumeric()
        && name.as_bytes()[name.len() - 1].is_ascii_alphanumeric()
        && !name.contains("..")
}

fn component(reason: &str) -> Option<Cause<'_>> {
    if let Some(name) = reason
        .strip_prefix("ModuleNotFoundError: No module named '")
        .and_then(|s| s.strip_suffix('\''))
        && safe_component(name)
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.'))
    {
        return Some(Cause::Module(name));
    }
    let loader = reason.strip_prefix("OSError: ").or_else(|| {
        reason
            .split_once("error while loading shared libraries: ")
            .map(|(_, tail)| tail)
    });
    if let Some(tail) = loader
        && let Some(name) =
            tail.strip_suffix(": cannot open shared object file: No such file or directory")
        && safe_component(name)
        && let Some((base, suffix)) = name.split_once(".so")
        && !base.is_empty()
        && (suffix.is_empty()
            || suffix
                .strip_prefix('.')
                .is_some_and(|s| s.split('.').all(|v| v.parse::<u32>().is_ok())))
    {
        return Some(Cause::Library(name));
    }
    // A shell's 'not found' differs from an arbitrary missing file.
    let command = if let Some(prefix) = reason.strip_suffix(": command not found") {
        prefix.rsplit(": ").next()?
    } else {
        let line = reason.strip_suffix(": not found")?;
        let (shell, rest) = line.split_once(": ")?;
        if !matches!(shell, "sh" | "/bin/sh" | "dash" | "/bin/dash") {
            return None;
        }
        let (line_number, name) = rest.split_once(": ")?;
        line_number.parse::<usize>().ok()?;
        name
    };
    safe_component(command).then_some(Cause::Program(command))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn enospc_needs_context() {
        for (text, expected) in [
            (WRITE_FULL, Cause::Capacity),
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

    #[test]
    fn only_a_runner_storage_failure_confirms_the_operation() {
        assert_eq!(
            infrastructure(Some("prepare"), WRITE_FULL),
            Some(Cause::Storage)
        );
        assert_eq!(
            infrastructure(Some("runner_execution"), WRITE_FULL),
            Some(Cause::Capacity)
        );
        assert_eq!(
            infrastructure(Some("prepare"), "ENOSPC"),
            Some(Cause::Capacity)
        );
    }

    #[test]
    fn do_not_expose_secrets_paths_or_incomplete_names() {
        assert_eq!(
            classify("/bin/sh: 1: git: not found"),
            Some(Cause::Program("git"))
        );
        for reason in [
            "config.txt: not found",
            "bash: ../local: command not found",
            "bash: --config: command not found",
            "ModuleNotFoundError: No module named 'api_key'",
            "ModuleNotFoundError: No module named 'unfinished",
            "ModuleNotFoundError: No module named 'foo..bar'",
            "ModuleNotFoundError: No module named 'foo...' ",
            "ModuleNotFoundError: No module named 'x\x1b[31m'",
            "secret=abc\nsh: 1: show: not found",
            "user:password@host: mytask: command not found",
            "a: error while loading shared libraries: name.source: cannot open shared object file: No such file or directory",
            &format!(
                "{}: hidden: command not found",
                "a".repeat(crate::pytest::REASON_LIMIT)
            ),
        ] {
            assert_eq!(classify(reason), None, "{reason:?}");
        }
    }
}

#[cfg(test)]
mod python_tests {
    use super::*;
    #[test]
    fn python_components_require_matching_safe_evidence() {
        let reason = "FileNotFoundError: [Errno 2] No such file or directory: 'draw-img'";
        let trace = format!(
            "self = <Popen: returncode: 255 args: ['draw-img']>\nargs = ['draw-img'], executable = b'draw-img', preexec_fn = None\nclose_fds = True, cwd = None, env = None\n    def _execute_child(self, args, executable, preexec_fn, close_fds,\n>    raise child_exception_type(errno_num, err_msg, err_filename)\nE     {reason}\n\n/usr/lib/python3.12/subprocess.py:1955: FileNotFoundError"
        );
        assert_eq!(
            pytest(reason, Some(&trace)),
            Some(Cause::Program("draw-img"))
        );
        assert_eq!(pytest(reason, None), None);
        for (old, new) in [
            ("cwd = None", "cwd = 'assets'"),
            ("b'draw-img'", "b'other'"),
            ("subprocess.py", "custom.py"),
            (":1955:", ":x:"),
            ("E     ", ""),
            ("raise child_exception_type(", "raise RuntimeError("),
        ] {
            assert_eq!(pytest(reason, Some(&trace.replace(old, new))), None);
        }
        let library =
            "OSError: libimage.so.2: cannot open shared object file: No such file or directory";
        assert_eq!(classify(library), Some(Cause::Library("libimage.so.2")));
        for name in [
            "token", "x/secret", "../image", "/bin/sh", "$(id)", "x\ny", "--flag", "x'bad",
        ] {
            assert_eq!(
                pytest(
                    &reason.replace("draw-img", name),
                    Some(&trace.replace("draw-img", name))
                ),
                None
            );
            assert_eq!(classify(&library.replace("libimage", name)), None);
        }
        assert_eq!(classify(&library.replace(".so.2", ".txt")), None);
    }
}
