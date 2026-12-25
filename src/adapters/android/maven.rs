//! Each JVM gets an isolated local repository. No settings from the user's
//! Maven home are included. Hash the private view before invoking the wrapper.
use super::*;
use sha2::{Digest, Sha256};
use std::io;
use std::os::unix::fs::MetadataExt;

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

pub(super) fn bind(root: Option<&Path>, expected: Option<&Build>) -> Result<Option<String>> {
    let digest = root.map(fingerprint).transpose()?;
    if expected.is_some_and(|build| build.maven_sha256 != digest) {
        return Err(invalid(
            "maven_repository contents changed since collection",
        ));
    }
    Ok(digest)
}

fn fingerprint(root: &Path) -> Result<String> {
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
            if !kind.is_file()
                || entry.metadata()?.nlink() != 1
                || relative.components().count() < 3
                || matches!(
                    entry.file_name().to_str(),
                    Some("settings.xml" | "settings-security.xml" | "toolchains.xml")
                )
            {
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn maven_repository_binds_paths_and_bytes_and_rejects_private_or_linked_files() {
        let d = tempfile::tempdir().unwrap();
        let repo = d.path().join("repository");
        let artifact = repo.join("local/sample/1");
        fs::create_dir_all(&artifact).unwrap();
        assert!(fingerprint(&repo).is_err());
        let file = artifact.join("sample-1.jar");
        fs::write(&file, b"same").unwrap();
        let expected = fingerprint(&repo).unwrap();
        let renamed = artifact.join("else.jar");
        fs::rename(&file, &renamed).unwrap();
        assert_ne!(fingerprint(&repo).unwrap(), expected);
        fs::rename(&renamed, &file).unwrap();
        let settings = d.path().join("settings.xml");
        fs::write(&settings, "private").unwrap();
        let bad = artifact.join("private.jar");
        symlink(&settings, &bad).unwrap();
        assert!(fingerprint(&repo).is_err());
        fs::remove_file(&bad).unwrap();
        fs::hard_link(&settings, &bad).unwrap();
        assert!(fingerprint(&repo).is_err());
        fs::remove_file(&bad).unwrap();
        fs::write(artifact.join("settings.xml"), "private").unwrap();
        assert!(fingerprint(&repo).is_err());
        fs::remove_file(artifact.join("settings.xml")).unwrap();
        symlink(d.path(), repo.join("linked")).unwrap();
        assert!(fingerprint(&repo).is_err());
        fs::remove_file(repo.join("linked")).unwrap();
        assert_eq!(fingerprint(&repo).unwrap(), expected);
        assert!(fingerprint(d.path()).is_err());
        let alias = d.path().join("alias");
        symlink(&repo, &alias).unwrap();
        assert!(mount(&mut Command::new("bwrap"), d.path(), &alias).is_err());
    }
}
