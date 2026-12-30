//! Preserve collection order and native invocation boundaries during admission.
use super::{Collection, Environment, Item};
use crate::{Error, Result};
use std::collections::HashMap;

pub(crate) struct Selection {
    pub selectors: Vec<String>,
    pub gradle_selection: Option<Box<super::android::FullSelection>>,
    pub units: Vec<Vec<Item>>,
    pub environment: Environment,
}

impl Collection {
    /// Only diagnose an empty registry after a successful unfiltered discovery.
    /// User filters are evaluated separately by bind.
    pub(crate) fn empty_diagnosis(&self) -> Option<(&'static str, &'static str)> {
        match &self.environment {
            Environment::Ctest(_) if self.items.is_empty() => {
                Some(("ctest", super::ctest::EMPTY_REGISTRY_HINT))
            }
            _ => None,
        }
    }

    pub(crate) fn bind(
        mut self,
        requested: Option<&[String]>,
        groups: &[Vec<String>],
        single: bool,
    ) -> Result<Selection> {
        if let Some(requested) = requested {
            let mut matches: HashMap<_, usize> =
                requested.iter().map(|name| (name.as_str(), 0)).collect();
            self.items.retain(|item| {
                let Some(count) = matches.get_mut(item.nodeid.as_str()) else {
                    return false;
                };
                *count += 1;
                true
            });
            if matches.values().any(|&count| count != 1) {
                return Err(Error::Invalid("empty or unknown test selection".into()));
            }
        }
        if self.items.is_empty() {
            return Err(Error::Invalid("empty or unknown test selection".into()));
        }
        let mut gradle_selection = None;
        if single && let Environment::AndroidJvm(build) = &self.environment {
            if !groups.is_empty() || requested.is_some_and(|ids| ids.len() != self.items.len()) {
                return Err(Error::Invalid(
                    "Android JVM --single-session requires unique methods and no pytest groups"
                        .into(),
                ));
            }
            gradle_selection =
                super::android::check_session(build, &self.items, requested.is_none())?;
        }
        // Keep this order even if a group connects non-adjacent items.
        let selectors = self.items.iter().map(|i| i.nodeid.clone()).collect();
        self.required_groups.extend_from_slice(groups);
        Ok(Selection {
            gradle_selection,
            selectors,
            units: execution_units(self.items, &self.required_groups, single)?,
            environment: self.environment,
        })
    }
}

/// Move each collected item into exactly one unit. Group membership is
/// transitive. The first member fixes the unit's place in collection order.
pub(crate) fn execution_units(
    items: Vec<Item>,
    groups: &[Vec<String>],
    single: bool,
) -> Result<Vec<Vec<Item>>> {
    if groups.is_empty() {
        return Ok(if single {
            vec![items]
        } else {
            items.into_iter().map(|item| vec![item]).collect()
        });
    }
    let bound = crate::batch::normalized_groups(groups)?;
    let mut membership = HashMap::new();
    for (index, group) in bound.iter().enumerate() {
        for name in group {
            membership.insert(name.as_str(), index);
        }
    }
    let mut positions = vec![None; bound.len()];
    let mut units: Vec<Vec<Item>> = Vec::new();
    for item in items {
        let group = membership.remove(item.nodeid.as_str());
        let index = if single {
            0
        } else if let Some(group) = group {
            *positions[group].get_or_insert(units.len())
        } else {
            units.len()
        };
        if index == units.len() {
            units.push(Vec::new());
        }
        units[index].push(item);
    }
    if !membership.is_empty() {
        return Err(Error::Invalid("group member is outside collection".into()));
    }
    Ok(units)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn names(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|name| name.to_string()).collect()
    }
    fn collection() -> Collection {
        Collection {
            timing: Default::default(),
            items: names(&["Z","unrelated","A","B","last"])
                .into_iter().map(|name|Item{
                    logical_path:name.clone(),nodeid:name,
                    compatible_module:None,parameters:Default::default()
                }).collect(),
            required_groups:vec![names(&["B","Z"])],
            environment:serde_json::from_value(json!({
                "ctest":"3.21","cmake":"3.21","configuration":"Debug","toolchain":{},"registry_sha256":"a".repeat(64)
            })).unwrap(),
        }
    }

    #[test]
    fn native_and_requested_groups_merge_without_reordering_the_selection() {
        let collection = collection();
        let fingerprint = collection.environment.clone();
        let selected = collection
            .bind(
                Some(&names(&["B", "unrelated", "A", "Z"])),
                &[names(&["A", "B"])],
                false,
            )
            .unwrap();
        assert_eq!(selected.environment, fingerprint);
        assert_eq!(selected.selectors, ["Z", "unrelated", "A", "B"]);
        assert_eq!(selected.units.len(), 2);
        let unit: Vec<_> = selected.units[0]
            .iter()
            .map(|item| item.nodeid.as_str())
            .collect();
        assert_eq!(unit, ["Z", "A", "B"]);
        assert_eq!(selected.units[1][0].nodeid, "unrelated");
    }

    #[test]
    fn partial_groups_and_unknown_or_ambiguous_names_cannot_reach_the_scheduler() {
        for single in [false, true] {
            assert!(
                collection()
                    .bind(Some(&names(&["Z"])), &[], single)
                    .is_err()
            );
            assert!(
                collection()
                    .bind(None, &[names(&["absent"])], single)
                    .is_err()
            );
            assert!(collection().bind(Some(&[]), &[], single).is_err());
            let mut ambiguous = collection();
            ambiguous.items.push(ambiguous.items[0].clone());
            // Counting the total matches would let a duplicate hide an absent name.
            assert!(
                ambiguous
                    .bind(Some(&names(&["Z", "B", "absent"])), &[], single)
                    .is_err()
            );
        }
    }

    #[test]
    fn independent_items_and_single_sessions_keep_the_borrowed_pytest_contract() {
        let items = collection().items;
        let independent = crate::pytest::units(&items, &[], false).unwrap();
        assert!(independent.iter().all(|u| u.len() == 1));
        assert!(independent.into_iter().flatten().eq(items.iter().cloned()));
        let mut single = crate::pytest::units(&items, &[names(&["B", "A"])], true).unwrap();
        assert_eq!(single.len(), 1);
        assert_eq!(single.pop().unwrap(), items);
    }
}
