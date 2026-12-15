//! Page reuse is automatic. A filesystem shrink is an explicit idle-time job.
use crate::{Error, Result};
use rusqlite::Connection;
pub(crate) fn sweep(db: &Connection, runner: bool) -> Result<()> {
    if runner {
        db.execute_batch(
            "DELETE FROM test_proofs WHERE test_id NOT IN
           (SELECT json_extract(grant,'$.test_id') FROM jobs);
         DELETE FROM evidence_pool WHERE id NOT IN (
           SELECT json_extract(identity,'$.manifest') FROM test_proofs
           UNION ALL SELECT CAST(expected AS INTEGER) FROM session_env
           UNION ALL SELECT CAST(job AS INTEGER) FROM jobs WHERE job!='{}');",
        )?;
    } else {
        db.execute_batch("DELETE FROM evidence_pool WHERE id NOT IN
          (SELECT json_extract(identity,'$.manifest') FROM test_proofs WHERE json_type(identity,'$.manifest')='integer');")?;
    }
    Ok(())
}
pub(crate) fn compact(db: &mut Connection, runner: bool) -> Result<()> {
    let tx = db.transaction()?;
    let busy = if runner {
        "SELECT EXISTS(SELECT 1 FROM jobs WHERE phase!='released') OR EXISTS(SELECT 1 FROM discoveries) OR EXISTS(SELECT 1 FROM cache_reservations)"
    } else {
        "SELECT EXISTS(SELECT 1 FROM batches WHERE open) OR EXISTS(SELECT 1 FROM runner_bookings WHERE active)
            OR EXISTS(SELECT 1 FROM pending_deliveries) OR EXISTS(SELECT 1 FROM collection_queue) OR EXISTS(SELECT 1 FROM calibrations WHERE active)"
    };
    if tx.query_row(busy, [], |r| r.get::<_, bool>(0))? {
        return Err(Error::Conflict(
            "active work prevents database compaction".into(),
        ));
    }
    sweep(&tx, runner)?;
    tx.commit()?;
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
