//! One immutable source proof per snapshot. Only the canonical file map goes
//! over the wire. Clones also share the prepared SHA-256 state.
use super::{BTreeMap, Deserialize, IdentityPrefix, Result, Serialize};
use std::sync::{Arc, OnceLock};

type Files = BTreeMap<String, String>;

#[derive(Default)]
struct Evidence {
    files: Files,
    #[cfg(test)]
    preparations: std::sync::atomic::AtomicUsize,
    prefix: OnceLock<(String, String, Option<IdentityPrefix>)>,
}

#[derive(Clone, Default)]
pub struct IdentityManifest(Arc<Evidence>);

impl IdentityManifest {
    pub(super) fn prefix(&self, source: &str, adapter: &str) -> Result<IdentityPrefix> {
        let (origin, kind, prepared) = self.0.prefix.get_or_init(|| {
            #[cfg(test)]
            self.0
                .preparations
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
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

    #[cfg(test)]
    pub(crate) fn preparations(&self) -> usize {
        self.0
            .preparations
            .load(std::sync::atomic::Ordering::Relaxed)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{TestIdentity, digest};

    #[test]
    fn sharing_files_never_substitutes_a_different_source_or_adapter() -> Result<()> {
        let item = TestIdentity {
            source: "repo".into(),
            adapter: "pytest".into(),
            manifest: [("a.py".into(), digest(b"x"))].into(),
            logical_path: "a.py::f".into(),
            parameters: Default::default(),
        };
        let expected = item.id()?;
        for (src, kind) in [("repo", "other"), ("another", "pytest")] {
            let other = TestIdentity {
                source: src.into(),
                adapter: kind.into(),
                ..item.clone()
            };
            assert_ne!(other.id()?, expected);
            assert_eq!(
                other.id()?.as_str(),
                format!("t1-{}", digest(&serde_json::to_vec(&(1, &other))?))
            );
        }
        assert!(
            TestIdentity {
                source: String::new(),
                ..item.clone()
            }
            .id()
            .is_err()
        );
        assert_eq!(item.id()?, expected);
        assert_eq!(item.manifest.preparations(), 1);
        Ok(())
    }
    #[test]
    fn concurrent_grants_initialize_only_one_prefix() {
        let files: IdentityManifest = [("src/main.rs".into(), digest(b"fn main(){}"))].into();
        std::thread::scope(|scope| {
            for _ in 0..8 {
                let shared = files.clone();
                scope.spawn(move || shared.prefix("repo", "pytest").unwrap());
            }
        });
        assert_eq!(files.preparations(), 1);
    }
}
