//! Project bounded diagnostics from the durable receipts for one Android batch.
use crate::Result;
use crate::adapter::diagnostics::download::{Distribution, Maven};
use rusqlite::Connection;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
struct Affected {
    tests: BTreeSet<String>,
    hosts: BTreeSet<String>,
}

pub(super) fn advice(db: &Connection, batch: &str) -> Result<Option<String>> {
    let mut statement=db.prepare_cached(
        "SELECT a.test_id, json_extract(a.start,'$.host_id'),
             CASE WHEN w.attempt_id IS NOT NULL AND json_extract(r.delivery,'$.outcome')='failed'
               AND json_type(r.delivery,'$.reason')='text' THEN json_extract(r.delivery,'$.reason') END,
             CASE WHEN json_type(r.delivery,'$.adapter_report.gradle_distribution')='object'
               THEN json_extract(r.delivery,'$.adapter_report.gradle_distribution') END
         FROM attempts a JOIN results r USING(attempt_id)
         LEFT JOIN winners w ON w.attempt_id=a.attempt_id AND w.batch_id=a.batch_id AND w.test_id=a.test_id
         WHERE a.batch_id=?1 AND r.durable IS NOT NULL
           AND json_extract(a.start,'$.identity.adapter')=?2
           AND NOT EXISTS(SELECT 1 FROM cleaned_attempts z WHERE z.attempt=a.attempt_id)")?;
    let mut rows = statement.query([batch, crate::adapter::Kind::AndroidJvm.id()])?;
    let mut causes = BTreeMap::<Maven, Affected>::new();
    let mut downloads = BTreeSet::new();
    while let Some(row) = rows.next()? {
        if let Some(reason) = row.get::<_, Option<String>>(2)?
            && let Some(key) = Maven::failure(&reason)
        {
            let group = causes.entry(key).or_default();
            group.tests.insert(row.get(0)?);
            group.hosts.insert(row.get(1)?);
        }
        if let Some(raw) = row.get::<_, Option<String>>(3)?
            && let Ok(download) = serde_json::from_str::<Distribution>(&raw)
        {
            downloads.insert(download);
        }
    }
    let mut hints = Vec::new();
    for (cause, group) in causes {
        if group.tests.len() < 2 {
            continue;
        }
        let status = cause
            .status
            .map_or_else(String::new, |n| format!(" (HTTP {n})"));
        let hosts = group.hosts.len();
        let unit = if hosts == 1 { "runner" } else { "runners" };
        hints.push(format!("Maven fetch failed for {}{status} in {} tests on {hosts} {unit}. Check maven_repository on each runner.",cause.coordinate,group.tests.len()));
    }
    hints.extend(downloads.iter().filter_map(Distribution::advice));
    Ok((!hints.is_empty()).then(|| hints.join(" ")))
}
