//! Inspect only the boundaries controlled by the runner. CMake resolves conditions,
//! expands project variables and configures the build inside the namespace.
use super::*;
use serde_json::Value;

fn names(v: &Value) -> Result<Vec<&str>> {
    match v {
        Value::Null => Ok(Vec::new()),
        Value::String(s) => Ok(vec![s]),
        Value::Array(values) => values
            .iter()
            .map(|name| {
                name.as_str()
                    .ok_or_else(|| invalid("invalid preset name or include"))
            })
            .collect(),
        _ => Err(invalid("invalid preset name or include")),
    }
}

fn projects(source: &Path) -> Result<BTreeMap<String, Value>> {
    let mut files = vec![source.join("CMakePresets.json")];
    let mut seen = BTreeSet::new();
    let mut presets = BTreeMap::new();
    while let Some(file) = files.pop() {
        let path = file
            .canonicalize()
            .map_err(|e| invalid(format!("preset file {}: {e}", file.display())))?;
        if !path.starts_with(source) || !path.is_file() {
            return Err(invalid("preset file outside snapshot"));
        }
        if !seen.insert(path.clone()) {
            continue;
        }
        let data: Value = serde_json::from_reader(File::open(&path)?)?;
        for name in names(&data["include"])? {
            files.push(path.parent().unwrap().join(name));
        }
        if let Some(items) = data["configurePresets"].as_array() {
            for p in items {
                let key = p["name"]
                    .as_str()
                    .ok_or_else(|| invalid("configure preset without a name"))?;
                if presets.insert(key.to_owned(), p.clone()).is_some() {
                    return Err(invalid(format!("duplicate configure preset {key:?}")));
                }
            }
        }
    }
    Ok(presets)
}

fn check_path(path: &str) -> Result<()> {
    let path = path.replace("${sourceDir}", "/work");
    let dir = Path::new(&path);
    if (dir.is_absolute() && !dir.starts_with("/work") && dir != Path::new(BUILD))
        || dir
            .components()
            .any(|c| c == std::path::Component::ParentDir)
        || path.contains("$env{")
        || path.contains("$penv{")
    {
        return Err(invalid(
            "preset binaryDir outside the project or private build directory",
        ));
    }
    Ok(())
}

pub(super) fn check(source: &Path, name: &str, request: &Request, generator: &str) -> Result<()> {
    let presets = projects(source)?;
    let mut stack = vec![name];
    let mut seen = BTreeSet::new();
    // Inheritance is left-to-right. A value in a child takes precedence over its parents.
    let mut fields = BTreeSet::new();
    let mut vars = BTreeSet::new();
    while let Some(label) = stack.pop() {
        if !seen.insert(label) {
            continue;
        }
        let p = presets
            .get(label)
            .ok_or_else(|| invalid(format!("unknown project configure preset {label:?}")))?;
        if label == name && p["hidden"] == true {
            return Err(invalid(format!("hidden configure preset {label:?}")));
        }
        stack.extend(names(&p["inherits"])?.into_iter().rev());
        if let Some(dir) = p["binaryDir"].as_str()
            && fields.insert("binaryDir")
        {
            check_path(dir)?;
        }
        if let Some(g) = p["generator"].as_str()
            && fields.insert("generator")
            && g != generator
        {
            return Err(invalid(format!(
                "preset generator {g:?} conflicts with {generator}"
            )));
        }
        if !p["toolchainFile"].is_null() {
            return Err(invalid("preset cannot replace the toolchainFile"));
        }
        if let Some(env) = p["environment"].as_object() {
            for k in env.keys() {
                if matches!(
                    k.as_str(),
                    "PATH" | "CC" | "CXX" | "ASM" | "LD_PRELOAD" | "LD_LIBRARY_PATH"
                ) || k.starts_with("CMAKE_")
                {
                    return Err(invalid(format!("protected preset environment key {k}")));
                }
            }
        }
        if let Some(cache) = p["cacheVariables"].as_object() {
            for (key, value) in cache {
                if !vars.insert(key) || value.is_null() {
                    continue;
                }
                let v = value.get("value").unwrap_or(value);
                if matches!(
                    key.as_str(),
                    "CMAKE_MAKE_PROGRAM"
                        | "CMAKE_HOME_DIRECTORY"
                        | "CMAKE_CACHEFILE_DIR"
                        | "CMAKE_TOOLCHAIN_FILE"
                        | "CMAKE_GENERATOR"
                        | "CMAKE_PROJECT_INCLUDE"
                        | "CMAKE_PROJECT_INCLUDE_BEFORE"
                        | "CMAKE_PROJECT_TOP_LEVEL_INCLUDES"
                ) || (key.starts_with("CMAKE_")
                    && (key.ends_with("_COMPILER") || key.ends_with("_COMPILER_LAUNCHER")))
                    || (key == "CMAKE_BUILD_TYPE" && v.as_str() != Some(&request.configuration))
                {
                    return Err(invalid(format!(
                        "protected or conflicting preset option {key}"
                    )));
                }
                if let Some(flag) = request.options.definitions.get(key)
                    && boolean(v) != Some(*flag)
                {
                    return Err(invalid(format!(
                        "definition {key} conflicts with configure preset {name:?}"
                    )));
                }
            }
        }
    }
    Ok(())
}

pub(super) fn boolean(value: &Value) -> Option<bool> {
    if let Some(b) = value.as_bool() {
        return Some(b);
    }
    match value.as_str()?.to_ascii_uppercase().as_str() {
        "1" | "ON" | "YES" | "TRUE" | "Y" => Some(true),
        "0" | "OFF" | "NO" | "FALSE" | "N" => Some(false),
        _ => None,
    }
}
