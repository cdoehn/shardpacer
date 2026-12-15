//! Observe execution at the installed pluggy hook boundaries, before report formatting.
use pyo3::prelude::*;
use pyo3::types::{PyAny, PyDict, PyTuple};
use std::cell::RefCell;
use std::collections::BTreeMap;

type Starts = BTreeMap<(String, &'static str), Vec<u64>>;
thread_local! { static STARTS: RefCell<Starts> = const { RefCell::new(BTreeMap::new()) }; }

type Finished = BTreeMap<(String, &'static str), (u64, u64)>;
thread_local! { static FINISHED: RefCell<Finished> = const { RefCell::new(BTreeMap::new()) }; }

pub(super) fn take(selector: &str, name: &str) -> Option<(u64, u64)> {
    let phase = match name {
        "setup" => "setup",
        "call" => "call",
        "teardown" => "teardown",
        _ => return None,
    };
    FINISHED.with_borrow_mut(|entries| entries.remove(&(selector.to_owned(), phase)))
}

fn phase(hook: &str) -> Option<&'static str> {
    match hook {
        "pytest_runtest_setup" => Some("setup"),
        "pytest_runtest_call" => Some("call"),
        "pytest_runtest_teardown" => Some("teardown"),
        _ => None,
    }
}
fn selector(kwargs: &Bound<'_, PyDict>) -> PyResult<Option<String>> {
    kwargs
        .get_item("item")?
        .map(|item| item.getattr("nodeid")?.extract())
        .transpose()
}
fn nanos(py: Python<'_>) -> PyResult<u64> {
    py.import("time")?.call_method0("monotonic_ns")?.extract()
}
#[pyfunction]
fn before(hook: &str, _impls: &Bound<'_, PyAny>, kwargs: &Bound<'_, PyDict>) -> PyResult<()> {
    if let Some(phase) = phase(hook)
        && let Some(selector) = selector(kwargs)?
    {
        let start = nanos(kwargs.py())?;
        STARTS.with_borrow_mut(|pending| pending.entry((selector, phase)).or_default().push(start));
    }
    Ok(())
}
#[pyfunction]
fn after(
    _outcome: &Bound<'_, PyAny>,
    hook: &str,
    _impls: &Bound<'_, PyAny>,
    kwargs: &Bound<'_, PyDict>,
) -> PyResult<()> {
    let Some(phase) = phase(hook) else {
        return Ok(());
    };
    let end = nanos(kwargs.py())?;
    if let Some(selector) = selector(kwargs)? {
        let key = (selector, phase);
        let start = STARTS.with_borrow_mut(|pending| {
            let stack = pending.get_mut(&key)?;
            let time = stack.pop();
            if stack.is_empty() {
                pending.remove(&key);
            }
            time
        });
        if let Some(start) = start {
            // The ordinary report carries the hook interval in the private event stream.
            // This costs no extra report write or SSH message per test phase.
            FINISHED.with_borrow_mut(|done| done.insert(key, (start, end)));
        }
    }
    Ok(())
}
// Observe the actual pytest module import (including its synchronous dependencies).
// The path and module contents are not part of the trace.
#[pyclass]
struct ModuleImport {
    original: Py<PyAny>,
}
#[pymethods]
impl ModuleImport {
    #[pyo3(signature=(*args, **kwargs))]
    fn __call__<'py>(
        &self,
        args: &Bound<'py, PyTuple>,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let py = args.py();
        let start = nanos(py).ok();
        let result = self.original.bind(py).call(args, kwargs);
        if let (Some(a), Ok(b)) = (start, nanos(py)) {
            let _ = super::message(
                serde_json::json!({"type":"profile_interval","nodeid":"","phase":"import","start":a,"end":b}),
            );
        }
        result
    }
}
pub(super) fn install(manager: &Bound<'_, PyAny>) -> PyResult<()> {
    let py = manager.py();
    let source = py.import("_pytest.python")?;
    let original = source.getattr("import_path")?.unbind();
    source.setattr("import_path", Py::new(py, ModuleImport { original })?)?;
    manager.call_method1(
        "add_hookcall_monitoring",
        (wrap_pyfunction!(before, py)?, wrap_pyfunction!(after, py)?),
    )?;
    Ok(())
}
