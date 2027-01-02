use super::*;
use components::Field;
use std::path::{Component, PathBuf};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    version: u8,
    jdk: PathBuf,
    android_sdk: PathBuf,
    gradle_user_home: Option<PathBuf>,
    #[serde(default, deserialize_with = "present")]
    maven_repository: Option<PathBuf>,
    #[serde(default, deserialize_with = "present")]
    module: Option<String>,
    #[serde(default, deserialize_with = "present")]
    variant: Option<String>,
    #[serde(default, deserialize_with = "present")]
    modules: Option<Vec<selection::Target>>,
    platform: sdk::Platform,
    ndk: Option<String>,
    build_tools: String,
}

// An explicit null must not be mistaken for an omitted selection field.
fn present<'de, T: Deserialize<'de>, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

fn directory(path: &Path) -> Result<PathBuf> {
    if !path.is_absolute() || !path.is_dir() {
        return Err(invalid(format!(
            "expected absolute directory {}",
            path.display()
        )));
    }
    let path = path.canonicalize()?;
    if path.parent().is_none() {
        return Err(invalid("unexpected filesystem root"));
    }
    Ok(path)
}

// The runner area is private to one probe, discovery or attempt. Both
// dependency stores require writable lock files, even for offline builds.
pub(super) fn overlay(
    cmd: &mut Command,
    area: &Path,
    source: &Path,
    key: &str,
    target: &str,
) -> Result<()> {
    let upper = area.join(format!("{key}-upper"));
    let work = area.join(format!("{key}-work"));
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

// Gradle stores expensive dependency transforms separately for each release.
// Only expose that subtree. Execution history and cached test outputs stay private.
fn cache_parts(home: &Path) -> Result<Vec<String>> {
    let mut parts = vec!["wrapper/dists".into(), "caches/modules-2".into()];
    let caches = directory(&home.join("caches"))?;
    if !caches.starts_with(home) {
        return Err(invalid("caches escape Gradle home"));
    }
    for entry in fs::read_dir(caches)? {
        let entry = entry?;
        let version = entry.file_name();
        let Some(version) = version.to_str() else {
            continue;
        };
        if !version.contains('.')
            || !version
                .split('.')
                .all(|part| !part.is_empty() && part.bytes().all(|c| c.is_ascii_digit()))
            || !entry.file_type()?.is_dir()
        {
            continue;
        }
        let transforms = entry.path().join("transforms");
        if transforms.try_exists()? {
            if !transforms.symlink_metadata()?.is_dir() {
                return Err(invalid("invalid Gradle transforms directory"));
            }
            parts.push(format!("caches/{version}/transforms"));
        }
    }
    Ok(parts)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlainProfile {
    version: u8,
    jdk: PathBuf,
    #[serde(default = "root_task")]
    tasks: Vec<String>,
    gradle_user_home: Option<PathBuf>,
    #[serde(default, deserialize_with = "present")]
    maven_repository: Option<PathBuf>,
}

fn root_task() -> Vec<String> {
    vec![":test".into()]
}

fn read_profile<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    Ok(serde_json::from_reader(File::open(path).map_err(|e| {
        invalid(format!("profile {}: {e}", path.display()))
    })?)?)
}

fn mount_sdk(cmd: &mut Command, profile: &selection::Context, sdk: &Path) -> Result<()> {
    for (field, version, prefix) in [
        (
            Field::Platform,
            profile.platform.to_string(),
            "platforms/android-",
        ),
        (
            Field::BuildTools,
            profile.build_tools.clone(),
            "build-tools/",
        ),
    ]
    .into_iter()
    .chain(
        profile
            .ndk
            .iter()
            .map(|version| (Field::Ndk, version.clone(), "ndk/")),
    ) {
        let part = format!("{prefix}{version}");
        let requested = sdk.join(&part);
        if !requested.try_exists()? {
            let field = field.name();
            return Err(invalid(format!(
                "missing SDK component {part} · profile {field}={version} · provision this version in android_sdk"
            )));
        }
        let source = directory(&requested)?;
        if source != requested {
            return Err(invalid(format!("unexpected SDK component link: {part}")));
        }
        cmd.arg("--ro-bind")
            .arg(source)
            .arg(format!("/tools/android/{part}"));
    }
    cmd.args([
        "--setenv",
        "ANDROID_HOME",
        "/tools/android",
        "--setenv",
        "ANDROID_SDK_ROOT",
        "/tools/android",
    ]);
    Ok(())
}

pub(crate) fn mount(
    cmd: &mut Command,
    root: &Path,
    area: &Path,
    job: &Job,
    run: Option<(Vec<String>, Build)>,
) -> Result<()> {
    configure(cmd, root, area, job, run).map(|_| ())
}

pub(super) fn configure(
    cmd: &mut Command,
    root: &Path,
    area: &Path,
    job: &Job,
    run: Option<(Vec<String>, Build)>,
) -> Result<Request> {
    let path = &job.python;
    let [Component::Normal(_)] = path.components().collect::<Vec<_>>()[..] else {
        return Err(invalid("expected a registered profile name"));
    };
    let base = root.join("environments").join(path);
    let (version, jdk, gradle_user_home, maven_repository, profile) = match job.adapter {
        Kind::GradleJvm => {
            let p: PlainProfile = read_profile(&base.join("gradle-jvm.json"))?;
            (
                p.version,
                p.jdk,
                p.gradle_user_home,
                p.maven_repository,
                selection::Project::Jvm { tasks: p.tasks },
            )
        }
        Kind::AndroidJvm => {
            let p: Profile = read_profile(&base.join("android-jvm.json"))?;
            let profile = selection::Context {
                modules: match (p.module, p.variant, p.modules) {
                    (Some(module), Some(variant), None) => {
                        vec![selection::Target { module, variant }]
                    }
                    (None, None, Some(modules)) => modules,
                    _ => {
                        return Err(invalid(
                            "use either module and variant or an explicit modules list",
                        ));
                    }
                },
                platform: p.platform,
                ndk: p.ndk,
                build_tools: p.build_tools,
            };
            profile.tasks()?;
            let sdk = directory(&p.android_sdk)?;
            mount_sdk(cmd, &profile, &sdk)?;
            (
                p.version,
                p.jdk,
                p.gradle_user_home,
                p.maven_repository,
                selection::Project::Android(profile),
            )
        }
        _ => return Err(invalid("expected a Gradle adapter")),
    };
    let tasks = profile.tasks()?;
    let jdk = directory(&jdk)?;
    if version != 1
        || !jdk.join("bin/java").is_file()
        || !jdk.join("bin/javac").is_file()
        || run.as_ref().is_some_and(|(_, build)| {
            build.kind() != job.adapter || build.tasks().ne(tasks.iter().map(String::as_str))
        })
    {
        return Err(invalid(
            "expected version 1, a complete JDK and the collected task",
        ));
    }
    cmd.arg("--ro-bind").arg(jdk).arg("/tools/jdk");
    // Never expose a developer's init scripts, properties, signing keys or daemon.
    // Gradle must be able to lock and update its own view of the offline caches.
    if let Some(home) = &gradle_user_home {
        let home = directory(home)?;
        for (index, part) in cache_parts(&home)?.iter().enumerate() {
            let source = directory(&home.join(part))?;
            if !source.starts_with(&home) {
                return Err(invalid("cache escapes Gradle home"));
            }
            overlay(
                cmd,
                area,
                &source,
                &format!("gradle-{index}"),
                &format!("/home/test/.gradle/{part}"),
            )?;
        }
    }
    if let Some(repo) = &maven_repository {
        maven::mount(cmd, area, repo)?;
    }
    let file = area.join("android-request.json");
    let request = Request {
        gradle_selection: job.gradle_selection.clone(),
        profile,
        offline: gradle_user_home.is_some(),
        maven: maven_repository.is_some(),
        run,
    };
    serde_json::to_writer(File::create(&file)?, &request)?;
    // A runner readiness probe has no selected method and never runs Gradle.
    if !matches!(&request.run, Some((selector, _)) if selector.is_empty()) {
        destinations::mount(cmd, area, &request)?;
    }
    cmd.arg("--ro-bind").arg(file).arg(REQUEST);
    for (name, target) in [(REPORT, RESULT), ("pytest-events.jsonl", EVENTS)] {
        let path = area.join(name);
        File::create(&path)?;
        cmd.arg("--bind").arg(path).arg(target);
    }
    for (name, value) in [
        ("JAVA_HOME", "/tools/jdk"),
        (
            "JAVA_TOOL_OPTIONS",
            "-Duser.home=/home/test -XX:ActiveProcessorCount=2",
        ),
        ("PATH", "/tools/jdk/bin:/usr/bin:/bin"),
        ("GRADLE_USER_HOME", "/home/test/.gradle"),
        ("CI", "true"),
    ] {
        cmd.args(["--setenv", name, value]);
    }
    cmd.arg("--ro-bind").arg(std::env::current_exe()?).args([
        "/shardpacer",
        "--remount-ro",
        "/",
        "--",
        "/shardpacer",
        "runner-android-jvm",
    ]);
    Ok(request)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn offline_profile_exposes_only_dependencies_and_versioned_transforms() {
        let home = tempfile::tempdir().unwrap();
        for path in [
            "caches/8.10.2/transforms",
            "caches/8.10.2/executionHistory",
            "caches/build-cache-1",
            "caches/custom/transforms",
            "init.d",
            "daemon",
        ] {
            fs::create_dir_all(home.path().join(path)).unwrap();
        }
        assert_eq!(
            cache_parts(home.path()).unwrap(),
            [
                "wrapper/dists",
                "caches/modules-2",
                "caches/8.10.2/transforms"
            ]
        );
        fs::create_dir_all(home.path().join("caches/9.0")).unwrap();
        std::os::unix::fs::symlink(home.path(), home.path().join("caches/9.0/transforms")).unwrap();
        assert!(cache_parts(home.path()).is_err());
    }
}
