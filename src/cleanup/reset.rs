use super::{Connection, Path, Result, params, text_rows};
use crate::domain::{digest, is_digest};

// Only tables owned by this controller are reset. The schema and the latest receipt survive.
// Empty dependent tables first. SQLite checks references even with deferred constraints.
const MANAGED:&str="artifact_refs batch_identities batch_contexts batch_failfast batch_infrastructure_failures batch_members
batch_omissions batch_pytest_exits batch_terminal batch_work batches block_plan block_policy block_revision
block_session_policy boundary_decisions calibration_candidates calibrations clean_mark_version clean_snapshot_use
cleaned_attempts collection_queue collection_slots deferred_attempts deferred_boundaries end_copy_agents end_copy_closed
end_copy_members end_copy_omissions end_copy_orders execution_starts fixture_waits grouped_members learning_active
learning_claims learning_classes learning_clocks learning_context learning_hosts learning_issued learning_marks learning_latest learning_policy
learning_replacements learning_stop_routes learning_stops monitor_clock monitor_focus optimizer_policy optional_deliveries
optional_sessions pending_deliveries permitted_tests prepared_batches prepared_units profile_events profile_owner profile_windows
profiling pytest_counts pytest_retries queue_focus reported_failures reservations runner_bookings runner_calibration_limits
ssh_rejections runner_hosts runner_parts runner_source_offers runner_waits runtime_aliases runtime_keys evidence_pool transfer_policy
timing_values winners results attempts test_proofs";

pub(super) fn controller(db: &Connection, root: &Path, id: &str) -> Result<()> {
    db.execute_batch("PRAGMA defer_foreign_keys=ON;
        INSERT OR IGNORE INTO clean_retired_batches SELECT batch_id FROM batches UNION SELECT batch_id FROM attempts;")?;
    for host in text_rows(db, "SELECT host FROM runner_hosts", [])? {
        super::central::remove_file(&root.join("host-keys").join(digest(host.as_bytes())))?;
    }
    #[cfg(test)]
    crate::storage::crash_test::checkpoint("reset_keys_removed");
    for partial in crate::artifacts::parts::staging::inventory(&root.join("objects"))? {
        partial.remove()?;
    }
    for obj in super::directories(&root.join("objects"))? {
        if let Some(name) = obj.file_name().to_str().filter(|n| is_digest(n))
            && obj.file_type()?.is_file()
        {
            db.execute(
                "INSERT OR IGNORE INTO clean_retired_objects VALUES(?)",
                [name],
            )?;
            db.execute("INSERT OR IGNORE INTO clean_orphans VALUES(?)", [name])?;
        }
    }
    for table in MANAGED.split_whitespace() {
        db.execute(&format!("DELETE FROM {table}"), [])?;
    }
    db.execute("DELETE FROM clean_sites WHERE job<>?", [id])?;
    db.execute("DELETE FROM clean_jobs WHERE id<>?", [id])?;
    db.execute(
        "UPDATE clean_sites SET items=? WHERE job=?",
        params![serde_json::to_string(&super::Items::default())?, id],
    )?;
    db.execute(
        "UPDATE clean_generation SET generation=lower(hex(randomblob(16)))",
        [],
    )?;
    if let Ok(file) = std::fs::OpenOptions::new()
        .write(true)
        .open(root.join("service.log"))
    {
        file.set_len(0)?;
        file.sync_all()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::{Result, store::Store};
    use rusqlite::Connection;

    fn assert_winner_lookup(db: &Connection) -> Result<()> {
        assert!(db.pragma_query_value(None, "foreign_keys", |r| r.get::<_, bool>(0))?);
        let mut query =
            db.prepare("EXPLAIN QUERY PLAN DELETE FROM results WHERE attempt_id='trial'")?;
        let plan = query
            .query_map([], |row| row.get::<_, String>(3))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        assert!(
            plan.iter()
                .any(|p| p.contains("SEARCH winners ") && p.contains("winners_attempt")),
            "{plan:?}"
        );
        assert!(!plan.iter().any(|p| p.contains("SCAN winners")), "{plan:?}");
        assert_eq!(
            db.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| r
                .get::<_, u32>(
                0
            ))?,
            0
        );
        Ok(())
    }

    #[test]
    fn winner_lookup_is_indexed_on_create_and_reopen() -> Result<()> {
        let home = tempfile::tempdir()?;
        for _ in 0..2 {
            let store = Store::open(home.path())?;
            store.write(|db| assert_winner_lookup(db))?;
        }
        Ok(())
    }

    #[test]
    fn opening_populated_storage_adds_one_index_without_changing_results() -> Result<()> {
        let home = tempfile::tempdir()?;
        let initial = Store::open(home.path())?;
        initial.write(|db| {
            db.execute_batch(
                "DROP INDEX winners_attempt;
                INSERT INTO test_proofs VALUES('test','{}');
                INSERT INTO attempts VALUES('trial','batch','test','{}','{}','{}',NULL);
                INSERT INTO results(attempt_id,delivery,binding) VALUES('trial','{}','preserve');
                INSERT INTO winners VALUES('batch','test','trial');",
            )?;
            Ok(())
        })?;
        drop(initial);
        for _ in 0..2 {
            let store = Store::open(home.path())?;
            store.write(|db| {
                assert_winner_lookup(db)?;
                let rows = db.query_row(
                    "SELECT count(*) FROM pragma_index_list('winners') i
                    WHERE (SELECT group_concat(name) FROM pragma_index_info(i.name))='attempt_id'",
                    [],
                    |r| r.get::<_, usize>(0),
                )?;
                assert_eq!(rows, 1);
                let binding: String = db.query_row(
                    "SELECT binding FROM results JOIN winners USING(attempt_id)
                    WHERE attempt_id='trial' AND batch_id='batch' AND test_id='test'",
                    [],
                    |r| r.get(0),
                )?;
                assert_eq!(binding, "preserve");
                Ok(())
            })?;
        }
        Ok(())
    }
}
