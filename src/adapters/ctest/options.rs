//! Options from a named runner profile. Do not accept arbitrary CMake command lines.
use super::*;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Options {
    #[serde(default, deserialize_with = "definitions")]
    pub definitions: BTreeMap<String, bool>,
    pub configure_preset: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub languages: BTreeSet<Language>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gcov: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(super) enum Language {
    C,
    #[serde(rename = "CXX")]
    Cxx,
}
impl Language {
    pub fn cmake(self) -> &'static str {
        match self {
            Self::C => "C",
            Self::Cxx => "CXX",
        }
    }
}

pub(super) fn definitions<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<BTreeMap<String, bool>, D::Error> {
    struct Flags;
    impl<'de> serde::de::Visitor<'de> for Flags {
        type Value = BTreeMap<String, bool>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a map of boolean CMake definitions")
        }
        fn visit_map<M: serde::de::MapAccess<'de>>(
            self,
            mut map: M,
        ) -> std::result::Result<Self::Value, M::Error> {
            let mut flags = BTreeMap::new();
            while let Some((name, value)) = map.next_entry::<String, bool>()? {
                if name.is_empty()
                    || !name
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c))
                    || name.starts_with(['-', '.'])
                    || name.starts_with("CMAKE_")
                    || name.starts_with("CTEST_")
                {
                    return Err(serde::de::Error::custom(format!(
                        "invalid or protected CMake definition {name:?}"
                    )));
                }
                if flags.insert(name.clone(), value).is_some() {
                    return Err(serde::de::Error::custom(format!(
                        "duplicate CMake definition {name:?}"
                    )));
                }
            }
            Ok(flags)
        }
    }
    d.deserialize_map(Flags)
}

impl Options {
    pub fn is_empty(&self) -> bool {
        self.configure_preset.is_none()
            && self.definitions.is_empty()
            && self.languages.is_empty()
            && !self.gcov
    }

    pub fn validate(&self) -> Result<()> {
        if let Some(name) = &self.configure_preset
            && (name.trim().is_empty()
                || name.starts_with('-')
                || name.contains(['/', '\\'])
                || name.chars().any(char::is_control)
                || matches!(name.as_str(), "." | ".."))
        {
            return Err(invalid(format!("invalid configure preset name {name:?}")));
        }
        Ok(())
    }
}

impl Request {
    pub(super) fn generator(&self) -> &'static str {
        if self.ninja {
            "Ninja"
        } else {
            "Unix Makefiles"
        }
    }

    fn program(&self) -> &'static str {
        if self.ninja {
            "/tools/bin/ninja"
        } else {
            "/usr/bin/make"
        }
    }

    pub(super) fn matches_profile(&self, build: &Build) -> bool {
        build.configuration == self.configuration
            && build.options == self.options
            && build
                .toolchain
                .get("generator")
                .is_some_and(|g| g == self.generator())
    }

    pub(super) fn validate_profile(&self) -> Result<()> {
        self.options.validate()?;
        if self
            .expected
            .as_ref()
            .is_some_and(|build| !self.matches_profile(build))
        {
            return Err(invalid("configuration changed after collection"));
        }
        Ok(())
    }

    // Only the private namespace may read project files or launch CMake.
    pub(super) fn configure_command(&self) -> Result<Command> {
        self.validate_profile()?;
        let mut cmd = Command::new("cmake");
        cmd.args(["-S", "/work", "-B", BUILD, "-G", self.generator()])
            .arg(format!("-DCMAKE_BUILD_TYPE={}", self.configuration));
        if let Some(name) = &self.options.configure_preset {
            preset::check(Path::new("/work"), name, self, self.generator())?;
            cmd.arg("--preset")
                .arg(name)
                .arg(format!("-DCMAKE_MAKE_PROGRAM:FILEPATH={}", self.program()));
        }
        for (key, enabled) in &self.options.definitions {
            let value = if *enabled { "ON" } else { "OFF" };
            cmd.arg(format!("-D{key}:BOOL={value}"));
        }
        Ok(cmd)
    }

    pub(super) fn verify_cache(&self, cache: &str) -> Result<()> {
        let mut flags = self.options.definitions.clone();
        let mut required = BTreeMap::from([
            ("CMAKE_BUILD_TYPE", self.configuration.as_str()),
            ("CMAKE_HOME_DIRECTORY", "/work"),
            ("CMAKE_CACHEFILE_DIR", BUILD),
            ("CMAKE_GENERATOR", self.generator()),
        ]);
        if self.options.configure_preset.is_some() {
            required.insert("CMAKE_MAKE_PROGRAM", self.program());
        }
        for line in cache.lines() {
            let Some((name, entry)) = line.split_once(':') else {
                continue;
            };
            let Some((kind, value)) = entry.split_once('=') else {
                continue;
            };
            if required.remove(name).is_some_and(|v| v != value) {
                return Err(invalid(format!("CMake changed {name}")));
            }
            if let Some(expected) = flags.remove(name)
                && (kind != "BOOL" || preset::boolean(value) != Some(expected))
            {
                return Err(invalid(format!(
                    "CMake changed requested definition {name}"
                )));
            }
        }
        if let Some(missing) = required
            .keys()
            .copied()
            .chain(flags.keys().map(String::as_str))
            .next()
        {
            return Err(invalid(format!("CMake did not retain {missing}")));
        }
        Ok(())
    }
}
