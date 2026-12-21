//! Resolve only explicitly declared runtime dependencies. The controller sees
//! a fingerprint, never private file locations or configuration values.
use super::{Profile, relative, unique_inputs};
use crate::{Error, Result, domain::digest};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u32,
    #[serde(deserialize_with = "unique_inputs")]
    programs: BTreeMap<String, PathBuf>,
    #[serde(default, deserialize_with = "unique_inputs")]
    libraries: BTreeMap<String, PathBuf>,
    #[serde(default, deserialize_with = "unique_inputs")]
    environment: BTreeMap<String, String>,
}

#[derive(Default)]
pub(super) struct Runtime {
    files: BTreeMap<PathBuf, PathBuf>,
    variables: BTreeMap<String, String>,
}

fn invalid() -> Error {
    Error::Invalid("invalid script profile".into())
}

pub(crate) fn check_name(name: &Path) -> Result<()> {
    if name
        .to_str()
        .is_none_or(|s| s.trim().is_empty() || s.contains('\0'))
    {
        return Err(invalid());
    }
    if !name.is_absolute() {
        relative(&name.to_string_lossy())?;
        if name.components().count() != 1 {
            return Err(invalid());
        }
    }
    Ok(())
}

fn file(path: &Path, executable: bool) -> Result<PathBuf> {
    let resolved = fs::canonicalize(path)?;
    let meta = resolved.metadata()?;
    if !meta.is_file() || (executable && meta.permissions().mode() & 0o111 == 0) {
        return Err(invalid());
    }
    Ok(resolved)
}

impl Runtime {
    fn manifest(base: &Path) -> Result<Self> {
        let config = file(&base.join("profile.json"), false)?;
        let spec: Manifest = serde_json::from_reader(File::open(config)?)?;
        if spec.version != 1 || spec.programs.is_empty() {
            return Err(invalid());
        }
        let mut runtime = Self::default();
        for (dir, entries) in [("bin", spec.programs), ("lib", spec.libraries)] {
            for (name, path) in entries {
                relative(&name)?;
                if name.contains('/') {
                    return Err(invalid());
                }
                runtime.files.insert(
                    Path::new("/runtime").join(dir).join(name),
                    file(&base.join(path), dir == "bin")?,
                );
            }
        }
        for (key, value) in spec.environment {
            if !key.starts_with(|c: char| c == '_' || c.is_ascii_alphabetic())
                || !key.chars().all(|c| c == '_' || c.is_ascii_alphanumeric())
                || key.starts_with("LD_")
                || key.starts_with("SHARDPACER_")
                || matches!(
                    key.as_str(),
                    "PATH" | "HOME" | "TMPDIR" | "TEMP" | "TMP" | "PWD"
                )
                || value.contains('\0')
            {
                return Err(invalid());
            }
            runtime.variables.insert(key, value);
        }
        Ok(runtime)
    }

    pub(super) fn mount(&self, cmd: &mut Command, area: &Path) -> Result<()> {
        for (dest, path) in &self.files {
            cmd.arg("--ro-bind").arg(path).arg(dest);
        }
        let config = area.join("script-env.json");
        serde_json::to_writer(File::create(&config)?, &self.variables)?;
        cmd.arg("--ro-bind")
            .arg(config)
            .arg("/run/script-env.json")
            .args([
                "--setenv",
                "PATH",
                "/runtime/bin:/usr/local/bin:/usr/bin:/bin",
            ]);
        Ok(())
    }
}

pub(super) fn profile(root: &Path, env: &Path) -> Result<(Profile, Runtime)> {
    check_name(env)?;
    let entry = if env.is_absolute() {
        env.to_owned()
    } else {
        root.join("environments").join(env)
    };
    let runtime = if entry.is_dir() {
        Runtime::manifest(&entry)?
    } else {
        let binary = file(&entry, true)?;
        // Keep the invocation name of symlinked multi-call executables.
        let name = entry.file_name().ok_or_else(invalid)?;
        let mut files = BTreeMap::new();
        files.insert(Path::new("/runtime/bin").join(name), binary);
        Runtime {
            files,
            variables: BTreeMap::new(),
        }
    };
    let mut bindings = BTreeMap::new();
    for (name, path) in &runtime.files {
        bindings.insert(name, crate::payload::stored_digest(&mut File::open(path)?)?);
    }
    let executable_sha256 = if entry.is_dir() {
        digest(&serde_json::to_vec(&(
            "script-profile/v1",
            bindings,
            &runtime.variables,
        ))?)
    } else {
        bindings.into_values().next().ok_or_else(invalid)?
    };
    Ok((
        Profile {
            script_runtime: env.to_string_lossy().into_owned(),
            executable_sha256,
            platform: std::env::consts::ARCH.into(),
        },
        runtime,
    ))
}
