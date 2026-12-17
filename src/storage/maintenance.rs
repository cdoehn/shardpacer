//! Page reuse is automatic. Only an explicit idle-time order may run VACUUM.
use crate::{Error, Result};
use rusqlite::Connection;

/// The controller uses the same work guard for reset, idle WAL maintenance and
/// compaction. Only the last of these has a running order of its own to exclude.
pub(crate) fn controller_idle(db: &Connection) -> Result<bool> {
    idle_except(db, None)
}

fn idle_except(db: &Connection, order: Option<&str>) -> Result<bool> {
    // A failed order keeps done=0 for its report. It may still have other sites
    // to finish. A reset also keeps the service fenced until recovery.
    let mut check = db.prepare_cached(
        "SELECT NOT (
            EXISTS(SELECT 1 FROM batches WHERE open)
            OR EXISTS(SELECT 1 FROM runner_bookings WHERE active)
            OR EXISTS(SELECT 1 FROM pending_deliveries)
            OR EXISTS(SELECT 1 FROM collection_queue)
            OR EXISTS(SELECT 1 FROM collection_slots)
            OR EXISTS(SELECT 1 FROM calibrations WHERE active)
            OR EXISTS(SELECT 1 FROM clean_jobs j WHERE NOT j.done AND j.id IS NOT ?1 AND (
                NOT EXISTS(SELECT 1 FROM clean_sites WHERE job=j.id AND state='failed')
                OR EXISTS(SELECT 1 FROM clean_sites WHERE job=j.id AND state NOT IN ('done','failed'))
                OR json_extract(j.scope,'$.kind')='reset'))
            OR EXISTS(SELECT 1 FROM optional_deliveries d LEFT JOIN artifact_refs a USING(attempt_id,name)
                WHERE a.name IS NULL OR NOT d.remote_done)
            OR EXISTS(SELECT 1 FROM runner_source_offers))",
    )?;
    Ok(check.query_row([order], |row| row.get(0))?)
}

pub(crate) fn sweep_runner(db: &Connection) -> Result<()> {
    db.execute_batch(
        "DELETE FROM test_proofs WHERE test_id NOT IN
           (SELECT json_extract(grant,'$.test_id') FROM jobs);
         DELETE FROM evidence_pool WHERE id NOT IN (
           SELECT json_extract(identity,'$.manifest') FROM test_proofs
           UNION ALL SELECT CAST(expected AS INTEGER) FROM session_env
           UNION ALL SELECT CAST(job AS INTEGER) FROM jobs WHERE job!='{}');",
    )?;
    Ok(())
}

pub(crate) fn compact_controller(db: &mut Connection, order: &str) -> Result<()> {
    let tx = db.transaction()?;
    if !idle_except(&tx, Some(order))? {
        return Err(Error::Conflict(
            "active work prevents database compaction".into(),
        ));
    }
    tx.execute_batch(
        "DELETE FROM evidence_pool WHERE id NOT IN
          (SELECT json_extract(identity,'$.manifest') FROM test_proofs
           WHERE json_type(identity,'$.manifest')='integer');",
    )?;
    tx.commit()?;
    reclaim_pages(db)
}

pub(crate) fn compact_runner(db: &mut Connection) -> Result<()> {
    let tx = db.transaction()?;
    let busy = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM jobs WHERE phase!='released')
            OR EXISTS(SELECT 1 FROM discoveries) OR EXISTS(SELECT 1 FROM cache_reservations)",
        [],
        |row| row.get::<_, bool>(0),
    )?;
    if busy {
        return Err(Error::Conflict(
            "active work prevents database compaction".into(),
        ));
    }
    sweep_runner(&tx)?;
    tx.commit()?;
    reclaim_pages(db)
}

fn reclaim_pages(db: &Connection) -> Result<()> {
    super::health::checkpoint(db)?;
    let free: i64 = db.query_row("PRAGMA freelist_count", [], |row| row.get(0))?;
    if free > 0 {
        let size: u64 = db.query_row(
            "SELECT page_size*page_count FROM pragma_page_size,pragma_page_count",
            [],
            |r| r.get(0),
        )?;
        let root = std::path::Path::new(db.path().unwrap_or(""))
            .parent()
            .ok_or(Error::Closed)?;
        if crate::runner::isolation::free_bytes(root)?
            < size.saturating_mul(2).saturating_add(10_000_000_000)
        {
            return Err(Error::Conflict(
                "insufficient free space for database compaction".into(),
            ));
        }
        db.execute_batch("VACUUM")?;
        super::health::checkpoint(db)?;
    }
    Ok(())
}
