//! Each JVM gets an isolated local repository. No settings from the user's
//! Maven home are included. Hash the private view before invoking the wrapper.
use super::*;
use sha2::{Digest, Sha256};
use std::io;

pub(super) const LOCAL: &str = "/home/test/.m2/repository";

pub(super) fn mount(cmd: &mut Command, area: &Path, repo: &Path) -> Result<()> {
    if !repo.is_absolute()
        || repo.parent().is_none()
        || !repo.is_dir()
        || repo.canonicalize()? != repo
    {
        return Err(invalid(
            "maven_repository must be an absolute, unlinked local repository directory",
        ));
    }
    let upper = area.join("maven-upper");
    let work = area.join("maven-work");
    fs::create_dir(&upper)?;
    fs::create_dir(&work)?;
    cmd.arg("--overlay-src")
        .arg(repo)
        .arg("--overlay")
        .arg(upper)
        .arg(work)
        .arg(LOCAL);
    Ok(())
}

pub(super) fn fingerprint(root: &Path) -> Result<String> {
    let mut hash = Sha256::new();
    let mut pending = vec![root.to_owned()];
    let mut found = false;
    while let Some(dir) = pending.pop() {
        let mut entries = fs::read_dir(dir)?.collect::<io::Result<Vec<_>>>()?;
        entries.sort_unstable_by_key(|e| e.file_name());
        for entry in entries {
            let path = entry.path();
            let relative = path.strip_prefix(root).expect("entry under repository");
            let kind = entry.file_type()?;
            if kind.is_dir() {
                pending.push(path);
                continue;
            }
            if !kind.is_file() || relative.components().count() < 3 {
                return Err(invalid(format!(
                    "invalid link or file in maven_repository: {}",
                    relative.display()
                )));
            }
            let name = relative.as_os_str().as_encoded_bytes();
            hash.update((name.len() as u64).to_be_bytes());
            hash.update(name);
            let mut file = File::open(&path)?;
            let len = file.metadata()?.len();
            hash.update(len.to_be_bytes());
            if io::copy(&mut file, &mut hash)? != len {
                return Err(invalid("maven_repository changed during validation"));
            }
            found = true;
        }
    }
    if !found {
        return Err(invalid("maven_repository contains no prepared artifacts"));
    }
    Ok(format!("{:x}", hash.finalize()))
}
