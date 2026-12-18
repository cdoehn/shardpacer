use shardpacer::{
    domain::Runtime,
    monitor::{DetailPage, TestDetail},
    runner::transport::RunnerView,
};

pub(super) fn host_lines(h: &RunnerView) -> Vec<String> {
    let mut lines = vec![
        format!(
            "{} · {}/{} Slots · {}",
            h.host.as_str(),
            h.occupied,
            h.slots,
            h.reason.as_deref().unwrap_or(&h.status)
        ),
        format!(
            "Mindestfreiraum {} B · Paketgrenze {} B · Vorpufferbudget {} B",
            h.min_free_disk_bytes, h.packet_limit_bytes, h.prefetch_ram_budget_bytes
        ),
    ];
    if let Some(result) = &h.ssh_capacity {
        lines.push(result.message(&h.host));
    }
    lines.extend(h.ssh_rejections.lines());
    if let Some(observation) = &h.resources {
        let r = &observation.resources;
        let c = &r.code_cache;
        let b = &r.bytecode;
        lines.push(format!(
            "Disk frei {} B · RAM verfügbar {} · Arbeit {} B",
            r.free_disk_bytes,
            r.available_ram_bytes
                .map_or_else(|| "unbekannt".into(), |n| format!("{n} B")),
            r.workspace_bytes
        ));
        lines.push(format!("Code-Cache {} B · {} Treffer / {} Misses · {} B per SSH · {} B gespart · {} Verdrängungen · {} gepinnt",c.bytes,c.hits,c.misses,c.transferred_bytes,c.saved_ssh_bytes,c.evictions,c.pinned_snapshots));
        lines.push(format!(
            "Bytecode {} B · {} Treffer / {} Misses · {} Neukompilierungen",
            b.bytes, b.hits, b.misses, b.recompilations
        ));
        let buffer = r.prefetch.as_ref().map_or_else(
            || "frei".into(),
            |p| {
                format!(
                    "{} B · {} · {}",
                    p.bytes,
                    if p.buffered {
                        "vollständig"
                    } else {
                        "in Übertragung"
                    },
                    p.binding.batch.as_str()
                )
            },
        );
        lines.push(database_line(&r.database));
        lines.push(format!("SSH-Vorpuffer {buffer}"));
        lines.push(format!(
            "Ohne Pflicht-ACK {} Ergebnisse · {} B · optionale Ablage {} B",
            r.unacknowledged_results, r.unacknowledged_required_bytes, r.optional_spool_bytes
        ));
    } else {
        lines.push(
            h.observation_error
                .as_deref()
                .unwrap_or("Runner-Messwerte ausstehend")
                .to_owned(),
        );
    }
    lines
}
fn measurement(t: &Runtime) -> String {
    match t {
        Runtime::Measured { nanos } => format!("gemessen {nanos} ns"),
        Runtime::Incomplete { lower_bound_nanos } => {
            format!("Teilbeobachtung · Untergrenze {lower_bound_nanos} ns")
        }
        Runtime::Estimated {
            nanos,
            reference_host,
            reference_nanos,
            host_factor,
            sample_size,
            lower_bound_nanos,
        } => format!(
            "geschätzt {nanos} ns · Referenz {} {reference_nanos} ns · Faktor {host_factor} aus {sample_size} Tests · Untergrenze {lower_bound_nanos} ns",
            reference_host.as_str()
        ),
    }
}
pub(super) fn test_lines(test: &TestDetail) -> Vec<String> {
    let mut lines = vec![
        test.selector.clone(),
        format!(
            "Gemessene Runner  {}",
            if !test.coverage_known {
                "Vergleichsidentität ausstehend".into()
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
            a.worker_id.as_deref().unwrap_or("Slot ausstehend"),
            a.purpose,
            a.state,
            a.attempt_id.as_deref().unwrap_or("Vorbereitung")
        ));
        if let Some(t) = &a.runtime {
            lines.push(measurement(t));
        }
        if let (Some(original), Some(copy)) = (a.original_remaining_ns, a.copy_ns) {
            lines.push(format!(
                "Endkopie · Ursprung {} · Rest {original} ns · Ziel {copy} ns",
                a.origin_attempt_id.as_deref().unwrap_or("—")
            ));
        }
        if let Some(w) = &a.winning_attempt_id {
            lines.push(format!("Übernommener Versuch {w}"));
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
        println!("Weitere Versuche über batch attempts abrufbar");
    }
}

pub(super) fn database_line(db: &shardpacer::storage::health::DatabaseStats) -> String {
    format!(
        "DB {} B + WAL {} B · {} · {} wartend · Ø {} / max {} µs · {} Sperren / {} Wiederholungen · {} ms",
        db.bytes,
        db.wal_bytes,
        if db.paused {
            "pausiert"
        } else if db.connected {
            "aktiv"
        } else {
            "inaktiv"
        },
        db.queued,
        db.average_us,
        db.max_us,
        db.contentions,
        db.retries,
        db.waiting_ms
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
            "geschätzt 12 ns · Referenz r1 8 ns · Faktor 1.25 aus 2 Tests · Untergrenze 12 ns"
        );
        assert_eq!(
            measurement(&Runtime::Measured { nanos: 12 }),
            "gemessen 12 ns"
        );
        assert_eq!(
            measurement(&Runtime::Incomplete {
                lower_bound_nanos: 12
            }),
            "Teilbeobachtung · Untergrenze 12 ns"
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
            waiting_without_focus_ms: Some(0),
            remaining_ms: Some(720_000),
            estimated_finish_unix_ms: Some(wall + 720_000),
            wait_reason: None,
        };
        assert_eq!(
            timing(&batch),
            "voraussichtlich gegen 15:10 Uhr · noch 12 Minuten"
        );
        batch.remaining_ms = None;
        batch.estimated_finish_unix_ms = None;
        batch.wait_reason = Some("required_artifacts".into());
        assert_eq!(timing(&batch), "Wartet · Pflichtartefakte ausstehend");
        batch.open = false;
        batch.cleanup_slots = 1;
        assert!(timing(&batch).contains("Nachlauf"));
    }
}
