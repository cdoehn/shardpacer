use super::*;
use std::path::{Component, PathBuf};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    version: u8,
    jdk: PathBuf,
    android_sdk: PathBuf,
    gradle_user_home: Option<PathBuf>,
    module: String,
    variant: String,
    platform: u32,
    build_tools: String,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Context {
    pub module: String,
    pub variant: String,
    pub platform: u32,
    pub build_tools: String,
}

impl Context {
    pub fn task(&self) -> Result<String> {
        let path = self
            .module
            .strip_prefix(':')
            .ok_or_else(|| invalid("expected :module"))?;
        if !path.is_empty()
            && path.split(':').any(|part| {
                part.is_empty()
                    || matches!(part, "." | "..")
                    || !part
                        .chars()
                        .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))
            })
        {
            return Err(invalid("invalid Gradle module"));
        }
        let mut variant = self.variant.chars();
        let initial = variant
            .next()
            .filter(char::is_ascii_lowercase)
            .ok_or_else(|| invalid("expected a lower camel case variant"))?;
        if !variant
            .as_str()
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
            || self.platform == 0
            || self.build_tools.split('.').count() != 3
            || self
                .build_tools
                .split('.')
                .any(|part| part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()))
        {
            return Err(invalid(
                "invalid variant, SDK platform or build tools revision",
            ));
        }
        Ok(format!(
            "{}:test{}{}UnitTest",
            self.module.trim_end_matches(':'),
            initial.to_ascii_uppercase(),
            variant.as_str()
        ))
    }

    pub fn reports(&self, task: &str) -> PathBuf {
        let mut base = PathBuf::from("/work");
        base.extend(self.module.split(':').filter(|part| !part.is_empty()));
        base.join("build/test-results")
            .join(task.rsplit(':').next().unwrap_or_default())
    }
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

pub(super) fn mount(
    cmd: &mut Command,
    root: &Path,
    area: &Path,
    job: &Job,
    run: Option<(String, Build)>,
) -> Result<()> {
    let path = &job.python;
    let [Component::Normal(_)] = path.components().collect::<Vec<_>>()[..] else {
        return Err(invalid("expected a registered profile name"));
    };
    let file = root
        .join("environments")
        .join(path)
        .join("android-jvm.json");
    let p: Profile = serde_json::from_reader(
        File::open(&file).map_err(|e| invalid(format!("profile {}: {e}", file.display())))?,
    )?;
    let profile = Context {
        module: p.module,
        variant: p.variant,
        platform: p.platform,
        build_tools: p.build_tools,
    };
    let task = profile.task()?;
    let sdk = directory(&p.android_sdk)?;
    let jdk = directory(&p.jdk)?;
    if p.version != 1
        || !jdk.join("bin/java").is_file()
        || !jdk.join("bin/javac").is_file()
        || run.as_ref().is_some_and(|(_, build)| build.task != task)
    {
        return Err(invalid(
            "expected version 1, a complete JDK and the collected task",
        ));
    }
    cmd.arg("--ro-bind").arg(jdk).arg("/tools/jdk");
    for part in [
        format!("platforms/android-{}", profile.platform),
        format!("build-tools/{}", profile.build_tools),
    ] {
        let source = directory(&sdk.join(&part))?;
        if !source.starts_with(&sdk) {
            return Err(invalid("component escapes the SDK"));
        }
        cmd.arg("--ro-bind")
            .arg(source)
            .arg(format!("/tools/android/{part}"));
    }
    // Never expose a developer's init scripts, properties, signing keys or daemon.
    // Gradle must be able to lock and update its own view of the offline caches.
    if let Some(home) = &p.gradle_user_home {
        let home = directory(home)?;
        for (index, part) in cache_parts(&home)?.iter().enumerate() {
            let source = directory(&home.join(part))?;
            if !source.starts_with(&home) {
                return Err(invalid("cache escapes Gradle home"));
            }
            let upper = area.join(format!("gradle-{index}-upper"));
            let work = area.join(format!("gradle-{index}-work"));
            fs::create_dir(&upper)?;
            fs::create_dir(&work)?;
            cmd.arg("--overlay-src")
                .arg(source)
                .arg("--overlay")
                .arg(upper)
                .arg(work)
                .arg(format!("/home/test/.gradle/{part}"));
        }
    }
    let file = area.join("android-request.json");
    serde_json::to_writer(
        File::create(&file)?,
        &Request {
            profile,
            offline: p.gradle_user_home.is_some(),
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
        ("JAVA_HOME", "/tools/jdk"),
        (
            "JAVA_TOOL_OPTIONS",
            "-Duser.home=/home/test -XX:ActiveProcessorCount=2",
        ),
        ("PATH", "/tools/jdk/bin:/usr/bin:/bin"),
        ("ANDROID_HOME", "/tools/android"),
        ("ANDROID_SDK_ROOT", "/tools/android"),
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
    Ok(())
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

    #[test]
    fn local_task_accepts_nested_modules_and_rejects_path_and_task_injection() {
        let mut profile = Context {
            module: ":shop:app".into(),
            variant: "demoDebug".into(),
            platform: 35,
            build_tools: "35.0.0".into(),
        };
        let task = profile.task().unwrap();
        assert_eq!(task, ":shop:app:testDemoDebugUnitTest");
        assert_eq!(
            profile.reports(&task),
            Path::new("/work/shop/app/build/test-results/testDemoDebugUnitTest")
        );
        for name in [
            ":shop:..",
            ":app/../../run",
            ":app::tool",
            "--tests",
            "app",
            ":app --tests",
        ] {
            profile.module = name.into();
            assert!(profile.task().is_err());
        }
        profile.module = ":".into();
        assert_eq!(profile.task().unwrap(), ":testDemoDebugUnitTest");
        profile.variant = "debug:connectedAndroidTest".into();
        assert!(profile.task().is_err());
    }
}
