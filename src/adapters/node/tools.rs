use super::*;
use std::path::Component;

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    version: u8,
    node: PathBuf,
    npm: Option<PathBuf>,
    pnpm: Option<PathBuf>,
    yarn: Option<PathBuf>,
    modules: Option<PathBuf>,
    cache: Option<PathBuf>,
}

fn profile(root: &Path, name: &Path) -> Result<Profile> {
    if name.is_absolute() || name == Path::new("node") {
        return Ok(Profile {
            version: 1,
            node: if name.is_absolute() {
                name.into()
            } else {
                "/usr/bin/node".into()
            },
            ..Default::default()
        });
    }
    let [Component::Normal(_)] = name.components().collect::<Vec<_>>()[..] else {
        return Err(invalid("expected a registered profile name"));
    };
    let path = root.join("environments").join(name).join("node.json");
    let profile: Profile = serde_json::from_reader(
        File::open(&path).map_err(|e| invalid(format!("profile {}: {e}", path.display())))?,
    )?;
    if profile.version != 1 || !profile.node.is_absolute() {
        return Err(invalid(
            "expected profile version 1 and an absolute Node executable",
        ));
    }
    Ok(profile)
}

fn directory(path: &Path) -> Result<&Path> {
    if !path.is_absolute()
        || path.parent().is_none()
        || !path.is_dir()
        || path.canonicalize()? != path
    {
        return Err(invalid(
            "expected a dedicated absolute directory without symbolic links",
        ));
    }
    Ok(path)
}

fn overlay(cmd: &mut Command, dir: &Path, path: &Path, target: &str, name: &str) -> Result<()> {
    let upper = dir.join(format!("node-{name}-upper"));
    let work = dir.join(format!("node-{name}-work"));
    fs::create_dir(&upper)?;
    fs::create_dir(&work)?;
    cmd.arg("--overlay-src")
        .arg(directory(path)?)
        .arg("--overlay")
        .arg(upper)
        .arg(work)
        .arg(target);
    Ok(())
}

pub(super) fn mount(
    cmd: &mut Command,
    root: &Path,
    dir: &Path,
    job: &Job,
    task: Task,
) -> Result<()> {
    let profile = profile(root, &job.python)?;
    let binary = profile
        .node
        .canonicalize()
        .map_err(|e| invalid(format!("Node executable: {e}")))?;
    if !binary.is_file() {
        return Err(invalid("missing Node executable"));
    }
    cmd.arg("--ro-bind").arg(binary).arg(NODE);
    for (name, path) in [
        ("npm", profile.npm),
        ("pnpm", profile.pnpm),
        ("yarn", profile.yarn),
    ] {
        if let Some(path) = path {
            cmd.arg("--ro-bind")
                .arg(directory(&path)?)
                .arg(format!("/tools/{name}"));
        }
    }
    if let Some(modules) = &profile.modules {
        if job
            .checkout
            .join("node_modules")
            .symlink_metadata()
            .is_ok_and(|s| !s.is_dir())
        {
            return Err(invalid("invalid node_modules mount point"));
        }
        overlay(cmd, dir, modules, "/work/node_modules", "modules")?;
    }
    if let Some(cache) = &profile.cache {
        overlay(cmd, dir, cache, "/cache/store", "cache")?;
    }
    for (key, value) in [
        ("PATH", "/tools/bin:/usr/bin:/bin"),
        ("CI", "true"),
        ("NO_COLOR", "1"),
        ("npm_config_update_notifier", "false"),
    ] {
        cmd.args(["--setenv", key, value]);
    }
    let path = dir.join("node-request.json");
    serde_json::to_writer(
        File::create(&path)?,
        &Request {
            adapter: job.adapter,
            prepared: profile.modules.is_some(),
            offline: profile.cache.is_some(),
            task,
        },
    )?;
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
        "runner-node",
    ]);
    Ok(())
}
