use super::*;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::io::{self, Write};
use std::time::Instant;

fn fingerprint(root: &Path, files: &[&str]) -> Result<String> {
    let mut hash = Sha256::new();
    for name in files {
        let mut file = File::open(root.join(name)).map_err(|e| invalid(format!("{name}: {e}")))?;
        if !file.metadata()?.is_file() {
            return Err(invalid(format!("not a file: {name}")));
        }
        if files.len() > 1 {
            hash.update(file.metadata()?.len().to_be_bytes());
        }
        io::copy(&mut file, &mut hash)?;
    }
    Ok(format!("{:x}", hash.finalize()))
}

fn component(root: &Path, file: &str) -> Result<std::path::PathBuf> {
    let path = root.join(file);
    if !path.is_file() || path.canonicalize()? != path {
        return Err(invalid(format!(
            "missing or linked SDK file {}",
            path.display()
        )));
    }
    Ok(path)
}

fn property(root: &Path, key: &str) -> Result<String> {
    let data = fs::read_to_string(component(root, "source.properties")?)?;
    let mut values = data.lines().filter_map(|line| {
        let (name, value) = line.split_once('=')?;
        (name.trim() == key).then(|| value.trim())
    });
    match (values.next(), values.next()) {
        (Some(value), None) => Ok(value.to_owned()),
        _ => Err(invalid(format!(
            "missing or duplicate {key} in {}",
            root.display()
        ))),
    }
}

fn ndk(sdk: &Path, revision: &str) -> Result<sdk::Ndk> {
    let path = sdk.join("ndk").join(revision);
    if property(&path, "Pkg.Revision")? != revision {
        return Err(invalid("unexpected NDK revision"));
    }
    let files = [
        "source.properties",
        "ndk-build",
        "build/ndk-build",
        "build/cmake/android.toolchain.cmake",
    ];
    for name in files {
        component(&path, name)?;
    }
    Ok(sdk::Ndk {
        revision: revision.to_owned(),
        sha256: fingerprint(&path, &files)?,
    })
}

fn binding(request: &Request, work: &Path, jdk: &Path, sdk: &Path) -> Result<Build> {
    let context = &request.profile;
    let task = context.task()?;
    let platform = sdk.join(format!("platforms/android-{}", context.platform));
    let tools = sdk.join("build-tools").join(&context.build_tools);
    component(&platform, "android.jar")?;
    if platform.join("source.properties").try_exists()? {
        let api = property(&platform, "AndroidVersion.ApiLevel")?;
        // The SDK manager can describe android-37 as API 37.0.
        if api != context.platform.to_string()
            && !matches!(context.platform, sdk::Platform::Api(n) if api == format!("{n}.0"))
        {
            return Err(invalid("unexpected Android platform version"));
        }
    }
    if property(&tools, "Pkg.Revision")? != context.build_tools {
        return Err(invalid("unexpected build tools revision"));
    }
    let build = Build {
        task,
        wrapper_sha256: fingerprint(
            work,
            &[
                "gradlew",
                "gradle/wrapper/gradle-wrapper.jar",
                "gradle/wrapper/gradle-wrapper.properties",
            ],
        )?,
        jdk_sha256: fingerprint(jdk, &["release", "bin/java", "bin/javac"])?,
        platform: context.platform.clone(),
        ndk: context
            .ndk
            .as_deref()
            .map(|revision| ndk(sdk, revision))
            .transpose()?,
        android_jar_sha256: fingerprint(&platform, &["android.jar"])?,
        build_tools: context.build_tools.clone(),
        build_tools_sha256: fingerprint(
            &tools,
            &["source.properties", "aapt2", "core-lambda-stubs.jar"],
        )?,
    };
    if request
        .run
        .as_ref()
        .is_some_and(|(_, expected)| &build != expected)
    {
        return Err(invalid(
            "wrapper, JDK, SDK, NDK or task changed since collection",
        ));
    }
    Ok(build)
}

pub(super) fn run(request: Request) -> Result<()> {
    let build = binding(
        &request,
        Path::new("/work"),
        Path::new("/tools/jdk"),
        Path::new("/tools/android"),
    )?;
    let reports = request.profile.reports(&build.task);
    let mut gradle = Command::new("./gradlew");
    gradle.stdin(Stdio::null()).args([
        "--no-daemon",
        "--max-workers=1",
        "--no-build-cache",
        "--console=plain",
        "-Pandroid.builder.sdkDownload=false",
        "-Dorg.gradle.java.home=/tools/jdk",
        "-Pkotlin.compiler.execution.strategy=in-process",
    ]);
    if request.offline {
        gradle.arg("--offline");
    }
    gradle.args([&build.task, "--rerun"]);
    report::clear(&reports)?;
    let Some((selector, _)) = request.run else {
        let status = gradle.arg("--test-dry-run").status()?;
        if !status.success() {
            return Err(invalid(format!("Gradle discovery {status}")));
        }
        let tests = report::discover(&reports, &build.task)?;
        serde_json::to_writer(File::create(RESULT)?, &Discovery { build, tests })?;
        return Ok(());
    };
    let name = selection::name(&build.task, &selector)?;
    let mut events = File::create(EVENTS)?;
    let mut journal = |kind: &str| -> Result<()> {
        writeln!(
            events,
            "{}",
            json!({"version":1,"type":kind,"nodeid":selector})
        )?;
        Ok(())
    };
    let start = Instant::now();
    let mut child = gradle.args(["--tests", name]).spawn()?;
    journal("started")?;
    let status = child.wait()?;
    let nanos = u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX);
    journal("member_closed")?;
    let exit_code = status
        .code()
        .ok_or_else(|| invalid("Gradle terminated by signal"))?;
    let case = report::selected(&reports, name)?;
    serde_json::to_writer(
        File::create(RESULT)?,
        &Receipt {
            selector,
            build,
            exit_code,
            case,
            nanos,
        },
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_changed_bindings_before_invoking_gradle() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().canonicalize().unwrap();
        let write = |name: &str, data: &str| {
            let file = base.join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, data).unwrap();
        };
        for file in [
            "gradlew",
            "gradle/wrapper/gradle-wrapper.jar",
            "gradle/wrapper/gradle-wrapper.properties",
            "release",
            "bin/java",
            "bin/javac",
            "build-tools/35.0.0/aapt2",
            "build-tools/35.0.0/core-lambda-stubs.jar",
            "platforms/android-37.1/android.jar",
            "platforms/android-37/android.jar",
            "ndk/29.0.1/ndk-build",
            "ndk/29.0.1/build/ndk-build",
            "ndk/29.0.1/build/cmake/android.toolchain.cmake",
        ] {
            write(file, "original");
        }
        write(
            "build-tools/35.0.0/source.properties",
            "Pkg.Revision = 35.0.0",
        );
        write(
            "platforms/android-37/source.properties",
            "AndroidVersion.ApiLevel=37.0",
        );
        write(
            "platforms/android-37.1/source.properties",
            "AndroidVersion.ApiLevel=37.1",
        );
        write("ndk/29.0.1/source.properties", "Pkg.Revision=29.0.1");
        let mut req = Request {
            profile: selection::Context {
                module: ":app".into(),
                variant: "debug".into(),
                platform: sdk::Platform::Minor("37.1".into()),
                ndk: Some("29.0.1".into()),
                build_tools: "35.0.0".into(),
            },
            offline: true,
            run: None,
        };
        let check = |r: &Request| binding(r, &base, &base, &base);
        let build = check(&req).unwrap();
        req.run = Some((":app:testDebugUnitTest#probe.Test.method".into(), build));
        assert!(check(&req).is_ok());
        req.profile.platform = sdk::Platform::Api(37);
        assert!(check(&req).is_err());
        req.profile.platform = sdk::Platform::Minor("37.1".into());
        req.profile.ndk = None;
        assert!(check(&req).is_err());
        req.profile.ndk = Some("29.0.1".into());
        for file in [
            "platforms/android-37.1/android.jar",
            "ndk/29.0.1/ndk-build",
            "ndk/29.0.1/build/cmake/android.toolchain.cmake",
        ] {
            write(file, "replaced");
            assert!(check(&req).is_err(), "{file}");
            write(file, "original");
            assert!(check(&req).is_ok());
        }
    }
}
