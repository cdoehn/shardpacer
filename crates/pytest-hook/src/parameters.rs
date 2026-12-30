//! A reusable parameter proof must be fully typed. JSON arrays preserve both
//! pair order and key types, unlike JSON objects with string keys.
use super::*;
use pyo3::exceptions::{PyEOFError, PyIndexError, PyKeyError, PyKeyboardInterrupt, PyTypeError};
use pyo3::types::{
    PyBool, PyBytes, PyComplex, PyFloat, PyFrozenSet, PyInt, PyList, PyRange, PySet, PySlice,
    PyString, PyType,
};

/// Only accept the interpreter's own type objects. Reading a class name,
/// module or repr could execute arbitrary code and admits lookalikes.
fn builtin_type(o: &Bound<'_, PyAny>) -> Option<&'static str> {
    let py = o.py();
    macro_rules! known {
        ($($ty:ty => $name:literal),+ $(,)?) => {
            $(
                if o.is(py.get_type::<$ty>()) {
                    return Some($name);
                }
            )+
        };
    }
    known!(
        PyBool => "bool",
        PyInt => "int",
        PyFloat => "float",
        PyComplex => "complex",
        PyString => "str",
        PyBytes => "bytes",
        PyList => "list",
        PyTuple => "tuple",
        PyDict => "dict",
        PySet => "set",
        PyFrozenSet => "frozenset",
        PyRange => "range",
        PySlice => "slice",
        PyAny => "object",
        PyType => "type",
        PyEOFError => "EOFError",
        PyIndexError => "IndexError",
        PyKeyError => "KeyError",
        PyKeyboardInterrupt => "KeyboardInterrupt",
        PyRuntimeError => "RuntimeError",
        PyTypeError => "TypeError",
        PyValueError => "ValueError",
    );
    None
}

pub(super) fn typed(o: &Bound<'_, PyAny>) -> PyResult<Value> {
    // Limit expansion of shared subgraphs as well as recursive depth.
    let mut budget = 65_536;
    Ok(encode(o, &mut Vec::new(), &mut budget)?
        .unwrap_or_else(|| json!({"kind":"opaque","value":null})))
}

fn encode(
    o: &Bound<'_, PyAny>,
    parents: &mut Vec<usize>,
    budget: &mut usize,
) -> PyResult<Option<Value>> {
    if parents.len() > 16 || *budget == 0 {
        return Ok(None);
    }
    *budget -= 1;
    let (kind, value) = if o.is_none() {
        ("none", Value::Null)
    } else if o.is_exact_instance_of::<PyType>() {
        let Some(name) = builtin_type(o) else {
            return Ok(None);
        };
        ("builtin_type", json!(name))
    } else if o.is_exact_instance_of::<PyBool>() {
        ("bool", json!(o.extract::<bool>()?))
    } else if o.is_exact_instance_of::<PyInt>() {
        // Python can cap decimal conversion of very large integers.
        match text(o) {
            Ok(number) => ("int", Value::String(number)),
            Err(e) if e.is_instance_of::<PyValueError>(o.py()) => return Ok(None),
            Err(e) => return Err(e),
        }
    } else if o.is_exact_instance_of::<PyString>() {
        match text(o) {
            Ok(s) => ("str", Value::String(s)),
            Err(e) if e.is_instance_of::<pyo3::exceptions::PyUnicodeEncodeError>(o.py()) => {
                let encoded = o.call_method1("encode", ("utf-8", "surrogatepass"))?;
                (
                    "str_surrogatepass",
                    json!(encoded.call_method0("hex")?.extract::<String>()?),
                )
            }
            Err(e) => return Err(e),
        }
    } else if o.is_exact_instance_of::<PyFloat>() {
        if o.extract::<f64>()?.is_nan() {
            return Ok(None);
        }
        ("float", json!(o.call_method0("hex")?.extract::<String>()?))
    } else if o.is_exact_instance_of::<PyBytes>() {
        ("bytes", json!(o.call_method0("hex")?.extract::<String>()?))
    } else {
        let address = o.as_ptr() as usize;
        if parents.contains(&address) {
            return Ok(None);
        }
        parents.push(address);
        let mut values = Vec::new();
        let kind = if let Ok(dict) = o.cast_exact::<PyDict>() {
            if dict.len() > *budget / 2 {
                return Ok(None);
            }
            for (key, value) in dict.iter() {
                let Some(key) = encode(&key, parents, budget)? else {
                    return Ok(None);
                };
                let Some(value) = encode(&value, parents, budget)? else {
                    return Ok(None);
                };
                values.push(Value::Array(vec![key, value]));
            }
            "dict"
        } else {
            let kind = if o.is_exact_instance_of::<PyTuple>() {
                "tuple"
            } else if o.is_exact_instance_of::<PyList>() {
                "list"
            } else if o.is_exact_instance_of::<PyFrozenSet>() {
                "frozenset"
            } else {
                return Ok(None);
            };
            if o.len()? > *budget {
                return Ok(None);
            }
            for child in o.try_iter()? {
                let Some(value) = encode(&child?, parents, budget)? else {
                    return Ok(None);
                };
                values.push(value);
            }
            if kind == "frozenset" {
                // Canonicalize the typed proofs, never Python objects. Traversal
                // order can differ between discovery and the runner process.
                values.sort_by_cached_key(Value::to_string);
                if values.windows(2).any(|p| p[0] == p[1]) {
                    return Ok(None);
                }
            }
            kind
        };
        parents.pop();
        (kind, Value::Array(values))
    };
    let mut proof = serde_json::Map::new();
    proof.insert("kind".into(), Value::String(kind.into()));
    proof.insert("value".into(), value);
    Ok(Some(Value::Object(proof)))
}
