//! Test processes can report imports, but cannot publish executable bytes. Compile
//! the observed modules from the pinned, immutable source using a clean interpreter.
use super::{agent, sandbox, source_cache};
use crate::domain::{SnapshotId, is_digest};
use crate::{Result, service};
use serde::Deserialize;
use shardpacer_cache_format as cache_format;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Deserialize)]
pub(crate) struct Import {
    profile: String,
    source: PathBuf,
    hit: bool,
    #[serde(default)]
    compiled: bool,
    candidate: Option<PathBuf>,
    #[serde(default)]
    optimize: u8,
    rewrite: Option<String>,
    #[serde(default)]
    assertion_pass: bool,
}

pub(crate) struct Cache<'a> {
    root: &'a Path,
    source: &'a Path,
    directory: PathBuf,
}

impl<'a> Cache<'a> {
    pub fn mount(
        root: &'a Path,
        source: &'a Path,
        id: &SnapshotId,
        cmd: &mut Command,
    ) -> Result<Option<Self>> {
        if !is_digest(id.as_str()) || source_cache::tree(root, id)? != source {
            return Ok(None);
        }
        let directory = source.with_file_name("bytecode");
        if let Err(error) =
            service::create_state(&directory).and_then(|_| sweep_publications(&directory))
        {
            eprintln!("optional snapshot bytecode: {error}");
            return Ok(None);
        }
        cmd.arg("--ro-bind")
            .arg(&directory)
            .arg("/run/shardpacer/bytecode")
            .args(["--setenv", "SHARDPACER_BYTECODE_SNAPSHOT", id.as_str()]);
        Ok(Some(Self {
            root,
            source,
            directory,
        }))
    }

    pub fn finish(&self, area: &Path, python: &Path, imports: &[Import]) -> Result<()> {
        if imports.is_empty() {
            return Ok(());
        }
        let db = agent::database(self.root)?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS snapshot_bytecode_stats (
            id INTEGER PRIMARY KEY CHECK(id=1), hits INTEGER NOT NULL,
            misses INTEGER NOT NULL, recompilations INTEGER NOT NULL)",
        )?;
        let mut groups = BTreeMap::<(&str, u8), BTreeMap<&Path, &Path>>::new();
        let mut rewrites = BTreeMap::<(&str, u8, bool), BTreeMap<&Path, &str>>::new();
        let mut hits = 0i64;
        let mut misses = 0i64;
        let mut compiled = 0i64;
        for entry in imports {
            hits += i64::from(entry.hit);
            misses += i64::from(!entry.hit);
            compiled += i64::from(entry.compiled);
            let Some(source) = cache_format::source_path(&entry.source) else {
                continue;
            };
            let Some(pyc) = entry
                .candidate
                .as_ref()
                .and_then(|p| p.strip_prefix("/work").ok())
            else {
                continue;
            };
            let source_parent = source.parent().expect("relative module file");
            if !entry.compiled
                || !is_digest(&entry.profile)
                || entry.optimize > 2
                || !pyc.components().all(|c| matches!(c, Component::Normal(_)))
                || pyc.parent() != Some(source_parent.join("__pycache__").as_path())
                || pyc.extension().is_none_or(|e| e != "pyc")
            {
                continue;
            }
            // Only admit regular output from this attempt and verified source inside the snapshot.
            let source_path = self.source.join(source);
            let private = area.join("upper").join(pyc);
            if !source_path
                .canonicalize()
                .is_ok_and(|p| p.starts_with(self.source) && p.is_file())
                || !private
                    .canonicalize()
                    .is_ok_and(|p| p.starts_with(area.join("upper")) && p.is_file())
            {
                continue;
            }
            if let Some(hash) = &entry.rewrite {
                if is_digest(hash) {
                    rewrites
                        .entry((&entry.profile, entry.optimize, entry.assertion_pass))
                        .or_default()
                        .insert(source, hash);
                }
                continue;
            }
            groups
                .entry((&entry.profile, entry.optimize))
                .or_default()
                .insert(source, pyc);
        }
        db.execute(
            "INSERT INTO snapshot_bytecode_stats VALUES(1,?1,?2,?3)
            ON CONFLICT(id) DO UPDATE SET hits=hits+excluded.hits,
            misses=misses+excluded.misses,recompilations=recompilations+excluded.recompilations",
            [hits, misses, compiled],
        )?;
        for ((profile, optimize), files) in groups {
            self.publish(area, python, profile, optimize, &files)?;
        }
        for ((profile, optimize, assertion_pass), files) in rewrites {
            self.publish_rewrites(area, python, profile, optimize, assertion_pass, files)?;
        }
        Ok(())
    }

    fn publish_rewrites(
        &self,
        attempt: &Path,
        python: &Path,
        profile: &str,
        optimize: u8,
        assertion_pass: bool,
        files: BTreeMap<&Path, &str>,
    ) -> Result<()> {
        let temp = tempfile::Builder::new()
            .prefix("rewrite-")
            .tempdir_in(attempt)?;
        let area = temp.path().join("compiler");
        sandbox::create(&area)?;
        let run = (|| -> Result<()> {
            let jobs = temp.path().join("rewrite.json");
            let origins: BTreeMap<_, _> = files
                .iter()
                .map(|(rel, digest)| (Path::new("/work").join(rel), digest))
                .collect();
            serde_json::to_writer(File::create(&jobs)?, &origins)?;
            let mut cmd = sandbox::command(&area, self.source)?;
            crate::pytest::mount_environment(&mut cmd, &area, python)?;
            cmd.arg("--ro-bind")
                .arg(jobs)
                .arg("/run/shardpacer/rewrite.json")
                .args([
                    "--setenv",
                    "PYTEST_DISABLE_PLUGIN_AUTOLOAD",
                    "1",
                    "--setenv",
                    "SHARDPACER_COMPILE_REWRITES",
                    "1",
                    "--chdir",
                    "/tmp",
                    "--remount-ro",
                    "/",
                    "--",
                ])
                .arg(python);
            if optimize == 1 {
                cmd.arg("-O");
            } else if optimize == 2 {
                cmd.arg("-OO");
            }
            let status = cmd
                .args([
                    "-m",
                    "pytest",
                    "-p",
                    "_shardpacer_pytest",
                    "--noconftest",
                    "--assert=plain",
                    "--rootdir=/tmp",
                    "-c",
                    "/dev/null",
                    "-o",
                ])
                .arg(format!("enable_assertion_pass_hook={assertion_pass}"))
                .arg("/tmp")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()?;
            if status.success() {
                for source in files.keys() {
                    let name = cache_format::entry_name(source);
                    self.publish_file(profile, source, &area.join("artifacts").join(name))?;
                }
            }
            Ok(())
        })();
        sandbox::remove_tree(temp.path())?;
        run
    }

    fn publish_file(&self, profile: &str, source: &Path, output: &Path) -> Result<()> {
        let Ok(bytes) = fs::read(output) else {
            return Ok(());
        };
        if !cache_format::checked_hash_bytecode(&bytes) {
            return Ok(());
        }
        let path = cache_format::entry(&self.directory, profile, source);
        let parent = path.parent().expect("cache profile");
        service::create_state(parent)?;
        let seal = cache_format::seal(profile, source, &bytes);
        let mut compiled = File::options().append(true).open(output)?;
        compiled.write_all(&seal)?;
        compiled.sync_all()?;
        drop(compiled);
        match fs::rename(output, &path) {
            Ok(()) => (),
            Err(e) if e.kind() == ErrorKind::CrossesDevices => {
                let staging = self.directory.join(".publishing");
                service::create_state(&staging)?;
                let _gate = PublicationGate::writer(&staging)?;
                let mut file = tempfile::Builder::new()
                    .prefix("pending-")
                    .tempfile_in(&staging)?;
                file.write_all(&bytes)?;
                file.write_all(&seal)?;
                file.as_file().sync_all()?;
                file.persist(&path).map_err(|e| e.error)?;
            }
            Err(e) => return Err(e.into()),
        }
        File::open(parent)?.sync_all()?;
        Ok(())
    }

    fn publish(
        &self,
        attempt: &Path,
        python: &Path,
        profile: &str,
        optimize: u8,
        files: &BTreeMap<&Path, &Path>,
    ) -> Result<()> {
        let temp = tempfile::Builder::new()
            .prefix("bytecode-")
            .tempdir_in(attempt)?;
        let area = temp.path().join("compiler");
        sandbox::create(&area)?;
        let run = (|| -> Result<()> {
            let inputs: Vec<_> = files.keys().copied().collect();
            for batch in inputs.chunks(32) {
                let mut cmd = sandbox::command(&area, self.source)?;
                sandbox::bind_interpreter(&mut cmd, python)?;
                let status = cmd
                    .args(["--chdir", "/", "--remount-ro", "/", "--"])
                    .arg(python)
                    .args([
                        "-I",
                        "-S",
                        "-m",
                        "compileall",
                        "-q",
                        "-q",
                        "-f",
                        "--invalidation-mode",
                        "checked-hash",
                        "-o",
                    ])
                    .arg(optimize.to_string())
                    .arg("--")
                    .args(batch.iter().map(|p| Path::new("/work").join(p)))
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()?;
                if !status.success() {
                    continue;
                }
                for source in batch {
                    let output = area.join("upper").join(files[source]);
                    self.publish_file(profile, source, &output)?;
                }
            }
            Ok(())
        })();
        sandbox::remove_tree(temp.path())?;
        run
    }
}

// flock belongs to the open file description, which a concurrent fork can
// inherit. Explicit unlock ends the critical section even while a child still
// has a copy of the descriptor before exec. Other producers open their own.
struct PublicationGate(File);
impl PublicationGate {
    fn writer(directory: &Path) -> Result<Self> {
        let file = File::open(directory)?;
        file.lock_shared()?;
        Ok(Self(file))
    }
}
impl Drop for PublicationGate {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

// When the work directory is on another disk, publication needs a private file
// on the cache volume. An exclusive gate proves that a pending file is orphaned.
fn sweep_publications(directory: &Path) -> Result<()> {
    let path = directory.join(".publishing");
    let gate = match File::open(&path) {
        Ok(f) => f,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    match gate.try_lock() {
        Ok(()) => (),
        Err(std::fs::TryLockError::WouldBlock) => return Ok(()),
        Err(std::fs::TryLockError::Error(e)) => return Err(e.into()),
    }
    let _gate = PublicationGate(gate);
    for entry in fs::read_dir(&path)? {
        let entry = entry?;
        if entry
            .file_name()
            .to_str()
            .is_some_and(|s| s.starts_with("pending-"))
            && entry.file_type()?.is_file()
        {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

pub(super) fn cleanup(root: &Path, id: &SnapshotId) -> Result<()> {
    if is_digest(id.as_str()) {
        sweep_publications(&source_cache::tree(root, id)?.with_file_name("bytecode"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn a_partial_or_killed_producer_never_replaces_the_readable_entry() {
        let root = tempfile::tempdir().unwrap();
        let cache = Cache {
            root: root.path(),
            source: root.path(),
            directory: root.path().join("bytecode"),
        };
        let profile = "a".repeat(64);
        let source = Path::new("core/helpers.py");
        let target = cache_format::entry(&cache.directory, &profile, source);
        let output = root.path().join("compiler-output");
        let mut original = vec![0u8; 16];
        original[4..8].copy_from_slice(&3u32.to_le_bytes());
        original.extend_from_slice(b"old complete payload");
        fs::write(&output, &original).unwrap();
        cache.publish_file(&profile, source, &output).unwrap();
        let old = fs::read(&target).unwrap();
        assert_eq!(
            cache_format::verified(&profile, source, &old),
            Some(original.as_slice())
        );
        assert!(cache_format::verified(&profile, Path::new("other.py"), &old).is_none());
        assert!(cache_format::verified(&"b".repeat(64), source, &old).is_none());
        let mut child = Command::new("sh")
            .args([
                "-c",
                "printf partial > \"$1\"; printf 'ready\\n'; exec cat >/dev/null",
                "private-writer",
            ])
            .arg(&output)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut ready = String::new();
        use std::io::BufRead;
        std::io::BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut ready)
            .unwrap();
        assert_eq!(ready, "ready\n");
        cache.publish_file(&profile, source, &output).unwrap();
        assert_eq!(fs::read(&target).unwrap(), old);
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(fs::read(&target).unwrap(), old);
        let mut next = original.clone();
        next.extend_from_slice(b" new revision");
        fs::write(&output, &next).unwrap();
        std::thread::scope(|scope| {
            let reader = scope.spawn(|| {
                for _ in 0..150 {
                    let raw = fs::read(&target).unwrap();
                    let valid = cache_format::verified(&profile, source, &raw).unwrap();
                    assert!(valid == original || valid == next);
                }
            });
            cache.publish_file(&profile, source, &output).unwrap();
            reader.join().unwrap();
        });
        assert_eq!(
            cache_format::verified(&profile, source, &fs::read(target).unwrap()),
            Some(next.as_slice())
        );
    }

    #[test]
    fn recovery_removes_only_inactive_cross_volume_publications() {
        let cache = tempfile::tempdir().unwrap();
        let stage = cache.path().join(".publishing");
        fs::create_dir(&stage).unwrap();
        let pending = stage.join("pending-interrupted");
        let retained = stage.join("unrelated");
        fs::write(&pending, "partial").unwrap();
        fs::write(&retained, "keep").unwrap();
        let producer = PublicationGate::writer(&stage).unwrap();
        // A fork in another thread inherits this open file description until exec.
        let inherited = producer.0.try_clone().unwrap();
        sweep_publications(cache.path()).unwrap();
        assert!(pending.is_file());
        let concurrent = PublicationGate::writer(&stage).unwrap();
        drop(producer);
        sweep_publications(cache.path()).unwrap();
        assert!(
            pending.is_file(),
            "another producer still owns its own lock"
        );
        drop(concurrent);
        sweep_publications(cache.path()).unwrap();
        assert!(!pending.exists() && retained.is_file());
        drop(inherited);
    }
}
