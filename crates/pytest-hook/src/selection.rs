//! Pytest has completed its own parameter generation. Restrict its actual Item
//! objects before ordinary collection modifiers see them. Never synthesize items.
use super::*;
use pyo3::types::PyList;
use std::collections::HashMap;

pub(super) fn restrict(items: &Bound<'_, PyAny>) -> PyResult<()> {
    let path = std::env::var_os("SHARDPACER_FILTER_FILE")
        .ok_or_else(|| PyValueError::new_err("missing bound pytest selection"))?;
    let ids: Vec<String> = serde_json::from_reader(File::open(path)?)
        .map_err(|e| PyValueError::new_err(e.to_string()))?;
    let positions: HashMap<_, _> = ids
        .iter()
        .enumerate()
        .map(|(i, id)| (id.as_str(), i))
        .collect();
    if ids.is_empty()
        || positions.len() != ids.len()
        || std::env::var_os("SHARDPACER_EXPECT_TESTS").is_none()
    {
        return Err(PyValueError::new_err(
            "invalid or duplicate bound pytest selection",
        ));
    }
    let items = items.cast::<PyList>()?;
    let mut matched = vec![None; ids.len()];
    for item in items.iter() {
        let node = attr(&item, "nodeid")?;
        if let Some(&slot) = positions.get(node.as_str())
            && matched[slot].replace(item).is_some()
        {
            return Err(PyValueError::new_err(format!(
                "duplicate collected pytest item {node}"
            )));
        }
    }
    // Replace the list only when the full selection is unambiguous. Pytest
    // plugins may subsequently deselect items. The final admission check must
    // see those changes and must never put a removed item back into the list.
    let ordered = PyList::empty(items.py());
    for (node, item) in ids.iter().zip(matched) {
        let item =
            item.ok_or_else(|| PyValueError::new_err(format!("missing bound pytest item {node}")))?;
        ordered.append(item)?;
    }
    items.set_slice(0, items.len(), &ordered)
}
