//! JUnit records stay keyed by the exact registered name. A fixture helper
//! contributes evidence, but never becomes an extra controller test.
use super::*;
use std::time::Duration;

#[derive(Debug, Serialize, Deserialize)]
struct Case {
    status: String,
    message: Option<String>,
    nanos: u64,
}

impl Case {
    fn failed(&self) -> Result<bool> {
        Ok(match self.status.as_str() {
            "run" | "disabled" => false,
            "fail" => true,
            "notrun" => !self
                .message
                .as_ref()
                .is_some_and(|s| s.starts_with("SKIP_")),
            s => return Err(invalid(format!("unknown JUnit status {s}"))),
        })
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Run {
    build: Build,
    exit_code: i32,
    cases: BTreeMap<String, Case>,
}

pub(super) fn read(
    build: Build,
    names: BTreeSet<String>,
    exit: Option<i32>,
    xml: &str,
) -> Result<Run> {
    let Some(exit_code @ (0 | 8)) = exit else {
        return Err(invalid("unexpected process exit"));
    };
    let document = roxmltree::Document::parse(xml).map_err(|e| invalid(e.to_string()))?;
    let suite = document.root_element();
    if !suite.has_tag_name("testsuite") || names.is_empty() {
        return Err(invalid("expected a nonempty JUnit suite"));
    }
    let mut cases = BTreeMap::new();
    for node in suite.children().filter(|n| n.has_tag_name("testcase")) {
        let attr = |key: &str| {
            node.attribute(key)
                .ok_or_else(|| invalid(format!("missing JUnit {key}")))
        };
        let name = attr("name")?.to_owned();
        let secs = attr("time")?
            .parse::<f64>()
            .map_err(|_| invalid("invalid JUnit time"))?;
        let nanos = Duration::try_from_secs_f64(secs)
            .ok()
            .and_then(|d| u64::try_from(d.as_nanos()).ok())
            .ok_or_else(|| invalid("invalid JUnit duration"))?;
        let status = attr("status")?.to_owned();
        let failure = node.children().find(|c| c.has_tag_name("failure"));
        let skipped = node.children().find(|c| c.has_tag_name("skipped"));
        let message = failure
            .or(skipped)
            .and_then(|n| n.attribute("message"))
            .map(str::to_owned);
        if node.children().any(|c| c.has_tag_name("error"))
            || (failure.is_some() && status != "fail")
            || (skipped.is_some() && status != "notrun")
            || cases
                .insert(
                    name,
                    Case {
                        status,
                        message,
                        nanos,
                    },
                )
                .is_some()
        {
            return Err(invalid("conflicting JUnit test record"));
        }
    }
    if !cases.keys().eq(names.iter()) {
        return Err(invalid(
            "JUnit records differ from the selected tests and fixtures",
        ));
    }
    Ok(Run {
        build,
        exit_code,
        cases,
    })
}

impl Run {
    fn validate(&self, build: &Build, elapsed: u64) -> Result<()> {
        let mut failed = false;
        for case in self.cases.values() {
            if case.nanos > elapsed {
                return Err(invalid("invalid native duration"));
            }
            failed |= case.failed()?;
        }
        if &self.build != build || !matches!((self.exit_code, failed), (0, false) | (8, true)) {
            return Err(invalid("JUnit status differs from build or process exit"));
        }
        Ok(())
    }

    pub(super) fn bind(
        mut self,
        grants: &[Start],
        build: &Build,
        elapsed: u64,
    ) -> Result<Vec<MemberResult>> {
        self.validate(build, elapsed)?;
        let selected = grants
            .iter()
            .map(|g| {
                let name = g
                    .selector
                    .as_deref()
                    .ok_or_else(|| invalid("missing selector"))?;
                let case = self
                    .cases
                    .remove(name)
                    .ok_or_else(|| invalid("missing native result"))?;
                Ok((name, case))
            })
            .collect::<Result<Vec<_>>>()?;
        let helper_failed = self
            .cases
            .values()
            .any(|case| matches!(case.failed(), Ok(true)));
        let mut results = Vec::with_capacity(selected.len());
        for (index, (name, case)) in selected.into_iter().enumerate() {
            let outcome = if case.failed()? {
                Outcome::Failed
            } else {
                Outcome::Passed
            };
            let runtime = if matches!(case.status.as_str(), "run" | "fail") {
                Runtime::Measured { nanos: case.nanos }
            } else {
                Runtime::Incomplete {
                    lower_bound_nanos: 0,
                }
            };
            let mut report = serde_json::json!({
                "selector": name, "ctest": case, "exit_code": self.exit_code, "build": build
            });
            // A helper is not a selected test. Keep its failure on the
            // invocation, even if a different member wins the delivery race.
            if helper_failed {
                report["invocation_failed"] = true.into();
            }
            if index == 0 {
                report["fixtures"] = serde_json::to_value(&self.cases)?;
            }
            results.push(MemberResult {
                outcome,
                runtime,
                reason: None,
                phases: Vec::new(),
                adapter_report: Some(report),
            });
        }
        Ok(results)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build() -> Build {
        Build {
            ctest: "ctest version 3.21.0".into(),
            cmake: "cmake version 3.21.0".into(),
            configuration: "Debug".into(),
            options: Options::default(),
            toolchain: BTreeMap::from([("C.id".into(), "GNU".into())]),
            registry_sha256: "a".repeat(64),
        }
    }

    fn parse(body: &str, code: i32) -> Result<Run> {
        read(
            build(),
            BTreeSet::from(["example".into()]),
            Some(code),
            &format!("<testsuite>{body}</testsuite>"),
        )
    }

    const PASS: &str = r#"<testcase name="example" status="run" time="0.125"/>"#;

    #[test]
    fn exact_nonempty_registration_set_and_consistent_junit_are_required() {
        assert!(parse("", 0).is_err());
        assert!(parse(&PASS.repeat(2), 0).is_err());
        assert!(parse(&PASS.replace("example", "unknown"), 0).is_err());
        assert!(parse(&PASS.replace("0.125", "NaN"), 0).is_err());
        assert!(parse(&PASS.replace("0.125", "-1"), 0).is_err());
        assert!(parse(PASS, 2).is_err());
        for tag in ["failure", "skipped", "error"] {
            assert!(parse(&PASS.replace("/>", &format!("><{tag}/></testcase>")), 0).is_err());
        }
    }

    #[test]
    fn result_binding_rejects_build_drift_wrong_exit_and_impossible_duration() {
        let run = parse(PASS, 0).unwrap();
        let elapsed = 125_000_000;
        run.validate(&build(), elapsed).unwrap();
        assert!(run.validate(&build(), elapsed - 1).is_err());
        assert!(parse(PASS, 8).unwrap().validate(&build(), elapsed).is_err());
        let release = Build {
            configuration: "Release".into(),
            ..build()
        };
        let clang = Build {
            toolchain: BTreeMap::from([("C.id".into(), "Clang".into())]),
            ..build()
        };
        let changed = Build {
            registry_sha256: "b".repeat(64),
            ..build()
        };
        let mut flags = build();
        flags
            .options
            .definitions
            .insert("ENABLE_CHECKS".into(), true);
        let mut preset = build();
        preset.options.configure_preset = Some("checks".into());
        for mismatch in [release, clang, changed, flags, preset] {
            assert!(run.validate(&mismatch, elapsed).is_err());
        }
    }
}
