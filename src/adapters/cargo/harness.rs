//! The adapter handles Cargo machine messages and the stable libtest text interface.
use super::*;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::time::Instant;

pub(super) struct Harness {
    binary: PathBuf,
    package_dir: PathBuf,
}

fn version(program: &str, flag: &str) -> Result<String> {
    let out = Command::new(program).arg(flag).output()?;
    if !out.status.success() {
        return Err(Error::Invalid(format!(
            "{program}: {}",
            String::from_utf8_lossy(&out.stderr)
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

pub(super) fn tools(expected: Option<&Build>) -> Result<Build> {
    let rustc = version(RUSTC, "-vV")?;
    let target = rustc
        .lines()
        .find_map(|s| s.strip_prefix("host: "))
        .filter(|s| s.contains("-linux-"))
        .ok_or_else(|| Error::Invalid("expected a Linux Rust host".into()))?
        .to_owned();
    let build = Build {
        cargo: version(CARGO, "--version")?,
        rustc,
        target,
        profile: "test".into(),
        lock_sha256: None,
    };
    if let Some(old) = expected
        && (old.cargo != build.cargo
            || old.rustc != build.rustc
            || old.target != build.target
            || old.profile != build.profile)
    {
        return Err(Error::Conflict(
            "Cargo toolchain or target differs from discovery".into(),
        ));
    }
    Ok(build)
}

pub(super) fn compile(
    expected: Option<&Build>,
    phase: &mut PhaseTotal,
) -> Result<(Build, BTreeMap<Target, Harness>)> {
    let mut build = tools(expected)?;
    let targets = phase.time(|| build_workspace(&build))?;
    build.lock_sha256 = match fs::read("Cargo.lock") {
        Ok(lock) => Some(digest(&lock)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    Ok((build, targets))
}

fn build_workspace(build: &Build) -> Result<BTreeMap<Target, Harness>> {
    let mut child = Command::new(CARGO)
        .args([
            "test",
            "--workspace",
            "--no-run",
            "--profile",
            &build.profile,
            "--target",
            &build.target,
            "--message-format=json",
        ])
        .stdout(Stdio::piped())
        .spawn()?;
    let input = BufReader::new(child.stdout.take().unwrap());
    let mut targets = BTreeMap::new();
    for line in input.lines() {
        let line = line?;
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            eprintln!("{line}");
            continue;
        };
        if let Some(s) = message["message"]["rendered"].as_str() {
            eprint!("{s}");
        }
        if message["reason"] != "compiler-artifact"
            || message["profile"]["test"] != true
            || message["executable"].is_null()
        {
            continue;
        }
        let key = Target {
            package: serde_json::from_value(message["package_id"].clone())?,
            kind: serde_json::from_value(message["target"]["kind"].clone())?,
            target: serde_json::from_value(message["target"]["name"].clone())?,
        };
        // Cargo can mark example and benchmark artifacts as test harnesses.
        // Prepare them with the workspace, but never expand our test selection.
        if key
            .kind
            .iter()
            .any(|kind| matches!(kind.as_str(), "example" | "bench"))
        {
            continue;
        }
        let binary: PathBuf = serde_json::from_value(message["executable"].clone())?;
        let manifest: PathBuf = serde_json::from_value(message["manifest_path"].clone())?;
        let package_dir = manifest
            .parent()
            .ok_or_else(|| Error::Invalid("missing package root".into()))?
            .to_owned();
        if targets
            .insert(
                key,
                Harness {
                    binary,
                    package_dir,
                },
            )
            .is_some()
        {
            return Err(Error::Conflict("ambiguous Cargo target".into()));
        }
    }
    if !child.wait()?.success() {
        return Err(Error::Invalid(
            "Cargo could not build the submitted test programs".into(),
        ));
    }
    Ok(targets)
}

impl Harness {
    fn command(&self) -> Command {
        let mut cmd = Command::new(&self.binary);
        cmd.current_dir(&self.package_dir)
            .args(["--format", "terse"]);
        if let Some(deps) = self.binary.parent() {
            cmd.env("LD_LIBRARY_PATH", deps);
        }
        cmd
    }
    fn list(&self, ignored: bool, phase: &mut PhaseTotal) -> Result<BTreeSet<String>> {
        let mut cmd = self.command();
        cmd.arg("--list");
        if ignored {
            cmd.arg("--ignored");
        }
        let out = phase.time(|| cmd.stderr(Stdio::inherit()).output())?;
        if !out.status.success() {
            return Err(Error::Invalid(format!(
                "listing {} failed",
                self.binary.display()
            )));
        }
        let mut tests = BTreeSet::new();
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            if let Some(name) = line.strip_suffix(": test")
                && !tests.insert(name.to_owned())
            {
                return Err(Error::Conflict("ambiguous libtest name".into()));
            }
        }
        Ok(tests)
    }
    pub(super) fn tests(&self, phase: &mut PhaseTotal) -> Result<BTreeSet<String>> {
        let mut tests = self.list(false, phase)?;
        if !tests.is_empty() {
            for name in self.list(true, phase)? {
                tests.remove(&name);
            }
        }
        Ok(tests)
    }
    pub(super) fn run(
        &self,
        name: &str,
        selector: &str,
        calls: &mut NativeCalls,
    ) -> Result<(Outcome, u64)> {
        // Never turn a zero-match exit code into a passing test.
        if !self.tests(&mut calls.discovery)?.contains(name) {
            return Err(Error::Conflict("exact Cargo test unavailable".into()));
        }
        let mut events = File::create(EVENTS)?;
        let event = |file: &mut File, kind: &str| {
            writeln!(
                file,
                "{}",
                json!({"version":1,"type":kind,"nodeid":selector})
            )
        };
        let start = Instant::now();
        let mut child = self
            .command()
            .args(["--exact", name])
            .stdout(Stdio::piped())
            .spawn()?;
        event(&mut events, "started")?;
        let mut summary = None;
        let mut output = std::io::stdout().lock();
        let mut input = BufReader::new(child.stdout.take().unwrap());
        let mut line = Vec::new();
        while input.read_until(b'\n', &mut line)? != 0 {
            output.write_all(&line)?;
            if line.starts_with(b"test result: ") {
                summary = Some(std::mem::take(&mut line));
            }
            line.clear();
        }
        let status = child.wait()?;
        let nanos = u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX);
        calls.execution.add(Some(nanos));
        event(&mut events, "member_closed")?;
        Ok((outcome(status.code(), summary.as_deref())?, nanos))
    }
}

fn outcome(code: Option<i32>, summary: Option<&[u8]>) -> Result<Outcome> {
    match (code, summary) {
        (Some(0), Some(s)) if s.starts_with(b"test result: ok. 1 passed; 0 failed;") => {
            Ok(Outcome::Passed)
        }
        (Some(101), Some(s)) if s.starts_with(b"test result: FAILED. 0 passed; 1 failed;") => {
            Ok(Outcome::Failed)
        }
        _ => Err(Error::Conflict(format!(
            "incomplete Rust test result (exit code {code:?})"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_successful_exit_alone_cannot_confirm_a_test() {
        let passed = b"test result: ok. 1 passed; 0 failed; 0 ignored";
        let failed = b"test result: FAILED. 0 passed; 1 failed; 0 ignored";
        assert_eq!(outcome(Some(0), Some(passed)).unwrap(), Outcome::Passed);
        assert_eq!(outcome(Some(101), Some(failed)).unwrap(), Outcome::Failed);
        assert!(
            outcome(
                Some(0),
                Some(b"test result: ok. 0 passed; 0 failed; 0 ignored")
            )
            .is_err()
        );
        assert!(outcome(Some(0), Some(failed)).is_err());
        assert!(outcome(None, Some(passed)).is_err());
        assert!(outcome(Some(0), None).is_err());
    }
}
