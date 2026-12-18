//! A module is a placement hint. Normal pytest fixtures and plugins work
//! across an invocation. Respect an explicit per-test process boundary.
use pyo3::prelude::*;

pub(super) fn module(item: &Bound<'_, PyAny>) -> Option<String> {
    let isolated = item.call_method1("get_closest_marker", ("forked",)).ok()?;
    if !isolated.is_none() {
        return None;
    }
    Some(item.getattr("path").ok()?.str().ok()?.to_string())
}
