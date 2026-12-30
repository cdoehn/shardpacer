//! Compact timing storage shared by the batch and individual projections.
use crate::{Error, Result, domain::Runtime};
use rusqlite::{Connection, types::ValueRef};

/// Called in the schema transaction, including for databases predating
/// integer timing storage. Both paths use the same compatible insert trigger.
pub(crate) fn install(db: &Connection) -> Result<()> {
    let legacy = !db.table_exists(None, "timing_values")?;
    if legacy {
        db.execute_batch(include_str!("timing_values.sql"))?;
    }
    if !db.query_row::<bool, _, _>(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('timing_values') WHERE name='evidence')",
        [],
        |r| r.get(0),
    )? {
        db.execute_batch(include_str!("timing_evidence.sql"))?;
    }
    if legacy {
        db.execute_batch(
            "INSERT INTO timings SELECT * FROM legacy_timings;
            DROP TABLE legacy_timings;",
        )?;
    }
    Ok(())
}

pub(crate) fn runtime(value: ValueRef<'_>) -> Result<Runtime> {
    match value {
        ValueRef::Integer(ns) if ns >= 0 => Ok(Runtime::Measured { nanos: ns as u64 }),
        ValueRef::Text(raw) => Ok(serde_json::from_slice(raw)?),
        _ => Err(Error::Invalid("invalid stored timing".into())),
    }
}
