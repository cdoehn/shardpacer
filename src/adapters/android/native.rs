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
        "--init-script",
        destinations::INIT,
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
    let Some((selectors, _)) = &request.run else {
        for task in build.tasks() {
            gradle.args([task, "--rerun", "--test-dry-run"]);
        }
        let status = gradle.status()?;
        if !status.success() {
            return Err(invalid(format!("Gradle discovery {status}")));
        }
        let targets = destinations::load(&request)?;
        let mut tests = Vec::new();
        for task in build.tasks() {
            tests.extend(
                checked_report(
                    task,
                    true,
                    destinations::locate(&targets, task)
                        .and_then(|path| report::discover(path, task)),
                )
                .map_err(|e| invalid(format!("{task}: {e}")))?,
            );
        }
        serde_json::to_writer(File::create(RESULT)?, &Discovery { build, tests })?;
        return Ok(());
    };
    let task = selected_task(&build, selectors)?;
    gradle.args([task, "--rerun"]);
    let names = selectors
        .iter()
        .map(|s| selection::name(task, s))
        .collect::<Result<Vec<_>>>()?;
    for name in &names {
        gradle.args(["--tests", name]);
    }
    let mut events = File::create(EVENTS)?;
    let mut journal = |kind: &str| -> Result<()> {
        for selector in selectors {
            writeln!(
                events,
                "{}",
                json!({"version":1,"type":kind,"nodeid":selector})
            )?;
        }
        Ok(())
    };
    let start = Instant::now();
    let mut child = gradle.spawn()?;
    journal("started")?;
    let status = child.wait()?;
    let nanos = u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX);
    journal("member_closed")?;
    let exit_code = status
        .code()
        .ok_or_else(|| invalid("Gradle terminated by signal"))?;
    let targets = destinations::load(&request)?;
    let cases = checked_report(
        task,
        status.success(),
        destinations::locate(&targets, task).and_then(|path| report::selected(path, &names)),
    )?;
    let receipts = selectors
        .iter()
        .zip(cases)
        .map(|(selector, case)| {
            Ok(Receipt {
                selector: selector.clone(),
                build: build.for_selector(selector)?,
                exit_code,
                case,
                nanos,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    serde_json::to_writer(File::create(RESULT)?, &receipts)?;
    Ok(())
}
