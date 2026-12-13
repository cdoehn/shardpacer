//! An atomically published file binds CPython's checked-hash pyc to its snapshot,
//! environment and logical source path. Both the publisher and the reader use this format.
use sha2::{Digest, Sha256};
use std::path::{Component, Path, PathBuf};

pub fn source_path(path: &Path) -> Option<&Path> {
    let relative = path.strip_prefix("/work").ok()?;
    (relative.extension()? == "py"
        && relative
            .components()
            .all(|c| matches!(c, Component::Normal(_))))
    .then_some(relative)
}

pub fn entry_name(relative: &Path) -> String {
    let file = Sha256::digest(relative.as_os_str().as_encoded_bytes());
    format!("{file:x}.pyc")
}

pub fn entry(root: &Path, profile: &str, relative: &Path) -> PathBuf {
    root.join(profile).join(entry_name(relative))
}

pub fn checked_hash_bytecode(pyc: &[u8]) -> bool {
    pyc.len() > 16 && pyc[4..8] == 3u32.to_le_bytes()
}

pub fn seal(profile: &str, relative: &Path, pyc: &[u8]) -> [u8; 32] {
    let mut sha = Sha256::new();
    sha.update(b"ShardPacer snapshot bytecode v1\0");
    sha.update(profile.as_bytes());
    sha.update([0]);
    sha.update(relative.as_os_str().as_encoded_bytes());
    sha.update([0]);
    sha.update(pyc);
    sha.finalize().into()
}

pub fn verified<'a>(profile: &str, relative: &Path, file: &'a [u8]) -> Option<&'a [u8]> {
    let (pyc, signature) = file.split_at_checked(file.len().checked_sub(32)?)?;
    (checked_hash_bytecode(pyc) && seal(profile, relative, pyc) == signature).then_some(pyc)
}
