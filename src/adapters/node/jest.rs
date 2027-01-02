//! Jest deduplicates paths across projects in --listTests but can run them
//! twice. Check ownership in the project lists before offering a file.
use super::*;
use std::collections::BTreeSet;

pub(super) const FRAMEWORK: Framework = Framework {
    package: "jest",
    config_prefixes: &["jest.config."],
};

pub(super) struct Projects {
    names: BTreeSet<String>,
}

fn invocation(tool: &Path) -> Command {
    let mut cmd = Command::new(NODE);
    cmd.arg(tool)
        .args([
            "--runInBand",
            "--maxConcurrency=1",
            "--watch=false",
            "--watchAll=false",
            "--json",
        ])
        .stdin(Stdio::null());
    cmd
}

fn configuration(mut config: serde_json::Value, build: &mut Build) -> Result<Projects> {
    let global = config["globalConfig"]
        .as_object_mut()
        .ok_or_else(|| invalid("missing Jest global configuration"))?;
    // Jest chooses a new seed on every invocation, even during discovery.
    global.remove("seed");
    build.jest_failure_code = Some(
        global
            .get("testFailureExitCode")
            .and_then(serde_json::Value::as_i64)
            .filter(|n| (1..=255).contains(n))
            .ok_or_else(|| invalid("Jest requires a nonzero testFailureExitCode in 1..255"))?
            as i32,
    );
    let configs = config["configs"]
        .as_array()
        .filter(|v| !v.is_empty())
        .ok_or_else(|| invalid("no resolved Jest project"))?;
    let mut names = BTreeSet::new();
    for spec in configs {
        let root = spec["rootDir"]
            .as_str()
            .ok_or_else(|| invalid("missing Jest project root"))?;
        if root != "/work" {
            relative(
                root.strip_prefix("/work/")
                    .ok_or_else(|| invalid("Jest project outside the snapshot"))?,
            )?;
        }
        if configs.len() > 1 {
            let name = spec["displayName"]["name"].as_str()
                .filter(|name| !name.trim().is_empty() && !name.chars().any(char::is_control))
                .ok_or_else(||invalid("multiple Jest projects need distinct displayName values for file selection"))?;
            if !names.insert(name.to_owned()) {
                return Err(invalid("duplicate Jest project displayName"));
            }
        }
    }
    build.configuration = digest(&serde_json::to_vec(&(&build.configuration, config))?);
    Ok(Projects { names })
}

pub(super) fn resolve(tool: &Path, build: &mut Build) -> Result<Projects> {
    let output = invocation(tool)
        .arg("--showConfig")
        .stderr(Stdio::inherit())
        .output()?;
    if !output.status.success() {
        return Err(invalid(format!("Jest configuration {}", output.status)));
    }
    configuration(
        serde_json::from_slice(&output.stdout)
            .map_err(|_| invalid("invalid Jest --showConfig output"))?,
        build,
    )
}

fn list(tool: &Path, project: Option<&str>, file: Option<&str>) -> Result<BTreeSet<String>> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("list.json");
    let mut cmd = invocation(tool);
    cmd.arg("--listTests")
        .arg(format!("--outputFile={}", path.display()));
    if let Some(name) = project {
        cmd.arg(format!("--selectProjects={name}"));
    }
    if let Some(file) = file {
        cmd.arg("--runTestsByPath").arg(format!("/work/{file}"));
    }
    let status = cmd.status()?;
    if !status.success() {
        return Err(invalid(format!("Jest list {status}")));
    }
    let rows: Vec<String> =
        serde_json::from_reader(File::open(path).map_err(|_| invalid("missing Jest file list"))?)?;
    let mut files = BTreeSet::new();
    for row in rows {
        let path = row
            .strip_prefix("/work/")
            .ok_or_else(|| invalid("Jest file outside the snapshot"))?;
        if !files.insert(relative(path)?.to_owned()) {
            return Err(invalid("duplicate Jest file in list"));
        }
    }
    Ok(files)
}

impl Projects {
    pub(super) fn discover(&self, tool: &Path) -> Result<Vec<String>> {
        let all = list(tool, None, None)?;
        if !self.names.is_empty() {
            let mut owned = BTreeSet::new();
            for name in &self.names {
                for file in list(tool, Some(name), None)? {
                    if !owned.insert(file.clone()) {
                        return Err(invalid(format!(
                            "ambiguous Jest file in multiple projects: {file}"
                        )));
                    }
                }
            }
            if owned != all {
                return Err(invalid("Jest project lists differ from combined discovery"));
            }
        }
        Ok(all.into_iter().collect())
    }

    pub(super) fn exact(&self, tool: &Path, file: &str, output: &Path) -> Result<Command> {
        let mut cmd = invocation(tool);
        if !self.names.is_empty() {
            let mut owner = None;
            for name in &self.names {
                let hits = list(tool, Some(name), Some(file))?;
                if !hits.is_empty()
                    && (hits.len() != 1 || !hits.contains(file) || owner.replace(name).is_some())
                {
                    return Err(invalid("ambiguous Jest project selection"));
                }
            }
            let name =
                owner.ok_or_else(|| invalid("no Jest project selected the requested file"))?;
            cmd.arg(format!("--selectProjects={name}"));
        }
        cmd.arg(format!("--outputFile={}", output.display()))
            .arg("--runTestsByPath")
            .arg(format!("/work/{file}"));
        Ok(cmd)
    }
}
