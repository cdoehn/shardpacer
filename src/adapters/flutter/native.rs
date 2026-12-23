use super::*;
use serde_json::json;
use std::io::Write;
use std::time::Instant;

fn flutter() -> Command {
    let mut command = Command::new(SDK);
    command.arg("--no-version-check").stdin(Stdio::null());
    command
}

fn prepare(offline: bool) -> Result<Build> {
    let mut pub_get = flutter();
    pub_get.args(["pub", "get"]);
    if offline {
        pub_get.arg("--offline");
    }
    let output = pub_get.output()?;
    if !output.status.success() {
        return Err(invalid(format!(
            "pub get {}: {}\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr),
            String::from_utf8_lossy(&output.stdout)
        )));
    }
    // pub get initializes the SDK version cache and resolves the dependencies
    // inside this checkout. Only that resolution may be used for the test.
    Ok(Build {
        flutter: version()?,
        lock_sha256: crate::domain::digest(&fs::read("pubspec.lock")?),
    })
}
fn version() -> Result<Version> {
    let version: Version =
        serde_json::from_reader(File::open("/tools/flutter/bin/cache/flutter.version.json")?)?;
    if [
        &version.framework_version,
        &version.framework_revision,
        &version.engine_revision,
        &version.dart_sdk_version,
    ]
    .iter()
    .any(|v| v.is_empty())
    {
        return Err(invalid("incomplete SDK version"));
    }
    Ok(version)
}

pub(super) fn run(request: Request) -> Result<()> {
    if crate::runner::tools::probing() {
        let installed = version()?;
        if request.run.is_some_and(|(_, b)| b.flutter != installed) {
            return Err(invalid("SDK version differs from discovery"));
        }
        return Ok(());
    }
    let root = Path::new("/work");
    let Some((selector, expected)) = request.run else {
        let files = selection::files(root)?;
        let build = prepare(request.offline)?;
        serde_json::to_writer(File::create(RESULT)?, &Discovery { build, files })?;
        return Ok(());
    };
    let build = prepare(request.offline)?;
    if build != expected {
        return Err(invalid(
            "SDK or dependency resolution changed since discovery",
        ));
    }
    selection::verify(root, &selector)?;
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
    let mut child = flutter()
        .args(["test", "--machine", "--no-pub", &selector])
        .spawn()?;
    journal("started")?;
    let status = child.wait()?;
    let nanos = u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX);
    journal("member_closed")?;
    let exit_code = status
        .code()
        .ok_or_else(|| invalid("test process terminated by signal"))?;
    serde_json::to_writer(
        File::create(RESULT)?,
        &Receipt {
            selector,
            build,
            exit_code,
            nanos,
        },
    )?;
    Ok(())
}
