use super::*;
use std::fs;
use std::path::{Component, PathBuf};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    version: u8,
    go: PathBuf,
    module_cache: Option<PathBuf>,
    build_cache: Option<PathBuf>,
}

fn profile(root: &Path, name: &Path) -> Result<Profile> {
    if name.is_absolute() || name == Path::new("go") {
        let go = if name.is_absolute() {
            name.to_owned()
        } else if Path::new("/usr/local/go/bin/go").is_file() {
            "/usr/local/go/bin/go".into()
        } else {
            "/usr/bin/go".into()
        };
        return Ok(Profile {
            version: 1,
            go,
            module_cache: None,
            build_cache: None,
        });
    }
    let [Component::Normal(_)] = name.components().collect::<Vec<_>>()[..] else {
        return Err(invalid("expected a registered profile name"));
    };
    let path = root.join("environments").join(name).join("go.json");
    let profile: Profile = serde_json::from_reader(
        File::open(&path).map_err(|e| invalid(format!("profile {}: {e}", path.display())))?,
    )?;
    if profile.version != 1 || !profile.go.is_absolute() {
        return Err(invalid(
            "expected profile version 1 and an absolute bin/go path",
        ));
    }
    Ok(profile)
}

// Use only the selected SDK components. Ubuntu splits GOROOT between lib and share.
fn sdk(cmd: &mut Command, go: &Path) -> Result<()> {
    let binary = go
        .canonicalize()
        .map_err(|e| invalid(format!("{}: {e}", go.display())))?;
    let sdk = binary
        .parent()
        .and_then(Path::parent)
        .filter(|p| p.parent().is_some())
        .ok_or_else(|| invalid("missing SDK root"))?;
    if binary != sdk.join("bin/go") || !binary.is_file() || !sdk.join("src/runtime").is_dir() {
        return Err(invalid("expected bin/go in a prepared Linux SDK"));
    }
    for entry in [
        "bin",
        "src",
        "lib",
        "pkg/tool",
        "pkg/include",
        "VERSION",
        "go.env",
    ] {
        let source = sdk
            .join(entry)
            .canonicalize()
            .map_err(|e| invalid(format!("SDK {entry}: {e}")))?;
        if source.parent().is_none() {
            return Err(invalid("invalid SDK component"));
        }
        cmd.arg("--ro-bind")
            .arg(source)
            .arg(format!("/tools/go/{entry}"));
    }
    Ok(())
}

// The shared directory is only a lower layer. Even Go's own cache bookkeeping
// and module extraction go into the attempt's private upper layer.
fn cache(cmd: &mut Command, dir: &Path, source: &Path, name: &str) -> Result<()> {
    if !source.is_absolute() || source.parent().is_none() || !source.symlink_metadata()?.is_dir() {
        return Err(invalid("expected a dedicated absolute cache directory"));
    }
    let upper = dir.join(format!("go-{name}-upper"));
    let work = dir.join(format!("go-{name}-work"));
    fs::create_dir(&upper)?;
    fs::create_dir(&work)?;
    cmd.arg("--overlay-src")
        .arg(source)
        .arg("--overlay")
        .arg(upper)
        .arg(work)
        .arg(format!("/cache/{name}"));
    Ok(())
}

pub(super) fn mount(
    cmd: &mut Command,
    root: &Path,
    dir: &Path,
    job: &Job,
    request: Request,
) -> Result<()> {
    let p = profile(root, &job.python)?;
    sdk(cmd, &p.go)?;
    if let Some(path) = p.module_cache {
        cache(cmd, dir, &path, "modules")?;
        cmd.args(["--setenv", "GOPROXY", "off"]);
    }
    if let Some(path) = p.build_cache {
        cache(cmd, dir, &path, "build")?;
    }
    for (key, value) in [
        ("PATH", "/tools/go/bin:/usr/bin:/bin"),
        ("GOROOT", "/tools/go"),
        ("GOPATH", "/cache/gopath"),
        ("GOCACHE", "/cache/build"),
        ("GOMODCACHE", "/cache/modules"),
        ("GOENV", "off"),
        ("GOTOOLCHAIN", "local"),
    ] {
        cmd.args(["--setenv", key, value]);
    }
    let path = dir.join("go-request.json");
    serde_json::to_writer(File::create(&path)?, &request)?;
    cmd.arg("--ro-bind").arg(path).arg(REQUEST);
    for (file, target) in [(REPORT, RESULT), ("pytest-events.jsonl", EVENTS)] {
        let path = dir.join(file);
        File::create(&path)?;
        cmd.arg("--bind").arg(path).arg(target);
    }
    cmd.arg("--ro-bind").arg(std::env::current_exe()?).args([
        "/shardpacer",
        "--remount-ro",
        "/",
        "--",
        "/shardpacer",
        "runner-go",
    ]);
    Ok(())
}
