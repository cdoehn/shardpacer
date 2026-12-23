//! Run only inside the private runner namespace. Use the CMake File API for
//! compiler identities and CTest's native index selection for literal names.
use super::*;
use crate::domain::digest;
use serde_json::{Value, json};
use std::io::{BufWriter, Write};

fn output(mut command: Command) -> Result<Vec<u8>> {
    let output = command.output()?;
    if !output.status.success() {
        return Err(invalid(format!(
            "{command:?} exited with {}: {}{}",
            output.status,
            String::from_utf8_lossy(&output.stderr),
            String::from_utf8_lossy(&output.stdout)
        )));
    }
    Ok(output.stdout)
}

fn version(program: &str) -> Result<String> {
    let mut command = Command::new(program);
    command.arg("--version");
    let bytes = output(command)?;
    String::from_utf8_lossy(&bytes)
        .lines()
        .next()
        .map(str::to_owned)
        .ok_or_else(|| invalid("missing tool version"))
}

fn configure(request: &Request) -> Result<Build> {
    let query = Path::new(BUILD).join(".cmake/api/v1/query");
    fs::create_dir_all(&query)?;
    File::create(query.join("toolchains-v1"))?;
    let generator = if request.ninja {
        "Ninja"
    } else {
        "Unix Makefiles"
    };
    if let Some(name) = &request.options.configure_preset {
        preset::check(Path::new("/work"), name, request, generator)?;
    }
    let mut command = Command::new("cmake");
    command
        .args(["-S", "/work", "-B", BUILD, "-G", generator])
        .arg(format!("-DCMAKE_BUILD_TYPE={}", request.configuration));
    request.options.configure(&mut command, request.ninja)?;
    let status = command.status()?;
    if !status.success() {
        return Err(invalid(format!(
            "configure {}: {status}",
            request.configuration
        )));
    }
    let mut toolchain = BTreeMap::from([
        ("generator".into(), generator.into()),
        ("arch".into(), std::env::consts::ARCH.into()),
    ]);
    let cache = fs::read_to_string(Path::new(BUILD).join("CMakeCache.txt"))?;
    let configured = cache.lines().find_map(|line| {
        line.strip_prefix("CMAKE_BUILD_TYPE:")
            .and_then(|kv| kv.split_once('='))
    });
    if configured.map(|(_, v)| v) != Some(request.configuration.as_str()) {
        return Err(invalid("CMake changed the requested build configuration"));
    }
    for (name, flag) in &request.options.definitions {
        let value = cache
            .lines()
            .find_map(|line| line.strip_prefix(name)?.strip_prefix(':')?.split_once('='));
        if value.is_none_or(|(kind, v)| {
            kind != "BOOL" || preset::boolean(&Value::String(v.into())) != Some(*flag)
        }) {
            return Err(invalid(format!(
                "CMake changed requested definition {name}"
            )));
        }
    }
    let mut found = false;
    for file in fs::read_dir(query.with_file_name("reply"))? {
        let file = file?;
        if !file
            .file_name()
            .to_string_lossy()
            .starts_with("toolchains-v1-")
        {
            continue;
        }
        if found {
            return Err(invalid("ambiguous CMake toolchain report"));
        }
        found = true;
        let reply: Value = serde_json::from_reader(File::open(file.path())?)?;
        for entry in reply["toolchains"]
            .as_array()
            .ok_or_else(|| invalid("missing toolchains"))?
        {
            let language = entry["language"]
                .as_str()
                .ok_or_else(|| invalid("missing language"))?;
            let compiler = &entry["compiler"];
            for key in ["id", "version", "target", "path"] {
                if let Some(value) = compiler[key].as_str() {
                    toolchain.insert(format!("{language}.{key}"), value.to_owned());
                }
            }
        }
    }
    if !found {
        return Err(invalid("CMake toolchains-v1 reply missing"));
    }
    Ok(Build {
        ctest: version("ctest")?,
        cmake: version("cmake")?,
        configuration: request.configuration.clone(),
        options: request.options.clone(),
        toolchain,
        registry_sha256: String::new(),
    })
}

#[derive(Serialize, Deserialize)]
struct Property {
    name: String,
    value: Value,
}
#[derive(Serialize, Deserialize)]
struct Test {
    name: String,
    #[serde(default)]
    command: Vec<String>,
    #[serde(default)]
    properties: Vec<Property>,
}
#[derive(Deserialize)]
struct List {
    kind: String,
    tests: Vec<Test>,
}

fn command(build: &Build, subset: bool) -> Command {
    let mut cmd = Command::new("ctest");
    cmd.current_dir(BUILD).args(["-C", &build.configuration]);
    if subset {
        cmd.args(["-I", SELECTION]);
    }
    cmd
}

fn registrations(build: &Build, subset: bool) -> Result<Vec<Test>> {
    let mut cmd = command(build, subset);
    cmd.arg("--show-only=json-v1");
    let list: List = serde_json::from_slice(&output(cmd)?)?;
    let mut unique = BTreeSet::new();
    if list.kind != "ctestInfo"
        || list.tests.iter().any(|t| {
            t.name.is_empty() || t.name.contains(['\n', '\r', '\0']) || !unique.insert(&t.name)
        })
    {
        return Err(invalid("ambiguous or invalid CTest registration"));
    }
    Ok(list.tests)
}

// Include unselected fixture helpers when connecting components, but never
// promote them to batch members. DEPENDS orders only tests already selected.
fn groups(tests: &[Test], selected: &BTreeSet<&str>) -> Result<Vec<Vec<String>>> {
    let names = tests
        .iter()
        .map(|t| t.name.as_str())
        .collect::<BTreeSet<_>>();
    let mut components = Vec::new();
    let mut resources: BTreeMap<(&str, &str), Vec<String>> = BTreeMap::new();
    for test in tests {
        for p in &test.properties {
            let kind = match p.name.as_str() {
                "FIXTURES_SETUP" | "FIXTURES_CLEANUP" | "FIXTURES_REQUIRED" => "fixture",
                "RESOURCE_LOCK" => "lock",
                "DEPENDS" => "depends",
                "RUN_SERIAL" | "RESOURCE_GROUPS" if p.value != false => {
                    return Ok(vec![selected.iter().map(|s| s.to_string()).collect()]);
                }
                _ => continue,
            };
            let values = p
                .value
                .as_array()
                .ok_or_else(|| invalid(format!("invalid {} property", p.name)))?;
            for value in values {
                let key = value
                    .as_str()
                    .ok_or_else(|| invalid("invalid dependency"))?;
                if kind == "depends" {
                    if names.contains(key) {
                        components.push(vec![test.name.clone(), key.into()])
                    }
                } else {
                    resources
                        .entry((kind, key))
                        .or_default()
                        .push(test.name.clone());
                }
            }
        }
    }
    components.extend(resources.into_values());
    let mut groups = crate::batch::normalized_groups(&components)?;
    for group in &mut groups {
        group.retain(|name| selected.contains(name.as_str()));
    }
    groups.retain(|group| group.len() > 1);
    Ok(groups)
}

fn subset(build: &Build, all: &[Test], selected: &BTreeSet<&str>) -> Result<Vec<Test>> {
    // The leading empty range prevents CTest's default "all" selection.
    // Index numbers come exclusively from the fresh complete registration list.
    let mut file = BufWriter::new(File::create(SELECTION)?);
    write!(file, "0,0,")?;
    let mut count = 0;
    for (index, test) in all.iter().enumerate() {
        if selected.contains(test.name.as_str()) {
            write!(file, ",{}", index + 1)?;
            count += 1;
        }
    }
    if count != selected.len() || count == 0 {
        return Err(invalid("empty or unknown test selection"));
    }
    writeln!(file)?;
    file.flush()?;
    let active = registrations(build, true)?;
    let names = active
        .iter()
        .map(|t| t.name.as_str())
        .collect::<BTreeSet<_>>();
    if !selected.is_subset(&names) {
        return Err(invalid("native test selection changed"));
    }
    Ok(active)
}

pub(super) fn run(request: Request) -> Result<()> {
    let mut build = configure(&request)?;
    if let Some(bound) = &request.expected
        && (bound.ctest != build.ctest
            || bound.cmake != build.cmake
            || bound.toolchain != build.toolchain
            || bound.configuration != build.configuration
            || bound.options != build.options)
    {
        return Err(invalid(
            "toolchain or configuration changed since discovery",
        ));
    }
    let status = Command::new("cmake")
        .args([
            "--build",
            BUILD,
            "--config",
            &build.configuration,
            "--parallel",
            "1",
        ])
        .status()?;
    if !status.success() {
        return Err(invalid(format!("build {}: {status}", build.configuration)));
    }
    let all = registrations(&build, false)?;
    build.registry_sha256 = digest(&serde_json::to_vec(&all)?);
    let executing = request.expected.is_some();
    if request
        .expected
        .as_ref()
        .is_some_and(|expected| *expected != build)
    {
        return Err(invalid("test registrations changed since discovery"));
    }
    let mut selected = request
        .selection
        .iter()
        .map(String::as_str)
        .collect::<BTreeSet<_>>();
    let filtered = !selected.is_empty();
    let active = if filtered {
        subset(&build, &all, &selected)?
    } else {
        if executing {
            return Err(invalid("empty grant"));
        }
        selected.extend(all.iter().map(|t| t.name.as_str()));
        Vec::new()
    };
    if !executing {
        let groups = groups(if filtered { &active } else { &all }, &selected)?;
        let names = all.into_iter().map(|t| t.name).collect();
        serde_json::to_writer(
            File::create(RESULT)?,
            &Discovery {
                build,
                names,
                groups,
            },
        )?;
        return Ok(());
    }
    if selected.len() != request.selection.len() {
        return Err(invalid("duplicate granted test"));
    }
    let mut events = BufWriter::new(File::create(EVENTS)?);
    let mut journal = |kind: &str| -> Result<()> {
        for name in &request.selection {
            writeln!(events, "{}", json!({"version":1,"type":kind,"nodeid":name}))?;
        }
        Ok(events.flush()?)
    };
    // A nonempty selection can consist entirely of disabled tests. CTest's
    // --no-tests=error would turn that valid result into an infrastructure
    // failure. Require the exact nonempty set in the JUnit report instead.
    let mut child = command(&build, true)
        .args(["--output-on-failure", "--output-junit", JUNIT, "-j", "1"])
        .spawn()?;
    journal("started")?;
    let status = child.wait()?;
    journal("member_closed")?;
    let names = active.into_iter().map(|t| t.name).collect();
    let report = report::read(build, names, status.code(), &fs::read_to_string(JUNIT)?)?;
    serde_json::to_writer(File::create(RESULT)?, &report)?;
    Ok(())
}
