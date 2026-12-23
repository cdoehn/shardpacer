//! Options from a named runner profile. Do not accept arbitrary CMake command lines.
use super::*;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Options {
    #[serde(default, deserialize_with = "definitions")]
    pub definitions: BTreeMap<String, bool>,
    pub configure_preset: Option<String>,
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
        self.configure_preset.is_none() && self.definitions.is_empty()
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

    pub fn configure(&self, cmd: &mut Command, ninja: bool) -> Result<()> {
        self.validate()?;
        if let Some(name) = &self.configure_preset {
            if !Path::new("/work/CMakePresets.json").is_file() {
                return Err(invalid(format!(
                    "missing CMakePresets.json for preset {name:?}"
                )));
            }
            cmd.arg("--preset").arg(name);
            let tool = if ninja {
                "/tools/bin/ninja"
            } else {
                "/usr/bin/make"
            };
            cmd.arg(format!("-DCMAKE_MAKE_PROGRAM:FILEPATH={tool}"));
        }
        for (key, enabled) in &self.definitions {
            let value = if *enabled { "ON" } else { "OFF" };
            cmd.arg(format!("-D{key}:BOOL={value}"));
        }
        Ok(())
    }
}
