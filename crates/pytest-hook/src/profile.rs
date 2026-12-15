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
fn distribution_manifest(config: &Bound<'_, PyAny>) -> PyResult<BTreeMap<String, Vec<String>>> {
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
        for field in ["METADATA", "PKG-INFO", "RECORD", "entry_points.txt"] {
            if let Some(value) = dist
                .call_method1("read_text", (field,))?
                .extract::<Option<String>>()?
            {
                contents.update(field.as_bytes());
                contents.update((value.len() as u64).to_le_bytes());
                contents.update(value.as_bytes());
            }
        }
        let version = dist
            .getattr("metadata")?
            .call_method1("get", ("Version",))?
            .extract::<Option<String>>()?
            .unwrap_or_default();
        result
            .entry(name.to_lowercase())
            .or_default()
            .push(format!("{version} {:x}", contents.finalize()));
    }
    for values in result.values_mut() {
        values.sort();
    }
    Ok(result)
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
pub fn fingerprint(config: &Bound<'_, PyAny>, sys: &Bound<'_, PyModule>) -> PyResult<String> {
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
    let manifest: Value = json!({"schema":1,"interpreter":interpreter,"plugins":plugins,"packages":distribution_manifest(config)?,"configuration":settings});
    Ok(hex(
        &serde_json::to_vec(&manifest).map_err(|e| PyValueError::new_err(e.to_string()))?
    ))
}
