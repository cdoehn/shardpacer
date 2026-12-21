use super::{Connection, Path, Result, params, text_rows};
use crate::domain::{digest, is_digest};

// Only tables owned by this controller are reset. The schema and the latest receipt survive.
const MANAGED:&str="artifact_refs attempts batch_identities batch_contexts batch_failfast batch_infrastructure_failures batch_members
batch_omissions batch_pytest_exits batch_terminal batch_work batches block_plan block_policy block_revision
block_session_policy boundary_decisions calibration_candidates calibrations clean_mark_version clean_snapshot_use
cleaned_attempts collection_queue collection_slots deferred_attempts deferred_boundaries end_copy_agents end_copy_closed
end_copy_members end_copy_omissions end_copy_orders execution_starts fixture_waits grouped_members learning_active
learning_claims learning_classes learning_clocks learning_context learning_hosts learning_issued learning_marks learning_latest learning_policy
learning_replacements learning_stop_routes learning_stops monitor_clock monitor_focus optimizer_policy optional_deliveries
optional_sessions pending_deliveries permitted_tests prepared_batches prepared_units profile_events profile_owner profile_windows
profiling pytest_counts pytest_retries queue_focus reported_failures reservations results runner_bookings runner_calibration_limits
ssh_rejections runner_hosts runner_parts runner_source_offers runner_waits runtime_aliases runtime_keys test_proofs evidence_pool timing_values transfer_policy winners";

pub(super) fn controller(db: &Connection, root: &Path, id: &str) -> Result<()> {
    db.execute_batch("PRAGMA defer_foreign_keys=ON;
        INSERT OR IGNORE INTO clean_retired_batches SELECT batch_id FROM batches UNION SELECT batch_id FROM attempts;")?;
    for host in text_rows(db, "SELECT host FROM runner_hosts", [])? {
        super::central::remove_file(&root.join("host-keys").join(digest(host.as_bytes())))?;
    }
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
