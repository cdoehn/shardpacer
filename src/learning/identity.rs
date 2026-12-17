//! Only the prediction index crosses manifest boundaries. Receipts, grants and
//! the result store always use the exact execution ID.
use crate::Result;
use crate::adapter::{Item, Kind};
use crate::domain::{TestId, digest};
use rusqlite::{Connection, params};
use std::collections::BTreeMap;

/// Run inside Store::open's schema transaction. Adding the generation is the
/// durable cutover marker. Existing attempts (including late deliveries) stay
/// at generation zero. No old profile, mark or timing is imported.
pub(crate) fn upgrade(db: &Connection) -> Result<()> {
    // A previous release stored aggregates only. Never reinterpret one as a sample.
    db.execute_batch("DROP TABLE IF EXISTS learning_means")?;
    let present: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('learning_context') WHERE name='runtime_version')",
        [], |r|r.get(0),
    )?;
    if !present {
        db.execute_batch(
            "ALTER TABLE learning_context ADD COLUMN runtime_version INTEGER NOT NULL DEFAULT 0;
            DELETE FROM learning_latest;
            DELETE FROM learning_marks;",
        )?;
    }
    Ok(())
}

// Keep each lookup indexed by the exact ID. Return that ID alongside the
// runtime key so callers cannot accidentally use prediction keys for grants.
// NULL is a rejected proof. Unmapped non-pytest rows retain exact-ID lookup.
macro_rules! inputs {
    ($($query:expr),+) => {
        concat!(
            "WITH inputs(id,series) AS NOT MATERIALIZED (
              SELECT i.value,CASE WHEN r.test_id IS NULL THEN i.value ELSE r.runtime_key END
              FROM json_each(?1) i LEFT JOIN runtime_aliases r ON r.test_id=i.value) ",
            $($query),+
        )
    };
}
pub(crate) use inputs;

/// Return true when a newly conflicting proof invalidates an existing plan.
/// The caller wakes the scheduler only after the admission transaction commits.
pub(crate) fn register(
    db: &Connection,
    source: &str,
    adapter: Kind,
    ids: &[(String, TestId)],
    units: &[Vec<Item>],
) -> Result<bool> {
    if !adapter.is_pytest() {
        return Ok(false);
    }
    let mut invalidated = false;
    let by_name: BTreeMap<_, _> = ids.iter().map(|(name, id)| (name.as_str(), id)).collect();
    let mut series = db.prepare_cached(
        "INSERT INTO runtime_keys(runtime_key,source,adapter,nodeid,parameters) VALUES(?,?,?,?,?)
        ON CONFLICT(runtime_key) DO UPDATE SET blocked=1
        WHERE runtime_keys.blocked=0 AND (source<>excluded.source OR adapter<>excluded.adapter
        OR nodeid<>excluded.nodeid OR parameters<>excluded.parameters) RETURNING blocked",
    )?;
    let mut link=db.prepare_cached("INSERT INTO runtime_aliases(test_id,runtime_key)
        SELECT ?1,CASE WHEN NOT blocked THEN runtime_key END FROM runtime_keys WHERE runtime_key=?2
        ON CONFLICT(test_id) DO UPDATE SET runtime_key=NULL WHERE runtime_aliases.runtime_key IS NOT NULL AND runtime_aliases.runtime_key IS NOT excluded.runtime_key
        RETURNING runtime_key IS NULL")?;
    for item in units.iter().flatten() {
        let id = by_name
            .get(item.nodeid.as_str())
            .ok_or_else(|| crate::Error::Conflict("missing execution identity".into()))?;
        if item.parameters.values().any(|v| v.kind == "opaque") {
            db.prepare_cached(
                "INSERT OR REPLACE INTO runtime_aliases(test_id,runtime_key) VALUES(?,NULL)",
            )?
            .execute([id.as_str()])?;
            continue;
        }
        let key = crate::domain::runtime_key(source, adapter.id(), &item.nodeid)?;
        // Pytest's collection order is part of the execution proof only.
        // Moving an explicitly named parameter must not invalidate its time.
        let typed: BTreeMap<_, _> = item
            .parameters
            .iter()
            .filter(|(_, param)| param.kind != "pytest_indices")
            .collect();
        let parameters = digest(&serde_json::to_vec(&typed)?);
        let blocked = series
            .query(params![key, source, adapter.id(), item.nodeid, parameters])?
            .next()?
            .map(|r| r.get::<_, bool>(0))
            .transpose()?
            .unwrap_or(false);
        if blocked {
            invalidated = true;
            // Different proofs for the same key invalidate both sides. Keep
            // results queryable but never reconstruct this series on cleanup.
            db.execute(
                "UPDATE runtime_aliases SET runtime_key=NULL WHERE runtime_key=?",
                [&key],
            )?;
            db.execute(
                "UPDATE learning_context SET runtime_version=0 WHERE test=?",
                [&key],
            )?;
            db.execute("DELETE FROM learning_latest WHERE test=?", [&key])?;
            db.execute("DELETE FROM learning_marks WHERE test=?", [&key])?;
        }
        invalidated |= link
            .query(params![id.as_str(), key])?
            .next()?
            .map(|r| r.get::<_, bool>(0))
            .transpose()?
            .unwrap_or(false);
    }
    Ok(invalidated)
}
