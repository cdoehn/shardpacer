//! Read only final winners. Session membership is the runner invocation,
//! independent of which worker or machine executed it.
use crate::Result;
use crate::adapter::Kind;
use crate::adapter::diagnostics::cause;
use crate::store::history::PROCESS_TRACE;
use rusqlite::Connection;
use std::collections::{HashMap, hash_map::Entry};

const ADVICE: &str = "Tests in one file failed in separate pytest sessions with the same error. Session boundaries may contribute. Try --single-session on a new submission.";

pub(in crate::controller) fn for_exit(
    db: &Connection,
    batch: &str,
    code: Option<i32>,
) -> Result<Option<String>> {
    // The adapter is fixed at admission. Use a single indexed grant to avoid
    // scanning non-Gradle batches or reloading a potentially huge submission.
    if !matches!(code, Some(0 | 1 | 3 | 4)) {
        return Ok(None);
    }
    let adapter: Option<String> = db.query_row(
        "SELECT (SELECT json_extract(start, '$.identity.adapter')
         FROM attempts WHERE batch_id=?1 LIMIT 1)",
        [batch],
        |row| row.get(0),
    )?;
    match adapter.as_deref().and_then(Kind::from_id) {
        Some(kind) if kind.is_gradle() => super::gradle::advice(db, batch),
        Some(Kind::Pytest) if code == Some(1) => advice(db, batch),
        _ => Ok(None),
    }
}

pub(super) fn advice(db: &Connection, batch: &str) -> Result<Option<String>> {
    // Resolve the stored outcome before decoding the grant. Read no test
    // selection, source manifest or logs, even for large batches.
    let mut statement = db.prepare_cached(&format!(
        "SELECT json_extract(a.start,'$.selector'),json_extract(r.delivery,'$.adapter_report.outcome'),
                json_extract(r.delivery,'$.reason'),p.leader,c.single_session,{PROCESS_TRACE}
         FROM winners w
         JOIN results r USING(attempt_id)
         JOIN attempts a USING(attempt_id,batch_id,test_id)
         JOIN runner_parts p ON p.attempt=w.attempt_id AND p.batch_id=w.batch_id
         JOIN batch_contexts c ON c.batch_id=w.batch_id
         WHERE w.batch_id=?1 AND r.durable IS NOT NULL
           AND json_extract(r.delivery,'$.outcome')='failed'
           AND json_extract(a.start,'$.identity.adapter')=?2
           AND json_extract(r.delivery,'$.adapter_report.outcome') IN ('failed','setup_error','teardown_error')
           AND json_type(r.delivery,'$.reason')='text'
           AND json_extract(r.delivery,'$.adapter_report.nodeid')=json_extract(a.start,'$.selector')
           AND json_extract(r.delivery,'$.adapter_report.session_exit') IS NULL
           AND NOT EXISTS(SELECT 1 FROM cleaned_attempts z WHERE z.attempt=w.attempt_id)"))?;
    let mut rows = statement.query([batch, Kind::Pytest.id()])?;
    let mut seen = HashMap::new();
    let mut repeated = false;
    while let Some(row) = rows.next()? {
        let Some(selector) = row.get::<_, Option<String>>(0)? else {
            continue;
        };
        let Some((file, test)) = selector.split_once("::") else {
            continue;
        };
        let phase: String = row.get(1)?;
        let reason: String = row.get(2)?;
        let invocation: String = row.get(3)?;
        // A summary at the size limit can be a truncated prefix of a different failure.
        if file.is_empty() || test.is_empty() || invocation.is_empty() || !cause::complete(&reason)
        {
            continue;
        }
        if let Some(cause) = cause::pytest(&reason, row.get::<_, Option<String>>(5)?.as_deref()) {
            return Ok(Some(cause.advice()));
        }
        // A later failure may contain a better explanation. Once we have a
        // possible match, keep scanning without growing the session map.
        if repeated || row.get::<_, bool>(4)? {
            continue;
        }
        match seen.entry((file.to_owned(), phase, reason)) {
            Entry::Vacant(slot) => {
                slot.insert(invocation);
            }
            Entry::Occupied(slot) if slot.get() != &invocation => repeated = true,
            _ => {}
        }
    }
    Ok(repeated.then(|| ADVICE.into()))
}
