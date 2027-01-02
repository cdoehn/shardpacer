use crate::Result;
use crate::adapter::{Item, Kind};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::BTreeMap;

const EXCLUDED: &str = "pytest_retry_excluded";
const GROUP_BLOCKED: &str = "required_group_cannot_retry_intact";

/// Run on the SQLite writer after the required failure bytes and their result are present.
/// A still-possible delivery for the same logical test takes precedence over declaring it lost.
pub(crate) fn assess_infrastructure(db: &Connection, attempt: &str) -> Result<bool> {
    let mut query = db.prepare_cached(
        "SELECT a.batch_id,member.retry_allowed AND json_extract(s.delivery,'$.phase') IS NOT ?2,
                CASE WHEN o.unit_no IS NULL AND json_array_length(u.items)>1 THEN EXISTS(
                    SELECT 1 FROM json_each(u.items) i WHERE NOT EXISTS(
                        SELECT 1 FROM batch_members x WHERE x.batch_id=a.batch_id
                        AND x.selector=json_extract(i.value,'$.nodeid') AND x.retry_allowed)) END,
                EXISTS(SELECT 1 FROM runner_parts m JOIN attempts g ON g.attempt_id=m.attempt
                       JOIN winners w ON w.batch_id=g.batch_id AND w.test_id=g.test_id
                       WHERE m.batch_id=p.batch_id AND m.unit_no=p.unit_no),
                EXISTS(SELECT 1 FROM batch_failfast f WHERE f.batch_id=a.batch_id AND f.stopped),
                json_extract(a.start,'$.identity.adapter')
         FROM results s JOIN attempts a USING(attempt_id) JOIN batches b ON b.batch_id=a.batch_id AND b.open
         JOIN reservations r ON r.attempt_id=a.attempt_id
         JOIN batch_members member ON member.batch_id=a.batch_id AND member.selector=r.selector
         LEFT JOIN runner_parts p ON p.attempt=a.attempt_id
         LEFT JOIN prepared_units u ON u.batch_id=p.batch_id AND u.unit_no=p.unit_no
         LEFT JOIN optional_sessions o ON o.batch_id=p.batch_id AND o.unit_no=p.unit_no
         WHERE s.attempt_id=?1 AND json_extract(s.delivery,'$.outcome')='infrastructure_error'
           AND NOT EXISTS(SELECT 1 FROM winners w WHERE w.batch_id=a.batch_id AND w.test_id=a.test_id)
           AND NOT EXISTS(SELECT 1 FROM batch_omissions m WHERE m.batch_id=a.batch_id AND m.selector=r.selector)
           AND NOT EXISTS(SELECT 1 FROM attempts other LEFT JOIN runner_parts part ON part.attempt=other.attempt_id
                          JOIN runner_bookings k ON k.attempt=coalesce(part.leader,other.attempt_id) AND k.active
                          LEFT JOIN results done ON done.attempt_id=other.attempt_id
                          WHERE other.batch_id=a.batch_id AND other.test_id=a.test_id AND other.attempt_id<>?1
                            AND done.attempt_id IS NULL)"
    )?;
    let candidate = query
        .query_row(
            params![attempt, crate::adapter::script::INVALID_PHASE],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, bool>(1)?,
                    row.get::<_, Option<bool>>(2)?,
                    row.get::<_, bool>(3)?,
                    row.get::<_, bool>(4)?,
                    row.get::<_, String>(5)?,
                ))
            },
        )
        .optional()?;
    let Some((batch, allowed, group_blocked, completed_member, failure_limit, adapter)) = candidate
    else {
        return Ok(false);
    };
    let Some(kind) = Kind::from_id(&adapter) else {
        return Ok(false);
    };
    if kind == Kind::Script && allowed && !failure_limit {
        return Ok(false);
    }
    let reason = if let Some(reason) = kind.infrastructure_stop() {
        reason
    } else if group_blocked.is_some_and(|blocked| completed_member || blocked) {
        GROUP_BLOCKED
    } else if !allowed {
        EXCLUDED
    } else if failure_limit {
        crate::failfast::REASON
    } else {
        return Ok(false);
    };
    db.execute("UPDATE batches SET open=0 WHERE batch_id=?", [&batch])?;
    db.execute("INSERT INTO batch_terminal VALUES(?,3)", [&batch])?;
    db.execute(
        "INSERT INTO batch_infrastructure_failures VALUES(?,?,?)",
        params![batch, attempt, reason],
    )?;
    crate::failfast::stop_after_terminal(db, &batch, "infrastructure_error")?;
    Ok(true)
}

pub(super) fn restore(db: &Connection) -> Result<()> {
    // Older controllers could leave a non-repeatable, already reconciled failure open.
    let mut failures=db.prepare("SELECT s.attempt_id FROM batches b JOIN reservations r USING(batch_id)
        JOIN results s USING(attempt_id) WHERE b.open AND json_extract(s.delivery,'$.outcome')='infrastructure_error'
        ORDER BY s.rowid")?;
    let attempts = failures
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for attempt in attempts {
        assess_infrastructure(db, &attempt)?;
    }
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
pub(crate) fn released(db: &Connection, leader: &str) -> Result<bool> {
    // When the last copy gives up its slot, an already released original may
    // finally need a sequential retry. Its submitted selector still owns that decision.
    let origin: Option<String> = db
        .prepare_cached(
            "SELECT p.leader FROM end_copy_orders c
        JOIN runner_parts p ON p.attempt=c.origin JOIN runner_bookings k ON k.attempt=p.leader
        WHERE c.attempt=? AND NOT k.active",
        )?
        .query_row([leader], |row| row.get(0))
        .optional()?;
    let leader = origin.as_deref().unwrap_or(leader);
    let mut query = db.prepare_cached("SELECT r.selector,p.attempt,member.retry_allowed FROM runner_parts p
        JOIN batches b ON b.batch_id=p.batch_id
        JOIN reservations r ON r.attempt_id=p.attempt JOIN attempts a ON a.attempt_id=p.attempt
        JOIN batch_members member ON member.batch_id=p.batch_id AND member.selector=r.selector
        JOIN results s ON s.attempt_id=p.attempt
        WHERE p.leader=?1 AND (b.open OR EXISTS(
            SELECT 1 FROM batch_infrastructure_failures f WHERE f.batch_id=b.batch_id AND f.attempt_id=p.attempt))
        AND json_extract(s.delivery,'$.outcome') IN ('aborted','infrastructure_error')
        AND NOT EXISTS(SELECT 1 FROM winners w WHERE w.batch_id=b.batch_id AND w.test_id=a.test_id)
        AND NOT EXISTS(SELECT 1 FROM batch_omissions o WHERE o.batch_id=b.batch_id AND o.selector=r.selector)
        AND NOT EXISTS(SELECT 1 FROM end_copy_orders c JOIN runner_bookings k ON k.attempt=c.attempt AND k.active
            WHERE c.origin=p.attempt AND c.revoked=0 AND NOT EXISTS(SELECT 1 FROM results d WHERE d.attempt_id=c.attempt))")?;
    let missing = query
        .query_map([leader], |row| {
            Ok((
                row.get::<_, String>(0)?,
                (row.get::<_, String>(1)?, row.get::<_, bool>(2)?),
            ))
        })?
        .collect::<rusqlite::Result<BTreeMap<_, _>>>()?;
    let Some((first_missing, _)) = missing.values().next() else {
        return Ok(false);
    };
    let (batch, unit, raw_items, optional, depth): (String,i64,String,bool,u32) =
        db.prepare_cached("SELECT p.batch_id,p.unit_no,u.items,
            o.unit_no IS NOT NULL, coalesce(t.depth,0)
            FROM runner_parts p JOIN prepared_units u USING(batch_id,unit_no)
            LEFT JOIN optional_sessions o USING(batch_id,unit_no) LEFT JOIN pytest_retries t USING(batch_id,unit_no)
            WHERE p.attempt=?")?.query_row([leader], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?)))?;
    // A companion in a required group may have succeeded since the failure was first stored.
    let mut closed = false;
    for (attempt, _) in missing.values() {
        if assess_infrastructure(db, attempt)? {
            closed = true;
            break;
        }
    }
    if crate::failfast::stopped(db, &batch)? {
        db.execute("UPDATE prepared_units SET state='blocked',reason=f.retry_block
            FROM batch_infrastructure_failures f JOIN runner_parts p ON p.attempt=f.attempt_id
            WHERE p.leader=?1 AND prepared_units.batch_id=p.batch_id AND prepared_units.unit_no=p.unit_no",[leader])?;
        return Ok(closed);
    }
    // A confirmed process abort in Gradle is final. Its methods cannot
    // be put through Pytest's replacement queue, even after a restart.
    let aborted_gradle: bool = db
        .prepare_cached(
            "SELECT EXISTS(SELECT 1 FROM attempts a JOIN results r USING(attempt_id)
         WHERE a.attempt_id=?1 AND json_extract(a.start,'$.identity.adapter') IN (?2, ?3)
           AND json_extract(r.delivery,'$.outcome')='aborted')",
        )?
        .query_row(
            params![first_missing, Kind::AndroidJvm.id(), Kind::GradleJvm.id()],
            |row| row.get(0),
        )?;
    if aborted_gradle {
        return crate::batch::cancel_open(db, &batch);
    }
    let items: Vec<Item> = serde_json::from_str(&raw_items)?;
    let required_group = !optional && items.len() > 1;
    let eligible: Vec<_> = items
        .iter()
        .filter(|item| {
            missing
                .get(&item.nodeid)
                .is_some_and(|(_, allowed)| *allowed)
        })
        .collect();
    let why = if required_group && eligible.len() != items.len() {
        Some(GROUP_BLOCKED)
    } else if eligible.len() != missing.len() {
        Some(EXCLUDED)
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
        return Ok(false);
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
        remove.execute([&missing[&item.nodeid].0])?;
    }
    Ok(false)
}
