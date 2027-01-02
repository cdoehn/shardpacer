//! Vitest's CLI matches substrings even for absolute arguments. Ask the local
//! tool which files it would run, exclude extra hits and verify the narrowed set.
use super::*;
use std::collections::BTreeSet;

pub(super) const FRAMEWORK: Framework = Framework {
    package: "vitest",
    config_prefixes: &["vite.config.", "vitest.config.", "vitest.workspace."],
};

#[derive(Deserialize)]
struct Found {
    file: String,
}

fn invocation(tool: &Path, mode: &str, filter: Option<&str>, exclusions: &[String]) -> Command {
    let mut cmd = Command::new(NODE);
    cmd.arg(tool).arg(mode);
    if let Some(path) = filter {
        cmd.arg(format!("/work/{path}"));
    }
    cmd.args(["--maxWorkers=1", "--no-file-parallelism", "--no-watch"]);
    cmd.args(exclusions);
    cmd
}

fn files(rows: Vec<Found>) -> Result<Vec<String>> {
    let mut paths = BTreeSet::new();
    for found in rows {
        let file = found
            .file
            .strip_prefix("/work/")
            .ok_or_else(|| invalid("Vitest file outside the snapshot"))?;
        if !paths.insert(relative(file)?.to_string()) {
            return Err(invalid("ambiguous Vitest file in multiple projects"));
        }
    }
    Ok(paths.into_iter().collect())
}

fn list(tool: &Path, filter: Option<&str>, exclusions: &[String]) -> Result<Vec<String>> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("list.json");
    let status = invocation(tool, "list", filter, exclusions)
        .arg("--filesOnly")
        .arg(format!("--json={}", path.display()))
        .stdin(Stdio::null())
        .status()?;
    if !status.success() {
        return Err(invalid(format!("Vitest list {status}")));
    }
    files(serde_json::from_reader(
        File::open(&path).map_err(|_| invalid("missing Vitest file list"))?,
    )?)
}

fn exclude(path: &str) -> String {
    let mut arg = String::from("--exclude=/work/");
    for ch in path.chars() {
        if "*?[]{}()!+@|".contains(ch) {
            arg.push('\\');
        }
        arg.push(ch);
    }
    arg
}

pub(super) fn discover(tool: &Path) -> Result<Vec<String>> {
    list(tool, None, &[])
}

pub(super) fn exact(tool: &Path, file: &str, output: &Path) -> Result<Command> {
    let hits = list(tool, Some(file), &[])?;
    if !hits.iter().any(|name| name == file) {
        return Err(invalid("Vitest did not select the requested file"));
    }
    let exclusions: Vec<_> = hits
        .iter()
        .filter(|name| *name != file)
        .map(|p| exclude(p))
        .collect();
    if !exclusions.is_empty() && list(tool, Some(file), &exclusions)? != [file] {
        return Err(invalid("Vitest file selection is ambiguous"));
    }
    let mut cmd = invocation(tool, "run", Some(file), &exclusions);
    cmd.arg("--reporter=json")
        .arg(format!("--outputFile={}", output.display()));
    Ok(cmd)
}
