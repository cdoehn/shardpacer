use super::*;
use std::path::{Component, PathBuf};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    version: u8,
    flutter: PathBuf,
    pub_cache: Option<PathBuf>,
}

fn profile(root: &Path, name: &Path) -> Result<Profile> {
    if name.is_absolute() || name == Path::new("flutter") {
        return Ok(Profile {
            version: 1,
            flutter: if name.is_absolute() {
                name.into()
            } else {
                "/opt/flutter/bin/flutter".into()
            },
            pub_cache: None,
        });
    }
    let [Component::Normal(_)] = name.components().collect::<Vec<_>>()[..] else {
        return Err(invalid("expected a registered profile name"));
    };
    let path = root.join("environments").join(name).join("flutter.json");
    let p: Profile = serde_json::from_reader(
        File::open(&path).map_err(|e| invalid(format!("profile {}: {e}", path.display())))?,
    )?;
    if p.version != 1
        || !p.flutter.is_absolute()
        || p.pub_cache.as_ref().is_some_and(|p| !p.is_absolute())
    {
        return Err(invalid("expected profile version 1 and absolute paths"));
    }
    Ok(p)
}

// Flutter writes SDK lock files and pub metadata even for an offline test.
// Each invocation gets its own upper layer on the runner's disk.
fn layer(cmd: &mut Command, area: &Path, source: &Path, target: &str, name: &str) -> Result<()> {
    let upper = area.join(format!("{name}-upper"));
    let work = area.join(format!("{name}-work"));
    fs::create_dir(&upper)?;
    fs::create_dir(&work)?;
    cmd.arg("--overlay-src")
        .arg(source)
        .arg("--overlay")
        .arg(upper)
        .arg(work)
        .arg(target);
    Ok(())
}

pub(crate) fn mount(
    cmd: &mut Command,
    root: &Path,
    area: &Path,
    job: &Job,
    run: Option<(String, Build)>,
) -> Result<()> {
    let profile = profile(root, &job.python)?;
    let tool = profile
        .flutter
        .canonicalize()
        .map_err(|e| invalid(format!("{}: {e}", profile.flutter.display())))?;
    let sdk = tool
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| invalid("missing SDK root"))?;
    if sdk.parent().is_none()
        || tool != sdk.join("bin/flutter")
        || !tool.is_file()
        || !sdk.join("bin/cache/dart-sdk/bin/dart").is_file()
        || !sdk.join("packages/flutter/pubspec.yaml").is_file()
    {
        return Err(invalid("expected bin/flutter in a prepared Linux SDK"));
    }
    layer(cmd, area, sdk, "/tools/flutter", "flutter")?;
    if let Some(cache) = &profile.pub_cache {
        if !cache.is_dir() {
            return Err(invalid("missing profile package cache"));
        }
        // Never mount the user's entire package cache or credential files.
        for kind in ["hosted", "hosted-hashes", "git"] {
            let path = cache.join(kind);
            if path.try_exists()? {
                if !path.symlink_metadata()?.is_dir() {
                    return Err(invalid("invalid package cache directory"));
                }
                layer(cmd, area, &path, &format!("/cache/pub/{kind}"), kind)?;
            }
        }
    }
    let file = area.join("flutter-request.json");
    serde_json::to_writer(
        File::create(&file)?,
        &Request {
            offline: profile.pub_cache.is_some(),
            run,
        },
    )?;
    cmd.arg("--ro-bind").arg(file).arg(REQUEST);
    for (name, target) in [(REPORT, RESULT), ("pytest-events.jsonl", EVENTS)] {
        let path = area.join(name);
        File::create(&path)?;
        cmd.arg("--bind").arg(path).arg(target);
    }
    for (name, value) in [
        ("PATH", "/tools/flutter/bin:/usr/bin:/bin"),
        ("PUB_CACHE", "/cache/pub"),
        ("CI", "true"),
        ("FLUTTER_SUPPRESS_ANALYTICS", "true"),
        ("DART_SUPPRESS_ANALYTICS", "true"),
    ] {
        cmd.args(["--setenv", name, value]);
    }
    cmd.arg("--ro-bind").arg(std::env::current_exe()?).args([
        "/shardpacer",
        "--remount-ro",
        "/",
        "--",
        "/shardpacer",
        "runner-flutter",
    ]);
    Ok(())
}
