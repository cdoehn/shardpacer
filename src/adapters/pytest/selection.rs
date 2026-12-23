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
