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

pub(super) fn platform_version(version: &str) -> bool {
    (version != "0" && number(version)) || Platform::Minor(version.to_owned()).valid()
}

pub(super) fn revision(value: &str) -> bool {
    value.split('.').count() == 3 && value.split('.').all(number)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct Ndk {
    pub revision: String,
    pub sha256: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn exact_api_numbers_round_trip_without_conflating_revisions() {
        for value in [json!(35), json!("37.0"), json!("37.1"), json!("37.10")] {
            let platform = serde_json::from_value::<Platform>(value.clone()).unwrap();
            assert!(platform.valid());
            assert_eq!(serde_json::to_value(platform).unwrap(), value);
        }
        for value in [
            json!(0),
            json!(-1),
            json!(37.1),
            json!("37"),
            json!("37."),
            json!(".1"),
            json!("37..1"),
            json!("37.0.1"),
            json!("0.1"),
            json!("37.+1"),
            json!("037.1"),
            json!("37.01"),
            json!("37.1/../37"),
            json!("37.4294967296"),
        ] {
            assert!(
                !serde_json::from_value::<Platform>(value.clone()).is_ok_and(|p| p.valid()),
                "{value}"
            );
        }
        for bad in [
            "",
            "..",
            "1./.3",
            "2.3",
            "1.2.3.4",
            "29.0.1/../2",
            "1.2.\n",
            "1.2.-1",
        ] {
            assert!(!revision(bad), "{bad}");
        }
    }
}
