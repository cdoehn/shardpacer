use super::*;
use std::path::PathBuf;

// A named profile is local to the runner. No mount paths come from the
// submitted repository, its CMake cache or its CTest registration properties.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    version: u8,
    ctest: PathBuf,
    configuration: String,
    ninja: Option<PathBuf>,
    compiler_prefix: Option<PathBuf>,
    #[serde(default, deserialize_with = "options::definitions")]
    definitions: BTreeMap<String, bool>,
    configure_preset: Option<String>,
}

fn profile(root: &Path, name: &Path) -> Result<Profile> {
    if name.is_absolute() || name == Path::new("ctest") {
        return Ok(Profile {
            version: 1,
            ctest: if name.is_absolute() {
                name.into()
            } else {
                "/usr/bin/ctest".into()
            },
            configuration: "Release".into(),
            ninja: None,
            compiler_prefix: None,
            definitions: BTreeMap::new(),
            configure_preset: None,
        });
    }
    let [std::path::Component::Normal(_)] = name.components().collect::<Vec<_>>()[..] else {
        return Err(invalid("expected a registered profile name"));
    };
    let path = root.join("environments").join(name).join("ctest.json");
    let profile: Profile = serde_json::from_reader(
        File::open(&path).map_err(|e| invalid(format!("profile {}: {e}", path.display())))?,
    )?;
    if profile.version != 1
        || profile.configuration.is_empty()
        || !profile
            .configuration
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    {
        return Err(invalid("invalid profile version or configuration"));
    }
    Ok(profile)
}

fn absolute(path: &Path) -> Result<PathBuf> {
    if !path.is_absolute() {
        return Err(invalid("expected an absolute tool path"));
    }
    Ok(path.canonicalize()?)
}

pub(super) fn mount(
    cmd: &mut Command,
    root: &Path,
    area: &Path,
    job: &Job,
    selection: Vec<String>,
    expected: Option<Build>,
) -> Result<Request> {
    let profile = profile(root, &job.python)?;
    let ctest = absolute(&profile.ctest)?;
    let prefix = ctest
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| invalid("missing CMake prefix"))?;
    if ctest != prefix.join("bin/ctest") || !ctest.is_file() || !prefix.join("bin/cmake").is_file()
    {
        return Err(invalid(
            "expected bin/ctest and bin/cmake in one installation",
        ));
    }
    if prefix != Path::new("/usr") {
        for name in ["bin/cmake", "bin/ctest"] {
            cmd.arg("--ro-bind")
                .arg(prefix.join(name))
                .arg(Path::new("/tools/cmake").join(name));
        }
        for item in fs::read_dir(prefix.join("share"))? {
            let item = item?;
            if item.file_name().to_string_lossy().starts_with("cmake-")
                && item.file_type()?.is_dir()
            {
                cmd.arg("--ro-bind")
                    .arg(item.path())
                    .arg(Path::new("/tools/cmake/share").join(item.file_name()));
            }
        }
    }
    if let Some(ninja) = &profile.ninja {
        cmd.arg("--ro-bind")
            .arg(absolute(ninja)?)
            .arg("/tools/bin/ninja");
    }
    if let Some(prefix) = &profile.compiler_prefix {
        let dir = absolute(prefix)?;
        if !dir.join("bin/cc").is_file() && !dir.join("bin/c++").is_file() {
            return Err(invalid("missing compiler in profile prefix"));
        }
        cmd.arg("--ro-bind").arg(dir).arg("/tools/gcc").args([
            "--setenv",
            "LD_LIBRARY_PATH",
            "/tools/gcc/lib/x86_64-linux-gnu:/tools/gcc/lib64:/tools/gcc/lib",
        ]);
    }
    let request = Request {
        configuration: profile.configuration,
        ninja: profile.ninja.is_some(),
        options: Options {
            definitions: profile.definitions,
            configure_preset: profile.configure_preset,
        },
        selection,
        expected,
    };
    request.options.validate()?;
    if request
        .expected
        .as_ref()
        .is_some_and(|b| b.configuration != request.configuration || b.options != request.options)
    {
        return Err(invalid("configuration changed after collection"));
    }
    let file = area.join("ctest-request.json");
    serde_json::to_writer(File::create(&file)?, &request)?;
    cmd.arg("--ro-bind").arg(file).arg(REQUEST);
    for (name, target) in [
        ("ctest-result.json", RESULT),
        ("pytest-events.jsonl", EVENTS),
    ] {
        let path = area.join(name);
        File::create(&path)?;
        cmd.arg("--bind").arg(path).arg(target);
    }
    cmd.args([
        "--setenv",
        "PATH",
        "/tools/cmake/bin:/tools/bin:/tools/gcc/bin:/usr/bin:/bin",
    ])
    .arg("--ro-bind")
    .arg(std::env::current_exe()?)
    .args([
        "/shardpacer",
        "--remount-ro",
        "/",
        "--",
        "/shardpacer",
        "runner-ctest",
    ]);
    Ok(request)
}
