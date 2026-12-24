use super::super::details::USABLE;
use super::load::Reading;
use super::*;
use crate::history;
use rusqlite::{OptionalExtension, params};
use serde_json::Value;
impl Book {
    pub(super) fn info(&self, db: &Connection, batch: &BatchId, row: &TestRow) -> Result<TestInfo> {
        let id = batch.as_str();
        let idx = self.names[&row.selector];
        let attempts = history::attempts(db, batch, history::Filter::Selector(&row.selector))?;
        let measurements = self.latest.get(&idx).cloned().unwrap_or_default();
        let coverage_known=self.environment.is_some() && db.query_row(
            "SELECT EXISTS(SELECT 1 FROM runtime_aliases a JOIN runtime_keys k USING(runtime_key)
             WHERE a.test_id=? AND NOT k.blocked)",[&row.id],|r|r.get::<_,bool>(0))?;
        let mut missing = Vec::new();
        let mut unresolved = Vec::new();
        let mut measured_hosts = Vec::new();
        for host in db
            .prepare_cached(&format!(
                "{USABLE} SELECT r.host,EXISTS(SELECT 1 FROM usable u WHERE u.host=r.host)
              FROM runner_hosts r WHERE r.mode<>'removed' ORDER BY r.host"
            ))?
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?)))?
        {
            let (host, configured) = host?;
            if !coverage_known || !configured {
                unresolved.push(host);
            } else if measurements.iter().any(|m| m.runner == host) {
                measured_hosts.push(host);
            } else {
                missing.push(host);
            }
        }
        let mut proof = db.prepare_cached(&format!(
            "SELECT delivery,{} FROM results r WHERE attempt_id=?",
            history::DISPLAY_OUTCOME
        ))?;
        let mut evidence = Vec::new();
        for a in &attempts {
            let Some(attempt) = &a.attempt_id else {
                continue;
            };
            let Some((raw, outcome)) = proof
                .query_row([attempt], |r| Ok((r.get::<_, String>(0)?, r.get(1)?)))
                .optional()?
            else {
                continue;
            };
            let value: Value = serde_json::from_str(&raw)?;
            let mut times = TestRow::default();
            times.apply(Reading(
                outcome,
                value["adapter_report"]["outcome"]
                    .as_str()
                    .map(str::to_owned),
                value["runtime"]["quality"].as_str().map(str::to_owned),
                value["adapter_report"]["measured_end_unix_ns"].as_u64(),
                serde_json::from_value(value["phases"].clone())?,
            ));
            let mut errors = Vec::new();
            if let Some(reports) = value["adapter_report"]["reports"].as_array() {
                for report in reports.iter().filter(|r| r["outcome"] == "failed") {
                    let phase = report["when"].as_str().unwrap_or("unknown");
                    let message = report["details"].as_str().unwrap_or("No adapter message");
                    let subtest = report
                        .get("subtest")
                        .filter(|s| !s.is_null())
                        .map(|s| format!(" · subtest {s}"))
                        .unwrap_or_default();
                    errors.push(format!("{phase}{subtest} · {message}"));
                }
            }
            // Native skip and expectation reasons are informational. A failed
            // phase already carries its own complete diagnostic.
            let reason = value["reason"]
                .as_str()
                .filter(|text| !errors.iter().any(|e| e.contains(*text)))
                .map(str::to_owned);
            let artifacts = value["artifacts"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(name, data)| format!("{name}  {}", data["sha256"].as_str().unwrap_or("—")))
                .collect();
            evidence.push(Proof {
                attempt: attempt.clone(),
                times,
                reason,
                errors,
                artifacts,
            });
        }
        let group:String=db.query_row("SELECT CASE WHEN c.single_session THEN 'Single session'
            WHEN g.selector IS NOT NULL THEN 'Required group' ELSE 'Independent' END
            FROM batch_contexts c LEFT JOIN grouped_members g ON c.batch_id=g.batch_id AND g.selector=?2
            WHERE c.batch_id=?1",params![id,row.selector],|r|r.get(0)).optional()?.unwrap_or_else(||"Independent".into());
        let group = if group == "Required group" {
            let unit:Option<i64>=db.query_row("SELECT unit_no FROM prepared_units u,json_each(u.items) j
                 WHERE batch_id=?1 AND json_extract(j.value,'$.nodeid')=?2 ORDER BY unit_no LIMIT 1",params![id,row.selector],|r|r.get(0)).optional()?;
            unit.map_or(group.clone(), |n| format!("{group} {n}"))
        } else {
            group
        };
        Ok(TestInfo {
            test: TestDetail {
                selector: row.selector.clone(),
                attempts,
                measured_hosts,
                coverage_known,
            },
            group,
            unresolved,
            missing,
            measurements,
            evidence,
        })
    }
}
