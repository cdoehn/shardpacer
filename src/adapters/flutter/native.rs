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
    Ok(Build {
        flutter: version,
        lock_sha256: crate::domain::digest(&fs::read("pubspec.lock")?),
    })
}

// Match flutter test's default file selection. Never load a suite to list
// it: a project's setup and test code belong to its granted invocation.
fn files() -> Result<Vec<String>> {
    let mut stack = vec![Path::new("test").to_owned()];
    let mut names = vec![];
    if !Path::new("test").symlink_metadata()?.is_dir() {
        return Err(invalid("expected a test directory"));
    }
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let kind = entry.file_type()?;
            if kind.is_dir() {
                stack.push(path);
                continue;
            }
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if !name.ends_with("_test.dart") || name.starts_with("._") {
                continue;
            }
            if kind.is_symlink() && !path.canonicalize()?.starts_with("/work") {
                return Err(invalid("test link outside snapshot"));
            }
            if path.is_file() {
                let key = path
                    .to_str()
                    .filter(|k| !k.contains(['\n', '\r']))
                    .ok_or_else(|| invalid("invalid test file name"))?;
                names.push(key.to_owned());
            }
        }
    }
    if names.is_empty() {
        return Err(invalid("no *_test.dart files under test/"));
    }
    names.sort_unstable();
    Ok(names)
}

pub(super) fn run(request: Request) -> Result<()> {
    let files = files()?;
    let build = prepare(request.offline)?;
    let Some((selector, expected)) = request.run else {
        serde_json::to_writer(File::create(RESULT)?, &Discovery { build, files })?;
        return Ok(());
    };
    if build != expected || files.binary_search(&selector).is_err() {
        return Err(invalid(
            "file, SDK or dependency resolution changed since discovery",
        ));
    }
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
