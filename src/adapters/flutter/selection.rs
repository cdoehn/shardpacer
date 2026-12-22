//! Flutter's local file selection. Loading a Dart suite would run user code.
//! Walk the tree once at discovery, then recheck only the granted path.
use super::{Result, invalid};
use std::fs;
use std::path::{Path, PathBuf};

fn candidate(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.ends_with("_test.dart") && !n.starts_with("._"))
}

fn is_file(root: &Path, path: &Path, kind: fs::FileType) -> Result<bool> {
    if kind.is_symlink() {
        let target = path.canonicalize()?;
        if !target.starts_with(root) {
            return Err(invalid("test link outside snapshot"));
        }
        Ok(target.is_file())
    } else {
        Ok(kind.is_file())
    }
}

pub(super) fn files(root: &Path) -> Result<Vec<String>> {
    let mut stack = vec![PathBuf::from("test")];
    let mut names = Vec::new();
    if !root.join("test").symlink_metadata()?.is_dir() {
        return Err(invalid("expected a test directory"));
    }
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(root.join(&dir))? {
            let entry = entry?;
            let kind = entry.file_type()?;
            let path = dir.join(entry.file_name());
            if kind.is_dir() {
                stack.push(path);
            } else if candidate(&path) && is_file(root, &entry.path(), kind)? {
                let key = path
                    .into_os_string()
                    .into_string()
                    .ok()
                    .filter(|s| !s.contains(['\n', '\r']))
                    .ok_or_else(|| invalid("invalid test file name"))?;
                names.push(key);
            }
        }
    }
    if names.is_empty() {
        return Err(invalid("no *_test.dart files under test/"));
    }
    names.sort_unstable();
    Ok(names)
}

pub(super) fn verify(root: &Path, selector: &str) -> Result<()> {
    if !selector.starts_with("test/")
        || !candidate(Path::new(selector))
        || selector.contains(['\n', '\r'])
        || selector.split('/').any(|s| matches!(s, "" | "." | ".."))
    {
        return Err(invalid("invalid test file selection"));
    }
    let mut path = root.to_path_buf();
    let mut parts = selector.split('/').peekable();
    while let Some(part) = parts.next() {
        path.push(part);
        let kind = path.symlink_metadata()?.file_type();
        let valid = if parts.peek().is_some() {
            kind.is_dir()
        } else {
            is_file(root, &path, kind)?
        };
        if !valid {
            return Err(invalid("test file changed since discovery"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn only_listed_files_and_internal_file_links_are_eligible() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        fs::create_dir_all(root.join("test/nested")).unwrap();
        for file in [
            "test/nested/a_test.dart",
            "test/helper.dart",
            "test/._ignore_test.dart",
            "outside_test.dart",
        ] {
            fs::write(root.join(file), "").unwrap();
        }
        symlink("nested/a_test.dart", root.join("test/alias_test.dart")).unwrap();
        symlink("nested", root.join("test/linked")).unwrap();
        let listed = files(&root).unwrap();
        assert_eq!(listed, ["test/alias_test.dart", "test/nested/a_test.dart"]);
        for name in listed {
            verify(&root, &name).unwrap();
        }
        for name in [
            "test/helper.dart",
            "test/._ignore_test.dart",
            "test/linked/a_test.dart",
            "test/../outside_test.dart",
            "test//alias_test.dart",
            "test/./alias_test.dart",
            "/test/alias_test.dart",
            "test/absent_test.dart",
        ] {
            assert!(verify(&root, name).is_err(), "{name}");
        }
    }

    #[test]
    fn rechecks_the_selected_path_without_walking_unrelated_suites() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let outside = tempfile::NamedTempFile::new().unwrap();
        fs::create_dir(root.join("test")).unwrap();
        let name = "test/valid_test.dart";
        fs::write(root.join(name), "").unwrap();
        assert_eq!(files(&root).unwrap(), [name]);
        // A full discovery would encounter this bad sibling link.
        symlink(outside.path(), root.join("test/other_test.dart")).unwrap();
        assert!(files(&root).is_err());
        verify(&root, name).unwrap();
        fs::remove_file(root.join(name)).unwrap();
        symlink(outside.path(), root.join(name)).unwrap();
        assert!(verify(&root, name).is_err());
    }
}
