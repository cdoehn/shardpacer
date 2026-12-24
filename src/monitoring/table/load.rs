use super::*;
use crate::clock::Interval;
use rusqlite::{OptionalExtension, params};

impl Book {
    fn admit(&mut self, db: &Connection, id: &str) -> Result<()> {
        let fingerprint:Option<String>=db.query_row(
            "SELECT json_extract(program,'$.fingerprint') FROM prepared_batches WHERE batch_id=?",
            [id],|r|r.get(0)).optional()?.flatten();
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
        self.order = None;
        self.initialized = true;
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
        if !self.initialized || self.members.is_empty() {
            self.admit(db, id)?;
        }
        self.history(db)?;
        self.workers.clear();
        let now = Instant::now();
        let mut sizes = HashMap::new();
        // Attempts arrive in append order. Revisit only unsettled grants and
        // new rows; results and their phase clocks are immutable after commit.
        let pending = serde_json::to_string(&self.waiting.keys().collect::<Vec<_>>())?;
        let mut stmt=db.prepare_cached(&format!("WITH changes AS (
            SELECT rowid seq,attempt_id,start,batch_id,test_id FROM attempts WHERE batch_id=?1 AND rowid>?2
            UNION ALL SELECT rowid,attempt_id,start,batch_id,test_id FROM attempts
            WHERE attempt_id IN (SELECT value FROM json_each(?3)) AND batch_id=?1
        )
        SELECT a.seq,a.attempt_id,coalesce(json_extract(a.start,'$.selector'),z.selector,json_extract(a.start,'$.identity.logical_path')),
            json_extract(a.start,'$.host_id'),json_extract(a.start,'$.worker_id'),
            w.attempt_id=a.attempt_id,
            CASE WHEN r.delivery IS NOT NULL THEN json_array({},
                json_extract(r.delivery,'$.adapter_report.outcome'),json_extract(r.delivery,'$.runtime.quality'),
                json_extract(r.delivery,'$.adapter_report.measured_end_unix_ns'),json_extract(r.delivery,'$.phases')) END,
            g.attempt IS NOT NULL OR e.attempt IS NOT NULL,
            p.leader,p.unit_no, o.unit_no IS NOT NULL,
            x.attempt_id IS NOT NULL,r.durable IS NOT NULL,
            CASE WHEN r.attempt_id IS NULL AND (g.attempt IS NOT NULL OR e.attempt IS NOT NULL)
                THEN coalesce((SELECT {} FROM boundary_decisions WHERE leader=p.leader ORDER BY number DESC LIMIT 1),a.attempt_id)<>a.attempt_id
                ELSE 0 END
        FROM changes a LEFT JOIN reservations z ON z.attempt_id=a.attempt_id
        LEFT JOIN winners w ON w.batch_id=a.batch_id AND w.test_id=a.test_id
        LEFT JOIN results r ON r.attempt_id=a.attempt_id
        LEFT JOIN permitted_tests g ON g.attempt=a.attempt_id
        LEFT JOIN execution_starts e ON e.attempt=a.attempt_id
        LEFT JOIN runner_parts p ON p.attempt=a.attempt_id
        LEFT JOIN optional_sessions o ON o.batch_id=p.batch_id AND o.unit_no=p.unit_no
        LEFT JOIN pending_deliveries x ON x.attempt_id=a.attempt_id
        WHERE NOT EXISTS(SELECT 1 FROM cleaned_attempts c WHERE c.attempt=a.attempt_id)
        ORDER BY a.seq",crate::history::DISPLAY_OUTCOME,crate::monitor::BOUNDARY_MEMBER))?;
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
                        let size = if let Some(size) = sizes.get(&leader) {
                            *size
                        } else {
                            let n = db
                                .prepare_cached("SELECT count(*) FROM runner_parts WHERE leader=?")?
                                .query_row([&leader], |r| r.get::<_, usize>(0))?;
                            sizes.insert(leader.clone(), n);
                            n
                        };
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
                row.apply(serde_json::from_str(&raw)?);
                self.waiting.remove(&attempt);
                self.positions.remove(&attempt);
                if !r.get::<_, bool>(12)? {
                    self.waiting.insert(attempt, now);
                    row.status = "Saving".into();
                }
            } else {
                let since = self.waiting.entry(attempt).or_insert(now);
                if r.get::<_, bool>(13)? || r.get::<_, bool>(11)? {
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
                if row != self.members[idx] {
                    self.order = None;
                    self.members[idx] = row;
                }
            }
        }
        // An older bundle member may still be uploading its result. Only the
        // latest admitted member on a worker is current, independent of copies.
        self.workers.reverse();
        let mut current = std::collections::BTreeSet::new();
        self.workers
            .retain(|w| current.insert((w.runner.clone(), w.worker.clone())));
        self.workers.reverse();
        for selector in db
            .prepare_cached("SELECT selector FROM batch_omissions WHERE batch_id=?")?
            .query_map([id], |r| r.get::<_, String>(0))?
        {
            if let Some(&index) = self.names.get(&selector?)
                && self.members[index].status == "Waiting"
            {
                self.order = None;
                self.members[index].status = "Not run".into();
            }
        }
        Ok(())
    }
}

// Projection of the five fields selected above. Large error reports and
// artifact payloads are read only for the inspected row.
#[derive(Deserialize)]
pub(super) struct Reading(
    pub(super) Option<String>,
    pub(super) Option<String>,
    pub(super) Option<String>,
    pub(super) Option<u64>,
    pub(super) Option<Vec<Interval>>,
);

impl TestRow {
    pub(super) fn apply(&mut self, Reading(outcome, code, quality, end, intervals): Reading) {
        self.status = match outcome
            .as_deref()
            .map(|value| crate::pytest::public_status(value, code.as_deref()))
        {
            Some("xfail") => "XFail",
            Some("xpass") => "XPass",
            Some("xpass_strict") => "XPass (strict)",
            Some("failed" | "infrastructure_error") => "Failed",
            Some("aborted") => "Cancelled",
            Some("skipped") => "Skipped",
            Some("passed") => "Passed",
            _ => "Unknown",
        }
        .into();
        let phases = intervals.unwrap_or_default();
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
            && (self.phases[2].is_none() || quality.as_deref() == Some("incomplete/censored"));
        self.end = end;
        if let (Some(first), Some(last)) = (phases.first(), phases.last())
            && first.start.domain == last.end.domain
        {
            self.elapsed = last.end.nanos.checked_sub(first.start.nanos);
            self.start = self
                .end
                .zip(self.elapsed)
                .and_then(|(end, span)| end.checked_sub(span));
        }
    }
}
