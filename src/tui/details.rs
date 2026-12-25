use crate::presentation::{disk, factor, local_date_time, memory, micros, millis, nanos};
use shardpacer::{
    domain::Runtime,
    monitor::{DetailPage, TestDetail},
    runner::transport::RunnerView,
};

pub(super) fn raw<T: serde::Serialize>(value: &T) -> Vec<String> {
    serde_json::to_string_pretty(value)
        .unwrap_or_else(|_| "Raw values unavailable".into())
        .lines()
        .map(str::to_owned)
        .collect()
}

fn when(time: Option<u64>, now: u64) -> String {
    time.and_then(|ts| {
        now.checked_sub(ts)
            .map(|d| format!("{} · {} ago", local_date_time(ts), millis(d)))
    })
    .unwrap_or_else(|| "Unknown".into())
}

pub(super) fn wal_lines(
    db: &shardpacer::storage::health::DatabaseStats,
    now: u64,
    reserve: Option<u64>,
) -> Vec<String> {
    let w = &db.wal;
    let mut lines = vec![
        format!(
            "Database file   {}",
            db.location.as_deref().unwrap_or("Unknown")
        ),
        format!(
            "Free disk       {}",
            db.free_disk_bytes.map_or_else(|| "Unknown".into(), disk)
        ),
        format!(
            "Pending frames  {}",
            w.backlog_frames
                .map_or_else(|| "Unknown".into(), |n| n.to_string())
        ),
        format!("Checkpoint      {}", when(w.measured_unix_ms, now)),
        format!("Last progress   {}", when(w.progress_unix_ms, now)),
    ];
    if w.stalled && w.backlog_frames.is_some_and(|n| n > 0) {
        lines.push("! WAL checkpoint stalled".into());
    }
    if db
        .free_disk_bytes
        .zip(reserve)
        .is_some_and(|(free, min)| free < min)
    {
        lines.push("! WAL disk below reserve".into());
    }
    if w.attempts > 0 {
        lines.push(format!(
            "Idle maintenance  {} attempts · {} · {}",
            w.attempts,
            micros(w.duration_us),
            w.error
                .as_deref()
                .unwrap_or(if w.busy { "busy" } else { "completed" })
        ));
    }
    lines
}

pub(super) fn controller(v: &super::Status, exact: bool) -> Vec<String> {
    if exact {
        return raw(&v.database);
    }
    let mut lines = vec![
        format!("Controller    PID {} · {}", v.server_pid, v.instance),
        database_line(&v.database),
    ];
    lines.extend(wal_lines(
        &v.database,
        v.observed_unix_ms,
        Some(10_000_000_000),
    ));
    lines.push(format!(
        "Transfers   {} active · {} queued · limit {}",
        v.transfers.active, v.transfers.waiting, v.transfers.limit
    ));
    lines
}

pub(super) fn observed(h: &RunnerView, v: &super::Status) -> Vec<String> {
    let mut lines = host_lines(h);
    let at = v.observed_unix_ms;
    lines.push(format!(
        "Last confirmed ACK  {}",
        when(h.last_ack_unix_ms, at)
    ));
    if let Some(error) = &h.observation_error
        && h.resources.is_some()
    {
        lines.push(format!("! Last observation failed · {error}"));
    }
    if let Some(reason) = &h.reason {
        lines.push(format!("Status  {} · {}", h.status, reason));
    }
    if let Some(obs) = &h.resources {
        lines.push(format!(
            "Sample age  {}",
            when(Some(obs.observed_unix_ms), at)
        ));
        lines.extend(wal_lines(
            &obs.resources.database,
            at,
            Some(h.min_free_disk_bytes),
        ));
    }
    for job in &h.active_tests {
        lines.push(format!(
            "Running   {} / {} · {} · ≥ {}",
            job.batch,
            job.worker,
            job.selector,
            millis(job.observed_ms)
        ));
    }
    lines
}

pub(super) fn host_lines(h: &RunnerView) -> Vec<String> {
    let mut lines = vec![
        format!(
            "{} · {}/{} slots · {}",
            h.host.as_str(),
            h.occupied,
            h.slots,
            h.reason.as_deref().unwrap_or(&h.status)
        ),
        format!(
            "Disk reserve {} · Packet limit {} · Prefetch budget {}",
            disk(h.min_free_disk_bytes),
            disk(h.packet_limit_bytes),
            memory(h.prefetch_ram_budget_bytes)
        ),
    ];
    lines.push(format!(
        "{} · {} free · {} busy · limit {}",
        if h.controller {
            "* Controller"
        } else {
            "Runner"
        },
        h.free_slots,
        h.occupied,
        h.slots
    ));
    lines.push(format!(
        "Calibration  {}",
        h.selected_calibration.as_deref().unwrap_or("None selected")
    ));
    if let Some(active) = &h.calibration {
        lines.push(format!(
            "Calibrating  {} · {} candidate slots · {} configured",
            active.calibration_id,
            active
                .candidate_slots
                .map_or_else(|| "pending".into(), |n| n.to_string()),
            active.permanent_slots
        ));
    }
    if let Some(result) = &h.ssh_capacity {
        lines.push(format!(
            "{}{} · checked {}",
            if result.status == shardpacer::runner::transport::CapacityStatus::Warning {
                "! "
            } else {
                ""
            },
            result.message(&h.host),
            local_date_time(result.measured_unix_ms)
        ));
        lines.push(format!(
            "SSH sessions observed {} · target {} · recommended MaxSessions {}",
            result.observed, result.target, result.recommended_max_sessions
        ));
    } else {
        lines.push("SSH capacity  Unknown".into());
    }
    lines.extend(h.ssh_rejections.lines());
    if let Some(observation) = &h.resources {
        let r = &observation.resources;
        lines.push(format!(
            "Metrics at {}",
            local_date_time(observation.observed_unix_ms)
        ));
        lines.push(format!(
            "CPU threads  {}",
            r.cpu_threads
                .map_or_else(|| "Unknown".into(), |n| n.to_string())
        ));
        let c = &r.code_cache;
        let b = &r.bytecode;
        lines.push(format!(
            "Free disk {}{} · Available RAM {} · Workspace {}",
            disk(r.free_disk_bytes),
            if r.free_disk_bytes < h.min_free_disk_bytes {
                " · below reserve"
            } else {
                ""
            },
            r.available_ram_bytes
                .map_or_else(|| "unknown".into(), memory),
            disk(r.workspace_bytes)
        ));
        lines.push(format!("Code cache {} · {} hits / {} misses · {} via SSH · {} saved · {} evictions · {} pinned",disk(c.bytes),c.hits,c.misses,disk(c.transferred_bytes),disk(c.saved_ssh_bytes),c.evictions,c.pinned_snapshots));
        lines.push(format!(
            "Bytecode {} · {} hits / {} misses · {} recompilations",
            disk(b.bytes),
            b.hits,
            b.misses,
            b.recompilations
        ));
        let buffer = r.prefetch.as_ref().map_or_else(
            || "idle".into(),
            |p| {
                format!(
                    "{} · {} · {}",
                    memory(p.bytes),
                    if p.buffered {
                        "buffered"
                    } else {
                        "transferring"
                    },
                    p.binding.batch.as_str()
                )
            },
        );
        lines.push(database_line(&r.database));
        lines.push(format!("SSH prefetch {buffer}"));
        lines.push(format!(
            "Awaiting required ACK · {} results · {} · optional spool {}",
            r.unacknowledged_results,
            disk(r.unacknowledged_required_bytes),
            disk(r.optional_spool_bytes)
        ));
    } else {
        lines.push(
            h.observation_error
                .as_deref()
                .unwrap_or("Runner metrics pending")
                .to_owned(),
        );
    }
    lines
}
fn measurement(t: &Runtime) -> String {
    match t {
        Runtime::Measured { nanos: elapsed } => format!("Measured {}", nanos(*elapsed)),
        Runtime::Incomplete { lower_bound_nanos } => {
            format!("Partial · lower bound {}", nanos(*lower_bound_nanos))
        }
        Runtime::Estimated {
            nanos: elapsed,
            reference_host,
            reference_nanos,
            host_factor,
            sample_size,
            lower_bound_nanos,
        } => format!(
            "Estimated {} · reference {} {} · factor {} from {sample_size} tests · lower bound {}",
            nanos(*elapsed),
            reference_host.as_str(),
            nanos(*reference_nanos),
            factor(*host_factor),
            nanos(*lower_bound_nanos)
        ),
    }
}
pub(super) fn test_lines(test: &TestDetail) -> Vec<String> {
    let mut lines = vec![
        test.selector.clone(),
        format!(
            "Measured on  {}",
            if !test.coverage_known {
                "identity pending".into()
            } else if test.measured_hosts.is_empty() {
                "—".into()
            } else {
                test.measured_hosts.join(", ")
            }
        ),
    ];
    for a in &test.attempts {
        lines.push(format!(
            "{} / {} · {} · {} · {}",
            a.host_id,
            a.worker_id.as_deref().unwrap_or("slot pending"),
            a.purpose,
            a.state,
            a.attempt_id.as_deref().unwrap_or("preparing")
        ));
        if let Some(t) = &a.runtime {
            lines.push(measurement(t));
        }
        if let (Some(original), Some(copy)) = (a.original_remaining_ns, a.copy_ns) {
            lines.push(format!(
                "Tail copy · original {} · remaining {} · target {}",
                a.origin_attempt_id.as_deref().unwrap_or("—"),
                nanos(original),
                nanos(copy)
            ));
        }
        if let Some(w) = &a.winning_attempt_id {
            lines.push(format!("Winning attempt {w}"));
        }
    }
    lines
}
pub(super) fn plain_page(page: &DetailPage) {
    for t in &page.tests {
        for line in test_lines(t) {
            println!("{line}");
        }
    }
    if page.more_attempts {
        println!("Use batch attempts for more attempts");
    }
}

pub(super) fn database_line(db: &shardpacer::storage::health::DatabaseStats) -> String {
    format!(
        "DB {} + WAL {} · {} · {} queued · avg {} / max {} · {} locks / {} retries · wait {}",
        disk(db.bytes),
        disk(db.wal_bytes),
        if db.paused {
            "paused"
        } else if db.connected {
            "active"
        } else {
            "inactive"
        },
        db.queued,
        micros(db.average_us),
        micros(db.max_us),
        db.contentions,
        db.retries,
        millis(db.waiting_ms)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Local, TimeZone};
    use shardpacer::monitor::BatchView;
    #[test]
    fn equal_numbers_retain_quality_and_single_finish_time_on_the_terminal() {
        use crate::tui::timing;
        let reference = Runtime::Estimated {
            nanos: 12,
            reference_host: "r1".to_string().try_into().unwrap(),
            reference_nanos: 8,
            host_factor: 1.25,
            sample_size: 2,
            lower_bound_nanos: 12,
        };
        assert_eq!(
            measurement(&reference),
            "Estimated 12 ns · reference r1 8 ns · factor 1.25 from 2 tests · lower bound 12 ns"
        );
        assert_eq!(
            measurement(&Runtime::Measured { nanos: 12 }),
            "Measured 12 ns"
        );
        assert_eq!(
            measurement(&Runtime::Incomplete {
                lower_bound_nanos: 12
            }),
            "Partial · lower bound 12 ns"
        );
        let wall = Local
            .with_ymd_and_hms(2026, 1, 1, 14, 58, 0)
            .unwrap()
            .timestamp_millis() as u64;
        let mut batch = BatchView {
            pytest: None,
            batch_id: "A".to_owned().try_into().unwrap(),
            priority: 3,
            open: true,
            total_tests: 1,
            remaining_tests: 1,
            running_attempts: 1,
            occupied_slots: 1,
            cleanup_slots: 0,
            exit_code: None,
            waiting_without_focus_ms: Some(0),
            remaining_ms: Some(720_000),
            estimated_finish_unix_ms: Some(wall + 720_000),
            wait_reason: None,
        };
        assert_eq!(timing(&batch), "Estimated finish 15:10 · 12 min remaining");
        batch.remaining_ms = None;
        batch.estimated_finish_unix_ms = None;
        batch.wait_reason = Some("required_artifacts".into());
        assert_eq!(timing(&batch), "Waiting · required artifacts pending");
        batch.open = false;
        batch.cleanup_slots = 1;
        batch.exit_code = Some(3);
        assert_eq!(
            timing(&batch),
            "Infrastructure failure · cleanup · 1 pending · slots 1"
        );
        batch.running_attempts = 0;
        assert!(timing(&batch).contains("0 pending"));
        batch.cleanup_slots = 0;
        assert_eq!(timing(&batch), "Infrastructure failure");
    }

    #[test]
    fn disk_reserve_uses_bytes_and_missing_ram_remains_distinct_from_zero() {
        let mut metrics =
            serde_json::to_value(shardpacer::runner::resources::Resources::default()).unwrap();
        metrics["free_disk_bytes"] = 9_999_999_999_u64.into();
        metrics["observed_unix_ms"] = 0.into();
        let mut runner: RunnerView = serde_json::from_value(serde_json::json!({
            "host":"sample","slots":3,"occupied":1,"free_slots":2,"status":"ready",
            "min_free_disk_bytes":10_000_000_000_u64,"packet_limit_bytes":4096,
            "prefetch_ram_budget_bytes":1048576,"resources":metrics
        }))
        .unwrap();
        let before = serde_json::to_value(&runner).unwrap();
        let text = host_lines(&runner).join("\n");
        assert!(
            text.contains("Disk reserve 10 GB") && text.contains("Free disk 10 GB · below reserve")
        );
        assert!(text.contains("Available RAM unknown") && text.contains("Prefetch budget 1 MiB"));
        assert!(raw(&runner).join("\n").contains("9999999999"));
        assert_eq!(before, serde_json::to_value(&runner).unwrap());
        let r = &mut runner.resources.as_mut().unwrap().resources;
        r.available_ram_bytes = Some(0);
        r.free_disk_bytes += 1;
        let text = host_lines(&runner).join("\n");
        assert!(!text.contains("below reserve") && text.contains("Available RAM 0 B"));
    }
}
