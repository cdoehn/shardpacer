use super::*;
use crate::{domain::is_digest, snapshot::Snapshot};
use std::fs;

pub(super) fn select(db: &Connection, root: &Path, s: &Scope) -> Result<Items> {
    let mut items = Items::default();
    let before = s.before_ms.map(|n| n.to_string());
    let filter = [
        s.batch.as_ref().map(BatchId::as_str),
        s.test_id.as_ref().map(TestId::as_str),
        s.source.as_deref(),
        s.runner.as_ref().map(HostId::as_str),
        before.as_deref(),
    ];
    if matches!(s.kind, Kind::Tests | Kind::Timings | Kind::Reset) {
        let eligible = if s.kind == Kind::Timings {
            "EXISTS(SELECT 1 FROM timings t WHERE t.attempt_id=a.attempt_id)"
        } else {
            "NOT EXISTS(SELECT 1 FROM cleaned_attempts z WHERE z.attempt=a.attempt_id)"
        };
        items.attempts=text_rows(db,&format!("SELECT a.attempt_id FROM attempts a LEFT JOIN batches b USING(batch_id)
            LEFT JOIN results r USING(attempt_id) WHERE (?1 IS NULL OR a.batch_id=?1) AND (?2 IS NULL OR a.test_id=?2)
            AND (?3 IS NULL OR coalesce(b.source,json_extract(a.start,'$.identity.source'))=?3)
            AND (?4 IS NULL OR json_extract(a.start,'$.host_id')=?4) AND (?5 IS NULL OR r.observed_at_ms<CAST(?5 AS INTEGER))
            AND {eligible} ORDER BY a.attempt_id"),filter)?;
    }
    if matches!(s.kind, Kind::Timings | Kind::Reset) {
        items.marks=text_rows(db,"SELECT DISTINCT m.token FROM clean_mark_version m LEFT JOIN runtime_aliases l ON l.runtime_key=m.test JOIN test_proofs p ON p.test_id=coalesce(l.test_id,m.test)
            WHERE (?1 IS NULL OR EXISTS(SELECT 1 FROM attempts a WHERE a.test_id=p.test_id AND a.batch_id=?1))
              AND (?2 IS NULL OR p.test_id=?2) AND (?3 IS NULL OR json_extract(p.identity,'$.source')=?3)
              AND (?4 IS NULL OR m.host=?4) AND (?5 IS NULL OR (m.created>0 AND m.created<CAST(?5 AS INTEGER))) ORDER BY m.token",filter)?;
    }
    if s.runner.is_none() && matches!(s.kind, Kind::Cache | Kind::Reset) {
        let snapshots = root.join("snapshots");
        for entry in directories(&snapshots)? {
            let Some(name) = entry
                .file_name()
                .to_str()
                .filter(|n| is_digest(n))
                .map(str::to_owned)
            else {
                continue;
            };
            let meta = entry.metadata()?;
            if !entry.file_type()?.is_dir() || !matches_time(&meta, s) {
                continue;
            }
            let snap = Snapshot::load(&snapshots, &name.clone().try_into()?)?;
            if s.source
                .as_ref()
                .is_none_or(|src| src == &snap.manifest.source)
            {
                items.snapshots.push(FileItem {
                    id: name,
                    token: stamp(&meta),
                });
            }
        }
        items.snapshots.sort_by(|a, b| a.id.cmp(&b.id));
    }
    if s.kind == Kind::Tests {
        for attempt in &items.attempts {
            if tests_protected(db, attempt)? {
                items.blocked.push(attempt.clone());
            }
        }
    }
    Ok(items)
}
pub(super) fn tests_protected(db: &Connection, id: &str) -> Result<bool> {
    Ok(db.query_row("SELECT EXISTS(SELECT 1 FROM attempts a JOIN batches b USING(batch_id) WHERE a.attempt_id=?1 AND b.open)
        OR NOT EXISTS(SELECT 1 FROM results WHERE attempt_id=?1)
        OR EXISTS(SELECT 1 FROM runner_bookings k LEFT JOIN runner_parts p ON p.leader=k.attempt WHERE k.active AND (k.attempt=?1 OR p.attempt=?1))
        OR EXISTS(SELECT 1 FROM pending_deliveries WHERE attempt_id=?1)
        OR EXISTS(SELECT 1 FROM optional_deliveries d LEFT JOIN artifact_refs a USING(attempt_id,name) WHERE d.attempt_id=?1 AND (a.name IS NULL OR NOT d.remote_done))",
        [id],|r|r.get(0))?)
}
fn snapshot_protected(db: &Connection, id: &str) -> Result<bool> {
    Ok(db.query_row("SELECT EXISTS(SELECT 1 FROM batches WHERE open AND snapshot=?1) OR EXISTS(SELECT 1 FROM runner_source_offers WHERE snapshot=?1)
        OR EXISTS(SELECT 1 FROM collection_queue) OR EXISTS(SELECT 1 FROM collection_slots)
        OR EXISTS(SELECT 1 FROM calibrations WHERE active) OR EXISTS(SELECT 1 FROM runner_bookings k JOIN attempts a ON a.attempt_id=k.attempt WHERE k.active AND json_extract(a.start,'$.snapshot_id')=?1)",
        [id],|r|r.get(0))?)
}

fn remove_test(db: &Connection, id: &str) -> Result<()> {
    // Preserve the receipt and scheduling identity. Keep the independent learning runtime in timings.
    db.execute("INSERT OR IGNORE INTO cleaned_attempts VALUES(?)", [id])?;
    db.execute("DELETE FROM artifact_refs WHERE attempt_id=?", [id])?;
    db.execute("DELETE FROM optional_deliveries WHERE attempt_id=?", [id])?;
    db.execute("DELETE FROM profile_events WHERE attempt=?", [id])?;
    db.execute(
        "UPDATE results SET delivery=json_object('outcome',json_extract(delivery,'$.outcome'),'reason',json_extract(delivery,'$.reason'),'phase',json_extract(delivery,'$.phase'),
            'measured_end_ns',coalesce(json_extract(delivery,'$.adapter_report.measured_end_unix_ns'),
                json_extract(delivery,'$.phases[#-1].end.nanos'),0))
        WHERE attempt_id=?",
        [id],
    )?;
    Ok(())
}
fn rebuild_means(db: &Connection, ids: &str) -> Result<()> {
    db.execute_batch("CREATE TEMP TABLE IF NOT EXISTS clean_series(test,host,profile,environment,PRIMARY KEY(test,host,profile,environment)) WITHOUT ROWID;
        DELETE FROM clean_series;")?;
    db.execute("INSERT OR IGNORE INTO clean_series SELECT c.test,c.host,c.profile,c.environment FROM learning_context c JOIN json_each(?) j ON j.value=c.attempt",[ids])?;
    db.execute(
        "DELETE FROM learning_latest WHERE (test,host,profile,environment) IN clean_series",
        [],
    )?;
    db.execute("WITH kept AS (
            SELECT c.test,c.host,c.profile,c.environment,c.rowid AS grant_seq,
                   json_extract(t.runtime,'$.nanos') AS ns,
                   coalesce(json_extract(r.delivery,'$.adapter_report.measured_end_unix_ns'),
                            json_extract(r.delivery,'$.measured_end_ns'),
                            json_extract(r.delivery,'$.phases[#-1].end.nanos'),0) AS measured_ns
            FROM timings t JOIN results r USING(attempt_id) JOIN learning_context c ON c.attempt=t.attempt_id
            JOIN clean_series s USING(test,host,profile,environment)
            WHERE c.runtime_version=1 AND json_extract(t.runtime,'$.quality')='measured'
              AND json_extract(r.delivery,'$.outcome')='passed'
        ), ranked AS (
            SELECT *, count(*) OVER series AS samples,
                   row_number() OVER (series ORDER BY measured_ns DESC,grant_seq DESC) AS position
            FROM kept WINDOW series AS (PARTITION BY test,host,profile,environment)
        ) INSERT INTO learning_latest SELECT test,host,profile,environment,ns,samples,measured_ns,grant_seq
            FROM ranked WHERE position=1",[])?;
    Ok(())
}
pub(super) fn apply(
    db: &Connection,
    root: &Path,
    kind: Kind,
    items: &Items,
    preview: bool,
) -> Result<Counts> {
    let mut counts = Counts::default();
    if kind == Kind::Timings {
        let ids = serde_json::to_string(&items.attempts)?;
        if preview {
            counts.removed = items.attempts.len() + items.marks.len();
        } else {
            counts.removed = db.execute(
                "DELETE FROM timing_values WHERE attempt_id IN (SELECT value FROM json_each(?))",
                [&ids],
            )?;
            rebuild_means(db, &ids)?;
            for table in ["learning_stop_routes", "learning_issued", "learning_stops"] {
                db.execute(
                    &format!(
                        "DELETE FROM {table} WHERE attempt IN (SELECT value FROM json_each(?))"
                    ),
                    [&ids],
                )?;
            }
            counts.removed += db.execute("DELETE FROM learning_marks WHERE (test,host,profile,environment) IN
                (SELECT test,host,profile,environment FROM clean_mark_version WHERE token IN (SELECT value FROM json_each(?)))",
                [serde_json::to_string(&items.marks)?])?;
        }
    }
    let mut hashes = std::collections::BTreeSet::new();
    if matches!(kind, Kind::Tests | Kind::Reset) {
        let blocked: std::collections::BTreeSet<_> = items.blocked.iter().collect();
        for attempt in &items.attempts {
            if kind != Kind::Reset && (blocked.contains(attempt) || tests_protected(db, attempt)?) {
                counts.protected += 1;
                continue;
            }
            if !preview {
                for hash in text_rows(
                    db,
                    "SELECT sha256 FROM artifact_refs WHERE attempt_id=?",
                    [Some(attempt.as_str())],
                )? {
                    hashes.insert(hash);
                }
                remove_test(db, attempt)?;
            }
            counts.removed += 1;
        }
    }
    for hash in hashes {
        db.execute("INSERT OR IGNORE INTO clean_orphans VALUES(?)", [hash])?;
    }
    for victim in &items.snapshots {
        let dir = root.join("snapshots").join(&victim.id);
        let trash = root.join("snapshots").join(format!(
            ".clean-{}-{}",
            victim.id,
            crate::domain::digest(victim.token.as_bytes())
        ));
        if !preview && trash.is_dir() {
            erase_snapshot(&trash)?;
        }
        let meta = match fs::symlink_metadata(&dir) {
            Ok(meta) => meta,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                counts.removed += 1;
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        if !meta.is_dir() || stamp(&meta) != victim.token || snapshot_protected(db, &victim.id)? {
            counts.protected += 1;
            continue;
        }
        if !preview {
            let snap = Snapshot::load(&root.join("snapshots"), &victim.id.clone().try_into()?)?;
            let key = crate::domain::digest(&serde_json::to_vec(&(
                &snap.manifest.source,
                &snap.manifest.revision,
            ))?);
            let revision = root.join("snapshots/revisions").join(key);
            if fs::read_to_string(&revision).ok().as_deref() == Some(&victim.id) {
                remove_file(&revision)?;
            }
            if directories(&dir)?.iter().any(|e| {
                !matches!(e.file_name().to_str(), Some("manifest" | "bytes"))
                    || !e.file_type().is_ok_and(|t| t.is_file())
            }) {
                counts.protected += 1;
                continue;
            }
            fs::rename(&dir, &trash)?;
            fs::File::open(dir.parent().unwrap())?.sync_all()?;
            erase_snapshot(&trash)?;
        }
        counts.removed += 1;
    }
    Ok(counts)
}
fn erase_snapshot(trash: &Path) -> Result<()> {
    for name in ["bytes", "manifest"] {
        remove_file(&trash.join(name))?;
    }
    fs::remove_dir(trash)?;
    fs::File::open(trash.parent().unwrap())?.sync_all()?;
    Ok(())
}
pub(super) fn sweep_objects(store: &Store) -> Result<()> {
    let objects = store.objects().clone();
    store.write(move |db|{
        let tx=db.transaction()?;
        for hash in text_rows(&tx,"SELECT hash FROM clean_orphans",[])? {
            let needed:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM artifact_refs WHERE sha256=?1)
                OR EXISTS(SELECT 1 FROM pending_deliveries p,json_each(p.delivery,'$.artifacts') j WHERE json_extract(j.value,'$.sha256')=?1)
                OR EXISTS(SELECT 1 FROM attempts a WHERE NOT EXISTS(SELECT 1 FROM results r WHERE r.attempt_id=a.attempt_id) AND NOT EXISTS(SELECT 1 FROM batch_terminal t WHERE t.batch_id=a.batch_id))",[&hash],|r|r.get(0))?;
            if !needed {remove_file(&objects.path(&hash)?)?;tx.execute("DELETE FROM clean_orphans WHERE hash=?",[&hash])?;}
        }
        Ok(tx.commit()?)
    })
}
pub(super) fn remove_file(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_remeasurement_survives_an_older_cleanup_and_schema_upgrade() -> Result<()> {
        let home = tempfile::tempdir()?;
        let _store = Store::open(home.path())?;
        let db = Connection::open(home.path().join("shardpacer.sqlite3"))?;
        let request = "INSERT INTO learning_marks VALUES('test','host','class','env',1)
            ON CONFLICT(test,host,profile,environment) DO UPDATE SET requested=1";
        let snapshot = || -> Result<Items> {
            Ok(Items {
                marks: text_rows(&db, "SELECT token FROM clean_mark_version", [])?,
                ..Items::default()
            })
        };
        let remove = |items: &Items| apply(&db, home.path(), Kind::Timings, items, false);
        db.execute(request, [])?;
        let earlier = snapshot()?;
        assert_eq!(earlier.marks.len(), 1);
        // Recreate an older database that still has the conflicting update trigger.
        db.execute_batch(
            "DROP TRIGGER mark_clean_refresh;
            CREATE TRIGGER mark_clean_update AFTER UPDATE ON learning_marks BEGIN
                INSERT OR REPLACE INTO clean_mark_version
                    VALUES(new.test,new.host,new.profile,new.environment,'stale',0);
            END;",
        )?;
        db.execute_batch(SCHEMA)?;
        assert_eq!(snapshot()?, earlier);
        db.execute(request, [])?;
        let renewed = snapshot()?;
        assert_eq!(renewed.marks.len(), 1);
        assert_ne!(renewed.marks, earlier.marks);
        assert_eq!(remove(&earlier)?.removed, 0);
        assert_eq!(snapshot()?, renewed);
        db.execute("UPDATE learning_marks SET requested=0", [])?;
        assert_eq!(remove(&renewed)?.removed, 0);
        assert_eq!(remove(&snapshot()?)?.removed, 1);
        assert!(snapshot()?.marks.is_empty());
        Ok(())
    }
}
