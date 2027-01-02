use super::*;
use crate::domain::Parameter;
use std::path::Component;

/// Preserve the import path as the user-facing selector and the local package
/// directory as its execution target. Neither value can be reinterpreted as a
/// user-supplied pattern or as a Go command-line option.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct Binding {
    pub selector: String,
    pub directory: String,
}

impl Binding {
    pub fn from_grant(grant: &Start) -> Result<Self> {
        let selector = &grant.identity.logical_path;
        if grant.identity.adapter != Kind::Go.id() || grant.selector.as_ref() != Some(selector) {
            return Err(invalid("missing or changed package selection"));
        }
        let directory = grant
            .identity
            .parameters
            .get("directory")
            .filter(|p| p.kind == "go_directory")
            .and_then(|p| p.value.as_str())
            .ok_or_else(|| invalid("missing bound package directory"))?;
        let binding = Self {
            selector: selector.clone(),
            directory: directory.into(),
        };
        binding.target()?;
        Ok(binding)
    }

    pub fn into_item(self) -> Result<Item> {
        self.target()?;
        Ok(Item {
            logical_path: self.selector.clone(),
            nodeid: self.selector,
            compatible_module: None,
            parameters: [(
                "directory".into(),
                Parameter {
                    kind: "go_directory".into(),
                    value: self.directory.into(),
                },
            )]
            .into(),
        })
    }

    pub fn target(&self) -> Result<String> {
        if self.selector.is_empty() || self.selector.chars().any(char::is_control) {
            return Err(invalid("invalid package import path"));
        }
        if self.directory.is_empty() {
            return Ok(".".into());
        }
        if self.directory.contains("...")
            || self.directory.chars().any(char::is_control)
            || Path::new(&self.directory)
                .components()
                .any(|c| !matches!(c, Component::Normal(_)))
        {
            return Err(invalid("expected one local package directory"));
        }
        Ok(format!("./{}", self.directory))
    }
}
