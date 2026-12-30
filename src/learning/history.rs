//! The immutable runner report and the scheduler's comparable timing series share attempt IDs.
use super::evidence::Evidence;
pub use super::evidence::Sample;
use super::profile;
use crate::domain::{HostId, Outcome, Runtime, TestId};
use crate::store::Store;
use crate::{Error, Result};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct Timing {
    pub batch: String,
    pub test: String,
    pub attempt: String,
    pub runner: String,
    pub worker: String,
    pub purpose: crate::domain::Purpose,
    pub environment: String,
    pub fingerprint: Option<String>,
    pub performance: Option<String>,
    pub runtime: Runtime,
    /// Controller wall time when the result was first written. Older rows can lack it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_at_unix_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub age_ms: Option<u64>,
    /// Eligibility as a full sample for the original host, performance class and environment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measured_series_sample: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample_reason: Option<Sample>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub junit_reported_zero: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub learning_cutoff: Option<LearningCutoff>,
}

/// The reference used at the time of a confirmed stop, even after later full runs.
#[derive(Debug, Serialize, Deserialize)]
pub struct LearningCutoff {
    pub reference_runner: String,
    pub reference_performance: String,
    pub reference_nanos: u64,
    pub host_factor: Option<f64>,
    pub sample_size: u64,
    pub elapsed_nanos: u64,
    pub protection: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replacement_runner: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replacement_worker: Option<String>,
    pub runner_runtime: Runtime,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct MeasurementRequest {
    pub test: TestId,
    pub runner: HostId,
    pub performance: String,
    pub fingerprint: String,
}

impl Store {
    pub(crate) fn timing_list(
        &self,
        source: &str,
        test: Option<&str>,
        host: Option<&HostId>,
    ) -> Result<Vec<Timing>> {
        let db = self.read()?;
        let mut query=db.prepare("SELECT a.batch_id,a.test_id,a.attempt_id,json_extract(a.start,'$.host_id'),json_extract(a.start,'$.worker_id'),
                json_extract(a.start,'$.purpose'),json_extract(a.start,'$.environment'),c.environment,c.profile,t.runtime,
                s.reference_host,s.reference_profile,s.reference_ns,s.factor,s.samples,s.elapsed_ns,s.reason,
                CASE WHEN s.attempt IS NOT NULL THEN json_extract(r.delivery,'$.runtime') END,route.host,route.slot,
                r.observed_at_ms,CAST(unixepoch('subsec')*1000 AS INTEGER)-r.observed_at_ms,json_extract(r.delivery,'$.outcome'),coalesce(c.runtime_version,0),e.evidence
            FROM attempts a JOIN timings t USING(attempt_id) JOIN results r USING(attempt_id) JOIN batches b USING(batch_id)
            JOIN timing_values e ON e.attempt_id=a.attempt_id
            LEFT JOIN learning_context c ON c.attempt=a.attempt_id
            LEFT JOIN learning_stops s ON s.attempt=a.attempt_id AND s.confirmed=1 LEFT JOIN learning_stop_routes route ON route.attempt=s.attempt WHERE b.source=?1
              AND (?2 IS NULL OR a.test_id=?2 OR json_extract(a.start,'$.selector')=?2)
              AND (?3 IS NULL OR json_extract(a.start,'$.host_id')=?3) ORDER BY b.seq,a.rowid")?;
        let mut rows = query.query(params![source, test, host.map(HostId::as_str)])?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            let purpose = serde_json::from_value(serde_json::Value::String(r.get(5)?))?;
            let learning_cutoff = match r.get::<_, Option<String>>(10)? {
                Some(reference_runner) => Some(LearningCutoff {
                    reference_runner,
                    reference_performance: r.get(11)?,
                    reference_nanos: r.get(12)?,
                    host_factor: r.get(13)?,
                    sample_size: r.get(14)?,
                    elapsed_nanos: r.get(15)?,
                    protection: r.get(16)?,
                    replacement_runner: r.get(18)?,
                    replacement_worker: r.get(19)?,
                    runner_runtime: serde_json::from_str(&r.get::<_, String>(17)?)?,
                }),
                None => None,
            };
            let runtime: Runtime = serde_json::from_str(&r.get::<_, String>(9)?)?;
            let performance: Option<String> = r.get(8)?;
            let fingerprint: Option<String> = r.get(7)?;
            let outcome: Option<Outcome> = r
                .get::<_, Option<String>>(22)?
                .map(|s| serde_json::from_value(serde_json::Value::String(s)))
                .transpose()?;
            let current = r.get::<_, u32>(23)? == 1;
            let measured_series_sample = outcome.map(|o| {
                current
                    && performance.is_some()
                    && fingerprint.is_some()
                    && runtime.measured_sample(o).is_some()
            });
            let evidence = Evidence::decode(r.get(24)?);
            out.push(Timing {
                sample_reason: evidence.map(|e| e.sample),
                junit_reported_zero: evidence.map(|e| e.junit_zero),
                learning_cutoff,
                batch: r.get(0)?,
                test: r.get(1)?,
                attempt: r.get(2)?,
                runner: r.get(3)?,
                worker: r.get(4)?,
                purpose,
                environment: r.get(6)?,
                fingerprint,
                performance,
                runtime,
                observed_at_unix_ms: r.get(20)?,
                age_ms: r
                    .get::<_, Option<i64>>(21)?
                    .and_then(|ms| ms.try_into().ok()),
                measured_series_sample,
            });
        }
        Ok(out)
    }

    pub(crate) fn remeasure(
        &self,
        source: String,
        test: TestId,
        host: HostId,
        worker: Option<String>,
        environment: String,
    ) -> Result<MeasurementRequest> {
        self.write(move |db|{
            let tx=db.transaction()?;
            let limit=host_slots(&tx,&host)?;
            let slot=if let Some(worker)=worker {
                check_worker(&worker,limit)?; worker
            } else {
                // Only effective slots count: every slot can override the host default.
                let count:u64=tx.query_row("WITH overrides AS (
                       SELECT class FROM learning_classes WHERE host=?1 AND worker<>''
                       AND CAST(substr(worker,8) AS INTEGER)<=?2),
                     effective AS (SELECT class FROM overrides UNION
                       SELECT coalesce((SELECT class FROM learning_classes WHERE host=?1 AND worker=''),'')
                       WHERE (SELECT count(*) FROM overrides) < ?2)
                     SELECT count(*) FROM effective",params![host.as_str(),limit],|r|r.get(0))?;
                if count>1 {return Err(Error::Invalid("runner has multiple performance classes; specify --worker".into()));}
                "worker-1".into()
            };
            let key=profile(&tx,&(host.clone(),slot))?.ok_or_else(||Error::Conflict("runner performance has not been observed".into()))?;
            let (runtime_test,fingerprint)=tx.query_row("SELECT c.test,c.environment FROM learning_context c JOIN attempts a ON a.attempt_id=c.attempt JOIN batches b USING(batch_id)
                WHERE b.source=? AND a.test_id=? AND c.runtime_version=1 AND json_extract(a.start,'$.environment')=? ORDER BY b.seq DESC,a.rowid DESC LIMIT 1",
                params![source,test.as_str(),environment],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?))).optional()?
                .ok_or_else(||Error::Missing("test and environment have no recorded execution in this repository".into()))?;
            tx.execute("INSERT INTO learning_marks VALUES(?,?,?,?,1) ON CONFLICT(test,host,profile,environment) DO UPDATE SET requested=1",
                params![runtime_test,host.as_str(),key,fingerprint])?;
            tx.commit()?;Ok(MeasurementRequest{test,runner:host,performance:key,fingerprint})
        })
    }

    pub(crate) fn set_performance(
        &self,
        host: HostId,
        worker: Option<String>,
        class: Option<String>,
    ) -> Result<()> {
        self.write(move|db|{
            let tx=db.transaction()?;
            let limit=host_slots(&tx,&host)?;
            if let Some(worker)=&worker {check_worker(worker,limit)?;}
            let worker=worker.as_deref().unwrap_or("");
            if let Some(class)=class {
                if class.trim().is_empty() || class.chars().any(char::is_control) {return Err(Error::Invalid("invalid performance class".into()));}
                tx.execute("INSERT INTO learning_classes VALUES(?,?,?) ON CONFLICT(host,worker) DO UPDATE SET class=excluded.class",params![host.as_str(),worker,class])?;
            } else {
                tx.execute("DELETE FROM learning_classes WHERE host=? AND worker=?",params![host.as_str(),worker])?;
            }
            tx.commit()?;Ok(())
        })
    }
}
fn host_slots(db: &rusqlite::Connection, host: &HostId) -> Result<u32> {
    db.query_row("SELECT json_extract(registration,'$.slots') FROM runner_hosts WHERE host=? AND mode<>'removed'",[host.as_str()],|r|r.get(0)).optional()?
        .ok_or_else(||Error::Missing("unknown runner".into()))
}
fn check_worker(worker: &str, limit: u32) -> Result<()> {
    if !worker
        .strip_prefix("worker-")
        .and_then(|s| s.parse::<u32>().ok())
        .is_some_and(|n| n > 0 && n <= limit && format!("worker-{n}") == worker)
    {
        return Err(Error::Invalid(
            "worker is outside the configured slot limit".into(),
        ));
    }
    Ok(())
}
