//! Only a complete, matching file can contribute one observation. Never add
//! per-assertion clocks: tests and suite hooks can overlap.
use super::*;
use std::time::Duration;

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Case {
    full_name: String,
    status: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    failure_messages: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Suite {
    name: String,
    status: String,
    message: String,
    assertion_results: Vec<Case>,
    start_time: Option<f64>,
    end_time: Option<f64>,
}

// Reject a present but null Jest marker even for the Vitest decoder.
fn present<'de, T: Deserialize<'de>, D: serde::Deserializer<'de>>(
    input: D,
) -> std::result::Result<Option<T>, D::Error> {
    T::deserialize(input).map(Some)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Output {
    success: bool,
    num_total_tests: usize,
    num_passed_tests: usize,
    num_failed_tests: usize,
    num_pending_tests: usize,
    num_todo_tests: usize,
    test_results: Vec<Suite>,
    // Vitest can count nested describe blocks as suites. Only Jest must
    // report one suite per file, together with the two Jest-only fields.
    #[serde(default, deserialize_with = "present")]
    was_interrupted: Option<bool>,
    #[serde(default, deserialize_with = "present")]
    num_runtime_error_test_suites: Option<usize>,
    num_total_test_suites: Option<usize>,
    num_passed_test_suites: Option<usize>,
    num_failed_test_suites: Option<usize>,
    num_pending_test_suites: Option<usize>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct JestSummary {
    was_interrupted: bool,
    num_total_test_suites: usize,
    num_passed_test_suites: usize,
    num_failed_test_suites: usize,
    num_pending_test_suites: usize,
    num_runtime_error_test_suites: usize,
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Native {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    jest: Option<JestSummary>,
    file: String,
    status: String,
    message: String,
    success: bool,
    passed: usize,
    failed: usize,
    skipped: usize,
    todo: usize,
    cases: Vec<Case>,
    duration_ns: Option<u64>,
}

fn message(raw: &str) -> String {
    // Inspect the whole message, including any sensitive lines in the stack.
    // Ordinary line breaks in a native failure trace are expected here.
    if crate::adapter::diagnostics::sensitive(&raw.replace(['\r', '\n'], " ")) {
        return "[details withheld]".into();
    }
    raw.chars()
        .filter(|ch| !ch.is_control() || *ch == '\n')
        .take(1536)
        .collect()
}

impl Output {
    fn summary(&self, adapter: Kind) -> Result<Option<JestSummary>> {
        let (interrupted, runtime_errors) =
            (self.was_interrupted, self.num_runtime_error_test_suites);
        match (adapter, interrupted, runtime_errors) {
            (Kind::Vitest, None, None) => Ok(None),
            (Kind::Jest, Some(was_interrupted), Some(num_runtime_error_test_suites)) => {
                let required =
                    |n: Option<usize>| n.ok_or_else(|| invalid("missing Jest suite count"));
                Ok(Some(JestSummary {
                    was_interrupted,
                    num_runtime_error_test_suites,
                    num_total_test_suites: required(self.num_total_test_suites)?,
                    num_passed_test_suites: required(self.num_passed_test_suites)?,
                    num_failed_test_suites: required(self.num_failed_test_suites)?,
                    num_pending_test_suites: required(self.num_pending_test_suites)?,
                }))
            }
            _ => Err(invalid("missing or foreign Node reporter fields")),
        }
    }
}

fn parse(output: Output, adapter: Kind) -> Result<Native> {
    let jest = output.summary(adapter)?;
    let [suite]: [Suite; 1] = output
        .test_results
        .try_into()
        .map_err(|_| invalid("expected exactly one file report"))?;
    if output.num_total_tests != suite.assertion_results.len() {
        return Err(invalid("incomplete case list"));
    }
    let duration_ns = match (suite.start_time, suite.end_time) {
        (Some(start), Some(end)) if start >= 0.0 && end >= start => {
            let time = Duration::try_from_secs_f64((end - start) / 1000.0)
                .map_err(|_| invalid("invalid file duration"))?;
            let n =
                u64::try_from(time.as_nanos()).map_err(|_| invalid("file duration overflow"))?;
            (n != 0).then_some(n)
        }
        (Some(_), Some(_)) => return Err(invalid("invalid file interval")),
        _ => None,
    };
    let mut cases = suite.assertion_results;
    for case in &mut cases {
        for text in &mut case.failure_messages {
            *text = message(text);
        }
    }
    Ok(Native {
        jest,
        file: suite.name,
        status: suite.status,
        message: message(&suite.message),
        success: output.success,
        passed: output.num_passed_tests,
        failed: output.num_failed_tests,
        skipped: output.num_pending_tests,
        todo: output.num_todo_tests,
        cases,
        duration_ns,
    })
}

pub(super) fn native(path: &Path, adapter: Kind) -> Result<Native> {
    let f = File::open(path).map_err(|_| invalid("missing test report"))?;
    // Decode once, skipping coverage and other unneeded fields. Duplicate
    // result keys must not silently overwrite an earlier observation.
    let output = serde_json::from_reader(std::io::BufReader::new(f))
        .map_err(|_| invalid("invalid JSON test report"))?;
    parse(output, adapter)
}

impl JestSummary {
    fn outcome(&self, native: &Native, code: i32, failure_code: i32) -> Result<Outcome> {
        if self.was_interrupted
            || self.num_total_test_suites != 1
            || !(1..=255).contains(&failure_code)
        {
            return Err(invalid("interrupted or inconsistent Jest suite"));
        }
        let suites = [
            self.num_passed_test_suites,
            self.num_failed_test_suites,
            self.num_pending_test_suites,
            self.num_runtime_error_test_suites,
        ];
        let expected_status = if native.skipped > 0 {
            "focused"
        } else {
            "passed"
        };
        match (code, native.success, native.status.as_str(), suites) {
            (0, true, "skipped", [0, 0, 1, 0])
                if native.skipped > 0 && native.skipped == native.cases.len() =>
            {
                Ok(Outcome::Skipped)
            }
            (0, true, status, [1, 0, 0, 0])
                if native.failed == 0
                    && (native.passed > 0 || native.todo > 0)
                    && status == expected_status =>
            {
                Ok(if native.passed > 0 {
                    Outcome::Passed
                } else {
                    Outcome::Skipped
                })
            }
            // Setup and teardown can fail before or after *all* assertions.
            (rc, false, "failed", [0, 1, 0, errors @ 0..=1])
                if rc == failure_code && (native.failed > 0 || errors == 1) =>
            {
                Ok(Outcome::Failed)
            }
            _ => Err(invalid(
                "Jest file, suite counts and process status disagree",
            )),
        }
    }
}

impl Native {
    fn vitest_outcome(&self, code: i32) -> Result<Outcome> {
        match (code, self.success, self.status.as_str()) {
            (0, true, "passed") if self.failed == 0 && self.passed > 0 => Ok(Outcome::Passed),
            (0, true, "passed") if self.failed == 0 && !self.cases.is_empty() => {
                Ok(Outcome::Skipped)
            }
            (1, false, "failed") => Ok(Outcome::Failed),
            _ => Err(invalid("incomplete or inconsistent Vitest file result")),
        }
    }

    fn observation(
        &self,
        file: &str,
        code: i32,
        jest_failure_code: Option<i32>,
    ) -> Result<(Outcome, Runtime)> {
        if self.duration_ns == Some(0) {
            return Err(invalid("zero duration in a measurement"));
        }
        if self.file != format!("/work/{file}") {
            return Err(invalid("unexpected file in test report"));
        }
        if self.success
            && (!self.message.is_empty()
                || self
                    .cases
                    .iter()
                    .flat_map(|case| &case.failure_messages)
                    .any(|s| !s.is_empty()))
        {
            return Err(invalid("unexpected failure in successful test report"));
        }
        let mut counts = [0; 4];
        for case in &self.cases {
            let i = match case.status.as_str() {
                "passed" => 0,
                "failed" => 1,
                "skipped" if self.jest.is_none() => 2,
                "pending" if self.jest.is_some() => 2,
                "todo" => 3,
                _ => return Err(invalid("unexpected test case status")),
            };
            counts[i] += 1;
        }
        if counts != [self.passed, self.failed, self.skipped, self.todo] {
            return Err(invalid("case counts differ from summary"));
        }
        let outcome = match (&self.jest, jest_failure_code) {
            (Some(jest), Some(failure)) => jest.outcome(self, code, failure)?,
            (None, None) => self.vitest_outcome(code)?,
            _ => return Err(invalid("missing or foreign Jest summary")),
        };
        let runtime = match (outcome, self.duration_ns) {
            (Outcome::Passed, Some(nanos)) if nanos > 0 => Runtime::Measured { nanos },
            _ => Runtime::Incomplete {
                lower_bound_nanos: 0,
            },
        };
        Ok((outcome, runtime))
    }
}

impl Receipt {
    fn outcome(&self, grant: &Start) -> Result<(Outcome, Runtime)> {
        if self.file != selector(grant)?
            || self.build.adapter.id() != grant.identity.adapter
            || (self.build.adapter == Kind::Jest) != self.node.jest.is_some()
        {
            return Err(invalid("result differs from selected file or adapter"));
        }
        self.node
            .observation(&self.file, self.exit_code, self.build.jest_failure_code)
    }
}

pub(super) fn read(dir: &Path, grant: &Start, build: &Build, elapsed: u64) -> Result<MemberResult> {
    let r: Receipt = serde_json::from_reader(File::open(dir.join(REPORT))?)?;
    if r.build != *build
        || r.node
            .duration_ns
            .is_some_and(|n| n > elapsed.saturating_add(1_000_000))
    {
        return Err(invalid("unexpected toolchain or file duration"));
    }
    let (outcome, runtime) = r.outcome(grant)?;
    Ok(MemberResult {
        outcome,
        runtime,
        reason: (outcome == Outcome::Skipped).then(|| "all cases skipped or todo".into()),
        phases: vec![],
        adapter_report: Some(serde_json::to_value(r)?),
    })
}

pub(crate) fn validate(grant: &Start, finish: &crate::domain::Finish) -> Result<()> {
    let report = finish
        .adapter_report
        .as_ref()
        .ok_or_else(|| invalid("missing file report"))?;
    let parsed = Receipt::deserialize(report)?;
    if parsed.outcome(grant)? != (finish.outcome, finish.runtime.clone()) {
        return Err(invalid("file report differs from delivered result"));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
