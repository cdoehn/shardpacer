use super::*;
use crate::domain::Parameter;
use serde_json::json;
use std::collections::HashSet;
use std::io::Write;
use std::path::Component;

fn toolchain() -> Result<Build> {
    let output = Command::new(GO)
        .args(["env", "-json", "GOVERSION", "GOOS", "GOARCH", "CGO_ENABLED"])
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()?;
    if !output.status.success() {
        return Err(invalid(format!("go env {}", output.status)));
    }
    let go: Toolchain = serde_json::from_slice(&output.stdout)?;
    if go.goos != "linux"
        || go.goarch.is_empty()
        || go.goversion.is_empty()
        || !matches!(go.cgo_enabled.as_str(), "0" | "1")
        || !Path::new("/tools/go/pkg/tool")
            .join(format!("linux_{}", go.goarch))
            .join("compile")
            .is_file()
    {
        return Err(invalid("incomplete Linux Go toolchain"));
    }
    Ok(Build { go })
}

#[derive(Deserialize)]
struct Package {
    #[serde(rename = "ImportPath")]
    import_path: String,
    #[serde(rename = "ForTest")]
    for_test: Option<String>,
    #[serde(rename = "Dir")]
    dir: std::path::PathBuf,
    #[serde(default, rename = "TestGoFiles")]
    tests: Vec<String>,
    #[serde(default, rename = "XTestGoFiles")]
    external: Vec<String>,
}

fn target(directory: &str) -> Result<String> {
    if directory.is_empty() {
        return Ok(".".into());
    }
    if directory.contains("...")
        || directory.chars().any(char::is_control)
        || Path::new(directory)
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(invalid("expected one local package directory"));
    }
    Ok(format!("./{directory}"))
}

// go list emits consecutive, multi-line JSON objects. No test binaries run here.
fn items(bytes: &[u8]) -> Result<Vec<Item>> {
    let mut items = Vec::new();
    let mut names = HashSet::new();
    for package in serde_json::Deserializer::from_slice(bytes).into_iter::<Package>() {
        let p = package?;
        // -test also validates imports used only by tests. Exclude its
        // synthetic test binaries and recompiled variants of real packages.
        if p.for_test.is_some() || (p.tests.is_empty() && p.external.is_empty()) {
            continue;
        }
        let nodeid = p.import_path;
        if nodeid.is_empty()
            || nodeid.chars().any(char::is_control)
            || !names.insert(nodeid.clone())
        {
            return Err(invalid("missing or duplicate package import path"));
        }
        let directory = p
            .dir
            .strip_prefix("/work")
            .ok()
            .and_then(Path::to_str)
            .ok_or_else(|| invalid("package outside checkout"))?;
        target(directory)?;
        items.push(Item {
            logical_path: nodeid.clone(),
            nodeid,
            compatible_module: None,
            parameters: [(
                "directory".into(),
                Parameter {
                    kind: "go_directory".into(),
                    value: json!(directory),
                },
            )]
            .into(),
        });
    }
    Ok(items)
}

fn discover(build: Build) -> Result<()> {
    if !Path::new("go.mod").is_file() {
        return Err(invalid("expected go.mod at the repository root"));
    }
    let output = Command::new(GO)
        .args([
            "list",
            "-test",
            "-json=ImportPath,Dir,TestGoFiles,XTestGoFiles,ForTest",
            "./...",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()?;
    if !output.status.success() {
        return Err(invalid(format!("go list {}", output.status)));
    }
    let items = items(&output.stdout)?;
    serde_json::to_writer(File::create(RESULT)?, &Discovery { build, items })?;
    Ok(())
}

pub(super) fn run(request: Request) -> Result<()> {
    let installed = toolchain()?;
    let (build, package, directory) = match request {
        Request::Probe(expected) if crate::runner::tools::probing() => {
            if expected.is_some_and(|expected| expected != installed) {
                return Err(invalid("toolchain differs from discovery"));
            }
            return Ok(());
        }
        Request::Probe(_) => return Err(invalid("missing probe flag")),
        Request::Discover => return discover(installed),
        Request::Run {
            build,
            package,
            directory,
        } => (build, package, directory),
    };
    if installed != build {
        return Err(invalid("toolchain differs from discovery"));
    }
    let mut events = File::create(EVENTS)?;
    let mut journal = |kind: &str| -> Result<()> {
        writeln!(
            events,
            "{}",
            json!({"version":1,"type":kind,"nodeid":package})
        )?;
        Ok(())
    };
    // Only the directory from discovery reaches argv. A package named "all"
    // cannot widen the selection. Limit compilation, not in-package parallelism.
    let mut child = Command::new(GO)
        .args(["test", "-json", "-count=1", "-p=1"])
        .arg(target(&directory)?)
        .stdin(Stdio::null())
        .spawn()?;
    journal("started")?;
    let status = child.wait()?;
    journal("member_closed")?;
    let exit_code = status
        .code()
        .ok_or_else(|| invalid("go test terminated by signal"))?;
    serde_json::to_writer(
        File::create(RESULT)?,
        &Receipt {
            build,
            package,
            exit_code,
        },
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn list_does_not_schedule_generated_packages_patterns_or_outside_work() {
        let cases = br#"
{"ImportPath":"all","Dir":"/work","XTestGoFiles":["check_test.go"]}
{"ImportPath":"all.test","Dir":"/work"}
{"ImportPath":"all [all.test]","Dir":"/work","ForTest":"all","TestGoFiles":["check_test.go"]}
"#;
        let entries = items(cases).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].nodeid, "all");
        assert_eq!(target("").unwrap(), ".");
        assert_eq!(target("std").unwrap(), "./std");
        assert!(items(&[cases.as_slice(), cases].concat()).is_err());
        for dir in [
            "/tmp/foo",
            "/work/../foo",
            "/worker/file",
            "/work/...",
            "/work/a/.../b",
        ] {
            let item =
                json!({"ImportPath":"example.invalid/name","Dir":dir,"TestGoFiles":["x_test.go"]});
            assert!(items(&serde_json::to_vec(&item).unwrap()).is_err(), "{dir}");
        }
    }
}
