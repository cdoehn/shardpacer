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

fn ndk(revision: &str) -> Result<sdk::Ndk> {
    let path = Path::new("/tools/android/ndk").join(revision);
    let properties = fs::read_to_string(path.join("source.properties"))?;
    let revisions = properties.lines().filter_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == "Pkg.Revision").then(|| value.trim())
    });
    if !revisions.eq([revision]) {
        return Err(invalid("unexpected NDK revision"));
    }
    Ok(sdk::Ndk {
        revision: revision.to_owned(),
        sha256: fingerprint(
            &path,
            &[
                "source.properties",
                "ndk-build",
                "build/ndk-build",
                "build/cmake/android.toolchain.cmake",
            ],
        )?,
    })
}

fn binding(context: &selection::Context) -> Result<Build> {
    let task = context.task()?;
    let platform =
        Path::new("/tools/android/platforms").join(format!("android-{}", context.platform));
    let tools = Path::new("/tools/android/build-tools").join(&context.build_tools);
    let version = fs::read_to_string(tools.join("source.properties"))?;
    if !version.lines().any(|line| {
        line.split_once('=').is_some_and(|(key, value)| {
            key.trim() == "Pkg.Revision" && value.trim() == context.build_tools
        })
    }) {
        return Err(invalid("unexpected build tools revision"));
    }
    Ok(Build {
        task,
        wrapper_sha256: fingerprint(
            Path::new("/work"),
            &[
                "gradlew",
                "gradle/wrapper/gradle-wrapper.jar",
                "gradle/wrapper/gradle-wrapper.properties",
            ],
        )?,
        jdk_sha256: fingerprint(
            Path::new("/tools/jdk"),
            &["release", "bin/java", "bin/javac"],
        )?,
        platform: context.platform.clone(),
        ndk: context.ndk.as_deref().map(ndk).transpose()?,
        android_jar_sha256: fingerprint(&platform, &["android.jar"])?,
        build_tools: context.build_tools.clone(),
        build_tools_sha256: fingerprint(
            &tools,
            &["source.properties", "aapt2", "core-lambda-stubs.jar"],
        )?,
    })
}

pub(super) fn run(request: Request) -> Result<()> {
    let build = binding(&request.profile)?;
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
    let Some((selector, expected)) = request.run else {
        let status = gradle.arg("--test-dry-run").status()?;
        if !status.success() {
            return Err(invalid(format!("Gradle discovery {status}")));
        }
        let tests = report::discover(&reports, &build.task)?;
        serde_json::to_writer(File::create(RESULT)?, &Discovery { build, tests })?;
        return Ok(());
    };
    if build != expected {
        return Err(invalid(
            "wrapper, JDK, SDK, NDK or task changed since collection",
        ));
    }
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
