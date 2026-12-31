//! Linux mount and PID namespaces. Private disk paths and namespace-local POSIX shared memory.
use crate::{Error, Result};
use rustix::fs::{statfs, statvfs};
use std::fs;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const WRITABLE: &[(&str, &str)] = &[
    ("home", "/home/test"),
    ("tmp", "/tmp"),
    ("var-tmp", "/var/tmp"),
    ("cache", "/cache"),
    ("artifacts", "/artifacts"),
    ("config", "/config"),
    ("systemd", "/run/systemd"),
];

pub fn free_bytes(path: &Path) -> Result<u64> {
    let fs = statfs(path).map_err(std::io::Error::from)?;
    if matches!(fs.f_type as u64, 0x0102_1994 | 0x8584_58f6) {
        return Err(Error::Conflict("runner workspace must be on disk".into()));
    }
    let space = statvfs(path).map_err(std::io::Error::from)?;
    Ok(space.f_bavail.saturating_mul(space.f_frsize))
}

fn private_metadata(path: &Path) -> Result<fs::Metadata> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_dir() || meta.uid() != rustix::process::geteuid().as_raw() {
        return Err(Error::Conflict(format!(
            "invalid private runner directory: {}",
            path.display()
        )));
    }
    Ok(meta)
}

fn check_private(path: &Path) -> Result<()> {
    if private_metadata(path)?.mode() & 0o7777 != 0o700 {
        return Err(Error::Conflict(format!(
            "unsafe private runner directory: {}",
            path.display()
        )));
    }
    Ok(())
}

pub(super) fn create_private(path: &Path) -> Result<()> {
    // mkdir must never expose the directory to another user, even briefly.
    // A restrictive umask can only remove permissions. Restore owner access
    // locally instead of changing the process-wide umask.
    fs::DirBuilder::new().mode(0o700).create(path)?;
    let meta = private_metadata(path)?;
    if meta.mode() & 0o7777 != 0o700 {
        // Only adjust the inode we created. Never follow a replacement link.
        use rustix::fs::{Mode, OFlags, open};
        use std::os::fd::AsRawFd;
        let fd = open(
            path,
            OFlags::PATH | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(std::io::Error::from)?;
        let pinned = format!("/proc/self/fd/{}", fd.as_raw_fd());
        let target = fs::metadata(&pinned)?;
        if (target.dev(), target.ino()) != (meta.dev(), meta.ino()) {
            return Err(Error::Conflict(
                "private runner directory was replaced".into(),
            ));
        }
        fs::set_permissions(pinned, fs::Permissions::from_mode(0o700))?;
        check_private(path)?;
    }
    Ok(())
}

pub fn create(area: &Path) -> Result<()> {
    create_private(area)?;
    for directory in ["upper", "overlay-work"]
        .into_iter()
        .chain(WRITABLE.iter().map(|&(name, _)| name))
    {
        create_private(&area.join(directory))?;
    }
    Ok(())
}

pub fn command(area: &Path, snapshot: &Path) -> Result<Command> {
    command_with_artifacts(area, snapshot, &area.join("artifacts"))
}

pub fn command_with_artifacts(area: &Path, snapshot: &Path, artifacts: &Path) -> Result<Command> {
    workspace(area, snapshot, artifacts, false)
}

pub(super) fn script_command(area: &Path, snapshot: &Path) -> Result<Command> {
    workspace(area, snapshot, &area.join("artifacts"), true)
}

fn workspace(area: &Path, snapshot: &Path, artifacts: &Path, script: bool) -> Result<Command> {
    check_private(area)?;
    for directory in ["upper", "overlay-work"] {
        check_private(&area.join(directory))?;
    }
    let mut cmd = Command::new("bwrap");
    cmd.args([
        "--unshare-user",
        "--unshare-pid",
        "--unshare-ipc",
        "--unshare-uts",
        "--unshare-cgroup-try",
        "--disable-userns",
        "--new-session",
        "--die-with-parent",
        "--cap-drop",
        "ALL",
        "--clearenv",
    ]);
    for system in ["/usr", "/bin", "/sbin", "/lib", "/lib64", "/etc"] {
        let path = Path::new(system);
        if path.is_symlink() {
            cmd.arg("--symlink").arg(fs::read_link(path)?).arg(path);
        } else if path.exists() {
            cmd.arg("--ro-bind").arg(path).arg(path);
        }
    }
    // Keep host IPC and service sockets outside the namespace. Only the POSIX
    // shared memory API needs RAM backing. All workspace paths stay on disk.
    cmd.args([
        "--dev", "/dev", "--tmpfs", "/dev/shm", "--proc", "/proc", "--dir", "/var", "--perms",
        "0700", "--dir", "/home",
    ]);
    if script {
        for name in ["code", "inputs"] {
            let mut source = snapshot.join(name);
            if !source.try_exists()? {
                source = area.join(name);
                create_private(&source)?;
            }
            if !fs::symlink_metadata(&source)?.is_dir() {
                return Err(Error::Invalid(format!("invalid script {name} tree")));
            }
            cmd.arg("--ro-bind").arg(source).arg(format!("/{name}"));
        }
        for name in ["work", "results"] {
            let source = area.join(name);
            create_private(&source)?;
            cmd.arg("--bind").arg(source).arg(format!("/{name}"));
        }
    } else {
        cmd.arg("--overlay-src")
            .arg(snapshot)
            .arg("--overlay")
            .arg(area.join("upper"))
            .arg(area.join("overlay-work"))
            .arg("/work");
    }
    for (name, mount) in WRITABLE {
        let source = if *mount == "/artifacts" {
            artifacts.to_owned()
        } else {
            area.join(name)
        };
        check_private(&source)?;
        cmd.arg("--bind").arg(source).arg(mount);
    }
    // /etc is visible, but Ubuntu often puts the target of resolv.conf inside
    // the private /run/systemd. Never expose the host service directory or sockets.
    if let Ok(target) = fs::canonicalize("/etc/resolv.conf")
        && matches!(
            target.to_str(),
            Some("/run/systemd/resolve/stub-resolv.conf" | "/run/systemd/resolve/resolv.conf")
        )
        && target.is_file()
    {
        cmd.arg("--ro-bind").arg(&target).arg(&target);
    }
    cmd.args([
        "--remount-ro",
        "/dev",
        "--remount-ro",
        "/proc",
        "--chdir",
        "/work",
    ]);
    for (key, value) in [
        ("HOME", "/home/test"),
        ("TMPDIR", "/tmp"),
        ("TMP", "/tmp"),
        ("TEMP", "/tmp"),
        ("XDG_CACHE_HOME", "/cache"),
        ("XDG_CONFIG_HOME", "/config"),
        ("SHARDPACER_ARTIFACTS", "/artifacts"),
        ("LANG", "C.UTF-8"),
        ("PATH", "/usr/local/bin:/usr/bin:/bin"),
    ] {
        cmd.args(["--setenv", key, value]);
    }
    Ok(cmd)
}

pub fn bind_interpreter(cmd: &mut Command, python: &Path) -> Result<()> {
    if !python.is_absolute() || !python.is_file() {
        return Err(Error::Invalid(
            "registered Python interpreter missing".into(),
        ));
    }
    // Inspect the registered launcher before following the venv's python symlink.
    if let Some(bin) = python.parent()
        && let Some(prefix) = bin.parent()
        && prefix.join("pyvenv.cfg").is_file()
    {
        let path = std::env::join_paths([
            bin,
            Path::new("/usr/local/bin"),
            Path::new("/usr/bin"),
            Path::new("/bin"),
        ])
        .map_err(|_| Error::Invalid("invalid virtual environment PATH".into()))?;
        cmd.args(["--setenv", "VIRTUAL_ENV"])
            .arg(prefix)
            .args(["--setenv", "PATH"])
            .arg(path);
    }
    // A venv can point at a version alias which itself names the base installation.
    // Python needs both the invocation prefix (pyvenv.cfg) and the target's stdlib.
    let actual = fs::canonicalize(python)?;
    let mut paths = std::collections::BTreeSet::from([actual]);
    let mut path = python.to_owned();
    loop {
        if !paths.insert(path.clone()) {
            break;
        }
        if !fs::symlink_metadata(&path)?.is_symlink() {
            break;
        }
        let target = fs::read_link(&path)?;
        path = path.parent().unwrap().join(target);
    }
    let mut mounted = std::collections::BTreeSet::new();
    for exe in paths {
        let bin = exe
            .parent()
            .ok_or_else(|| Error::Invalid("invalid Python installation path".into()))?;
        let prefix = bin
            .parent()
            .ok_or_else(|| Error::Invalid("invalid Python installation prefix".into()))?;
        if prefix == Path::new("/") {
            return Err(Error::Invalid("invalid Python installation prefix".into()));
        }
        if prefix.starts_with("/usr") {
            continue;
        }
        let runtime = prefix.join("lib");
        let has_stdlib = runtime.is_dir()
            && fs::read_dir(runtime)?.filter_map(|e| e.ok()).any(|e| {
                e.file_name().to_string_lossy().starts_with("python")
                    && e.path().join("os.py").is_file()
            });
        let target = if prefix.join("pyvenv.cfg").is_file() || has_stdlib {
            prefix
        } else {
            &exe
        };
        let actual = fs::canonicalize(target)?;
        if !actual.starts_with("/usr") && mounted.insert(actual.clone()) {
            cmd.arg("--ro-bind").arg(&actual).arg(&actual);
        }
        // Keep registered aliases resolvable to the same physical installation as
        // outside the namespace. Python derives its stdlib and pyc paths from it.
        if actual != target && mounted.insert(target.to_owned()) {
            cmd.arg("--symlink").arg(&actual).arg(target);
        }
    }
    Ok(())
}

// Remove an owned tree at its cleanup boundary; links are removed as entries.
pub fn remove_tree(path: &Path) -> std::io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_dir() {
        return fs::remove_file(path);
    }
    let mode = metadata.permissions().mode();
    if mode & 0o700 != 0o700 {
        fs::set_permissions(path, fs::Permissions::from_mode(mode | 0o700))?;
    }
    for entry in fs::read_dir(path)? {
        remove_tree(&entry?.path())?;
    }
    fs::remove_dir(path)
}

/// OverlayFS may leave mode-000 work directories after the namespace exits.
/// Clean them on either outcome, before releasing the discovery slot.
pub(crate) fn with_collection<T>(root: &Path, run: impl FnOnce(PathBuf) -> Result<T>) -> Result<T> {
    free_bytes(root)?;
    let temp = tempfile::Builder::new()
        .prefix("collect-")
        .tempdir_in(root)?;
    let area = temp.path().join("attempt");
    let result = create(&area).and_then(|()| run(area));
    remove_tree(temp.path())?;
    result
}

pub fn probe(root: &Path) -> Result<()> {
    probe_with(root, None).map(|_| ())
}
pub(super) fn probe_with(root: &Path, query: Option<&super::preflight::Query>) -> Result<Vec<u8>> {
    free_bytes(root)?;
    let temp = tempfile::Builder::new().prefix("probe-").tempdir_in(root)?;
    let observed = probe_paths(root, temp.path(), query);
    remove_tree(temp.path())?;
    observed
}
fn probe_paths(
    root: &Path,
    path: &Path,
    query: Option<&super::preflight::Query>,
) -> Result<Vec<u8>> {
    let area = path.join("attempt");
    let base = path.join("source");
    create_private(&base)?;
    create(&area)?;
    let canary = path.join("outside");
    fs::write(&canary, b"untouched")?;
    let mut cmd = command(&area, &base)?;
    let inspection = query
        .map(|q| super::preflight::configure(&mut cmd, root, q))
        .transpose()?;
    cmd.arg("--ro-bind")
        .arg(&canary)
        .arg("/control")
        .arg("--ro-bind")
        .arg(std::env::current_exe()?)
        .arg("/probe")
        .args(["--remount-ro", "/", "--", "/probe", "runner-probe"]);
    if let Some(inspection) = inspection {
        cmd.arg("--inspect").arg(inspection);
    }
    cmd.stdin(Stdio::null());
    let out = if query.is_some() {
        let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
        super::preflight::Deadline::for_child(&mut child)?
            .run(std::time::Duration::from_secs(8), || {
                Ok(child.wait_with_output()?)
            })?
    } else {
        cmd.output()
            .map_err(|e| Error::Conflict(format!("isolation_unavailable: bubblewrap probe: {e}")))?
    };
    if !out.status.success() || fs::read(&canary)? != b"untouched" {
        return Err(Error::Conflict(format!(
            "isolation_unavailable: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    for dir in std::iter::once("upper").chain(WRITABLE.iter().map(|&(name, _)| name)) {
        if fs::read(area.join(dir).join("probe"))? != b"private" {
            return Err(Error::Conflict(
                "isolation probe did not observe private disk data".into(),
            ));
        }
    }
    Ok(out.stdout)
}

// Executed as the child of the namespace supervisor, with no inherited host descriptors.
pub fn inside_probe() -> Result<()> {
    // Check what an isolated process actually sees, including the parent of HOME.
    check_private(Path::new("/home"))?;
    for (_, mount) in WRITABLE {
        check_private(Path::new(mount))?;
    }
    if !matches!(fs::write("/control",b"unsafe"),Err(e) if e.kind()==std::io::ErrorKind::ReadOnlyFilesystem)
    {
        return Err(Error::Conflict(
            "write to read-only control was not denied".into(),
        ));
    }
    let child = Command::new("/usr/bin/touch").arg("/control").output()?;
    if child.status.success() {
        return Err(Error::Conflict(
            "child could modify read-only control".into(),
        ));
    }
    if statfs("/dev/shm").map_err(std::io::Error::from)?.f_type as u64 != 0x0102_1994 {
        return Err(Error::Conflict(
            "private POSIX shared memory unavailable".into(),
        ));
    }
    for path in ["/work", "/dev/shm"]
        .into_iter()
        .chain(WRITABLE.iter().map(|&(_, mount)| mount))
    {
        fs::write(PathBuf::from(path).join("probe"), b"private")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
