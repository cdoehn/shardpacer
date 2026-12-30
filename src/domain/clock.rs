use crate::{Error, Result};
use rustix::time::{ClockId, clock_gettime};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stamp {
    pub domain: String,
    pub nanos: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Interval {
    pub phase: String,
    pub start: Stamp,
    pub end: Stamp,
}

#[derive(Clone)]
pub struct Clock {
    domain: &'static str,
}
pub(crate) fn monotonic_nanos() -> u64 {
    let t = clock_gettime(ClockId::Monotonic);
    t.tv_sec as u64 * 1_000_000_000 + t.tv_nsec as u64
}
impl Clock {
    pub fn linux() -> Result<Self> {
        static DOMAIN: OnceLock<String> = OnceLock::new();
        if let Some(domain) = DOMAIN.get() {
            return Ok(Self { domain });
        }
        let boot = std::fs::read_to_string("/proc/sys/kernel/random/boot_id")?;
        let domain = DOMAIN.get_or_init(|| format!("linux-monotonic/{}", boot.trim()));
        Ok(Self { domain })
    }
    pub fn now(&self) -> Stamp {
        self.at(monotonic_nanos())
    }
    pub(crate) fn domain(&self) -> &str {
        self.domain
    }
    pub(crate) fn at(&self, nanos: u64) -> Stamp {
        Stamp {
            domain: self.domain.to_owned(),
            nanos,
        }
    }
}
impl Stamp {
    /// Compare monotonic readings only within a known clock domain.
    pub(crate) fn elapsed_since(&self, start: &Self) -> Option<u64> {
        if self.domain.is_empty() || self.domain != start.domain {
            return None;
        }
        self.nanos.checked_sub(start.nanos)
    }
}
impl Interval {
    pub fn validate(&self) -> Result<()> {
        if self.phase.is_empty() || self.end.elapsed_since(&self.start).is_none() {
            return Err(Error::Invalid(
                "incomparable or reversed phase interval".into(),
            ));
        }
        Ok(())
    }
}

/// Elapsed time covered by the intervals on one clock, with overlaps counted once.
pub fn covered_nanos(intervals: &[Interval]) -> Result<u64> {
    let Some(first) = intervals.first() else {
        return Ok(0);
    };
    let mut spans = Vec::with_capacity(intervals.len());
    for interval in intervals {
        interval.validate()?;
        if interval.start.domain != first.start.domain {
            return Err(Error::Invalid("different clock domains".into()));
        }
        spans.push((interval.start.nanos, interval.end.nanos));
    }
    spans.sort_unstable();
    let mut end = 0;
    let mut elapsed = 0;
    for (a, b) in spans {
        elapsed += b.saturating_sub(a.max(end));
        end = end.max(b);
    }
    Ok(elapsed)
}
