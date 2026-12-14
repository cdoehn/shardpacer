//! Each interval and its recording windows belong to the same Linux boot clock.
use crate::Result;
use crate::clock::Stamp;
use rusqlite::{Connection, params};

pub(super) fn install(db: &Connection) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS profile_windows(
             domain TEXT NOT NULL, run INTEGER NOT NULL, opened INTEGER NOT NULL, closed INTEGER,
             PRIMARY KEY(domain,run), CHECK(closed IS NULL OR closed>=opened));
         CREATE INDEX IF NOT EXISTS profile_window_time ON profile_windows(domain,opened);",
    )?;
    for (name, ddl) in [
        (
            "partial_start",
            "ALTER TABLE profile_events ADD COLUMN partial_start INTEGER NOT NULL DEFAULT 0",
        ),
        (
            "partial_end",
            "ALTER TABLE profile_events ADD COLUMN partial_end INTEGER NOT NULL DEFAULT 0",
        ),
    ] {
        let exists: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('profile_events') WHERE name=?)",
            [name],
            |r| r.get(0),
        )?;
        if !exists {
            db.execute_batch(ddl)?;
        }
    }
    // Runner slices travel once in the immutable adapter report. The view joins
    // them to the authenticated grant without copying them into a second table.
    db.execute_batch("CREATE VIEW IF NOT EXISTS profile_timeline AS
      SELECT run,batch,snapshot,host,worker,block,test,attempt,occupancy,phase,domain,started,ended,
             payload_bytes,buffer_bytes,partial_start,partial_end,correlation FROM profile_events
      UNION ALL
      SELECT json_extract(e.value,'$.run'), a.batch_id,json_extract(a.start,'$.snapshot_id'),
             json_extract(a.start,'$.host_id'),json_extract(a.start,'$.worker_id'),json_extract(a.start,'$.block_id'),
             a.test_id,a.attempt_id,json_extract(a.start,'$.occupancy_id'),json_extract(e.value,'$.phase'),
             json_extract(e.value,'$.start.domain'),json_extract(e.value,'$.start.nanos'),json_extract(e.value,'$.end.nanos'),
             NULL,NULL,json_extract(e.value,'$.partial_start'),json_extract(e.value,'$.partial_end'),NULL
        FROM attempts a JOIN results r USING(attempt_id),json_each(r.delivery,'$.adapter_report.profile_slices') e
       WHERE json_extract(e.value,'$.phase') IN ('materialize','workspace_materialized','python_preparation_started',
            'python_start','collect','import','python_preparation_finished','test_started','setup','call','teardown')
         AND json_extract(e.value,'$.start.domain')=json_extract(e.value,'$.end.domain')
         AND json_type(e.value,'$.start.nanos')='integer' AND json_type(e.value,'$.end.nanos')='integer'
         AND json_extract(e.value,'$.end.nanos')>=json_extract(e.value,'$.start.nanos');")?;
    Ok(())
}

pub(super) fn transition(db: &Connection, run: u64, enabled: bool, stamp: &Stamp) -> Result<()> {
    if enabled {
        db.execute(
            "INSERT INTO profile_windows(domain,run,opened) VALUES(?,?,?)
                ON CONFLICT(domain,run) DO NOTHING",
            params![stamp.domain, run, stamp.nanos],
        )?;
    } else {
        db.execute(
            "UPDATE profile_windows SET closed=? WHERE domain=? AND run=? AND closed IS NULL",
            params![stamp.nanos, stamp.domain, run],
        )?;
    }
    Ok(())
}

// The half-open window assigns a point on a switch boundary exactly once.
// A byte count is a complete phase total. A buffer level is an end-point reading.
pub(super) const INSERT_SLICES: &str = "
    WITH sample(batch,snapshot,host,worker,block,test,attempt,occupancy,phase,domain,a,b,
                bytes,buffer,priority,focus,plan,correlation) AS
        (VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?))
    INSERT INTO profile_events(run,batch,snapshot,host,worker,block,test,attempt,occupancy,phase,
             domain,started,ended,payload_bytes,buffer_bytes,priority,focus_generation,plan_generation,
             correlation,partial_start,partial_end)
    SELECT w.run,s.batch,s.snapshot,s.host,s.worker,s.block,s.test,s.attempt,s.occupancy,s.phase,
           s.domain,max(s.a,w.opened),min(s.b,coalesce(w.closed,s.b)),
           CASE WHEN s.a>=w.opened AND (w.closed IS NULL OR s.b<=w.closed) THEN s.bytes END,
           CASE WHEN w.closed IS NULL OR s.b<w.closed THEN s.buffer END,
           s.priority,s.focus,s.plan,s.correlation,w.opened>s.a,coalesce(w.closed<s.b,0)
      FROM sample s JOIN profile_windows w ON w.domain=s.domain AND w.opened<=s.b
     WHERE (w.closed IS NULL OR s.a<w.closed)
       AND (w.opened<s.b OR s.a=s.b)";

#[cfg(test)]
mod tests {
    use crate::profile::{Detail, Target};
    use crate::store::Store;
    use rusqlite::Connection;

    #[test]
    fn server_splits_active_phase_across_two_runs_and_restart() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let set = |value| {
            store
                .profiling_setting(Some("profiling_enabled"), Some(value))
                .unwrap();
        };
        let observed = store.span();
        let target = Target {
            batch: "batch",
            ..Default::default()
        };
        observed.mark(&store, target, "before", Detail::default());
        set("1");
        set("1");
        let inside = store.span();
        inside.mark(&store, target, "point", Detail::default());
        set("0");
        set("0");
        let gap = store.span();
        gap.mark(&store, target, "gap", Detail::default());
        set("1");
        observed.record(
            &store,
            target,
            "transfer",
            Detail {
                bytes: Some(999),
                ..Default::default()
            },
        );
        store.write(|_| Ok(())).unwrap();
        let db = store.read().unwrap();
        let windows = |db: &Connection| {
            db.prepare("SELECT run,opened,closed FROM profile_windows ORDER BY run")
                .unwrap()
                .query_map([], |r| {
                    Ok((
                        r.get::<_, u64>(0)?,
                        r.get::<_, u64>(1)?,
                        r.get::<_, Option<u64>>(2)?,
                    ))
                })
                .unwrap()
                .collect::<rusqlite::Result<Vec<_>>>()
                .unwrap()
        };
        let times = windows(&db);
        assert_eq!(times.len(), 2);
        let mut q = db
            .prepare(
                "SELECT run,started,ended,partial_start,partial_end,payload_bytes
                               FROM profile_events WHERE phase='transfer' ORDER BY run",
            )
            .unwrap();
        let parts = q
            .query_map([], |r| {
                Ok((
                    r.get::<_, u64>(0)?,
                    r.get::<_, u64>(1)?,
                    r.get::<_, u64>(2)?,
                    r.get::<_, bool>(3)?,
                    r.get::<_, bool>(4)?,
                    r.get::<_, Option<u64>>(5)?,
                ))
            })
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!(
            parts[0],
            (1, times[0].1, times[0].2.unwrap(), true, true, None)
        );
        assert_eq!(parts[1], (2, times[1].1, parts[1].2, true, false, None));
        assert!(parts[1].2 >= parts[1].1 && parts[0].2 < parts[1].1);
        let count = |p| {
            db.query_row(
                "SELECT count(*) FROM profile_events WHERE phase=?",
                [p],
                |r| r.get::<_, u32>(0),
            )
            .unwrap()
        };
        assert_eq!((count("before"), count("gap"), count("point")), (0, 0, 1));
        drop(q);
        drop(db);
        drop(store);
        let reopened = Store::open(root.path()).unwrap();
        assert_eq!(reopened.profile.policy().epoch, 3);
        assert_eq!(windows(&reopened.read().unwrap()), times);
    }
}
