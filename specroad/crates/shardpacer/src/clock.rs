use crate::{Error, Result};
use rustix::time::{ClockId, clock_gettime};
use serde::{Deserialize, Serialize};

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
    domain: String,
}
impl Clock {
    pub fn linux() -> Result<Self> {
        let boot = std::fs::read_to_string("/proc/sys/kernel/random/boot_id")?;
        Ok(Self {
            domain: format!("linux-monotonic/{}", boot.trim()),
        })
    }
    pub fn now(&self) -> Stamp {
        let t = clock_gettime(ClockId::Monotonic);
        Stamp {
            domain: self.domain.clone(),
            nanos: t.tv_sec as u64 * 1_000_000_000 + t.tv_nsec as u64,
        }
    }
}
impl Interval {
    pub fn validate(&self) -> Result<()> {
        if self.phase.is_empty()
            || self.start.domain.is_empty()
            || self.start.domain != self.end.domain
            || self.start.nanos > self.end.nanos
        {
            return Err(Error::Invalid(
                "incomparable or reversed phase interval".into(),
            ));
        }
        Ok(())
    }
}
