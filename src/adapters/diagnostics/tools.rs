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
        for (program, kind) in [("rustfmt", Self::Rustfmt), ("cargo-fmt", Self::CargoFmt)] {
            if line.starts_with(&format!("error: '{program}' is not installed for "))
                || line
                    .strip_suffix(&format!("{program}: not found"))
                    .or_else(|| line.strip_suffix(&format!("{program}: command not found")))
                    .is_some_and(|p| p.is_empty() || p.ends_with(": ") || p.ends_with('/'))
            {
                return Some(kind);
            }
        }
        None
    }

    pub(super) fn advice(self) -> String {
        let program = match self {
            Self::Rustfmt => "rustfmt",
            Self::CargoFmt => "cargo-fmt",
        };
        format!("Missing {program} · install the rustfmt component in the selected Rust toolchain")
    }
}
