//! One immutable source proof per snapshot. Only the canonical file map goes
//! over the wire. Clones also share the prepared SHA-256 state.
use super::{BTreeMap, Deserialize, IdentityPrefix, Result, Serialize};
use std::sync::{Arc, OnceLock};

type Files = BTreeMap<String, String>;

#[derive(Default)]
struct Evidence {
    files: Files,
    prefix: OnceLock<(String, String, Option<IdentityPrefix>)>,
}

#[derive(Clone, Default)]
pub struct IdentityManifest(Arc<Evidence>);

impl IdentityManifest {
    pub(super) fn prefix(&self, source: &str, adapter: &str) -> Result<IdentityPrefix> {
        let (origin, kind, prepared) = self.0.prefix.get_or_init(|| {
            (
                source.to_owned(),
                adapter.to_owned(),
                IdentityPrefix::build(source, self, adapter).ok(),
            )
        });
        // Never reuse a digest for different metadata. Invalid input must
        // still fail validation, even if a valid prefix was already cached.
        if origin == source
            && kind == adapter
            && let Some(prefix) = prepared
        {
            return Ok(prefix.clone());
        }
        IdentityPrefix::build(source, self, adapter)
    }

    pub fn shares_files_with(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl std::ops::Deref for IdentityManifest {
    type Target = Files;
    fn deref(&self) -> &Files {
        &self.0.files
    }
}
impl PartialEq for IdentityManifest {
    fn eq(&self, other: &Self) -> bool {
        self.shares_files_with(other) || self.0.files == other.0.files
    }
}
impl std::fmt::Debug for IdentityManifest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.files.fmt(f)
    }
}
impl From<Files> for IdentityManifest {
    fn from(files: Files) -> Self {
        Self(Arc::new(Evidence {
            files,
            ..Default::default()
        }))
    }
}
impl<const N: usize> From<[(String, String); N]> for IdentityManifest {
    fn from(entries: [(String, String); N]) -> Self {
        Files::from(entries).into()
    }
}
impl FromIterator<(String, String)> for IdentityManifest {
    fn from_iter<I: IntoIterator<Item = (String, String)>>(iter: I) -> Self {
        Files::from_iter(iter).into()
    }
}
impl Serialize for IdentityManifest {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        self.0.files.serialize(s)
    }
}
impl<'de> Deserialize<'de> for IdentityManifest {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        Files::deserialize(d).map(Into::into)
    }
}
