//! Test processes can report imports, but cannot publish executable bytes. Compile
//! the observed modules from the pinned, immutable source using a clean interpreter.
use super::{agent, sandbox, source_cache};
use crate::domain::{SnapshotId, is_digest};
use crate::{Result, service};
use serde::Deserialize;
use shardpacer_pytest::cache_format;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Write;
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
        service::create_state(&directory)?;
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
        let hits = imports.iter().filter(|e| e.hit).count();
        let compiled = imports.iter().filter(|e| e.compiled).count();
        db.execute(
            "INSERT INTO snapshot_bytecode_stats VALUES(1,?1,?2,?3)
            ON CONFLICT(id) DO UPDATE SET hits=hits+excluded.hits,
            misses=misses+excluded.misses,recompilations=recompilations+excluded.recompilations",
            [hits as i64, (imports.len() - hits) as i64, compiled as i64],
        )?;
        let mut groups = BTreeMap::<(&str, u8), BTreeMap<&Path, &Path>>::new();
        for entry in imports {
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
            groups
                .entry((&entry.profile, entry.optimize))
                .or_default()
                .insert(source, pyc);
        }
        for ((profile, optimize), files) in groups {
            self.publish(python, profile, optimize, &files)?;
        }
        Ok(())
    }

    fn publish(
        &self,
        python: &Path,
        profile: &str,
        optimize: u8,
        files: &BTreeMap<&Path, &Path>,
    ) -> Result<()> {
        let temp = tempfile::Builder::new()
            .prefix("bytecode-")
            .tempdir_in(self.root)?;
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
                    let Ok(bytes) = fs::read(output) else {
                        continue;
                    };
                    if bytes.len() <= 16 || bytes[4..8] != 3u32.to_le_bytes() {
                        continue;
                    }
                    let path = cache_format::entry(&self.directory, profile, source);
                    let parent = path.parent().expect("cache profile");
                    service::create_state(parent)?;
                    let mut file = tempfile::NamedTempFile::new_in(parent)?;
                    file.write_all(&bytes)?;
                    file.write_all(&cache_format::seal(profile, source, &bytes))?;
                    file.as_file().sync_all()?;
                    file.persist(&path).map_err(|e| e.error)?;
                    File::open(parent)?.sync_all()?;
                }
            }
            Ok(())
        })();
        sandbox::remove_tree(temp.path())?;
        run
    }
}
