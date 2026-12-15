//! Conservative proof for short, fixture-free modules made entirely of inert test functions.
use pyo3::prelude::*;
use pyo3::types::PyDict;
fn name(node: &Bound<'_, PyAny>) -> PyResult<String> {
    Ok(node.get_type().name()?.to_string())
}
fn inert_module(item: &Bound<'_, PyAny>) -> PyResult<bool> {
    let py = item.py();
    let config = item.getattr("config")?;
    let manager = config.getattr("pluginmanager")?;
    if manager.getattr("_conftest_plugins")?.is_truthy()?
        || manager.call_method0("list_plugin_distinfo")?.is_truthy()?
    {
        return Ok(false);
    }
    for plugin in manager.call_method0("get_plugins")?.try_iter()? {
        let plugin = plugin?;
        let module = if plugin.hasattr("__file__")? {
            plugin.getattr("__name__")?
        } else {
            plugin.getattr("__module__")?
        };
        let module = module.extract::<String>()?;
        if module != "_shardpacer_pytest"
            && module != "pytest"
            && !module.starts_with("_pytest.")
            && !module.starts_with("pluggy.")
        {
            return Ok(false);
        }
    }
    let path = item.getattr("path")?;
    if !path.getattr("parent")?.eq(config.getattr("rootpath")?)? {
        return Ok(false);
    }
    let source = path.call_method0("read_bytes")?;
    let tree = py.import("ast")?.call_method1("parse", (source,))?;
    for node in tree.getattr("body")?.try_iter()? {
        let node = node?;
        if name(&node)? != "FunctionDef"
            || node.getattr("decorator_list")?.is_truthy()?
            || !node.getattr("returns")?.is_none()
        {
            return Ok(false);
        }
        let args = node.getattr("args")?;
        for key in ["posonlyargs", "args", "kwonlyargs", "vararg", "kwarg"] {
            if args.getattr(key)?.is_truthy()? {
                return Ok(false);
            }
        }
        for line in node.getattr("body")?.try_iter()? {
            let line = line?;
            let inert = match name(&line)?.as_str() {
                "Pass" => true,
                "Assert" => {
                    line.getattr("msg")?.is_none() && name(&line.getattr("test")?)? == "Constant"
                }
                _ => false,
            };
            if !inert {
                return Ok(false);
            }
        }
    }
    Ok(true)
}
pub(super) fn module(item: &Bound<'_, PyAny>) -> Option<String> {
    (|| -> PyResult<Option<String>> {
        if item.get_type().name()? != "Function"
            || item.getattr("fixturenames")?.is_truthy()?
            || item.hasattr("callspec")?
        {
            return Ok(None);
        }
        let path = item.getattr("path")?.str()?.to_string();
        let native = item.py().import("_shardpacer_pytest")?;
        let cache = native.getattr("_compatible")?.cast_into::<PyDict>()?;
        let verified = if let Some(value) = cache.get_item(&path)? {
            value.is_truthy()?
        } else {
            let value = inert_module(item)?;
            cache.set_item(&path, value)?;
            value
        };
        Ok(verified.then_some(path))
    })()
    .ok()
    .flatten()
}
