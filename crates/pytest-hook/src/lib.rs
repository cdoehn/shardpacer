//! The native plugin observes the repository's ordinary pytest session.
mod bytecode;
use shardpacer_cache_format as cache_format;
mod compatible;
mod profile;
mod rewrite;
mod timing;
use pyo3::exceptions::{PyRuntimeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyAny, PyDict, PyModule, PyTuple};
use serde_json::{Value, json};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::sync::{Mutex, OnceLock};

fn profile_time() -> Option<u64> {
    std::env::var_os("SHARDPACER_PROFILE").map(|_| timing::nanos())
}
fn profile(phase: &str) -> PyResult<()> {
    if let Some(nanos) = profile_time() {
        message(json!({"type":"profile_marker","phase":phase,"nanos":nanos}))?;
    }
    Ok(())
}
fn message(mut event: Value) -> PyResult<()> {
    static FILE: OnceLock<Mutex<File>> = OnceLock::new();
    event["version"] = 1.into();
    if FILE.get().is_none() {
        let path = std::env::var_os("SHARDPACER_EVENT_FILE")
            .ok_or_else(|| PyValueError::new_err("missing runner event stream"))?;
        let file = OpenOptions::new().append(true).open(path)?;
        let _ = FILE.set(Mutex::new(file));
    }
    let mut line = serde_json::to_vec(&event).map_err(|e| PyValueError::new_err(e.to_string()))?;
    line.push(b'\n');
    FILE.get()
        .unwrap()
        .lock()
        .map_err(|_| PyRuntimeError::new_err("closed event stream"))?
        .write_all(&line)?;
    Ok(())
}
enum Permission {
    Allowed,
    Stopped,
    Deferred,
}
fn failure_limit(config: &Bound<'_, PyAny>) -> PyResult<i64> {
    Ok(config
        .call_method1("getoption", ("maxfail",))?
        .extract::<Option<i64>>()?
        .unwrap_or_default()
        .max(0))
}
// Newer pytest versions register the post-finalizer hook itself in every
// FixtureDef. Identify its actual code object once; user callbacks stay pending.
fn builtin_post_finalizer(py: Python<'_>) -> PyResult<Option<Bound<'_, PyAny>>> {
    let execute = py
        .import("_pytest.fixtures")?
        .getattr("FixtureDef")?
        .getattr("execute")?;
    for constant in execute
        .getattr("__code__")?
        .getattr("co_consts")?
        .try_iter()?
    {
        let code = constant?;
        if code
            .getattr("co_names")
            .and_then(|n| n.extract::<Vec<String>>())
            .is_ok_and(|names| names == ["node", "ihook", "pytest_fixture_post_finalizer"])
        {
            return Ok(Some(code));
        }
    }
    Ok(None)
}
// A fixture-free compatible pair needs no extra journal message. Pytest's active
// request also contains fixtures obtained dynamically with getfixturevalue().
fn shared_teardown(item: &Bound<'_, PyAny>) -> PyResult<(bool, bool)> {
    let Some(defs) = item
        .getattr("_request")
        .ok()
        .and_then(|r| r.getattr("_fixture_defs").ok())
    else {
        return Ok((false, false));
    };
    let mut shared = false;
    for fixture in defs.call_method0("values")?.try_iter()? {
        let fixture = fixture?;
        let scope = fixture.getattr("scope")?.extract::<String>()?;
        if matches!(scope.as_str(), "class" | "module" | "package" | "session") {
            shared = true;
            let Ok(finalizers) = fixture.getattr("_finalizers") else {
                return Ok((true, true));
            };
            let builtin = item
                .py()
                .import("_shardpacer_pytest")?
                .getattr("_builtin_post_finalizer")?;
            for callback in finalizers.try_iter()? {
                if !callback?.getattr("__code__").is_ok_and(|c| c.is(&builtin)) {
                    return Ok((true, true));
                }
            }
        }
    }
    if shared {
        let hook = item
            .getattr("ihook")?
            .getattr("pytest_fixture_post_finalizer")?;
        for entry in hook.call_method0("get_hookimpls")?.try_iter()? {
            let function = entry?.getattr("function")?;
            if !function
                .getattr("__module__")
                .and_then(|m| m.extract::<String>())
                .is_ok_and(|m| m.starts_with("_pytest."))
            {
                return Ok((true, true));
            }
        }
    }
    Ok((shared, false))
}
// With pytest -s, report sections cannot reconstruct binary output. Record offsets
// in the original process streams so each group member keeps its own raw bytes.
fn raw_offsets(py: Python<'_>, native: &Bound<'_, PyModule>) -> PyResult<Option<[u64; 2]>> {
    if !native.getattr("_uncaptured_group")?.is_truthy()? {
        return Ok(None);
    }
    let sys = py.import("sys")?;
    for name in ["stdout", "stderr"] {
        if let Ok(stream) = sys.getattr(name) {
            let _ = stream.call_method0("flush");
        }
    }
    let position = |fd| {
        std::fs::metadata(format!("/proc/self/fd/{fd}"))
            .ok()
            .filter(|m| m.is_file())
            .map(|m| m.len())
    };
    Ok(position(1).zip(position(2)).map(|(out, err)| [out, err]))
}
fn boundary(notice: Value) -> PyResult<Permission> {
    use std::io::{BufRead, BufReader};
    use std::os::unix::net::UnixStream;
    let Some(address) = std::env::var_os("SHARDPACER_BOUNDARY_SOCKET") else {
        return Ok(Permission::Allowed);
    };
    let mut socket = UnixStream::connect(address)?;
    let mut notice = notice;
    notice["version"] = 1.into();
    serde_json::to_writer(&mut socket, &notice)
        .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
    socket.write_all(b"\n")?;
    let mut line = String::new();
    BufReader::new(socket).read_line(&mut line)?;
    let reply: Value =
        serde_json::from_str(&line).map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
    if !line.ends_with('\n') || reply["version"] != 1 || reply["type"] != "boundary_decision" {
        return Err(PyRuntimeError::new_err("invalid test-start decision"));
    }
    match reply["allow"].as_bool() {
        Some(true) => Ok(Permission::Allowed),
        Some(false) if reply["deferred"] == true => Ok(Permission::Deferred),
        Some(false) => Ok(Permission::Stopped),
        None => Err(PyRuntimeError::new_err("missing test-start decision")),
    }
}
// A stop can arrive after pytest retained a shared fixture for its planned next item.
// Finish that real fixture through pytest and attach any teardown error to the last test.
fn drain_shared_fixture(py: Python<'_>, native: &Bound<'_, PyModule>) -> PyResult<()> {
    let last = native.getattr("_last_item")?;
    if last.is_none() {
        return Ok(());
    }
    let setup = native.getattr("_session")?.getattr("_setupstate")?;
    if !setup.getattr("stack")?.is_truthy()? {
        return Ok(());
    }
    let call = py
        .import("functools")?
        .call_method1("partial", (setup.getattr("teardown_exact")?, py.None()))?;
    let info = py
        .import("_pytest.runner")?
        .getattr("CallInfo")?
        .call_method1("from_call", (call, "teardown"))?;
    if !info.getattr("excinfo")?.is_none() {
        let kwargs = PyDict::new(py);
        kwargs.set_item("item", &last)?;
        kwargs.set_item("call", info)?;
        let hooks = last.getattr("ihook")?;
        let report = hooks.call_method("pytest_runtest_makereport", (), Some(&kwargs))?;
        let args = PyDict::new(py);
        args.set_item("report", report)?;
        hooks.call_method("pytest_runtest_logreport", (), Some(&args))?;
    }
    Ok(())
}
fn text(o: &Bound<'_, PyAny>) -> PyResult<String> {
    o.str()?.extract()
}
fn attr(o: &Bound<'_, PyAny>, key: &str) -> PyResult<String> {
    text(&o.getattr(key)?)
}
fn typed(o: &Bound<'_, PyAny>, depth: usize) -> PyResult<Value> {
    let name = o.get_type().name()?.to_string();
    let module = attr(&o.get_type(), "__module__")?;
    let value = if module != "builtins" || depth > 16 {
        Value::Null
    } else {
        match name.as_str() {
            "NoneType" => return Ok(json!({"kind":"none","value":null})),
            "bool" => json!(o.extract::<bool>()?),
            "int" => json!(text(o)?),
            "str" => match text(o) {
                Ok(s) => json!(s),
                Err(e) if e.is_instance_of::<pyo3::exceptions::PyUnicodeEncodeError>(o.py()) => {
                    // Python strings can contain unpaired UTF-16 surrogates.
                    // Give their reversible byte encoding a separate type so
                    // neither replacement characters nor bytes can alias it.
                    let encoded = o.call_method1("encode", ("utf-8", "surrogatepass"))?;
                    let hex = encoded.call_method0("hex")?.extract::<String>()?;
                    return Ok(json!({"kind":"str_surrogatepass","value":hex}));
                }
                Err(e) => return Err(e),
            },
            "float" => json!(o.call_method0("hex")?.extract::<String>()?),
            "bytes" => json!(o.call_method0("hex")?.extract::<String>()?),
            "tuple" | "list" => {
                let mut values = Vec::new();
                for child in o.try_iter()? {
                    values.push(typed(&child?, depth + 1)?)
                }
                if values
                    .iter()
                    .any(|v| v.get("kind") == Some(&json!("opaque")))
                {
                    Value::Null
                } else {
                    json!(values)
                }
            }
            _ => Value::Null,
        }
    };
    if value.is_null() {
        return Ok(json!({"kind":"opaque","value":null}));
    }
    Ok(json!({"kind":name,"value":value}))
}
fn item_event(item: &Bound<'_, PyAny>) -> PyResult<Value> {
    let node = attr(item, "nodeid")?;
    let mut params = serde_json::Map::new();
    if let Ok(call) = item.getattr("callspec") {
        for (k, v) in call.getattr("params")?.cast::<PyDict>()?.iter() {
            params.insert(text(&k)?, typed(&v, 0)?);
        }
    }
    if let Ok(call) = item.getattr("callspec") {
        let mut positions = std::collections::BTreeMap::new();
        for (k, v) in call.getattr("indices")?.cast::<PyDict>()?.iter() {
            positions.insert(text(&k)?, v.extract::<usize>()?);
        }
        // Pytest can collect the same typed values twice as separate invocation slots.
        // Parameter names accepted by pytest can never be this artificial tuple key in normal Python signatures.
        let mut key = String::from("@pytest:indices");
        while params.contains_key(&key) {
            key.push('@');
        }
        params.insert(key, json!({"kind":"pytest_indices","value":positions}));
    }
    let logical = if let Ok(name) = item.getattr("originalname")
        && !name.is_none()
    {
        format!(
            "{}::{}",
            attr(&item.getattr("parent")?, "nodeid")?,
            text(&name)?
        )
    } else {
        node.clone()
    };
    Ok(
        json!({"type":"item","nodeid":node,"logical_path":logical,"parameters":params,"compatible_module":compatible::module(item)}),
    )
}
fn report_event(report: &Bound<'_, PyAny>) -> PyResult<Value> {
    let phase = attr(report, "when")?;
    let mut v = json!({"type":"report","nodeid":attr(report,"nodeid")?,"when":phase,
                       "outcome":attr(report,"outcome")?,"monotonic_ns":timing::nanos(),"duration":report.getattr("duration").and_then(|d| d.extract::<f64>()).ok()});
    if let Ok(o) = report.getattr("wasxfail") {
        v["wasxfail"] = text(&o)?.into();
    }
    let repr = report.getattr("longrepr")?;
    if !repr.is_none() {
        v["details"] = text(&repr)?.into();
    }
    if let Ok(context) = report.getattr("context") {
        let mut args = serde_json::Map::new();
        for (key, value) in context.getattr("kwargs")?.cast::<PyDict>()?.iter() {
            args.insert(text(&key)?, typed(&value, 0)?);
        }
        let msg = context.getattr("msg")?;
        v["subtest"] = json!({"msg":if msg.is_none(){None}else{Some(text(&msg)?)},"kwargs":args});
    }
    if v.get("subtest").is_none()
        && let Some(selector) = v["nodeid"].as_str()
        && let Some(interval) = timing::take(selector, &phase)
    {
        v["observed"] = json!(interval);
    }
    let sections = report
        .getattr("sections")?
        .extract::<Vec<(String, String)>>()?;
    if !sections.is_empty() {
        v["sections"] = json!(sections);
    }
    Ok(v)
}

// Python's normal wrapper protocol lets pluggy discover the installed hookspec's argument
// names on both inspect.signature-based and __code__-based versions. The actual calls are Rust.
#[pyclass]
struct NativeHook {
    name: String,
    signature: Py<PyAny>,
}
#[pymethods]
impl NativeHook {
    fn __get__(
        slf: Py<Self>,
        _obj: Option<&Bound<'_, PyAny>>,
        _ty: Option<&Bound<'_, PyAny>>,
    ) -> Py<Self> {
        slf
    }
    #[getter]
    fn __wrapped__(&self, py: Python<'_>) -> Py<PyAny> {
        self.signature.clone_ref(py)
    }
    #[getter]
    fn __name__(&self) -> &str {
        &self.name
    }
    #[pyo3(signature=(*args))]
    fn __call__(&self, args: &Bound<'_, PyTuple>) -> PyResult<Option<i32>> {
        let obj = args.get_item(0)?;
        if self.name == "pytest_cmdline_main" {
            return crate::rewrite::compile(&obj).map(Some);
        }
        self.observe(args, &obj)?;
        Ok(None)
    }
}

impl NativeHook {
    fn observe(&self, args: &Bound<'_, PyTuple>, obj: &Bound<'_, PyAny>) -> PyResult<()> {
        match self.name.as_str() {
            "pytest_load_initial_conftests" => profile::remove_anchor(obj, &args.get_item(2)?),
            "pytest_sessionstart" => {
                profile("python_ready")?;
                let py = args.py();
                let sys = py.import("sys")?;
                let version: (u8, u8, u8) = sys
                    .getattr("version_info")?
                    .get_item(pyo3::types::PySlice::new(py, 0, 3, 1))?
                    .extract()?;
                let pytest = py
                    .import("pytest")?
                    .getattr("__version__")?
                    .extract::<String>()?;
                profile::supported(py, version, &pytest)?;
                let config = obj.getattr("config")?;
                let profile_enabled = std::env::var_os("SHARDPACER_PROFILE").is_some();
                if profile_enabled || std::env::var_os("SHARDPACER_ARTIFACT_MAP_FILE").is_some() {
                    timing::install(&config.getattr("pluginmanager")?, profile_enabled)?;
                }
                let xdist = config.call_method1("getoption", ("numprocesses", py.None()))?;
                if xdist.is_truthy()? {
                    return Err(PyValueError::new_err(
                        "pytest-xdist worker scheduling (-n/--numprocesses) cannot run inside a ShardPacer slot",
                    ));
                }
                let configuration = profile::configuration(&config)?;
                let (fingerprint, comparison) = profile::fingerprint(&config, &sys)?;
                let maxfail = failure_limit(&obj.getattr("config")?)?;
                let native = py.import("_shardpacer_pytest")?;
                native.setattr("_session", obj)?;
                if std::env::var_os("SHARDPACER_CHECK_TEARDOWN").is_some() {
                    native.setattr(
                        "_builtin_post_finalizer",
                        builtin_post_finalizer(py).unwrap_or(None),
                    )?;
                }
                let paths = PyDict::new(py);
                if let Some(file) = std::env::var_os("SHARDPACER_ARTIFACT_MAP_FILE") {
                    let bytes = std::fs::read(file)?;
                    let entries: std::collections::BTreeMap<String, String> =
                        serde_json::from_slice(&bytes)
                            .map_err(|e| PyValueError::new_err(e.to_string()))?;
                    if entries.is_empty()
                        || serde_json::to_vec(&entries)
                            .map_err(|e| PyValueError::new_err(e.to_string()))?
                            != bytes
                    {
                        return Err(PyValueError::new_err(
                            "invalid or duplicate artifact mapping",
                        ));
                    }
                    for (node, path) in entries {
                        paths.set_item(node, path)?;
                    }
                }
                let uncaptured_group = paths.len() > 1
                    && config
                        .call_method1("getoption", ("capture",))?
                        .extract::<String>()?
                        == "no";
                native.setattr("_artifact_paths", paths)?;
                native.setattr("_uncaptured_group", uncaptured_group)?;
                native.setattr("_reported", 0)?;
                if std::env::var_os("SHARDPACER_BOUNDARY_SOCKET").is_some() {
                    native.setattr("_completed", pyo3::types::PySet::empty(py)?)?;
                }
                native.setattr("_deferred", false)?;
                native.setattr("_withheld", false)?;
                native.setattr("_maxfail", maxfail)?;
                native.setattr("_last_item", py.None())?;
                native.setattr("_limit_stop", false)?;
                let mut environment = json!({"configuration":configuration,"profile_sha256":fingerprint,"comparison_sha256":comparison,"maxfail":maxfail,"python":version,"pytest":pytest,"executable":attr(&sys,"executable")?,
                    "platform":attr(&sys,"platform")?,"abi":py.import("sysconfig")?.call_method1("get_config_var",("SOABI",))?.extract::<String>()?});
                let seed = native.getattr("_hash_seed")?.extract::<Option<u32>>()?;
                if let Ok(expected) = std::env::var("SHARDPACER_EXPECT_ENV") {
                    let mut expected: Value = serde_json::from_str(&expected)
                        .map_err(|e| PyValueError::new_err(e.to_string()))?;
                    // The seed is a run binding, not a bytecode compatibility attribute.
                    let expected_seed =
                        expected.as_object_mut().and_then(|e| e.remove("hash_seed"));
                    if expected_seed != seed.map(Value::from) {
                        return Err(PyValueError::new_err(
                            "Python hash seed differs from collection",
                        ));
                    }
                    expected["executable"] = environment["executable"].clone();
                    // Previously admitted sessions stored the original ABI/version fields.
                    if expected.get("profile_sha256").is_none() {
                        expected["profile_sha256"] = environment["profile_sha256"].clone();
                    }
                    if expected.get("comparison_sha256").is_none() {
                        expected["comparison_sha256"] = environment["comparison_sha256"].clone();
                    }
                    if expected.get("configuration").is_none() {
                        // Pre-1.2 admissions did not store the paths.
                        environment.as_object_mut().unwrap().remove("configuration");
                    } else if expected["configuration"] != environment["configuration"] {
                        return Err(PyValueError::new_err(
                            "pytest root or configuration file changed after discovery",
                        ));
                    }
                    if expected != environment {
                        return Err(PyValueError::new_err(
                            "runner environment differs from bound collection",
                        ));
                    }
                }
                bytecode::install(&sys, &config, &environment)?;
                if let Some(seed) = seed {
                    environment["hash_seed"] = seed.into();
                }
                environment["type"] = "environment".into();
                message(environment)
            }
            "pytest_runtest_logstart" => {
                let nodeid = text(obj)?;
                let decision = boundary(json!({"type":"start","nodeid":nodeid}))?;
                if !matches!(decision, Permission::Allowed) {
                    let py = args.py();
                    let native = py.import("_shardpacer_pytest")?;
                    let deferred = matches!(decision, Permission::Deferred);
                    native.setattr("_deferred", deferred)?;
                    native.setattr("_limit_stop", !deferred)?;
                    drain_shared_fixture(py, &native)?;
                    let code = if deferred
                        && !native
                            .getattr("_session")?
                            .getattr("testsfailed")?
                            .is_truthy()?
                    {
                        0
                    } else {
                        1
                    };
                    native.setattr("_withheld", true)?;
                    py.import("pytest")?
                        .call_method1("exit", ("ShardPacer: next test start withheld", code))?;
                }
                if std::env::var_os("SHARDPACER_CHECK_TEARDOWN").is_some() {
                    let native = args.py().import("_shardpacer_pytest")?;
                    native.setattr("_last_item", native.getattr("_nodes")?.get_item(&nodeid)?)?;
                    native.setattr("_pending_shared_teardown", true)?;
                }
                let py = args.py();
                let native = py.import("_shardpacer_pytest")?;
                let mut event = json!({"type":"started","nodeid":nodeid});
                if let Some(nanos) = profile_time() {
                    event["nanos"] = nanos.into();
                }
                if let Some(position) = raw_offsets(py, &native)? {
                    event["raw_start"] = json!(position);
                }
                message(event)?;
                let paths = native.getattr("_artifact_paths")?;
                if let Some(path) = paths.cast::<PyDict>()?.get_item(&nodeid)? {
                    py.import("os")?
                        .getattr("environ")?
                        .set_item("SHARDPACER_ARTIFACTS", path)?;
                }
                Ok(())
            }
            "pytest_runtest_logfinish" => {
                let py = args.py();
                let native = py.import("_shardpacer_pytest")?;
                if let Some(end) = raw_offsets(py, &native)? {
                    message(json!({"type":"raw_output_end","nodeid":text(obj)?,"end":end}))?;
                }
                if std::env::var_os("SHARDPACER_CHECK_TEARDOWN").is_some()
                    && !native.getattr("_pending_shared_teardown")?.is_truthy()?
                    && native.getattr("_completed")?.contains(obj)?
                {
                    message(json!({"type":"member_closed","nodeid":text(obj)?}))?;
                }
                Ok(())
            }
            "pytest_collection" => profile("collect"),
            "pytest_collection_finish" => {
                profile("collection_finished")?;
                let nodes = PyDict::new(args.py());
                let expected = std::env::var_os("SHARDPACER_EXPECT_TESTS")
                    .map(|path| -> PyResult<serde_json::Map<String, Value>> {
                        serde_json::from_reader(File::open(path)?)
                            .map_err(|e| PyValueError::new_err(e.to_string()))
                    })
                    .transpose()?;
                let native = args.py().import("_shardpacer_pytest")?;
                let mapping = native.getattr("_artifact_paths")?;
                let paths = mapping.cast::<PyDict>()?;
                if expected.as_ref().is_some_and(|e| e.len() != paths.len()) {
                    return Err(PyValueError::new_err("incomplete artifact mapping"));
                }
                let mut selected = std::collections::BTreeSet::new();
                for item in obj.getattr("items")?.try_iter()? {
                    let item = item?;
                    let event = item_event(&item)?;
                    if let Some(expected) = expected.as_ref() {
                        let node = attr(&item, "nodeid")?;
                        let destination = paths
                            .get_item(&node)?
                            .ok_or_else(|| PyValueError::new_err("missing artifact destination"))?
                            .extract::<String>()?;
                        let mut identity = json!({"logical_path":event["logical_path"],"parameters":event["parameters"],"artifact_dir":destination});
                        // Previously admitted items have no pytest invocation indices.
                        if let Some(old) = expected
                            .get(&node)
                            .and_then(|v| v.get("parameters"))
                            .and_then(Value::as_object)
                            && !old.values().any(|p| p["kind"] == "pytest_indices")
                            && let Some(params) = identity["parameters"].as_object_mut()
                        {
                            params.retain(|_, p| p["kind"] != "pytest_indices");
                        }
                        if expected.get(&node) != Some(&identity) || !selected.insert(node.clone())
                        {
                            return Err(PyValueError::new_err(format!(
                                "pytest selection or parameters differ from admission for {node}"
                            )));
                        }
                    }
                    if std::env::var_os("SHARDPACER_CHECK_TEARDOWN").is_some() {
                        nodes.set_item(attr(&item, "nodeid")?, item)?;
                    }
                    message(event)?;
                }
                if expected.is_some_and(|e| e.len() != selected.len()) {
                    return Err(PyValueError::new_err(
                        "pytest selection lost a bound test before start",
                    ));
                }
                args.py()
                    .import("_shardpacer_pytest")?
                    .setattr("_nodes", nodes)?;
                Ok(())
            }
            "pytest_collectreport" => {
                if obj.getattr("failed")?.is_truthy()? {
                    message(
                        json!({"type":"collection_error","origin":attr(obj,"nodeid")?,"diagnostic":attr(obj,"longrepr")?}),
                    )?;
                }
                Ok(())
            }
            "pytest_runtest_logreport" => {
                let report = report_event(obj)?;
                if std::env::var_os("SHARDPACER_BOUNDARY_SOCKET").is_some() {
                    let native = args.py().import("_shardpacer_pytest")?;
                    if report["when"] == "teardown" && report.get("subtest").is_none() {
                        native
                            .getattr("_completed")?
                            .call_method1("add", (attr(obj, "nodeid")?,))?;
                    }
                    let total = native
                        .getattr("_session")?
                        .getattr("testsfailed")?
                        .extract::<u64>()?;
                    if native.getattr("_maxfail")?.is_truthy()?
                        && total > native.getattr("_reported")?.extract::<u64>()?
                    {
                        boundary(
                            json!({"type":"failures","nodeid":report["nodeid"],"total":total}),
                        )?;
                        native.setattr("_reported", total)?;
                    }
                }
                if std::env::var_os("SHARDPACER_CHECK_TEARDOWN").is_some()
                    && report["when"] == "call"
                    && report.get("subtest").is_none()
                {
                    let native = args.py().import("_shardpacer_pytest")?;
                    let item = native.getattr("_last_item")?;
                    let (shared, pending) = shared_teardown(&item)?;
                    native.setattr("_pending_shared_teardown", pending)?;
                    if native.getattr("_maxfail")?.is_truthy()? {
                        let mut notice =
                            json!({"type":"before_teardown","nodeid":report["nodeid"]});
                        if shared {
                            notice["shared"] = true.into();
                        }
                        if matches!(boundary(notice)?, Permission::Stopped) {
                            native.setattr("_limit_stop", true)?;
                            native
                                .getattr("_session")?
                                .setattr("shouldfail", "ShardPacer batch maxfail")?;
                        }
                    } else if shared {
                        boundary(json!({"type":"shared_teardown","nodeid":report["nodeid"]}))?;
                    }
                }
                message(report)
            }

            "pytest_keyboard_interrupt" => {
                let py = args.py();
                let exc = obj.getattr("value")?;
                let pytest = py.import("pytest")?;
                if exc.is_instance(&pytest.getattr("exit")?.getattr("Exception")?)?
                    && !py
                        .import("_shardpacer_pytest")?
                        .getattr("_withheld")
                        .is_ok_and(|value| value.is_truthy().unwrap_or(false))
                {
                    let native = py.import("_shardpacer_pytest")?;
                    let item = native
                        .getattr("_last_item")
                        .ok()
                        .filter(|o| !o.is_none())
                        .or_else(|| {
                            let items = native.getattr("_session").ok()?.getattr("items").ok()?;
                            (items.len().ok()? == 1)
                                .then(|| items.get_item(0).ok())
                                .flatten()
                        });
                    if let Some(item) = item
                        && let Ok(raw) = item.getattr("_report_sections")
                    {
                        let sections: Vec<(String, String, String)> = raw.extract()?;
                        message(
                            json!({"type":"interrupted_output","nodeid":attr(&item,"nodeid")?,"sections":sections}),
                        )?;
                    }
                    let requested: Option<i32> = exc.getattr("returncode")?.extract()?;
                    let code = match requested {
                        Some(code) => code,
                        None => pytest
                            .getattr("ExitCode")?
                            .getattr("INTERRUPTED")?
                            .extract()?,
                    };
                    let reason = attr(&exc, "msg")?;
                    message(json!({"type":"explicit_exit","code":code,"reason":reason}))?;
                    // Send the stop on the existing control stream before artifact transfer.
                    // A unit with all teardowns reported delivers its last normal result first.
                    if let Ok(completed) = native.getattr("_completed") {
                        for item in native.getattr("_session")?.getattr("items")?.try_iter()? {
                            let nodeid = attr(&item?, "nodeid")?;
                            if !completed.contains(&nodeid)? {
                                boundary(
                                    json!({"type":"session_exit","nodeid":nodeid,"code":code,"reason":reason}),
                                )?;
                                break;
                            }
                        }
                    }
                }
                Ok(())
            }
            "pytest_sessionfinish" => {
                let maxfail = failure_limit(&obj.getattr("config")?)?;
                let stopped = (maxfail > 0
                    && obj.getattr("testsfailed")?.extract::<i64>()? >= maxfail)
                    || args
                        .py()
                        .import("_shardpacer_pytest")?
                        .getattr("_limit_stop")?
                        .is_truthy()?;
                message(
                    json!({"type":"sessionfinish","code":args.get_item(1)?.extract::<i32>()?,"stopped_at_limit":stopped,"deferred":args.py().import("_shardpacer_pytest")?.getattr("_deferred")?.is_truthy()?}),
                )
            }
            _ => Err(PyValueError::new_err("unknown runner hook")),
        }
    }
}
#[pymodule(name = "_shardpacer_pytest")]
fn plugin(module: &Bound<'_, PyModule>) -> PyResult<()> {
    let py = module.py();
    // Capture the interpreter's launch environment before importing the test suite.
    module.add(
        "_hash_seed",
        std::env::var("PYTHONHASHSEED")
            .ok()
            .and_then(|v| v.parse::<u32>().ok()),
    )?;
    let compiler = std::env::var_os("SHARDPACER_COMPILE_REWRITES").is_some();
    let spec = py.import("_pytest.hookspec")?;
    let hooks: &[&str] = if compiler {
        &["pytest_cmdline_main"]
    } else {
        &[
            "pytest_load_initial_conftests",
            "pytest_sessionstart",
            "pytest_collection",
            "pytest_collectreport",
            "pytest_collection_finish",
            "pytest_runtest_logstart",
            "pytest_runtest_logfinish",
            "pytest_runtest_logreport",
            "pytest_keyboard_interrupt",
            "pytest_sessionfinish",
        ]
    };
    for &name in hooks {
        let native = Py::new(
            py,
            NativeHook {
                name: name.into(),
                signature: spec.getattr(name)?.unbind(),
            },
        )?;
        let method = py
            .import("builtins")?
            .getattr("staticmethod")?
            .call1((native,))?;
        let marker = py.import("pytest")?.getattr("hookimpl")?;
        let marked = if compiler || name == "pytest_load_initial_conftests" {
            let options = PyDict::new(py);
            options.set_item("tryfirst", true)?;
            marker.call((), Some(&options))?.call1((method,))?
        } else {
            marker.call1((method,))?
        };
        module.add(name, marked)?;
    }
    Ok(())
}
