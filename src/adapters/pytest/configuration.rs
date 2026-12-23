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
