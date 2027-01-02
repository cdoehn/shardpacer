//! Evidence at the original result commit. The mutable latest-time index
//! cannot tell which earlier batch supplied a runner's first measurement.
use super::UpdatedTiming;
use crate::adapter::Kind;
use crate::domain::{Finish, Outcome, Purpose, Runtime, Start};
use serde::{Deserialize, Serialize};

/// Stable on-disk tags. One primary reason per receipt, independent of how
/// the scheduler selected it. Skips take precedence over incomplete timing.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum Sample {
    First = 1,
    Repeat = 2,
    Skipped = 3,
    ExpectedFailure = 4,
    OpaqueParameters = 5,
    Incomplete = 6,
    Estimated = 7,
    Failed = 8,
    Unknown = 9,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Evidence {
    pub sample: Sample,
    pub marked: bool,
    pub junit_zero: bool,
}

impl Evidence {
    // All current tags fit in a single SQLite integer byte. NULL is reserved
    // for receipts written before this evidence existed or without a grant.
    const MARKED: u8 = 16;
    const JUNIT_ZERO: u8 = 32;

    pub fn record(
        db: &rusqlite::Connection,
        start: &Start,
        finish: &Finish,
        change: Option<&UpdatedTiming>,
    ) -> crate::Result<u8> {
        let report = finish
            .adapter_report
            .as_ref()
            .unwrap_or(&serde_json::Value::Null);
        let sample = if let Some(update) = change {
            if update.first {
                Sample::First
            } else {
                Sample::Repeat
            }
        } else {
            match (finish.outcome, &finish.runtime) {
                (Outcome::Skipped, _) if report["outcome"] == "xfail" => Sample::ExpectedFailure,
                (Outcome::Skipped, _) => Sample::Skipped,
                (Outcome::Failed, _) => Sample::Failed,
                (Outcome::Passed, Runtime::Incomplete { .. })
                    if report["android_jvm"]["skipped"] == true
                        || report["gradle_jvm"]["skipped"] == true
                        || report["ctest"]["status"] == "disabled"
                        || (report["ctest"]["status"] == "notrun"
                            && report["ctest"]["message"]
                                .as_str()
                                .is_some_and(|s| s.starts_with("SKIP_"))) =>
                {
                    Sample::Skipped
                }
                (_, Runtime::Incomplete { .. }) => Sample::Incomplete,
                (_, Runtime::Estimated { .. }) => Sample::Estimated,
                // Hot grants omit parameters. Read only the exact proof for an
                // otherwise measured pass that did not enter the index.
                (Outcome::Passed, _)
                    if start.identity.adapter == Kind::Pytest.id()
                        && db
                            .prepare_cached(
                                "SELECT EXISTS(
                        SELECT 1 FROM test_proofs p, json_each(p.identity,'$.parameters') k
                        WHERE p.test_id=? AND json_extract(k.value,'$.kind')='opaque')",
                            )?
                            .query_row([start.key.test_id.as_str()], |r| r.get::<_, bool>(0))? =>
                {
                    Sample::OpaqueParameters
                }
                _ => Sample::Unknown,
            }
        };
        let marked = start.purpose == Purpose::Learning;
        let junit_zero = matches!(finish.runtime, Runtime::Measured { nanos: 0 })
            && ((start.identity.adapter == Kind::AndroidJvm.id()
                && report["android_jvm"]["seconds"].as_f64() == Some(0.0))
                || (start.identity.adapter == Kind::GradleJvm.id()
                    && report["gradle_jvm"]["seconds"].as_f64() == Some(0.0)));
        Ok(sample as u8
            | (u8::from(marked) * Self::MARKED)
            | (u8::from(junit_zero) * Self::JUNIT_ZERO))
    }

    pub fn decode(value: Option<i64>) -> Option<Self> {
        let value = u8::try_from(value?).ok()?;
        let sample = match value & !(Self::MARKED | Self::JUNIT_ZERO) {
            1 => Sample::First,
            2 => Sample::Repeat,
            3 => Sample::Skipped,
            4 => Sample::ExpectedFailure,
            5 => Sample::OpaqueParameters,
            6 => Sample::Incomplete,
            7 => Sample::Estimated,
            8 => Sample::Failed,
            9 => Sample::Unknown,
            _ => return None,
        };
        Some(Self {
            sample,
            marked: value & Self::MARKED != 0,
            junit_zero: value & Self::JUNIT_ZERO != 0,
        })
    }
}
