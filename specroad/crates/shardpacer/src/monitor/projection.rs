use crate::Result;
use crate::batch::Focus;
use crate::domain::BatchId;
use crate::flow::{Engine, planning::forecast::Forecast};
use crate::runner::{HostStatus, transport::Runners};
use crate::store::Store;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Status {
    pub version: u64,
    pub observed_unix_ms: u64,
    pub focus: Focus,
    pub batches: Vec<BatchView>,
    pub hosts: Vec<HostStatus>,
    pub events: Vec<FocusChange>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BatchView {
    pub batch_id: BatchId,
    pub priority: i64,
    pub open: bool,
    pub total_tests: u64,
    pub remaining_tests: u64,
    pub running_attempts: u64,
    pub occupied_slots: u32,
    pub waiting_without_focus_ms: Option<u64>,
    pub estimated_finish_unix_ms: Option<u64>,
    pub remaining_ms: Option<u64>,
    pub wait_reason: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FocusChange {
    pub generation: u64,
    pub previous: Option<String>,
    pub batch_id: Option<String>,
    pub cause: String,
    pub at_unix_ms: u64,
}

impl Status {
    pub(super) fn observe(store: &Store, engine: &Engine, version: u64) -> Result<Self> {
        let mut connection = store.read()?;
        let db = connection.transaction()?;
        let focus = crate::batch::read_focus(&db)?;
        let observed_unix_ms: u64 = db.query_row(
            "SELECT CAST(unixepoch('subsec')*1000 AS INTEGER)",
            [],
            |r| r.get(0),
        )?;
        let now = store.clock.now();
        let hosts = Runners::inventory(&db, None)?;
        let mut forecast = Forecast::observe(&db, &now)?;
        let mut uses = BTreeMap::new();
        let mut q=db.prepare("SELECT a.batch_id,count(DISTINCT b.attempt),count(*)-count(r.attempt_id)
            FROM runner_bookings b JOIN attempts a ON a.attempt_id=b.attempt
            LEFT JOIN runner_parts p ON p.leader=b.attempt LEFT JOIN results r ON r.attempt_id=coalesce(p.attempt,b.attempt)
            WHERE b.active GROUP BY a.batch_id")?;
        for entry in q.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                (r.get::<_, u32>(1)?, r.get::<_, u64>(2)?),
            ))
        })? {
            let (batch, counts) = entry?;
            uses.insert(batch, counts);
        }
        let mut q=db.prepare("WITH visible AS (
            SELECT batch_id FROM batches WHERE open UNION SELECT batch_id FROM
              (SELECT batch_id FROM batches WHERE NOT open ORDER BY seq DESC LIMIT 12)
            UNION SELECT a.batch_id FROM runner_bookings k JOIN attempts a ON a.attempt_id=k.attempt WHERE k.active
          ) SELECT b.batch_id,b.priority,b.open,
            (SELECT count(*) FROM batch_members m WHERE m.batch_id=b.batch_id),
            max(0,coalesce(c.closed_ms,?1)-c.admitted_ms-c.focus_ms-
                  coalesce(max(0,coalesce(c.closed_ms,?1)-c.focused_since_ms),0))
            FROM visible v JOIN batches b USING(batch_id) LEFT JOIN monitor_clock c USING(batch_id)
            ORDER BY b.open DESC,b.priority DESC,b.batch_id IS ?2 DESC,b.seq")?;
        let mut rows = q.query(rusqlite::params![
            observed_unix_ms,
            focus.batch_id.as_ref().map(BatchId::as_str)
        ])?;
        let mut batches = Vec::new();
        while let Some(row) = rows.next()? {
            let id: BatchId = row.get::<_, String>(0)?.try_into()?;
            let open: bool = row.get(2)?;
            let (occupied_slots, running_attempts) = uses.remove(id.as_str()).unwrap_or_default();
            let completion = store.completion(&db, &id)?;
            let mut reason = completion.wait_reason;
            let mut left = completion.remaining_ms;
            if open && reason.as_deref() == Some("execution_pending") {
                match forecast.batch(engine, &db, &id, &hosts, completion.remaining_tests)? {
                    Ok(nanos) => {
                        left = Some(nanos.div_ceil(1_000_000));
                        reason = None;
                    }
                    Err(why) => reason = Some(why.to_owned()),
                }
            }
            // Completion already supplies an actual durable deadline for transfers.
            // Every displayed prediction uses this snapshot's single observation time.
            let finish = if open {
                left.map(|n| observed_unix_ms.saturating_add(n))
            } else {
                db.query_row("SELECT max(r.observed_at_ms) FROM winners w JOIN results r USING(attempt_id) WHERE w.batch_id=?",[id.as_str()],|r|r.get(0))?
            };
            batches.push(BatchView {
                batch_id: id,
                priority: row.get(1)?,
                open,
                total_tests: row.get(3)?,
                remaining_tests: completion.remaining_tests,
                running_attempts,
                occupied_slots,
                waiting_without_focus_ms: row.get(4)?,
                estimated_finish_unix_ms: finish,
                remaining_ms: left,
                wait_reason: reason,
            });
        }
        let mut q=db.prepare("SELECT generation,previous,batch_id,cause,at_ms FROM monitor_focus ORDER BY generation DESC LIMIT 32")?;
        let events = q
            .query_map([], |r| {
                Ok(FocusChange {
                    generation: r.get(0)?,
                    previous: r.get(1)?,
                    batch_id: r.get(2)?,
                    cause: r.get(3)?,
                    at_unix_ms: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Self {
            version,
            observed_unix_ms,
            focus,
            batches,
            hosts,
            events,
        })
    }
}
