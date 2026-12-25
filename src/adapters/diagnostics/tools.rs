//! Toolchain-specific hints require an actual diagnostic from the selected build.
use super::*;

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Formatter {
    Rustfmt,
    CargoFmt,
}

impl Formatter {
    pub(super) fn missing(line: &str) -> Option<Self> {
        if line.starts_with("error: no such command: `fmt`") {
            return Some(Self::CargoFmt);
        }
        let name = line
            .strip_prefix("error: '")
            .and_then(|s| {
                s.split_once("' is not installed for ")
                    .map(|(name, _)| name)
            })
            .or_else(|| {
                let cmd = line
                    .strip_suffix(": not found")
                    .or_else(|| line.strip_suffix(": command not found"))?;
                cmd.rsplit(": ").next()?.rsplit('/').next()
            });
        match name {
            Some("rustfmt") => Some(Self::Rustfmt),
            Some("cargo-fmt") => Some(Self::CargoFmt),
            _ => None,
        }
    }

    pub(super) fn advice(self) -> String {
        let program = match self {
            Self::Rustfmt => "rustfmt",
            Self::CargoFmt => "cargo-fmt",
        };
        format!("Missing {program} · install the rustfmt component in the selected Rust toolchain")
    }
}
