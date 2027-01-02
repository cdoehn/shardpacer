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

fn select_task(
    gradle: &mut Command,
    task: &str,
    names: &[&str],
    proof: Option<&FullSelection>,
) -> Result<()> {
    gradle.args([task, "--rerun"]);
    if let Some(full) = proof
        && full.covers(task, names)?
    {
        return Ok(());
    }
    for name in names {
        gradle.args(["--tests", *name]);
    }
    Ok(())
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
        "-Dorg.gradle.java.home=/tools/jdk",
        "-Pkotlin.compiler.execution.strategy=in-process",
    ]);
    if build.kind() == Kind::AndroidJvm {
        gradle.arg("-Pandroid.builder.sdkDownload=false");
    }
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
    let tasks = by_task(&build, selectors.iter().map(String::as_str))?;
    if tasks.len() > 1 {
        // A failing task must not suppress the other requested test tasks.
        gradle.arg("--continue");
    }
    for (task, names) in &tasks {
        select_task(
            &mut gradle,
            task,
            names,
            request.gradle_selection.as_deref(),
        )?;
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
    let mut by_selector = std::collections::BTreeMap::new();
    let mut failures = Mismatches::default();
    for (task, names) in tasks {
        let cases = match report::selection(
            destinations::locate(&targets, task),
            &names,
            status.success(),
        )? {
            report::Selection::Complete(cases) => cases,
            report::Selection::Mismatch(difference, missing_xml) => {
                failures.mismatches.insert(
                    task.to_owned(),
                    TaskMismatch {
                        difference,
                        missing_xml,
                    },
                );
                continue;
            }
        };
        for (name, case) in names.into_iter().zip(cases) {
            by_selector.insert(format!("{task}#{name}"), case);
        }
    }
    if !failures.mismatches.is_empty() {
        serde_json::to_writer(File::create(RESULT)?, &failures)?;
        return Err(invalid("JUnit selection mismatch"));
    }
    let receipts = selectors
        .iter()
        .map(|selector| {
            let case = by_selector
                .remove(selector)
                .ok_or_else(|| invalid("missing method result"))?;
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_runner_jobs_retain_method_filters() {
        let legacy = json!({"checkout":"/work","python":"jvm","adapter":"android-jvm"});
        let job: Job = serde_json::from_value(legacy.clone()).unwrap();
        assert_eq!(serde_json::to_value(&job).unwrap(), legacy);
        let mut cmd = Command::new("./gradlew");
        select_task(
            &mut cmd,
            ":app:testDebugUnitTest",
            &["probe.T.a"],
            job.gradle_selection.as_deref(),
        )
        .unwrap();
        assert_eq!(
            cmd.get_args().collect::<Vec<_>>(),
            [":app:testDebugUnitTest", "--rerun", "--tests", "probe.T.a"]
        );
    }

    #[test]
    fn filter_exemption_checks_task_and_exact_membership_independently() {
        let task = ":lib:testDebugUnitTest";
        let other = ":app:testDebugUnitTest";
        let original = ["probe.Test.a", "probe.Test.b"];
        let proof = FullSelection::capture([(task, original.to_vec())].into()).unwrap();
        let mut stored = serde_json::to_value(proof).unwrap();
        stored[other] = stored[task].clone();
        let proof: FullSelection = serde_json::from_value(stored).unwrap();
        let args = |id: &str, names: &[&str], proof: Option<&FullSelection>| {
            let mut cmd = Command::new("./gradlew");
            select_task(&mut cmd, id, names, proof).unwrap();
            cmd.get_args()
                .map(|arg| arg.to_str().unwrap().to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            args(task, &["probe.Test.b", "probe.Test.a"], Some(&proof)),
            [task, "--rerun"]
        );
        for (id, names, evidence) in [
            (task, &original[..], None),
            (task, &original[..1], Some(&proof)),
            (task, &["probe.Test.a", "probe.Test.c"], Some(&proof)),
            (other, &original[..], Some(&proof)),
        ] {
            let mut expected = vec![id, "--rerun"];
            for name in names {
                expected.extend(["--tests", *name]);
            }
            assert_eq!(args(id, names, evidence), expected);
        }
    }
}
