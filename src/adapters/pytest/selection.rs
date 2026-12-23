//! Reduce only execution arguments. Collection and admission always use pytest's
//! original inputs. One call here represents exactly one existing session.
use super::*;
use std::borrow::Cow;

const MIN_SELECTION: usize = 128;

fn one_file(ids: &[String]) -> Option<&str> {
    if ids.len() < MIN_SELECTION {
        return None;
    }
    let (path, _) = ids.first()?.split_once("::")?;
    if !path.ends_with(".py")
        || path.starts_with(['-', '@'])
        || path.contains(['[', ']', '\r', '\n'])
        || path.split('/').any(|p| matches!(p, "" | "." | ".."))
    {
        return None;
    }
    // bind_inputs already rejects duplicate selectors before any process starts.
    ids.iter()
        .all(|id| {
            id.split_once("::").is_some_and(|(file, name)| {
                file == path && !name.is_empty() && !name.contains(['\n', '\r'])
            })
        })
        .then_some(path)
}

pub(crate) fn execution_selectors<'a>(
    cmd: &mut Command,
    area: &Path,
    ids: &'a [String],
    bound: bool,
) -> Result<Cow<'a, [String]>> {
    if bound && let Some(file) = one_file(ids) {
        bind_json(cmd, area, "selection.json", "SHARDPACER_FILTER_FILE", &ids)?;
        return Ok(Cow::Owned(vec![file.to_owned()]));
    }
    Ok(Cow::Borrowed(ids))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_large_bound_single_file_session_can_use_the_short_form() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let ids = (0..128)
            .map(|i| format!("sub dir/test_x.py::Test::test_y[row {i} [::] #@]"))
            .collect::<Vec<_>>();
        let mut cmd = Command::new("bwrap");
        assert_eq!(one_file(&ids[..127]), None);
        assert!(matches!(
            execution_selectors(&mut cmd, dir.path(), &ids, false)?,
            Cow::Borrowed(_)
        ));
        assert_eq!(cmd.get_args().len(), 0);
        for id in [
            "other.py::item",
            "sub dir/test_x.py::",
            "sub dir/test_x.py",
            "sub dir/test_x.py::test\nname",
        ] {
            let mut mixed = ids.clone();
            mixed[127] = id.to_owned();
            assert!(one_file(&mixed).is_none());
        }
        for file in [
            "../test.py",
            "/tmp/all.py",
            "@list.py",
            "test.txt",
            "-s.py",
            "foo[1].py",
        ] {
            let other: Vec<_> = ids
                .iter()
                .map(|id| id.replace("sub dir/test_x.py", file))
                .collect();
            assert!(one_file(&other).is_none());
        }
        assert_eq!(
            &*execution_selectors(&mut cmd, dir.path(), &ids, true)?,
            ["sub dir/test_x.py"]
        );
        let saved: Vec<String> =
            serde_json::from_slice(&std::fs::read(dir.path().join("selection.json"))?)?;
        assert_eq!(saved, ids);
        Ok(())
    }
}
