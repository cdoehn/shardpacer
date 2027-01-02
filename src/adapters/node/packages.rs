//! Resolve only project tools. No global test executable or npx fallback.
use super::*;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct Manager {
    name: String,
    version: String,
}

fn manager_command(entry: &Path) -> Command {
    let mut cmd = Command::new(NODE);
    cmd.arg(entry);
    // Ubuntu packages npm's dependencies separately. The selected Node path
    // inside the namespace has a different prefix. Keep this search path
    // local to npm so it never supplies test dependencies.
    if entry.ends_with("bin/npm-cli.js") && Path::new("/usr/share/nodejs").is_dir() {
        cmd.env("NODE_PATH", "/usr/share/nodejs");
    }
    cmd
}

fn version(entry: Option<&Path>) -> Result<String> {
    let out = entry
        .map_or_else(|| Command::new(NODE), manager_command)
        .arg("--version")
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()?;
    let value = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if !out.status.success()
        || value.is_empty()
        || value.len() > 128
        || value.chars().any(char::is_control)
    {
        return Err(invalid(
            "unable to identify Node or package manager version",
        ));
    }
    Ok(value)
}

fn executable(name: &str) -> Result<PathBuf> {
    let script = match name {
        "npm" => "bin/npm-cli.js",
        "pnpm" => "bin/pnpm.cjs",
        "yarn" => "bin/yarn.js",
        _ => return Err(invalid("unsupported package manager")),
    };
    let root = Path::new("/tools").join(name);
    let path = if root.exists() {
        root.join(script)
    } else {
        Path::new("/usr/bin").join(name)
    };
    path.canonicalize()
        .ok()
        .filter(|p| p.is_file())
        .ok_or_else(|| invalid(format!("missing {name} executable in runner profile")))
}

fn manager(project: &Value, locks: &[&str], prepared: bool) -> Result<Option<Manager>> {
    let declared = project
        .get("packageManager")
        .map(|v| {
            v.as_str()
                .and_then(|s| s.split_once('@'))
                .ok_or_else(|| invalid("expected packageManager name@version"))
        })
        .transpose()?;
    let selected = select(declared.map(|(n, _)| n), locks, prepared)?;
    let Some(name) = selected else {
        return Ok(None);
    };
    let actual = version(Some(&executable(name)?))?;
    if let Some((_, pin)) = declared
        && pin.split('+').next() != Some(actual.as_str())
    {
        return Err(invalid(
            "package manager version differs from packageManager",
        ));
    }
    Ok(Some(Manager {
        name: name.into(),
        version: actual,
    }))
}

fn select<'a>(name: Option<&'a str>, locks: &[&'a str], prepared: bool) -> Result<Option<&'a str>> {
    match (name, locks) {
        (Some(n), _) if !matches!(n, "npm" | "pnpm" | "yarn") => {
            Err(invalid("unsupported packageManager"))
        }
        (Some(n), []) if prepared => Ok(Some(n)),
        (Some(n), _) if locks.contains(&n) => Ok(Some(n)),
        (Some(_), _) => Err(invalid("packageManager has no matching lockfile")),
        (None, [one]) => Ok(Some(one)),
        (None, []) if prepared => Ok(None),
        (None, []) => Err(invalid("provide a lockfile or prepared node_modules")),
        _ => Err(invalid("ambiguous lockfiles, specify packageManager")),
    }
}

fn install(m: &Manager, offline: bool) -> Result<()> {
    let mut command = manager_command(&executable(&m.name)?);
    command.stdin(Stdio::null());
    match m.name.as_str() {
        "npm" => {
            command.args(["ci", "--no-audit", "--no-fund", "--cache=/cache/store"]);
        }
        "pnpm" => {
            command.args(["install", "--frozen-lockfile", "--store-dir=/cache/store"]);
        }
        "yarn" if m.version.starts_with("1.") => {
            command.args([
                "install",
                "--frozen-lockfile",
                "--non-interactive",
                "--cache-folder",
                "/cache/store",
            ]);
        }
        "yarn" => {
            command
                .args(["install", "--immutable"])
                .env("YARN_CACHE_FOLDER", "/cache/store");
            if offline {
                command.env("YARN_ENABLE_NETWORK", "0");
            }
        }
        _ => return Err(invalid("unsupported package manager")),
    }
    if offline && (m.name != "yarn" || m.version.starts_with("1.")) {
        command.arg("--offline");
    }
    if !command.status()?.success() {
        return Err(invalid(format!("{} locked install failed", m.name)));
    }
    Ok(())
}

fn matches_range(version: &str, range: &str, what: &str) -> Result<()> {
    // Use the Node toolchain's npm-compatible range parser, including || and hyphen ranges.
    let entry = [
        "/tools/npm/node_modules/semver/bin/semver.js",
        "/usr/share/nodejs/semver/bin/semver.js",
        "/usr/lib/node_modules/npm/node_modules/semver/bin/semver.js",
        "/work/node_modules/semver/bin/semver.js",
    ]
    .into_iter()
    .find(|p| Path::new(p).is_file())
    .ok_or_else(|| invalid("missing semver CLI in npm or prepared modules"))?;
    let status = Command::new(NODE)
        .args([entry, "--range", range, version.trim_start_matches('v')])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status()?;
    if !status.success() {
        return Err(invalid(format!(
            "{what} version {version} does not match the project"
        )));
    }
    Ok(())
}

fn json_file(path: &Path) -> Result<Value> {
    let f = File::open(path).map_err(|e| invalid(format!("{}: {e}", path.display())))?;
    let value: Value = serde_json::from_reader(f)?;
    if !value.is_object() {
        return Err(invalid("invalid package manifest"));
    }
    Ok(value)
}

fn local_file(path: &Path) -> Result<PathBuf> {
    let path = path
        .canonicalize()
        .map_err(|e| invalid(format!("{}: {e}", path.display())))?;
    if !path.is_file() || !path.starts_with("/work/node_modules") {
        return Err(invalid("local test tool outside node_modules"));
    }
    Ok(path)
}

fn local_tool(name: &str, node: &str) -> Result<(PathBuf, String, String)> {
    let root = Path::new("/work/node_modules").join(name);
    let meta = local_file(&root.join("package.json"))?;
    let pkg = json_file(&meta)?;
    if pkg["name"] != name {
        return Err(invalid("unexpected local test tool"));
    }
    let bin = pkg["bin"]
        .as_str()
        .or_else(|| pkg["bin"][name].as_str())
        .ok_or_else(|| invalid("missing local test executable"))?;
    let version = pkg["version"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| invalid("missing test package version"))?;
    let entry = local_file(&root.join(bin))?;
    if let Some(range) = pkg["engines"]["node"].as_str() {
        matches_range(node, range, "Node")?;
    }
    let hash = digest(&serde_json::to_vec(&(&pkg, digest(&fs::read(&entry)?)))?);
    Ok((entry, version.into(), hash))
}

pub(super) fn probe(req: &Request, framework: &Framework, expected: Option<&Build>) -> Result<()> {
    let node = version(None)?;
    if let Some(build) = expected {
        if node != build.node || req.prepared != build.prepared || req.adapter != build.adapter {
            return Err(invalid("Node environment differs from discovery"));
        }
        if let Some(m) = &build.manager
            && version(Some(&executable(&m.name)?))? != m.version
        {
            return Err(invalid("package manager differs from discovery"));
        }
    }
    if req.prepared {
        let (_, v, h) = local_tool(framework.package, &node)?;
        if expected.is_some_and(|b| b.package_version != v || b.tool_digest != h) {
            return Err(invalid("local test tool differs from discovery"));
        }
    }
    Ok(())
}

pub(super) fn prepare(req: &Request, framework: &Framework) -> Result<(Build, PathBuf)> {
    let node = version(None)?;
    let project = json_file(Path::new("package.json"))?;
    let mut config = BTreeMap::new();
    let mut locks = Vec::new();
    for (name, file) in [
        ("npm", "package-lock.json"),
        ("npm", "npm-shrinkwrap.json"),
        ("pnpm", "pnpm-lock.yaml"),
        ("yarn", "yarn.lock"),
    ] {
        if Path::new(file).is_file() {
            config.insert(file.to_owned(), digest(&fs::read(file)?));
            if !locks.contains(&name) {
                locks.push(name);
            }
        }
    }
    for entry in fs::read_dir(".")? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if (matches!(
            name.as_str(),
            "package.json"
                | "tsconfig.json"
                | ".npmrc"
                | ".yarnrc"
                | ".yarnrc.yml"
                | "pnpm-workspace.yaml"
        ) || framework
            .config_prefixes
            .iter()
            .any(|prefix| name.starts_with(prefix)))
            && entry.path().is_file()
        {
            config.insert(name, digest(&fs::read(entry.path())?));
        }
    }
    let manager = manager(&project, &locks, req.prepared)?;
    if let Some(range) = project["engines"]["node"].as_str() {
        matches_range(&node, range, "Node")?;
    }
    if !req.prepared {
        install(
            manager
                .as_ref()
                .ok_or_else(|| invalid("missing package manager"))?,
            req.offline,
        )?;
    }
    let (entry, package_version, tool_digest) = local_tool(framework.package, &node)?;
    if let Some(range) = project["devDependencies"][framework.package]
        .as_str()
        .or_else(|| project["dependencies"][framework.package].as_str())
    {
        matches_range(&package_version, range, framework.package)?;
    }
    Ok((
        Build {
            adapter: req.adapter,
            node,
            manager,
            prepared: req.prepared,
            package_version,
            tool_digest,
            configuration: digest(&serde_json::to_vec(&config)?),
            jest_failure_code: None,
        },
        entry,
    ))
}
