//! Bind the effective installed environment while keeping host-specific installation paths out of its identity.
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::PyModule;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::PathBuf;

pub fn supported(py: Python<'_>, python: (u8, u8, u8), pytest: &str) -> PyResult<()> {
    let parse = py.import("packaging.version")?.getattr("Version")?;
    let version = parse.call1((pytest,))?;
    if python < (3, 10, 0)
        || version.lt(parse.call1(("9.0.0",))?)?
        || version.ge(parse.call1(("10.0.0",))?)?
        || version.getattr("major")?.extract::<usize>()? != 9
    {
        return Err(PyValueError::new_err(format!(
            "unsupported runner: Python {}.{}.{} with pytest {pytest}; supported: Python >=3.10, pytest >=9.0.0,<10.0.0",
            python.0, python.1, python.2
        )));
    }
    Ok(())
}
fn hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
type Packages = BTreeMap<String, Vec<String>>;

// RECORD contains path-dependent console launchers and installation receipts.
// Keep package payload digests, including native extensions. The full RECORD
// continues to participate in the execution check.
fn runtime_record(record: &str) -> Vec<&str> {
    let mut entries: Vec<_> = record
        .lines()
        .filter(|row| {
            let path = row.rsplitn(3, ',').nth(2).unwrap_or(row).trim_matches('"');
            !path.trim_start_matches("../").starts_with("bin/")
                && !path.contains("/__pycache__/")
                && !path.ends_with(".pyc")
                && !path.contains(".dist-info/")
        })
        .collect();
    entries.sort_unstable();
    entries
}

fn distribution_manifest(config: &Bound<'_, PyAny>) -> PyResult<(Packages, Packages)> {
    let mut comparable = Packages::new();
    let mut result: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for dist in config
        .py()
        .import("importlib.metadata")?
        .call_method0("distributions")?
        .try_iter()?
    {
        let dist = dist?;
        let name = dist
            .getattr("metadata")?
            .call_method1("get", ("Name",))?
            .extract::<Option<String>>()?
            .or_else(|| {
                dist.getattr("_path")
                    .ok()?
                    .getattr("name")
                    .ok()?
                    .extract::<String>()
                    .ok()
            })
            .unwrap_or_else(|| "<unnamed distribution>".into());
        let mut contents = Sha256::new();
        let mut payload = Sha256::new();
        for field in ["METADATA", "PKG-INFO", "RECORD", "entry_points.txt"] {
            if let Some(value) = dist
                .call_method1("read_text", (field,))?
                .extract::<Option<String>>()?
            {
                contents.update(field.as_bytes());
                contents.update((value.len() as u64).to_le_bytes());
                contents.update(value.as_bytes());
                let records = match field {
                    "RECORD" => runtime_record(&value),
                    "entry_points.txt" => vec![value.as_str()],
                    _ => continue,
                };
                payload.update(field.as_bytes());
                for row in records {
                    payload.update((row.len() as u64).to_le_bytes());
                    payload.update(row.as_bytes());
                }
            }
        }
        let version = dist
            .getattr("metadata")?
            .call_method1("get", ("Version",))?
            .extract::<Option<String>>()?
            .unwrap_or_default();
        comparable
            .entry(name.to_lowercase())
            .or_default()
            .push(format!("{version} {:x}", payload.finalize()));
        result
            .entry(name.to_lowercase())
            .or_default()
            .push(format!("{version} {:x}", contents.finalize()));
    }
    for values in result.values_mut().chain(comparable.values_mut()) {
        values.sort();
    }
    Ok((result, comparable))
}
fn file_hash(py: Python<'_>, file: &std::path::Path) -> PyResult<String> {
    let bytes = py
        .import("pathlib")?
        .getattr("Path")?
        .call1((file,))?
        .call_method0("read_bytes")?;
    py.import("hashlib")?
        .call_method1("sha256", (bytes,))?
        .call_method0("hexdigest")?
        .extract()
}
pub fn fingerprint(
    config: &Bound<'_, PyAny>,
    sys: &Bound<'_, PyModule>,
) -> PyResult<(String, String)> {
    let py = config.py();
    let mut plugins = BTreeMap::new();
    for entry in config
        .getattr("pluginmanager")?
        .call_method0("list_name_plugin")?
        .try_iter()?
    {
        let plugin = entry?.get_item(1)?;
        let Ok(module) = plugin.cast::<PyModule>() else {
            continue;
        };
        let name = module.name()?.to_string();
        let Some(file) = module
            .getattr("__file__")
            .ok()
            .and_then(|p| p.extract::<PathBuf>().ok())
        else {
            continue;
        };
        if file.starts_with("/work") {
            continue;
        } // Repository plugins are bound by the snapshot.
        plugins.insert(name, file_hash(py, &file)?);
    }
    let ini = config
        .getattr("inipath")?
        .extract::<Option<PathBuf>>()?
        .map(std::fs::read)
        .transpose()?
        .map(|bytes| hex(&bytes));
    let overrides = config
        .call_method1("getoption", ("override_ini", py.None()))?
        .extract::<Option<Vec<String>>>()?;
    let settings = json!({"ini":ini,"overrides":overrides});
    let exe: PathBuf = sys.getattr("executable")?.extract()?;
    let interpreter = file_hash(py, &exe)?;
    let (packages, comparable) = distribution_manifest(config)?;
    let manifest: Value = json!({"schema":1,"interpreter":interpreter,"plugins":plugins,"packages":packages,"configuration":settings});
    let timing =
        json!({"schema":1,"interpreter":interpreter,"plugins":plugins,"packages":comparable});
    let hash = |data: &Value| {
        serde_json::to_vec(data)
            .map(|bytes| hex(&bytes))
            .map_err(|e| PyValueError::new_err(e.to_string()))
    };
    Ok((hash(&manifest)?, hash(&timing)?))
}

/// Bind the effective configuration even when no configuration file was found.
pub fn configuration(config: &Bound<'_, PyAny>) -> PyResult<Value> {
    let base = config
        .getattr("invocation_params")?
        .getattr("dir")?
        .extract::<PathBuf>()?;
    let real = base.canonicalize()?;
    let relative = |path: PathBuf| -> PyResult<PathBuf> {
        let outside = || {
            PyValueError::new_err(format!(
                "pytest configuration outside snapshot: {}",
                path.display()
            ))
        };
        let rel = path.strip_prefix(&base).map_err(|_| outside())?;
        if !path.canonicalize()?.starts_with(&real)
            || rel
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
            || rel.to_str().is_none()
        {
            return Err(outside());
        }
        Ok(if rel.as_os_str().is_empty() {
            PathBuf::from(".")
        } else {
            rel.to_owned()
        })
    };
    let root = relative(config.getattr("rootpath")?.extract()?)?;
    let file = config
        .getattr("inipath")?
        .extract::<Option<PathBuf>>()?
        .map(relative)
        .transpose()?;
    Ok(json!({"root":root,"file":file}))
}

/// Pytest's --rootdir alone still consults configuration files next to selectors.
/// The explicit root participates in configuration discovery only.
pub fn remove_anchor(config: &Bound<'_, PyAny>, args: &Bound<'_, PyAny>) -> PyResult<()> {
    let Ok(anchor) = std::env::var("SHARDPACER_PYTEST_ANCHOR") else {
        return Ok(());
    };
    let pos = args.call_method1("index", ("--",))?.extract::<usize>()? + 1;
    if !config.getattr("inipath")?.is_none() || args.get_item(pos)?.extract::<String>()? != anchor {
        return Err(PyValueError::new_err(
            "pytest selection or configuration changed after discovery",
        ));
    }
    args.del_item(pos)
}
