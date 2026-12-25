//! Read only final winners. Session membership is the runner invocation,
//! independent of which worker or machine executed it.
use crate::Result;
use rusqlite::Connection;
use std::collections::HashMap;

const ADVICE: &str = "Tests in one file failed in separate pytest sessions with the same error. Session boundaries may contribute. Try --single-session on a new submission.";

pub(in crate::controller) fn advice(db: &Connection, batch: &str) -> Result<Option<String>> {
    let mut statement = db.prepare(
        "SELECT json_extract(a.start,'$.selector'),json_extract(r.delivery,'$.adapter_report.outcome'),
                json_extract(r.delivery,'$.reason'),p.leader
         FROM winners w
         JOIN attempts a USING(attempt_id,batch_id,test_id)
         JOIN results r USING(attempt_id)
         JOIN runner_parts p ON p.attempt=w.attempt_id AND p.batch_id=w.batch_id
         JOIN batch_contexts c ON c.batch_id=w.batch_id
         WHERE w.batch_id=?1 AND c.single_session=0 AND r.durable IS NOT NULL
           AND json_extract(r.delivery,'$.outcome')='failed'
           AND json_extract(a.start,'$.identity.adapter')=?2
           AND json_extract(r.delivery,'$.adapter_report.outcome') IN ('failed','setup_error','teardown_error')
           AND json_type(r.delivery,'$.reason')='text'
           AND json_extract(r.delivery,'$.adapter_report.nodeid')=json_extract(a.start,'$.selector')
           AND json_extract(r.delivery,'$.adapter_report.session_exit') IS NULL
           AND NOT EXISTS(SELECT 1 FROM cleaned_attempts z WHERE z.attempt=w.attempt_id)")?;
    let mut rows = statement.query([batch, crate::adapter::Kind::Pytest.id()])?;
    let mut seen = HashMap::new();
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
        // A 512-character summary can be a truncated prefix of a different failure.
        if file.is_empty()
            || test.is_empty()
            || invocation.is_empty()
            || reason.trim().is_empty()
            || reason.chars().count() >= 512
        {
            continue;
        }
        let first = seen
            .entry((file.to_owned(), phase, reason))
            .or_insert_with(|| invocation.clone());
        if first != &invocation {
            return Ok(Some(ADVICE.into()));
        }
    }
    Ok(None)
}
