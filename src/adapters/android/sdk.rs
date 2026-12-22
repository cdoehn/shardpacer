//! Keep integer profiles and their serialized bindings compatible with earlier runners.
//! The minor part is textual so that 37.10 and 37.1 remain distinct.
use super::*;
use std::fmt;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(untagged)]
pub(super) enum Platform {
    Api(u32),
    Minor(String),
}

impl fmt::Display for Platform {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Api(n) => n.fmt(f),
            Self::Minor(s) => s.fmt(f),
        }
    }
}

fn number(s: &str) -> bool {
    s.parse::<u32>().is_ok_and(|n| n.to_string() == s)
}

impl Platform {
    pub(super) fn valid(&self) -> bool {
        match self {
            Self::Api(n) => *n > 0,
            Self::Minor(s) => s
                .split_once('.')
                .is_some_and(|(api, minor)| api != "0" && number(api) && number(minor)),
        }
    }
}

pub(super) fn revision(value: &str) -> bool {
    value.split('.').count() == 3 && value.split('.').all(number)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct Ndk {
    pub revision: String,
    pub sha256: String,
}
