//! Reuse a rewritten module only after an isolated rewrite of the immutable
//! source reproduced the code observed in the real pytest configuration.
use crate::{bytecode, cache_format, message};
use pyo3::prelude::*;
use pyo3::types::{PyAny, PyBytes};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

#[pyclass]
struct Read {
    original: Py<PyAny>,
    rewrite: Py<PyAny>,
    profile: String,
}

#[pymethods]
impl Read {
    #[pyo3(signature=(source,pyc,trace=None))]
    fn __call__<'py>(
        &self,
        source: &Bound<'py, PyAny>,
        pyc: &Bound<'py, PyAny>,
        trace: Option<&Bound<'py, PyAny>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let py = source.py();
        let fallback = || match trace {
            Some(trace) => self.original.bind(py).call1((source, pyc, trace)),
            None => self.original.bind(py).call1((source, pyc)),
        };
        let path: PathBuf = source.extract()?;
        let Some(rel) = cache_format::source_path(&path) else {
            return fallback();
        };
        if !py
            .import("_pytest.assertion.rewrite")?
            .getattr("_rewrite_test")?
            .is(self.rewrite.bind(py))
            || !py.import("sys")?.getattr("pycache_prefix")?.is_none()
        {
            return fallback();
        }
        let name = source.str()?.into_any();
        if let Some(code) = bytecode::load(
            py,
            &self.profile,
            &name,
            path.to_str().unwrap_or_default(),
            rel,
        )? {
            message(
                json!({"type":"snapshot_import","profile":self.profile,"source":path,"hit":true}),
            )?;
            return Ok(code);
        }
        fallback()
    }
}

#[pyclass]
struct Observe {
    original: Py<PyAny>,
    profile: String,
    optimize: u8,
    pass_hook: bool,
}

#[pymethods]
impl Observe {
    fn __call__<'py>(
        &self,
        source: &Bound<'py, PyAny>,
        config: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let py = source.py();
        let result = self.original.bind(py).call1((source, config))?;
        let path: PathBuf = source.extract()?;
        if cache_format::source_path(&path).is_none() {
            return Ok(result);
        }
        let sys = py.import("sys")?;
        let mut candidate = None;
        let mut witness = None;
        if !sys.getattr("dont_write_bytecode")?.is_truthy()?
            && sys.getattr("pycache_prefix")?.is_none()
        {
            let engine = py.import("_pytest.assertion.rewrite")?;
            let dir: PathBuf = engine.call_method1("get_cache_dir", (source,))?.extract()?;
            let tail: String = engine.getattr("PYC_TAIL")?.extract()?;
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            candidate = Some(dir.join(format!("{stem}{tail}")));
            witness = Some(code_digest(py, &result.get_item(1)?)?);
        }
        message(
            json!({"type":"snapshot_import","profile":self.profile,"source":path,"hit":false,
          "compiled":true,"candidate":candidate,"optimize":self.optimize,"rewrite":witness,
          "assertion_pass":self.pass_hook}),
        )?;
        Ok(result)
    }
}

fn code_digest(py: Python<'_>, code: &Bound<'_, PyAny>) -> PyResult<String> {
    let bytes = py.import("marshal")?.call_method1("dumps", (code,))?;
    Ok(format!(
        "{:x}",
        Sha256::digest(bytes.cast::<PyBytes>()?.as_bytes())
    ))
}

pub fn install(config: &Bound<'_, PyAny>, regular: &str, optimize: u8) -> PyResult<()> {
    let py = config.py();
    let mode: String = config
        .call_method1("getoption", ("assertmode",))?
        .extract()?;
    if mode != "rewrite" {
        return Ok(());
    }
    let pass_hook: bool = config
        .call_method1("getini", ("enable_assertion_pass_hook",))?
        .extract()?;
    let profile = format!(
        "{:x}",
        Sha256::digest(format!("pytest-rewrite-v1/{regular}/{pass_hook}").as_bytes())
    );
    let engine = py.import("_pytest.assertion.rewrite")?;
    let original = engine.getattr("_rewrite_test")?;
    // A replacement provided by a plugin can have different compilation semantics.
    if original
        .getattr("__module__")
        .ok()
        .and_then(|v| v.extract::<String>().ok())
        .as_deref()
        != Some("_pytest.assertion.rewrite")
    {
        return Ok(());
    }
    let watch = Py::new(
        py,
        Observe {
            original: original.unbind(),
            profile: profile.clone(),
            optimize,
            pass_hook,
        },
    )?;
    let read = Py::new(
        py,
        Read {
            original: engine.getattr("_read_pyc")?.unbind(),
            rewrite: watch.clone_ref(py).into_any(),
            profile,
        },
    )?;
    engine.setattr("_rewrite_test", watch)?;
    engine.setattr("_read_pyc", read)
}

/// The runner starts this hook in an empty directory with plugin autoload and
/// conftest loading disabled. No module from the submitted repository is executed.
pub(super) fn compile(config: &Bound<'_, PyAny>) -> PyResult<i32> {
    let py = config.py();
    let jobs: std::collections::BTreeMap<PathBuf, String> =
        serde_json::from_slice(&std::fs::read("/run/shardpacer/rewrite.json")?)
            .map_err(|e| pyo3::exceptions::PyValueError::new_err(e.to_string()))?;
    let paths = py.import("pathlib")?.getattr("Path")?;
    let engine = py.import("_pytest.assertion.rewrite")?;
    let util = py.import("importlib.util")?;
    let pack = py
        .import("importlib._bootstrap_external")?
        .getattr("_code_to_hash_pyc")?;
    for (source, witness) in jobs {
        let Some(rel) = cache_format::source_path(&source) else {
            continue;
        };
        let path = paths.call1((&source,))?;
        let result = engine.call_method1("_rewrite_test", (&path, config))?;
        let code = result.get_item(1)?;
        if code_digest(py, &code)? != witness {
            continue;
        }
        let hash = util.call_method1("source_hash", (path.call_method0("read_bytes")?,))?;
        let pyc = pack.call1((code, hash, true))?;
        let name = format!(
            "{:x}.pyc",
            Sha256::digest(rel.as_os_str().as_encoded_bytes())
        );
        std::fs::write(
            Path::new("/artifacts").join(name),
            pyc.extract::<Vec<u8>>()?,
        )?;
    }
    Ok(0)
}
