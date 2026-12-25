//! Gradle resolves providers lazily. Read the task's effective destination
//! immediately before it writes XML, in the same invocation as the test.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufReader, Write};
use std::path::{Component, PathBuf};

const INDEX: &str = "/run/shardpacer-junit.json";
pub(super) const INIT: &str = "/run/shardpacer-junit.gradle";

// The bridge only exposes the Test API to the Rust adapter. In particular,
// do not capture a Project in an action stored in Gradle's configuration cache.
const BRIDGE: &str = r#"
class ShardPacerReport implements Action<Test> {
    void execute(Test task) {
        if (!task.reports.junitXml.required.get()) return
        def xml = task.reports.junitXml.outputLocation.get().asFile
        def helper = new ProcessBuilder('/shardpacer', 'runner-android-report', task.path, xml.absolutePath)
            .directory(new File('/work')).redirectErrorStream(true).start()
        def message = helper.inputStream.getText('UTF-8')
        if (helper.waitFor() != 0) throw new GradleException(message)
    }
}
gradle.beforeProject { p ->
    if (p.gradle.parent == null) {
        p.tasks.withType(Test).configureEach { t ->
            if (t.path in @TASKS@) t.doFirst(new ShardPacerReport())
        }
    }
}
"#;

fn selected(request: &Request) -> Result<Vec<String>> {
    match &request.run {
        Some((selector, build)) => Ok(vec![build.selected_task(selector)?.into()]),
        None => request.profile.tasks(),
    }
}

pub(super) fn mount(cmd: &mut Command, area: &Path, request: &Request) -> Result<()> {
    let bridge = area.join("junit.gradle");
    let index = area.join("junit.json");
    let tasks = selected(request)?;
    fs::write(
        &bridge,
        BRIDGE.replace("@TASKS@", &serde_json::to_string(&tasks)?),
    )?;
    File::create(&index)?;
    cmd.arg("--ro-bind")
        .arg(bridge)
        .arg(INIT)
        .arg("--bind")
        .arg(index)
        .arg(INDEX);
    Ok(())
}

pub(super) type Targets = BTreeMap<String, PathBuf>;

fn validate(dir: &Path) -> Result<()> {
    let root = Path::new("/work");
    let suffix = dir
        .strip_prefix(root)
        .map_err(|_| invalid("JUnit directory outside workspace"))?;
    if suffix.as_os_str().is_empty()
        || suffix
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(invalid("invalid JUnit directory"));
    }
    for parent in dir.ancestors().take_while(|p| *p != root) {
        match fs::symlink_metadata(parent) {
            Ok(meta) if !meta.is_dir() => {
                return Err(invalid("unexpected JUnit directory link or file"));
            }
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error.into()),
            _ => {}
        }
    }
    Ok(())
}

// Keep each task announcement separate. A second entry must never silently
// overwrite the first, even if the same directory is spelled differently.
pub(super) fn load(request: &Request) -> Result<Targets> {
    let reader = BufReader::new(File::open(INDEX)?);
    let tasks = selected(request)?;
    let mut targets = Targets::new();
    let mut directories = BTreeSet::new();
    for record in serde_json::Deserializer::from_reader(reader).into_iter::<(String, PathBuf)>() {
        let (task, dir) = record?;
        if !tasks.contains(&task) {
            return Err(invalid("unselected Gradle report task"));
        }
        validate(&dir)?;
        if !directories.insert(dir.clone()) || targets.insert(task, dir).is_some() {
            return Err(invalid("ambiguous Gradle report directory"));
        }
    }
    Ok(targets)
}

pub(super) fn locate<'a>(targets: &'a Targets, task: &str) -> Result<&'a Path> {
    targets
        .get(task)
        .map(PathBuf::as_path)
        .ok_or_else(|| Error::Missing("JUnit XML report".into()))
}

// Gradle runs with a single worker. This handshake completes before the
// selected task starts and never reads a path from human-readable stdout.
pub(super) fn register(request: &Request, task: String, dir: PathBuf) -> Result<()> {
    let targets = load(request)?;
    if !selected(request)?.contains(&task) {
        return Err(invalid("unselected Gradle report task"));
    }
    validate(&dir)?;
    if targets.contains_key(&task) || targets.values().any(|other| other == &dir) {
        return Err(invalid("ambiguous Gradle report directory"));
    }
    report::clear(&dir)?;
    let mut index = File::options().append(true).open(INDEX)?;
    writeln!(index, "{}", serde_json::to_string(&(task, dir))?)?;
    Ok(())
}
