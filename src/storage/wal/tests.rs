use super::*;
use crate::storage::Store;

#[test]
fn bundled_sqlite_and_idle_writer_release_a_large_log() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::open(dir.path())?;
    let version: String = store
        .read()?
        .query_row("SELECT sqlite_version()", [], |r| r.get(0))?;
    assert_eq!(version, rusqlite::version());
    assert!(rusqlite::version_number() >= 3_051_003);
    store.write(|db| {
        assert_eq!(
            db.query_row("PRAGMA synchronous", [], |r| r.get::<_, u32>(0))?,
            2
        );
        db.execute_batch(
            "INSERT INTO collection_queue VALUES(1,1);
            CREATE TABLE big(data BLOB);",
        )?;
        Ok(())
    })?;
    store.write(|db| {
        // A later commit can recycle a checkpointed file at journal_size_limit.
        // End the work phase with the large transaction itself.
        let tx = db.transaction()?;
        tx.execute("INSERT INTO big VALUES(zeroblob(9437184))", [])?;
        tx.execute("DELETE FROM collection_queue WHERE sequence=1", [])?;
        tx.commit()?;
        Ok(())
    })?;
    let start = Instant::now();
    let stats = loop {
        let stats = store.database_stats().wal;
        if stats.attempts > 0 {
            break stats;
        }
        assert!(start.elapsed().as_secs() < 5, "{stats:?}");
        std::thread::yield_now();
    };
    println!("SQLite {version} {stats:?}");
    assert_eq!(stats.attempts, 1);
    assert!(stats.before_bytes.unwrap() > THRESHOLD);
    assert_eq!(stats.after_bytes, Some(0));
    assert_eq!(stats.error, None);
    assert!(!stats.busy);
    assert_eq!(
        store
            .read()?
            .query_row("SELECT length(data) FROM big", [], |r| r.get::<_, u64>(0))?,
        9437184
    );
    Ok(())
}

use rusqlite::hooks::{AuthAction, AuthContext, Authorization};
use std::time::Duration;

struct Fixture {
    db: Connection,
    _dir: tempfile::TempDir,
    idle: Idle,
    metrics: Arc<Metrics>,
}

impl Fixture {
    fn new() -> Result<Self> {
        let dir = tempfile::tempdir()?;
        let store = Store::open(dir.path())?;
        let mut db = Connection::open(&store.db)?;
        let path = store.db.clone();
        store.write(|_| Ok(()))?;
        drop(store);
        crate::storage::health::configure(&mut db)?;
        // Keep the large file between transactions even if passive backfill succeeds.
        db.execute_batch(
            "PRAGMA journal_size_limit=-1;
            CREATE TABLE big(data BLOB); INSERT INTO big VALUES(zeroblob(9437184));",
        )?;
        let metrics = Arc::new(Metrics::default());
        let idle = Idle::watch(&mut db, &path, &metrics)?;
        assert!(idle.path.metadata()?.len() > THRESHOLD);
        Ok(Self {
            db,
            _dir: dir,
            idle,
            metrics,
        })
    }
    fn observe(&mut self) -> WalStats {
        self.idle.poll(&self.db, &self.metrics);
        self.metrics.wal.lock().unwrap().clone()
    }

    fn assert_retries(&self) -> Result<()> {
        // A real conflicting writer must enter the usual retry handler again.
        let blocker = Connection::open(self.db.path().unwrap())?;
        blocker.execute_batch("BEGIN IMMEDIATE")?;
        let stats = self.metrics.clone();
        let initial = stats.snapshot(self.idle.path.as_path()).retries;
        crate::storage::health::activate(&stats);
        let release = std::thread::spawn(move || {
            let start = Instant::now();
            while stats.snapshot(Path::new("")).retries == initial
                && start.elapsed() < Duration::from_secs(2)
            {
                std::thread::yield_now();
            }
            blocker.execute_batch("ROLLBACK")
        });
        self.db.execute_batch("BEGIN IMMEDIATE; ROLLBACK")?;
        release.join().unwrap()?;
        assert!(self.metrics.snapshot(Path::new("")).retries > initial);
        Ok(())
    }
}

#[test]
fn first_idle_and_queued_work_obey_the_strict_limit() -> Result<()> {
    let mut f = Fixture::new()?;
    // SQLite itself recycles the WAL at exactly journal_size_limit.
    f.db.execute_batch("PRAGMA journal_size_limit=8388608; UPDATE big SET data=1")?;
    assert_eq!(f.idle.path.metadata()?.len(), THRESHOLD);
    assert_eq!(f.observe().attempts, 0);
    let mut f = Fixture::new()?;
    f.metrics.enqueue();
    assert_eq!(f.observe().attempts, 0);
    f.metrics.start();
    assert_eq!(f.observe().after_bytes, Some(0));
    assert_eq!(f.observe().attempts, 1);
    f.assert_retries()
}

#[test]
fn all_work_kinds_protect_the_log_until_the_last_one_finishes() -> Result<()> {
    // Independent rows stand in for external jobs, without their unrelated parents.
    let mut f = Fixture::new()?;
    f.db.execute_batch("PRAGMA foreign_keys=OFF")?;
    for (table, cols, values) in [
        (
            "batches",
            "batch_id,source,requested,snapshot,selection,priority,received",
            "'b','s','','','','0',''",
        ),
        (
            "runner_bookings",
            "attempt,host,slot,occupancy,job,active",
            "'a','h','s','o','j',1",
        ),
        ("collection_queue", "sequence", "1"),
        ("collection_slots", "id,host,slot", "'c','h','s'"),
        ("pending_deliveries", "attempt_id,delivery", "'a','d'"),
        (
            "calibrations",
            "id,host,snapshot,inputs,permanent_slots",
            "'c','h','s','',1",
        ),
        (
            "runner_source_offers",
            "token,host,snapshot,releasing",
            "'t','h','s',0",
        ),
        ("optional_deliveries", "attempt_id,name", "'a','n'"),
        ("clean_jobs", "id,scope,cut", "'j','{}',0"),
    ] {
        f.db.execute(
            &format!("INSERT INTO {table} ({cols}) VALUES ({values})"),
            [],
        )?;
        assert_eq!(f.observe().attempts, 0, "{table}");
        assert!(!controller_idle(&f.db)?, "{table}");
        f.db.execute(&format!("DELETE FROM {table} WHERE rowid>=0"), [])?;
    }
    assert_eq!(f.observe().after_bytes, Some(0));
    Ok(())
}

#[test]
fn reader_defers_once_and_a_real_new_idle_period_reclaims_without_a_followup_write() -> Result<()> {
    let mut f = Fixture::new()?;
    f.db.execute("INSERT INTO collection_queue VALUES(1,1)", [])?;
    assert_eq!(f.observe().attempts, 0);
    let reader = Connection::open(f.db.path().unwrap())?;
    reader.execute_batch("BEGIN; SELECT * FROM collection_queue;")?;
    f.db.execute_batch(
        "UPDATE big SET data=zeroblob(10485760); DELETE FROM collection_queue WHERE sequence=1",
    )?;
    let blocked = f.observe();
    println!("Reader active {blocked:?}");
    assert!(blocked.busy && blocked.error.is_none());
    assert!(blocked.backlog_frames.unwrap() > 0);
    assert_eq!(blocked.attempts, 1);
    reader.execute_batch("ROLLBACK")?;
    f.assert_retries()?;
    for _ in 0..3 {
        assert_eq!(f.observe(), blocked);
    }
    f.db.execute("INSERT INTO collection_queue VALUES(2,1)", [])?;
    assert_eq!(f.observe().attempts, 1);
    f.db.execute("DELETE FROM collection_queue WHERE sequence=2", [])?;
    let free = f.observe();
    println!("Next idle {free:?}");
    assert_eq!(
        (free.attempts, free.busy, free.after_bytes),
        (2, false, Some(0))
    );
    assert_eq!(f.idle.path.metadata()?.len(), 0);
    Ok(())
}

#[test]
fn checkpoint_error_preserves_the_reason_and_normal_busy_handling() -> Result<()> {
    let mut f = Fixture::new()?;
    f.db.authorizer(Some(|ctx: AuthContext<'_>| {
        if matches!(
            ctx.action,
            AuthAction::Pragma {
                pragma_name: "wal_checkpoint",
                ..
            }
        ) {
            Authorization::Deny
        } else {
            Authorization::Allow
        }
    }))?;
    let status = f.observe();
    assert_eq!(status.attempts, 1);
    assert!(
        status
            .error
            .as_deref()
            .is_some_and(|s| s.contains("authorized"))
    );
    assert_eq!(status.before_bytes, status.after_bytes);
    f.assert_retries()
}

#[test]
fn request_arriving_during_truncate_runs_immediately_after_it() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::open(dir.path())?;
    let (begin, started) = std::sync::mpsc::sync_channel(1);
    store.write(move |db| {
        db.authorizer(Some(move |ctx: AuthContext<'_>| {
            if matches!(
                ctx.action,
                AuthAction::Pragma {
                    pragma_name: "wal_checkpoint",
                    ..
                }
            ) {
                begin.send(Instant::now()).unwrap();
            }
            Authorization::Allow
        }))?;
        db.execute_batch("INSERT INTO collection_queue VALUES(1,1); CREATE TABLE big(data BLOB)")?;
        Ok(())
    })?;
    store.write(|db| {
        db.execute_batch("BEGIN IMMEDIATE; INSERT INTO big VALUES(zeroblob(9437184)); DELETE FROM collection_queue WHERE sequence=1; COMMIT")?;
        Ok(())
    })?;
    let start = started.recv_timeout(Duration::from_secs(5)).unwrap();
    let arrived = Instant::now();
    let granted = store.write(|_| Ok(Instant::now()))?;
    println!(
        "During TRUNCATE queue delay {:?}, total {:?}, {:?}",
        granted - arrived,
        granted - start,
        store.database_stats().wal
    );
    assert_eq!(store.database_stats().wal.attempts, 1);
    Ok(())
}

#[test]
fn repeated_idle_checks_reuse_sql_but_observe_each_new_occupancy() -> Result<()> {
    use std::sync::atomic::AtomicUsize;
    let dir = tempfile::tempdir()?;
    let store = Store::open(dir.path())?;
    let prepared = store.write(|db| {
        let count = Arc::new(AtomicUsize::new(0));
        let observed = count.clone();
        // The SQLite authorizer runs when compiling SQL, before reading any rows.
        db.authorizer(Some(move |ctx: AuthContext<'_>| {
            if matches!(
                ctx.action,
                AuthAction::Read {
                    table_name: "batches",
                    column_name: "open"
                }
            ) {
                observed.fetch_add(1, Relaxed);
            }
            Authorization::Allow
        }))?;
        assert!(controller_idle(db)?);
        let first = count.load(Relaxed);
        assert!(first > 0);
        for id in 1..=3 {
            db.execute("INSERT INTO collection_queue VALUES(?,1)", [id])?;
            // Model a mix of grant, boundary and result statements on this writer.
            for index in 0..32 {
                db.prepare_cached(&format!("SELECT {index}"))?
                    .query_row([], |_| Ok(()))?;
            }
            assert!(!controller_idle(db)?);
            db.execute("DELETE FROM collection_queue WHERE sequence=?", [id])?;
            assert!(controller_idle(db)?);
        }
        Ok((first, count.load(Relaxed)))
    })?;
    assert_eq!(prepared.0, prepared.1);
    Ok(())
}

#[test]
fn explicit_compaction_ignores_only_its_own_active_order() -> Result<()> {
    let mut f = Fixture::new()?;
    f.db.execute_batch(
        "PRAGMA foreign_keys=OFF;
         INSERT INTO clean_jobs(id,scope,cut) VALUES('mine','{\"kind\":\"database\"}',1);
         INSERT INTO clean_sites(job,location,items,discovered,matched,state)
             VALUES('mine','controller','{}',1,1,'pending');
         INSERT INTO collection_slots(id,host,slot) VALUES('c','host','slot');",
    )?;
    let compact = |db: &mut Connection| crate::storage::maintenance::compact_controller(db, "mine");
    assert!(matches!(compact(&mut f.db), Err(crate::Error::Conflict(_))));
    f.db.execute_batch(
        "DELETE FROM collection_slots WHERE id='c';
         INSERT INTO clean_jobs(id,scope,cut) VALUES('other','{\"kind\":\"database\"}',2);
         INSERT INTO clean_sites(job,location,items,discovered,matched,state) VALUES
           ('other','controller','{}',1,1,'failed'),('other','runner:h','{}',1,1,'pending');",
    )?;
    assert!(matches!(compact(&mut f.db), Err(crate::Error::Conflict(_))));
    f.db.execute(
        "UPDATE clean_sites SET state='done' WHERE location='runner:h'",
        [],
    )?;
    assert!(!controller_idle(&f.db)?);
    compact(&mut f.db)?;
    f.db.execute("UPDATE clean_jobs SET done=1 WHERE id='mine'", [])?;
    assert!(controller_idle(&f.db)?);
    // A failed reset is still fenced. It cannot be bypassed as a retired order.
    f.db.execute(
        "UPDATE clean_jobs SET scope=json_object('kind','reset') WHERE id='other'",
        [],
    )?;
    assert!(!controller_idle(&f.db)?);
    Ok(())
}

#[test]
fn idle_checkpoint_preserves_free_pages_and_reacts_to_a_final_site_failure() -> Result<()> {
    let mut f = Fixture::new()?;
    f.db.execute_batch(
        "INSERT INTO clean_jobs(id,scope,cut) VALUES('old','{\"kind\":\"database\"}',1);
         INSERT INTO clean_sites(job,location,items,discovered,matched,state)
             VALUES('old','controller','{}',1,1,'pending');
         DROP TABLE big;",
    )?;
    assert_eq!(f.observe().attempts, 0);
    let free =
        |db: &Connection| db.query_row("PRAGMA freelist_count", [], |r| r.get::<_, usize>(0));
    let before = free(&f.db)?;
    assert!(before > 500);
    f.db.execute("UPDATE clean_sites SET state='failed' WHERE job='old'", [])?;
    let stats = f.observe();
    assert_eq!((stats.attempts, stats.after_bytes), (1, Some(0)));
    assert_eq!(free(&f.db)?, before);
    assert_eq!(f.observe(), stats);
    Ok(())
}

#[test]
fn passive_observer_distinguishes_progress_from_repeated_pinned_frames() {
    let mut cursor = Progress::default();
    let mut w = WalStats::default();
    cursor.record(&mut w, Some((515, 415)), 10_000);
    assert_eq!(w.backlog_frames, Some(100));
    assert!(!w.stalled);
    cursor.record(&mut w, Some((700, 415)), 11_500);
    assert_eq!(w.progress_unix_ms, Some(10_000));
    assert!(w.stalled);
    cursor.record(&mut w, Some((720, 600)), 11_700);
    assert!(!w.stalled);
    assert_eq!(w.progress_unix_ms, Some(11_700));
    cursor.record(&mut w, None, 13_000);
    assert_eq!(w.backlog_frames, None);
    cursor.record(&mut w, Some((800, 800)), 14_000);
    assert_eq!(w.backlog_frames, Some(0));
    assert_eq!(w.progress_unix_ms, Some(14_000));
}
