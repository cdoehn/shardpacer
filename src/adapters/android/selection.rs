//! Bind a local JVM selector to its exact module, variant and method.
use super::*;
use std::path::PathBuf;

#[derive(Serialize, Deserialize)]
pub(super) struct Context {
    pub module: String,
    pub variant: String,
    pub platform: sdk::Platform,
    pub ndk: Option<String>,
    pub build_tools: String,
}

impl Context {
    pub(super) fn task(&self) -> Result<String> {
        let path = self
            .module
            .strip_prefix(':')
            .ok_or_else(|| invalid("expected :module"))?;
        if !path.is_empty()
            && path.split(':').any(|part| {
                part.is_empty()
                    || matches!(part, "." | "..")
                    || !part
                        .chars()
                        .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))
            })
        {
            return Err(invalid("invalid Gradle module"));
        }
        let mut variant = self.variant.chars();
        let initial = variant
            .next()
            .filter(char::is_ascii_lowercase)
            .ok_or_else(|| invalid("expected a lower camel case variant"))?;
        if !variant
            .as_str()
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
            || !self.platform.valid()
            || !sdk::revision(&self.build_tools)
            || self
                .ndk
                .as_deref()
                .is_some_and(|value| !sdk::revision(value))
        {
            return Err(invalid(
                "invalid variant, SDK platform, build tools or NDK revision",
            ));
        }
        Ok(format!(
            "{}:test{}{}UnitTest",
            self.module.trim_end_matches(':'),
            initial.to_ascii_uppercase(),
            variant.as_str()
        ))
    }

    pub(super) fn reports(&self, task: &str) -> PathBuf {
        let mut base = PathBuf::from("/work");
        base.extend(self.module.split(':').filter(|part| !part.is_empty()));
        base.join("build/test-results")
            .join(task.rsplit(':').next().unwrap_or_default())
    }
}

pub(super) fn selectable(name: &str) -> bool {
    name.split_once('.')
        .is_some_and(|(class, method)| !class.trim().is_empty() && !method.trim().is_empty())
        && !name.ends_with('.')
        && !name.starts_with('-')
        && !name.contains(['*', '#'])
        && !name.chars().any(char::is_control)
}

pub(super) fn name<'a>(task: &str, selector: &'a str) -> Result<&'a str> {
    selector
        .split_once('#')
        .filter(|(prefix, name)| *prefix == task && selectable(name))
        .map(|(_, name)| name)
        .ok_or_else(|| invalid("invalid selection for the bound task"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_selection_keeps_kotlin_names_and_rejects_another_context() {
        let task = ":app:testDebugUnitTest";
        for method in [
            "Example.test",
            "probe.Nested$Suite.computes a price",
            "p.Class.test[3]",
        ] {
            let selector = format!("{task}#{method}");
            assert_eq!(name(task, &selector).unwrap(), method);
            for other in [
                ":other:testDebugUnitTest",
                ":app:testReleaseUnitTest",
                ":app:connectedDebugAndroidTest",
            ] {
                assert!(name(other, &selector).is_err());
            }
        }
        assert!(name(task, task).is_err());
        for method in [
            "",
            "Class",
            ".test",
            "Class.",
            "p.Class.",
            "Class.*",
            "Class.#test",
            "Class.\n",
            "-a.b",
        ] {
            assert!(name(task, &format!("{task}#{method}")).is_err());
        }
    }

    #[test]
    fn local_task_accepts_nested_modules_and_rejects_path_and_task_injection() {
        let mut profile = Context {
            module: ":shop:app".into(),
            variant: "demoDebug".into(),
            platform: sdk::Platform::Api(35),
            ndk: None,
            build_tools: "35.0.0".into(),
        };
        let task = profile.task().unwrap();
        assert_eq!(task, ":shop:app:testDemoDebugUnitTest");
        assert_eq!(
            profile.reports(&task),
            Path::new("/work/shop/app/build/test-results/testDemoDebugUnitTest")
        );
        for name in [
            ":shop:..",
            ":app/../../run",
            ":app::tool",
            "--tests",
            "app",
            ":app --tests",
        ] {
            profile.module = name.into();
            assert!(profile.task().is_err());
        }
        profile.module = ":".into();
        assert_eq!(profile.task().unwrap(), ":testDemoDebugUnitTest");
        profile.variant = "debug:connectedAndroidTest".into();
        assert!(profile.task().is_err());
    }
}
