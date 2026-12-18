use super::super::details::USABLE;
use super::*;
use crate::{clock::Interval, history};
use rusqlite::{OptionalExtension, params};
use serde_json::Value;

impl Book {
    fn admit(&mut self, db: &Connection, id: &str) -> Result<()> {
        let fingerprint:Option<String>=db.query_row("SELECT json_extract(program,'$.fingerprint') FROM prepared_batches WHERE batch_id=?",[id],|r|r.get(0)).optional()?.flatten();
        if let Some(raw) = fingerprint {
            self.environment = Some(crate::learning::environment(&serde_json::from_str(&raw)?)?);
        }
        let mut stmt = db.prepare_cached(
            "SELECT m.selector,coalesce(i.test_id,'member-'||m.rowid),r.runtime_key FROM batch_members m
            LEFT JOIN batch_identities i USING(batch_id,selector)
            LEFT JOIN runtime_aliases r ON r.test_id=i.test_id
            WHERE m.batch_id=? ORDER BY m.selector",
        )?;
        let mut rows = stmt.query([id])?;
        while let Some(r) = rows.next()? {
            let selector: String = r.get(0)?;
            // Legacy submissions can lack a proof. Their batch-local row key
            // suffices for navigation and never becomes a runtime key.
            let id: String = r.get(1)?;
            let index = self.members.len();
            self.names.insert(selector.clone(), index);
            if let Some(key) = r.get::<_, Option<String>>(2)? {
                self.keys.insert(key, index);
            }
            self.members.push(TestRow {
                selector,
                id,
                status: "Waiting".into(),
                ..Default::default()
            });
        }
        self.initialized = true;
        Ok(())
    }

    fn history(&mut self, db: &Connection) -> Result<()> {
        self.latest.clear();
        let Some(env) = &self.environment else {
            return Ok(());
        };
        if self.keys.is_empty() {
            return Ok(());
        }
        let mut stmt = db.prepare_cached(&format!(
            "{USABLE}
            SELECT m.test,m.host,m.duration_ns,a.test_id
            FROM usable u JOIN learning_latest m ON m.host=u.host AND m.profile=u.profile
            JOIN learning_context c ON c.rowid=m.grant_seq AND c.test=m.test AND c.host=m.host
              AND c.environment=m.environment AND c.profile=m.profile AND c.runtime_version=1
            JOIN attempts a ON a.attempt_id=c.attempt
            JOIN runtime_keys k ON k.runtime_key=m.test AND NOT k.blocked
            WHERE m.environment=? AND m.samples>0 ORDER BY m.host,m.profile"
        ))?;
        let mut rows = stmt.query([env])?;
        while let Some(r) = rows.next()? {
            if let Some(&i) = self.keys.get(
                r.get_ref(0)?
                    .as_str()
                    .map_err(|_| crate::Error::Invalid("invalid runtime key".into()))?,
            ) {
                self.latest.entry(i).or_default().push(Measurement {
                    runner: r.get(1)?,
                    nanos: r.get(2)?,
                    exact: self.members[i].id == r.get::<_, String>(3)?,
                });
            }
        }
        Ok(())
    }

    pub(super) fn refresh(&mut self, db: &Connection, batch: &BatchId) -> Result<()> {
        let id = batch.as_str();
        let cleaned: i64 = db.query_row(
            "SELECT coalesce(max(rowid),0) FROM cleaned_attempts",
            [],
            |r| r.get(0),
        )?;
        if self.cleaned != cleaned {
            *self = Self {
                cleaned,
                ..Default::default()
            };
        }
        if !self.initialized {
            self.admit(db, id)?;
        }
        self.history(db)?;
        self.workers.clear();
        let now = Instant::now();
        // Attempts arrive in append order. Revisit only unsettled grants and
        // new rows; results and their phase clocks are immutable after commit.
        let pending = serde_json::to_string(&self.waiting.keys().collect::<Vec<_>>())?;
        let mut stmt=db.prepare_cached("WITH changes AS (
            SELECT rowid seq,attempt_id,start,batch_id,test_id FROM attempts WHERE batch_id=?1 AND rowid>?2
            UNION ALL SELECT rowid,attempt_id,start,batch_id,test_id FROM attempts
            WHERE attempt_id IN (SELECT value FROM json_each(?3)) AND batch_id=?1
        )
        SELECT a.seq,a.attempt_id,coalesce(json_extract(a.start,'$.selector'),z.selector,json_extract(a.start,'$.identity.logical_path')),
            json_extract(a.start,'$.host_id'),json_extract(a.start,'$.worker_id'),
            w.attempt_id=a.attempt_id,r.delivery,
            g.attempt IS NOT NULL OR (e.attempt IS NOT NULL AND p.attempt IS NULL),
            p.leader,p.unit_no, o.unit_no IS NOT NULL,
            x.attempt_id IS NOT NULL,r.durable IS NOT NULL
        FROM changes a LEFT JOIN reservations z ON z.attempt_id=a.attempt_id
        LEFT JOIN winners w ON w.batch_id=a.batch_id AND w.test_id=a.test_id
        LEFT JOIN results r ON r.attempt_id=a.attempt_id
        LEFT JOIN permitted_tests g ON g.attempt=a.attempt_id
        LEFT JOIN execution_starts e ON e.attempt=a.attempt_id
        LEFT JOIN runner_parts p ON p.attempt=a.attempt_id
        LEFT JOIN optional_sessions o ON o.batch_id=p.batch_id AND o.unit_no=p.unit_no
        LEFT JOIN pending_deliveries x ON x.attempt_id=a.attempt_id
        WHERE NOT EXISTS(SELECT 1 FROM cleaned_attempts c WHERE c.attempt=a.attempt_id)
        ORDER BY a.seq")?;
        let mut rows = stmt.query(params![id, self.watermark, pending])?;
        while let Some(r) = rows.next()? {
            let seq: i64 = r.get(0)?;
            let fresh = seq > self.watermark;
            self.watermark = self.watermark.max(seq);
            let attempt: String = r.get(1)?;
            let name: String = r.get(2)?;
            let Some(&idx) = self.names.get(&name) else {
                continue;
            };
            let runner: String = r.get(3)?;
            let worker: Option<String> = r.get(4)?;
            let winner = r.get::<_, Option<bool>>(5)?.unwrap_or(false);
            let delivery: Option<String> = r.get(6)?;
            let live: bool = r.get(7)?;
            let mut bundle = None;
            if r.get::<_, bool>(10)? {
                let leader: String = r.get(8)?;
                if fresh {
                    let pos = self.counts.entry(leader.clone()).or_default();
                    *pos += 1;
                    if delivery.is_none() {
                        let size = db.query_row(
                            "SELECT count(*) FROM runner_parts WHERE leader=?",
                            [&leader],
                            |r| r.get(0),
                        )?;
                        self.positions.insert(attempt.clone(), (*pos, size));
                    }
                }
                bundle = self.positions.get(&attempt).copied();
            }
            let mut row = TestRow {
                id: self.members[idx].id.clone(),
                selector: name,
                runner: Some(runner.clone()),
                worker: worker.clone(),
                ..Default::default()
            };
            if let Some(raw) = delivery {
                let value: Value = serde_json::from_str(&raw)?;
                row.apply(&value)?;
                self.waiting.remove(&attempt);
                self.positions.remove(&attempt);
                if !r.get::<_, bool>(12)? {
                    self.waiting.insert(attempt, now);
                    row.status = "Saving".into();
                }
            } else {
                let since = self.waiting.entry(attempt).or_insert(now);
                if r.get::<_, bool>(11)? {
                    row.status = "Saving".into();
                } else if live {
                    row.status = "Running".into();
                    row.elapsed = Some(
                        now.duration_since(*since)
                            .as_nanos()
                            .min(u128::from(u64::MAX)) as u64,
                    );
                    row.bundle = bundle;
                    if let (Some((position, size)), Some(worker)) = (bundle, worker) {
                        self.workers.push(Bundle {
                            runner,
                            worker,
                            position,
                            size,
                        });
                    }
                } else {
                    *since = now;
                    row.status = "Waiting".into();
                }
            }
            let rank = (winner, seq);
            if self.chosen.get(&idx).is_none_or(|old| *old <= rank) {
                self.chosen.insert(idx, rank);
                self.members[idx] = row;
            }
        }
        for selector in db
            .prepare_cached("SELECT selector FROM batch_omissions WHERE batch_id=?")?
            .query_map([id], |r| r.get::<_, String>(0))?
        {
            if let Some(&index) = self.names.get(&selector?)
                && self.members[index].status == "Waiting"
            {
                self.members[index].status = "Skipped".into();
            }
        }
        Ok(())
    }
}

impl TestRow {
    fn apply(&mut self, v: &Value) -> Result<()> {
        let report = &v["adapter_report"];
        let code = report["outcome"].as_str().unwrap_or("");
        self.status = match v["outcome"].as_str() {
            Some("failed" | "infrastructure_error") => "Failed",
            Some("aborted") => "Cancelled",
            Some("passed") if matches!(code, "skipped" | "xfailed") => "Skipped",
            Some("passed") => "Passed",
            _ => "Unknown",
        }
        .into();
        let phases: Vec<Interval> = if v["phases"].is_array() {
            serde_json::from_value(v["phases"].clone())?
        } else {
            vec![]
        };
        for phase in &phases {
            let i = match phase.phase.as_str() {
                "pytest_setup" => 0,
                "pytest_call" => 1,
                "pytest_teardown" => 2,
                _ => continue,
            };
            if phase.validate().is_ok() {
                let ns = phase.end.nanos - phase.start.nanos;
                *self.phases[i].get_or_insert(0) =
                    self.phases[i].unwrap_or_default().saturating_add(ns);
            }
        }
        self.total = self
            .phases
            .iter()
            .flatten()
            .copied()
            .reduce(u64::saturating_add);
        self.partial = self.total.is_some()
            && (self.phases[2].is_none() || v["runtime"]["quality"] == "incomplete/censored");
        self.end = report["measured_end_unix_ns"].as_u64();
        if let (Some(first), Some(last)) = (phases.first(), phases.last())
            && first.start.domain == last.end.domain
        {
            self.elapsed = last.end.nanos.checked_sub(first.start.nanos);
            self.start = self
                .end
                .zip(self.elapsed)
                .and_then(|(end, span)| end.checked_sub(span));
        }
        Ok(())
    }
}

impl Book {
    pub(super) fn info(&self, db: &Connection, batch: &BatchId, row: &TestRow) -> Result<TestInfo> {
        let id = batch.as_str();
        let idx = self.names[&row.selector];
        let attempts = history::attempts(db, batch, history::Filter::Single(Some(&row.selector)))?;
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
        let mut proof = db.prepare_cached("SELECT delivery FROM results WHERE attempt_id=?")?;
        let mut evidence = Vec::new();
        for a in &attempts {
            let Some(attempt) = &a.attempt_id else {
                continue;
            };
            let Some(raw) = proof
                .query_row([attempt], |r| r.get::<_, String>(0))
                .optional()?
            else {
                continue;
            };
            let value: Value = serde_json::from_str(&raw)?;
            let mut times = TestRow::default();
            times.apply(&value)?;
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
            if let Some(reason) = value["reason"].as_str() {
                errors.push(reason.into());
            }
            let artifacts = value["artifacts"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(name, data)| format!("{name}  {}", data["sha256"].as_str().unwrap_or("—")))
                .collect();
            evidence.push(Proof {
                attempt: attempt.clone(),
                times,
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
