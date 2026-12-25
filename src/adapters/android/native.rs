use super::*;
use serde_json::json;
use std::io::Write;
use std::time::Instant;

// A successful Gradle process may still leave no fresh report. Communicate
// that fact out of band so stale diagnostics in its output cannot win.
fn checked_report<T>(task: &str, success: bool, result: Result<T>) -> Result<T> {
    if success && matches!(&result, Err(Error::Missing(_))) {
        serde_json::to_writer(
            File::create(RESULT)?,
            &MissingReport {
                missing_report_for: task.into(),
            },
        )?;
    }
    result
}

pub(super) fn run(request: Request) -> Result<()> {
    let build = binding::verify(
        &request,
        Path::new("/work"),
        Path::new("/tools/jdk"),
        Path::new("/tools/android"),
    )?;
    if crate::runner::tools::probing() {
        return Ok(());
    }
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
    let Some((selector, _)) = request.run else {
        for task in build.tasks() {
            report::clear(&selection::reports(task))?;
            gradle.args([task, "--rerun", "--test-dry-run"]);
        }
        let status = gradle.status()?;
        if !status.success() {
            return Err(invalid(format!("Gradle discovery {status}")));
        }
        let mut tests = Vec::new();
        for task in build.tasks() {
            tests.extend(
                checked_report(
                    task,
                    true,
                    report::discover(&selection::reports(task), task),
                )
                .map_err(|e| invalid(format!("{task}: {e}")))?,
            );
        }
        serde_json::to_writer(File::create(RESULT)?, &Discovery { build, tests })?;
        return Ok(());
    };
    let build = build.for_selector(&selector)?;
    let reports = selection::reports(&build.task);
    report::clear(&reports)?;
    gradle.args([&build.task, "--rerun"]);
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
    let case = checked_report(
        &build.task,
        status.success(),
        report::selected(&reports, name),
    )?;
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
