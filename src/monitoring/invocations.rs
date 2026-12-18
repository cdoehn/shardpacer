//! One compact row per admitted Pytest batch. Count evidence inside the
//! original deduplicating transaction, never by polling all past attempts.
use crate::{
    Result,
    domain::{Finish, Start},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS pytest_counts(
 batch_id TEXT PRIMARY KEY, discoveries INTEGER NOT NULL,
 invocations INTEGER NOT NULL DEFAULT 0, retries INTEGER NOT NULL DEFAULT 0,
 required INTEGER NOT NULL DEFAULT 0, single_session INTEGER NOT NULL DEFAULT 0,
 automatic INTEGER NOT NULL DEFAULT 0, bundled_members INTEGER NOT NULL DEFAULT 0,
 avoided INTEGER NOT NULL DEFAULT 0
);";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PytestCounts {
    pub discoveries: u64,
    pub invocations: u64,
    pub retries: u64,
    pub required: u64,
    pub single_session: u64,
    pub automatic: u64,
    pub bundled_members: u64,
    pub avoided: u64,
}

impl PytestCounts {
    pub(super) fn read(row: &rusqlite::Row<'_>) -> rusqlite::Result<Option<Self>> {
        let Some(discoveries) = row.get(5)? else {
            return Ok(None);
        };
        Ok(Some(Self {
            discoveries,
            invocations: row.get(6)?,
            retries: row.get(7)?,
            required: row.get(8)?,
            single_session: row.get(9)?,
            automatic: row.get(10)?,
            bundled_members: row.get(11)?,
            avoided: row.get(12)?,
        }))
    }
}

pub(crate) fn admitted(db: &Connection, batch: &str) -> Result<()> {
    db.prepare_cached("INSERT INTO pytest_counts(batch_id,discoveries) VALUES(?,1)")?
        .execute([batch])?;
    Ok(())
}

// The first authenticated boundary proves a running interpreter even if
// permission is denied. A standalone job may have no boundary channel.
pub(crate) fn invocation(db: &Connection, leader: &str, from_result: bool) -> Result<()> {
    db.prepare_cached("UPDATE pytest_counts AS n SET invocations=invocations+1,
        retries=retries+(r.unit_no IS NOT NULL),
        single_session=n.single_session+c.single_session,
        required=required+(NOT c.single_session AND g.selector IS NOT NULL),
        automatic=automatic+(o.unit_no IS NOT NULL)
        FROM runner_parts p JOIN batch_contexts c ON c.batch_id=p.batch_id
        JOIN attempts a ON a.attempt_id=p.attempt
        LEFT JOIN grouped_members g ON g.batch_id=p.batch_id AND g.selector=json_extract(a.start,'$.selector')
        LEFT JOIN optional_sessions o ON o.batch_id=p.batch_id AND o.unit_no=p.unit_no
        LEFT JOIN pytest_retries r ON r.batch_id=p.batch_id AND r.unit_no=p.unit_no
        WHERE p.attempt=?1 AND p.leader=?1 AND n.batch_id=p.batch_id
          AND (?2=0 OR NOT EXISTS(SELECT 1 FROM boundary_decisions WHERE leader=?1 AND number=1))")?
        .execute(params![leader,from_result])?;
    Ok(())
}

pub(crate) fn delivered(db: &Connection, start: &Start, finish: &Finish) -> Result<()> {
    if start.identity.adapter != "pytest/v1"
        || !(finish.outcome.is_test_result() || finish.adapter_report.is_some())
    {
        return Ok(());
    }
    let attempt = start.key.attempt_id.as_str();
    // A grant, a reservation or an omission alone does not prove execution.
    // Charge only the additional members actually executed in this session.
    let part: Option<(bool, bool)> = db
        .prepare_cached(
            "SELECT p.attempt=p.leader,o.unit_no IS NOT NULL
       FROM runner_parts p LEFT JOIN optional_sessions o USING(batch_id,unit_no) WHERE p.attempt=?",
        )?
        .query_row([attempt], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?;
    if let Some((leader, automatic)) = part {
        if leader {
            invocation(db, attempt, true)?;
        }
        if automatic {
            db.prepare_cached("UPDATE pytest_counts SET bundled_members=bundled_members+1,avoided=avoided+? WHERE batch_id=?")?
               .execute(params![!leader,start.key.batch_id.as_str()])?;
        }
    }
    Ok(())
}
