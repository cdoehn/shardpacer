//! Bound paths refer to the snapshot. No collection-time host path is reused.
use super::*;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Configuration {
    pub root: PathBuf,
    pub file: Option<PathBuf>,
}

impl Configuration {
    fn validate(&self) -> Result<()> {
        for p in std::iter::once(&self.root).chain(&self.file) {
            if p.as_os_str().is_empty()
                || p.to_str().is_none_or(|s| s.contains('\0'))
                || p.components().any(|c| {
                    !matches!(
                        c,
                        std::path::Component::Normal(_) | std::path::Component::CurDir
                    )
                })
            {
                return Err(Error::Invalid(
                    "pytest configuration outside snapshot".into(),
                ));
            }
        }
        Ok(())
    }

    fn path(&self) -> PathBuf {
        Path::new("/work").join(&self.root)
    }
}

pub(crate) fn arguments<'a>(
    cmd: &mut Command,
    selectors: &'a [String],
    binding: Option<&Configuration>,
) -> Result<std::borrow::Cow<'a, [String]>> {
    let Some(config) = binding else {
        return Ok(std::borrow::Cow::Borrowed(selectors));
    };
    config.validate()?;
    if config.file.is_none() {
        // Force initial INI discovery at the original root. The plugin removes
        // this extra argument before pytest parses the actual test selection.
        cmd.args(["--setenv", "SHARDPACER_PYTEST_ANCHOR"])
            .arg(config.path());
    }
    if config.root == Path::new(".") {
        return Ok(std::borrow::Cow::Borrowed(selectors));
    }
    // Pytest reports node IDs relative to rootpath even if invoked from /work.
    Ok(std::borrow::Cow::Owned(
        selectors
            .iter()
            .map(|id| format!("{}/{id}", config.root.display()))
            .collect(),
    ))
}

pub(crate) fn execute(python: &Path, selectors: &[String]) -> Result<Command> {
    let expected = std::env::var("SHARDPACER_EXPECT_ENV")
        .ok()
        .map(|s| serde_json::from_str::<Environment>(&s))
        .transpose()?;
    let binding = expected
        .as_ref()
        .and_then(|env| env.configuration.as_deref());
    if let Some(config) = binding {
        config.validate()?;
    }
    Ok(command(python, Mode::Execute, selectors, binding))
}

pub(super) fn command(
    python: &Path,
    mode: Mode,
    selectors: &[String],
    binding: Option<&Configuration>,
) -> Command {
    let mut command = Command::new(python);
    command.args(["-m", "pytest", "-p", "_shardpacer_pytest"]);
    if matches!(mode, Mode::Collect) {
        command.arg("--collect-only");
    }
    if let Some(config) = binding {
        command.arg("--rootdir").arg(config.path());
        if let Some(file) = &config.file {
            command.arg("-c").arg(Path::new("/work").join(file));
        }
    }
    command.arg("--");
    if let Some(config) = binding
        && config.file.is_none()
    {
        command.arg(config.path());
    }
    command.args(selectors);
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(cmd: &Command) -> Vec<&str> {
        cmd.get_args().map(|arg| arg.to_str().unwrap()).collect()
    }

    #[test]
    fn old_environment_round_trips_without_changing_the_invocation() -> Result<()> {
        let saved = serde_json::json!({"python":[3,12,1],"pytest":"9.0.0","abi":"cp312",
            "platform":"linux","executable":"python","maxfail":1});
        let env: Environment = serde_json::from_value(saved.clone())?;
        assert_eq!(serde_json::to_value(&env)?, saved);
        let mut sandbox = Command::new("bwrap");
        let selectors = ["sub/test_x.py::test_a".into()];
        let binding = env.configuration.as_deref();
        let actual = arguments(&mut sandbox, &selectors, binding)?;
        assert!(args(&sandbox).is_empty());
        assert_eq!(
            args(&command(
                Path::new("python"),
                Mode::Execute,
                &actual,
                binding
            )),
            [
                "-m",
                "pytest",
                "-p",
                "_shardpacer_pytest",
                "--",
                "sub/test_x.py::test_a"
            ]
        );
        Ok(())
    }

    #[test]
    fn replay_rebases_selectors_and_rejects_external_paths() -> Result<()> {
        let binding = Configuration {
            root: "sub".into(),
            file: Some("sub/pytest.ini".into()),
        };
        let mut sandbox = Command::new("bwrap");
        let selectors = ["test_x.py::test_a[param]".into()];
        let actual = arguments(&mut sandbox, &selectors, Some(&binding))?;
        assert_eq!(
            args(&command(
                Path::new("python"),
                Mode::Execute,
                &actual,
                Some(&binding)
            )),
            [
                "-m",
                "pytest",
                "-p",
                "_shardpacer_pytest",
                "--rootdir",
                "/work/sub",
                "-c",
                "/work/sub/pytest.ini",
                "--",
                "sub/test_x.py::test_a[param]"
            ]
        );
        for (root, file) in [
            ("../other", "pytest.ini"),
            ("sub", "/etc/config"),
            ("sub", "sub/../../config"),
            ("", "pytest.ini"),
        ] {
            let invalid = Configuration {
                root: root.into(),
                file: Some(file.into()),
            };
            assert!(arguments(&mut sandbox, &selectors, Some(&invalid)).is_err());
        }
        assert!(args(&sandbox).is_empty());
        Ok(())
    }
}
