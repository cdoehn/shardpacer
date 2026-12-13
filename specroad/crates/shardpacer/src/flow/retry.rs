use crate::Result;
use crate::pytest::{Item, RetryPolicy};
use rusqlite::{Connection, params};
use std::collections::BTreeMap;

pub(super) fn restore(db: &Connection) -> Result<()> {
    let mut query = db.prepare("SELECT DISTINCT p.leader FROM batches b
        JOIN reservations r USING(batch_id) JOIN runner_parts p ON p.attempt=r.attempt_id
        JOIN runner_bookings k ON k.attempt=p.leader JOIN results s USING(attempt_id)
        WHERE b.open AND NOT k.active AND json_extract(s.delivery,'$.outcome') IN ('aborted','infrastructure_error')")?;
    let leaders = query
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for leader in leaders {
        released(db, &leader)?;
    }
    Ok(())
}

/// Called in the same writer transaction that accepts proved cleanup of the old occupancy.
pub(crate) fn released(db: &Connection, leader: &str) -> Result<()> {
    let mut query = db.prepare_cached("SELECT r.selector,p.attempt FROM runner_parts p
        JOIN batches b ON b.batch_id=p.batch_id AND b.open
        JOIN reservations r ON r.attempt_id=p.attempt JOIN attempts a ON a.attempt_id=p.attempt
        JOIN results s ON s.attempt_id=p.attempt
        WHERE p.leader=?1 AND json_extract(s.delivery,'$.outcome') IN ('aborted','infrastructure_error')
        AND NOT EXISTS(SELECT 1 FROM winners w WHERE w.batch_id=b.batch_id AND w.test_id=a.test_id)
        AND NOT EXISTS(SELECT 1 FROM batch_omissions o WHERE o.batch_id=b.batch_id AND o.selector=r.selector)")?;
    let missing = query
        .query_map([leader], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<rusqlite::Result<BTreeMap<_, _>>>()?;
    if missing.is_empty() {
        return Ok(());
    }
    let (batch, unit, raw_items, raw_policy, optional, depth): (String,i64,String,Option<String>,bool,u32) =
        db.prepare_cached("SELECT p.batch_id,p.unit_no,u.items,json_extract(b.requested,'$.header.pytest_retry'),
            o.unit_no IS NOT NULL, coalesce(t.depth,0)
            FROM runner_parts p JOIN batches b USING(batch_id) JOIN prepared_units u USING(batch_id,unit_no)
            LEFT JOIN optional_sessions o USING(batch_id,unit_no) LEFT JOIN pytest_retries t USING(batch_id,unit_no)
            WHERE p.attempt=?")?.query_row([leader], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?)))?;
    if crate::failfast::stopped(db, &batch)? {
        return Ok(());
    }
    let policy: RetryPolicy = raw_policy
        .as_deref()
        .map(serde_json::from_str)
        .transpose()?
        .unwrap_or_default();
    let items: Vec<Item> = serde_json::from_str(&raw_items)?;
    let required_group = !optional && items.len() > 1;
    let eligible: Vec<_> = items
        .iter()
        .filter(|item| missing.contains_key(&item.nodeid) && policy.allows(&item.nodeid))
        .collect();
    let why = if required_group && eligible.len() != items.len() {
        Some("required_group_cannot_retry_intact")
    } else if eligible.len() != missing.len() {
        Some("pytest_retry_excluded")
    } else {
        None
    };
    db.execute(
        "UPDATE prepared_units SET state=?3, reason=?4 WHERE batch_id=?1 AND unit_no=?2",
        params![
            batch,
            unit,
            if why.is_some() { "blocked" } else { "done" },
            why
        ],
    )?;
    if eligible.is_empty() || (required_group && why.is_some()) {
        return Ok(());
    }
    let next: i64 = db
        .prepare_cached("SELECT coalesce(max(unit_no),-1)+1 FROM prepared_units WHERE batch_id=?")?
        .query_row([&batch], |r| r.get(0))?;
    // The first replacement is immediately eligible. Repeated infrastructure failures
    // back off only this unit; other tests and runners remain available.
    let delay_ms = if depth == 0 {
        0
    } else {
        (1000_i64 << (depth - 1).min(5)).min(30_000)
    };
    db.execute(
        "INSERT INTO prepared_units(batch_id,unit_no,items) VALUES(?,?,?)",
        params![batch, next, serde_json::to_string(&eligible)?],
    )?;
    db.execute(
        "INSERT INTO pytest_retries(batch_id,unit_no,previous_leader,depth,available_ms)
        VALUES(?1,?2,?3,?4,CAST(unixepoch('subsec')*1000 AS INTEGER)+?5)",
        params![batch, next, leader, depth + 1, delay_ms],
    )?;
    if optional && eligible.len() > 1 {
        db.execute(
            "INSERT INTO optional_sessions VALUES(?,?)",
            params![batch, next],
        )?;
    }
    let mut remove = db.prepare_cached("DELETE FROM reservations WHERE attempt_id=?")?;
    for item in eligible {
        remove.execute([&missing[&item.nodeid]])?;
    }
    Ok(())
}
