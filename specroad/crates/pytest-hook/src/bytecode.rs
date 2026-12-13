//! Preserve standard imports outside /work. Inside it, CPython validates each
//! checked-hash pyc and materializes its code object before a hit is reported.
use crate::{cache_format, message};
use pyo3::prelude::*;
use pyo3::types::{PyAny, PyBytes, PyDict, PyModule, PyTuple};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[pyclass]
struct CompileProbe {
    original: Py<PyAny>,
    compiled: Arc<AtomicBool>,
}

#[pymethods]
impl CompileProbe {
    #[pyo3(signature=(*args, **kwargs))]
    fn __call__<'py>(
        &self,
        args: &Bound<'py, PyTuple>,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let code = self.original.bind(args.py()).call(args, kwargs)?;
        self.compiled.store(true, Ordering::Relaxed);
        Ok(code)
    }
}

#[pyclass]
struct Loader {
    original: Py<PyAny>,
    loader_type: Py<PyAny>,
    profile: String,
    optimize: u8,
}

fn load_verified<'py>(
    profile: &str,
    py: Python<'py>,
    name: &Bound<'py, PyAny>,
    path: &str,
    rel: &Path,
) -> PyResult<Option<Bound<'py, PyAny>>> {
    let file = cache_format::entry(Path::new("/run/shardpacer/bytecode"), profile, rel);
    let Ok(raw) = std::fs::read(&file) else {
        return Ok(None);
    };
    let Some(pyc) = cache_format::verified(profile, rel, &raw) else {
        return Ok(None);
    };
    let Ok(source) = std::fs::read(path) else {
        return Ok(None);
    };
    let data = PyBytes::new(py, pyc);
    let details = PyDict::new(py);
    details.set_item("name", name)?;
    details.set_item("path", path)?;
    let api = py.import("importlib._bootstrap_external")?;
    api.call_method1("_classify_pyc", (&data, name, &details))?;
    let source_hash = py
        .import("importlib.util")?
        .call_method1("source_hash", (PyBytes::new(py, &source),))?;
    api.call_method1("_validate_hash_pyc", (&data, source_hash, name, &details))?;
    let code = api.call_method1(
        "_compile_bytecode",
        (PyBytes::new(py, &pyc[16..]), name, file, path),
    )?;
    Ok(Some(code))
}

pub(super) fn load<'py>(
    py: Python<'py>,
    profile: &str,
    name: &Bound<'py, PyAny>,
    path: &str,
    relative: &Path,
) -> PyResult<Option<Bound<'py, PyAny>>> {
    match load_verified(profile, py, name, path, relative) {
        Ok(code) => Ok(code),
        Err(e) if e.is_instance_of::<pyo3::exceptions::PyException>(py) => Ok(None),
        Err(e) => Err(e),
    }
}

#[pymethods]
impl Loader {
    fn __call__<'py>(
        &self,
        loader: &Bound<'py, PyAny>,
        name: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let py = loader.py();
        let fallback = || self.original.bind(py).call1((loader, name));
        if !loader.get_type().is(self.loader_type.bind(py)) {
            return fallback();
        }
        let path: String = loader.getattr("path")?.extract()?;
        let Some(rel) = cache_format::source_path(Path::new(&path)) else {
            return fallback();
        };
        let sys = py.import("sys")?;
        if !sys.getattr("pycache_prefix")?.is_none() {
            return fallback();
        }
        let cached = load(py, &self.profile, name, &path, rel)?;
        if let Some(code) = cached {
            message(
                json!({"type":"snapshot_import","profile":self.profile,"source":path,"hit":true}),
            )?;
            return Ok(code);
        }

        let compiled = Arc::new(AtomicBool::new(false));
        let dict = loader.getattr("__dict__")?;
        if dict.contains("source_to_code")? {
            return fallback();
        }
        let original = loader.getattr("source_to_code")?.unbind();
        loader.setattr(
            "source_to_code",
            Py::new(
                py,
                CompileProbe {
                    original,
                    compiled: compiled.clone(),
                },
            )?,
        )?;
        let code = fallback();
        loader.delattr("source_to_code")?;
        let code = code?;
        let recompiled = compiled.load(Ordering::Relaxed);
        let mut candidate = None;
        if recompiled && !sys.getattr("dont_write_bytecode")?.is_truthy()? {
            let pyc: PathBuf = py
                .import("importlib.util")?
                .call_method1("cache_from_source", (&path,))?
                .extract()?;
            if pyc.is_file() {
                candidate = Some(pyc);
            }
        }
        message(
            json!({"type":"snapshot_import","profile":self.profile,"source":path,"hit":false,
                        "compiled":recompiled,"candidate":candidate,"optimize":self.optimize}),
        )?;
        Ok(code)
    }
}

pub fn install(
    sys: &Bound<'_, PyModule>,
    config: &Bound<'_, PyAny>,
    environment: &serde_json::Value,
) -> PyResult<()> {
    let Ok(snapshot) = std::env::var("SHARDPACER_BYTECODE_SNAPSHOT") else {
        return Ok(());
    };
    let py = sys.py();
    let implementation = sys.getattr("implementation")?;
    let instance: String = implementation.getattr("name")?.extract()?;
    if instance != "cpython" {
        return Ok(());
    }
    let tag: String = implementation.getattr("cache_tag")?.extract()?;
    let optimize: u8 = sys.getattr("flags")?.getattr("optimize")?.extract()?;
    let magic: Vec<u8> = py
        .import("importlib.util")?
        .getattr("MAGIC_NUMBER")?
        .extract()?;
    let key = json!([
        "regular-pyc-v1",
        snapshot,
        "/work",
        instance,
        tag,
        optimize,
        magic,
        environment
    ]);
    let profile = format!("{:x}", Sha256::digest(key.to_string().as_bytes()));
    crate::rewrite::install(config, &profile, optimize)?;
    let loader = py
        .import("importlib.machinery")?
        .getattr("SourceFileLoader")?;
    let wrapper = Py::new(
        py,
        Loader {
            original: loader.getattr("get_code")?.unbind(),
            loader_type: loader.clone().unbind(),
            profile,
            optimize,
        },
    )?;
    let method = py
        .import("functools")?
        .call_method1("partialmethod", (wrapper,))?;
    loader.setattr("get_code", method)
}
