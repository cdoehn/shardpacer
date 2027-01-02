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
    let mut statement = db.prepare_cached(
        "SELECT a.test_id, json_extract(a.start,'$.host_id'),
             CASE WHEN w.attempt_id IS NOT NULL AND json_extract(r.delivery,'$.outcome')='failed'
               AND json_type(r.delivery,'$.reason')='text' THEN json_extract(r.delivery,'$.reason') END,
             CASE WHEN json_type(r.delivery,'$.adapter_report.gradle_distribution')='object'
               THEN json_extract(r.delivery,'$.adapter_report.gradle_distribution') END
         FROM attempts a JOIN results r USING(attempt_id)
         LEFT JOIN winners w ON w.attempt_id=a.attempt_id AND w.batch_id=a.batch_id AND w.test_id=a.test_id
         WHERE a.batch_id=?1 AND r.durable IS NOT NULL
           AND json_extract(a.start,'$.identity.adapter') IN (?2, ?3)
           AND NOT EXISTS(SELECT 1 FROM cleaned_attempts z WHERE z.attempt=a.attempt_id)")?;
    let mut rows = statement.query([
        batch,
        crate::adapter::Kind::AndroidJvm.id(),
        crate::adapter::Kind::GradleJvm.id(),
    ])?;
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
        hints.push(format!(
            "Maven fetch failed for {}{status} in {} tests on {hosts} {unit}. Check maven_repository on each runner.",
            cause.coordinate,group.tests.len()
        ));
    }
    hints.extend(downloads.iter().filter_map(Distribution::advice));
    Ok((!hints.is_empty()).then(|| hints.join(" ")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::params;

    #[test]
    fn gradle_download_summary_counts_distinct_winners_by_version_and_status() -> Result<()> {
        let db = Connection::open_in_memory()?;
        db.execute_batch(
            "CREATE TABLE attempts(attempt_id PRIMARY KEY,batch_id,test_id,start);
           CREATE TABLE results(attempt_id PRIMARY KEY,delivery,durable);
           CREATE TABLE winners(batch_id,test_id,attempt_id,PRIMARY KEY(batch_id,test_id));
           CREATE TABLE cleaned_attempts(attempt PRIMARY KEY);",
        )?;
        let add = |id: &str, test: &str, host: &str, version: &str, code: u16| -> Result<()> {
            let start = serde_json::json!({"host_id":host,"identity":{"adapter":crate::adapter::Kind::AndroidJvm.id()}});
            db.execute(
                "INSERT INTO attempts VALUES(?1,'batch',?2,?3)",
                params![id, test, start.to_string()],
            )?;
            let reason = format!(
                "Failed to fetch maven artifact org.demo:runtime:{version}\nHTTP {code} during download"
            );
            let result = serde_json::json!({"outcome":"failed","reason":reason});
            db.execute(
                "INSERT INTO results VALUES(?1,?2,1)",
                params![id, result.to_string()],
            )?;
            db.execute(
                "INSERT OR IGNORE INTO winners VALUES('batch',?1,?2)",
                [test, id],
            )?;
            Ok(())
        };
        add("1", "a", "one", "1.0", 429)?;
        add("replay", "a", "other", "1.0", 429)?;
        add("2", "b", "two", "1.0", 404)?;
        add("3", "c", "three", "2.0", 429)?;
        assert_eq!(advice(&db, "batch")?, None);
        add("4", "d", "two", "1.0", 429)?;
        add("5", "e", "two", "1.0", 404)?;
        add("6", "f", "one", "2.0", 429)?;
        let text = advice(&db, "batch")?.unwrap();
        for part in [
            "1.0 (HTTP 429) in 2 tests on 2 runners",
            "1.0 (HTTP 404) in 2 tests on 1 runner",
            "2.0 (HTTP 429) in 2 tests on 2 runners",
        ] {
            assert!(text.contains(part), "{text}");
        }
        assert_eq!(advice(&db, "other")?, None);
        db.execute("INSERT INTO cleaned_attempts VALUES('4')", [])?;
        db.execute("UPDATE results SET durable=NULL WHERE attempt_id='5'", [])?;
        let text = advice(&db, "batch")?.unwrap();
        assert!(!text.contains("runtime:1.0") && text.contains("runtime:2.0"));
        Ok(())
    }
}
