//! A single external process. The controller replaces input origins with
//! verified content IDs before scheduling or recording a request.
mod results;

use super::{Collected, Collection, CollectionError, Environment, Item, Kind};
use crate::domain::{SnapshotId, Start, digest, is_digest};
use crate::runner::Job;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::BufReader;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

pub(crate) use results::{artifact_path, finish, validate};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, untagged)]
enum Input {
    File { file: PathBuf },
    Object { sha256: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Descriptor<I> {
    version: u32,
    argv: Vec<String>,
    #[serde(
        deserialize_with = "unique_inputs",
        bound(deserialize = "I: Deserialize<'de>")
    )]
    pub(crate) inputs: BTreeMap<String, I>,
    required_results: Vec<String>,
    #[serde(default)]
    repeat_safe: bool,
    #[serde(default)]
    parallel_safe: bool,
}

// A JSON object with duplicate keys must not silently overwrite an input.
fn unique_inputs<'de, I: Deserialize<'de>, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<BTreeMap<String, I>, D::Error> {
    struct Inputs<I>(std::marker::PhantomData<I>);
    impl<'de, I: Deserialize<'de>> serde::de::Visitor<'de> for Inputs<I> {
        type Value = BTreeMap<String, I>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("named inputs")
        }
        fn visit_map<M: serde::de::MapAccess<'de>>(
            self,
            mut map: M,
        ) -> std::result::Result<Self::Value, M::Error> {
            let mut out = BTreeMap::new();
            while let Some((name, value)) = map.next_entry()? {
                if out.insert(name, value).is_some() {
                    return Err(serde::de::Error::custom("duplicate script input"));
                }
            }
            Ok(out)
        }
    }
    d.deserialize_map(Inputs(std::marker::PhantomData))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Submission(Descriptor<Input>);
pub(crate) type Task = Descriptor<String>;

fn relative(name: &str) -> Result<()> {
    if name.contains('\0') || name.split('/').any(|s| matches!(s, "" | "." | "..")) {
        return Err(Error::Invalid(format!("invalid script path {name:?}")));
    }
    Ok(())
}
fn paths<'a>(names: impl Iterator<Item = &'a String>) -> Result<()> {
    let mut seen = BTreeSet::new();
    for name in names {
        relative(name)?;
        if !seen.insert(Path::new(name)) {
            return Err(Error::Invalid(format!("duplicate script path {name}")));
        }
    }
    for path in &seen {
        if path.ancestors().skip(1).any(|p| seen.contains(p)) {
            return Err(Error::Invalid("overlapping script paths".into()));
        }
    }
    Ok(())
}

impl<I> Descriptor<I> {
    fn check(&self) -> Result<()> {
        if self.version != 1 {
            return Err(Error::Invalid(
                "only script job version 1 is supported".into(),
            ));
        }
        if self.argv.first().is_none_or(String::is_empty)
            || self.argv.iter().any(|a| a.contains('\0'))
        {
            return Err(Error::Invalid("invalid script argument list".into()));
        }
        paths(self.inputs.keys())?;
        paths(self.required_results.iter())
    }
}

impl Submission {
    pub fn read(path: &Path) -> Result<Self> {
        let (mut job, base): (Self, _) = if path.as_os_str() == "-" {
            (
                serde_json::from_reader(std::io::stdin().lock())?,
                std::env::current_dir()?,
            )
        } else {
            let absolute = std::env::current_dir()?.join(path);
            let file = File::open(&absolute).map_err(|e| {
                Error::Invalid(format!("script descriptor {}: {e}", path.display()))
            })?;
            (
                serde_json::from_reader(BufReader::new(file))?,
                absolute
                    .parent()
                    .ok_or_else(|| Error::Invalid("invalid script descriptor path".into()))?
                    .to_owned(),
            )
        };
        job.0.check()?;
        for origin in job.0.inputs.values_mut() {
            if let Input::File { file } = origin {
                *file = base.join(&*file);
            }
        }
        Ok(job)
    }

    pub(crate) fn bind(self, objects: &crate::artifacts::Objects) -> Result<String> {
        self.0.check()?;
        let mut inputs = BTreeMap::new();
        for (name, origin) in self.0.inputs {
            let sha = match origin {
                Input::File { file } => {
                    if !file.is_absolute() || !file.is_file() {
                        return Err(Error::Invalid(format!("inaccessible script input {name}")));
                    }
                    let mut source = File::open(file)
                        .map_err(|e| Error::Invalid(format!("script input {name}: {e}")))?;
                    objects.import_input(&mut source)?
                }
                Input::Object { sha256 } => {
                    let sha = sha256.to_ascii_lowercase();
                    objects.file(&sha)?;
                    sha
                }
            };
            inputs.insert(name, sha);
        }
        let bound = Task {
            version: self.0.version,
            argv: self.0.argv,
            inputs,
            required_results: self.0.required_results,
            repeat_safe: self.0.repeat_safe,
            parallel_safe: self.0.parallel_safe,
        };
        Ok(serde_json::to_string(&bound)?)
    }
}

pub(crate) fn task(selectors: &[String]) -> Result<Task> {
    let [one] = selectors else {
        return Err(Error::Invalid("script requires one descriptor".into()));
    };
    parse(one)
}

fn parse(selector: &str) -> Result<Task> {
    let task: Task = serde_json::from_str(selector)?;
    task.check()?;
    if task.inputs.values().any(|sha| !is_digest(sha)) {
        return Err(Error::Invalid("unbound script input".into()));
    }
    Ok(task)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Profile {
    script_runtime: String,
    executable_sha256: String,
    platform: String,
}

fn profile(root: &Path, env: &Path) -> Result<(Profile, PathBuf)> {
    let binary = if env.is_absolute() {
        env.to_owned()
    } else {
        relative(&env.to_string_lossy())?;
        if env.components().count() != 1 {
            return Err(Error::Invalid("invalid script profile".into()));
        }
        root.join("environments").join(env)
    };
    let binary = fs::canonicalize(binary)
        .map_err(|e| Error::Missing(format!("script profile {}: {e}", env.display())))?;
    if !binary.is_file() || binary.metadata()?.permissions().mode() & 0o111 == 0 {
        return Err(Error::Invalid(format!(
            "script runtime {} is not executable",
            env.display()
        )));
    }
    let runtime = Profile {
        script_runtime: env.to_string_lossy().into_owned(),
        executable_sha256: crate::payload::stored_digest(&mut File::open(&binary)?)?,
        platform: std::env::consts::ARCH.into(),
    };
    Ok((runtime, binary))
}

impl Task {
    fn logical_path(&self, snapshot: &SnapshotId, runtime: &Profile) -> Result<String> {
        let binding = (
            &self.version,
            snapshot,
            &self.argv,
            &self.inputs,
            &self.required_results,
            runtime,
        );
        Ok(format!("script/{}", digest(&serde_json::to_vec(&binding)?)))
    }
}

pub(crate) fn collect(
    root: &Path,
    job: &Job,
    id: &str,
    snapshot: &SnapshotId,
    selectors: &[String],
) -> Collected {
    let resolve = || -> Result<Collection> {
        let task = task(selectors)?;
        let (runtime, _) = profile(root, &job.python)?;
        let item = Item {
            nodeid: selectors[0].clone(),
            logical_path: task.logical_path(snapshot, &runtime)?,
            compatible_module: None,
            parameters: Default::default(),
        };
        Ok(Collection {
            items: vec![item],
            environment: Environment::Script(runtime),
        })
    };
    match resolve() {
        Ok(c) => Collected::Ready(c),
        Err(e) => Collected::Failed(CollectionError {
            collection_id: id.into(),
            snapshot_id: snapshot.clone(),
            origin: "script".into(),
            diagnostic: e.to_string(),
        }),
    }
}

pub(crate) fn prepare(
    cmd: &mut Command,
    root: &Path,
    area: &Path,
    job: &Job,
    expected: &Profile,
    grants: &[Start],
) -> Result<Task> {
    let [grant] = grants else {
        return Err(Error::Conflict("script requires a single grant".into()));
    };
    let task = parse(
        grant
            .selector
            .as_deref()
            .ok_or_else(|| Error::Conflict("missing script job".into()))?,
    )?;
    let (observed, binary) = profile(root, &job.python)?;
    if job.adapter != Kind::Script
        || grant.identity.adapter != Kind::Script.id()
        || &observed != expected
        || task.logical_path(&grant.snapshot_id, &observed)? != grant.identity.logical_path
        || task
            .inputs
            .iter()
            .any(|(name, sha)| grant.identity.manifest.get(&format!("inputs/{name}")) != Some(sha))
    {
        return Err(Error::Conflict(
            "script runtime or job binding changed".into(),
        ));
    }
    let name = binary
        .file_name()
        .ok_or_else(|| Error::Invalid("invalid script runtime".into()))?;
    cmd.arg("--ro-bind")
        .arg(&binary)
        .arg(Path::new("/runtime/bin").join(name))
        .args([
            "--setenv",
            "PATH",
            "/runtime/bin:/usr/local/bin:/usr/bin:/bin",
        ]);
    let status = area.join("process-exit");
    File::create(&status)?;
    cmd.arg("--bind")
        .arg(status)
        .arg("/run/process-exit")
        .arg("--ro-bind")
        .arg(std::env::current_exe()?)
        .args([
            "/shardpacer",
            "--remount-ro",
            "/",
            "--",
            "/shardpacer",
            "runner-script",
            "--",
        ]);
    for arg in &task.argv {
        cmd.arg(
            arg.replace("{code}", "/code")
                .replace("{inputs}", "/inputs")
                .replace("{work}", "/work")
                .replace("{results}", "/results"),
        );
    }
    Ok(task)
}

/// Run inside the same PID and mount namespace. Only the child's normal exit
/// writes a status. Launcher or namespace failure cannot impersonate exit 1.
pub fn inside(argv: Vec<String>) -> Result<()> {
    let (program, args) = argv
        .split_first()
        .ok_or_else(|| Error::Invalid("missing script program".into()))?;
    let status = Command::new(program).args(args).status()?;
    let code = status
        .code()
        .ok_or_else(|| Error::Conflict(format!("script interrupted: {status}")))?;
    Ok(fs::write("/run/process-exit", code.to_string())?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn descriptor_guards_version_argument_list_and_unambiguous_names() {
        let base =
            json!({"version":1,"argv":["bash",""],"inputs":{},"required_results":["answer"]});
        let read = |job: serde_json::Value| -> Result<Submission> {
            let s: Submission = serde_json::from_value(job)?;
            s.0.check()?;
            Ok(s)
        };
        let job = read(base.clone()).unwrap();
        assert!(!job.0.repeat_safe && !job.0.parallel_safe);
        for (field, invalid) in [
            ("version", json!(2)),
            ("argv", json!([])),
            ("inputs", json!({"../a":{"file":"data"}})),
            ("inputs", json!({"a":{"file":"data","sha256":"also"}})),
            ("required_results", json!(["abs", "abs/file"])),
            ("required_results", json!(["/outside"])),
            ("required_results", json!(["a//b"])),
            ("required_results", json!(["a", "a"])),
        ] {
            let mut input = base.clone();
            input[field] = invalid;
            assert!(read(input.clone()).is_err(), "{input}");
        }
        let duplicated = r#"{"version":1,"argv":["echo"],"inputs":{"a":{"file":"a"},"a":{"file":"b"}},"required_results":[]}"#;
        assert!(serde_json::from_str::<Submission>(duplicated).is_err());
    }
    #[test]
    fn output_links_are_rejected_at_every_depth() {
        let temp = tempfile::tempdir().unwrap();
        let results = temp.path().join("results");
        fs::create_dir_all(results.join("tree")).unwrap();
        std::os::unix::fs::symlink("/etc", results.join("tree/link")).unwrap();
        assert!(results::artifact_path(temp.path(), "tree/link/passwd").is_err());
        assert!(results::artifact_path(temp.path(), "tree/link").is_err());
        assert!(results::artifact_path(temp.path(), "../results/tree/link").is_err());
    }
}
