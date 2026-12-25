use crate::Result;
use crate::batch::Focus;
use crate::domain::BatchId;
use crate::progress::Completion;
use crate::runner::{
    HostStatus,
    transport::{RunnerView, Runners},
};
use crate::scheduler::{Engine, prediction::Forecast};
use crate::store::Store;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Status {
    #[serde(default)]
    pub database: crate::storage::health::DatabaseStats,
    pub version: u64,
    pub instance: String,
    pub server_pid: u32,
    pub observed_unix_ms: u64,
    pub focus: Focus,
    pub batches: Vec<BatchView>,
    pub hosts: Vec<RunnerView>,
    pub events: Vec<FocusChange>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<super::DetailPage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tests: Option<super::TestWindow>,
    pub transfers: crate::transfer::TransferStatus,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BatchView {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pytest: Option<super::PytestCounts>,
    pub batch_id: BatchId,
    pub priority: i64,
    pub open: bool,
    pub total_tests: u64,
    pub remaining_tests: u64,
    pub running_attempts: u64,
    pub occupied_slots: u32,
    pub cleanup_slots: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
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

struct Observation<'a> {
    version: u64,
    instance: &'a str,
    wall: u64,
    now: crate::clock::Stamp,
}
fn wall_time(db: &rusqlite::Connection) -> Result<u64> {
    Ok(db.query_row(
        "SELECT CAST(unixepoch('subsec')*1000 AS INTEGER)",
        [],
        |r| r.get(0),
    )?)
}
struct BatchForecast<'a> {
    db: &'a rusqlite::Connection,
    engine: &'a Engine,
    wall: u64,
    hosts: Vec<HostStatus>,
    forecast: Forecast,
}
impl<'a> BatchForecast<'a> {
    fn new(
        db: &'a rusqlite::Connection,
        engine: &'a Engine,
        wall: u64,
        now: &crate::clock::Stamp,
    ) -> Result<Self> {
        Ok(Self {
            db,
            engine,
            wall,
            hosts: Runners::inventory(db, None)?,
            forecast: Forecast::observe(db, now)?,
        })
    }
    fn project(&mut self, id: &BatchId, mut c: Completion) -> Result<Completion> {
        if c.wait_reason.as_deref() == Some("execution_pending") {
            match self
                .forecast
                .batch(self.engine, self.db, id, &self.hosts, c.remaining_tests)?
            {
                Ok(nanos) => {
                    let ms = nanos.div_ceil(1_000_000);
                    c.remaining_ms = Some(ms);
                    c.estimated_finish_unix_ms = Some(self.wall.saturating_add(ms));
                    c.wait_reason = None;
                }
                Err(reason) => c.wait_reason = Some(reason.into()),
            }
        }
        Ok(c)
    }
}
/// Apply the same ranked forecast as the monitor, inside the caller's read transaction.
/// Completed batches and pending uploads already carry their own durable or transfer deadline.
pub(crate) fn batch_completion(
    db: &rusqlite::Connection,
    store: &Store,
    engine: &Engine,
    id: &BatchId,
) -> Result<Completion> {
    let wall = wall_time(db)?;
    let own = store.completion(db, id, wall)?;
    if own.wait_reason.as_deref() != Some("execution_pending") {
        return Ok(own);
    }
    let mut forecast = BatchForecast::new(db, engine, wall, &store.clock.now())?;
    let mut query = db.prepare_cached(crate::flow::frontier::RANK)?;
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        let batch: BatchId = row.get::<_, String>(0)?.try_into()?;
        if batch == *id {
            return forecast.project(id, own);
        }
        forecast.project(&batch, store.completion(db, &batch, wall)?)?;
    }
    Ok(own)
}
impl Status {
    pub(super) fn observe(
        db: &rusqlite::Connection,
        store: &Store,
        engine: &Engine,
        version: u64,
        poll: bool,
        instance: &str,
    ) -> Result<Self> {
        let observed_unix_ms = wall_time(db)?;
        Self::at(
            db,
            store,
            engine,
            poll,
            Observation {
                version,
                instance,
                wall: observed_unix_ms,
                now: store.clock.now(),
            },
        )
    }
    fn at(
        db: &rusqlite::Connection,
        store: &Store,
        engine: &Engine,
        poll: bool,
        at: Observation<'_>,
    ) -> Result<Self> {
        let Observation {
            version,
            instance,
            wall: observed_unix_ms,
            now,
        } = at;
        let focus = crate::batch::read_focus(db)?;
        let mut forecast = BatchForecast::new(db, engine, observed_unix_ms, &now)?;
        let mut uses = BTreeMap::new();
        // Drive the join from live slots even when SQLite can group all past
        // attempts in batch order without a sort.
        let mut q=db.prepare("SELECT a.batch_id,count(DISTINCT b.attempt),count(*)-count(r.attempt_id)
            FROM runner_bookings b INDEXED BY runner_live CROSS JOIN attempts a ON a.attempt_id=b.attempt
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
                  coalesce(max(0,coalesce(c.closed_ms,?1)-c.focused_since_ms),0)),
            n.discoveries,n.invocations,n.retries,n.required,n.single_session,n.automatic,n.bundled_members,n.avoided
            FROM visible v JOIN batches b USING(batch_id) LEFT JOIN monitor_clock c USING(batch_id)
            LEFT JOIN pytest_counts n USING(batch_id)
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
            let completion = forecast.project(&id, store.completion(db, &id, observed_unix_ms)?)?;
            batches.push(BatchView {
                pytest: super::PytestCounts::read(row)?,
                batch_id: id,
                priority: row.get(1)?,
                open,
                total_tests: row.get(3)?,
                remaining_tests: completion.remaining_tests,
                running_attempts,
                occupied_slots,
                cleanup_slots: completion.occupied_after_completion,
                exit_code: completion.exit_code,
                waiting_without_focus_ms: row.get(4)?,
                estimated_finish_unix_ms: completion.estimated_finish_unix_ms,
                remaining_ms: completion.remaining_ms,
                wait_reason: completion.wait_reason,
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
            instance: instance.into(),
            server_pid: std::process::id(),
            observed_unix_ms,
            focus,
            batches,
            hosts: engine.runners.observed_hosts(db, &forecast.hosts, poll)?,
            events,
            detail: None,
            tests: None,
            transfers: store.transfers.status(),
            database: store.database_stats(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{clock::Clock, runner::transport::Runners};
    use rusqlite::params;
    use std::sync::Arc;

    #[test]
    fn replay_at_1458_predicts_each_batch_through_its_own_receipt_for_sparse_and_dense_history() {
        let home = tempfile::tempdir().unwrap();
        let store = Store::open(home.path()).unwrap();
        let clock = Clock::linux().unwrap();
        let runners = Arc::new(Runners::new(home.path(), store.clone()).unwrap());
        let engine = Engine::new(home.path(), store.clone(), runners, clock.clone()).unwrap();
        let stamp = clock.at(0);
        let raw = serde_json::to_string(&stamp).unwrap();
        // Keep all clock domains fixed so that neither test speed nor wall time can affect the oracle.
        let wall = 14 * 3_600_000 + 58 * 60_000;
        store.write(move |db|{
            let tx=db.transaction()?;
            for (id,minutes) in [("A",12),("B",4)] {
                tx.execute("INSERT INTO batches(batch_id,source,requested,snapshot,selection,priority,received) VALUES(?,'src','[]','snap','[]',1,?)",params![id,raw])?;
                tx.execute("INSERT INTO batch_work VALUES(?,1)",[id])?;
                tx.execute("INSERT INTO batch_members(batch_id,selector) VALUES(?,?)", [id,id])?;
                tx.execute("INSERT INTO test_proofs VALUES(?,'{}')",[id])?;
                tx.execute("INSERT INTO attempts(attempt_id,batch_id,test_id,start,received,ready) VALUES(?1,?1,?1,'{}',?2,?2)",params![id,raw])?;
                tx.execute("INSERT INTO runner_bookings VALUES(?1,?1,'worker-1',?1,'{}',1)",[id])?;
                tx.execute("INSERT INTO learning_context VALUES(?1,?1,?1,'model/','env',?2,1)",params![id,raw])?;
                tx.execute("INSERT INTO learning_latest(test,host,profile,environment,duration_ns,samples) VALUES(?1,?1,'model/','env',?2,1)",params![id,minutes as f64*60_000_000_000.0])?;
            }
            Ok(tx.commit()?)
        }).unwrap();
        let view = || {
            Status::at(
                &store.read().unwrap(),
                &store,
                &engine,
                false,
                Observation {
                    instance: "replay",
                    version: 7,
                    wall,
                    now: stamp.clone(),
                },
            )
            .unwrap()
        };
        let expected = || {
            let frame = view();
            for (id, minutes) in [("A", 12), ("B", 4)] {
                let b = frame
                    .batches
                    .iter()
                    .find(|b| b.batch_id.as_str() == id)
                    .unwrap();
                assert_eq!(
                    (
                        b.remaining_ms,
                        b.estimated_finish_unix_ms,
                        b.wait_reason.as_deref()
                    ),
                    (Some(minutes * 60_000), Some(wall + minutes * 60_000), None)
                );
                assert_eq!((b.running_attempts, b.occupied_slots), (1, 1));
            }
        };
        expected();
        store
            .write(|db| Ok(db.execute_batch("UPDATE learning_latest SET samples=90")?))
            .unwrap();
        expected();
        store
            .write(move |db| {
                Ok(db.execute_batch(
                    "UPDATE learning_context SET environment='other' WHERE attempt='A'",
                )?)
            })
            .unwrap();
        let unavailable = view();
        let a = unavailable
            .batches
            .iter()
            .find(|b| b.batch_id.as_str() == "A")
            .unwrap();
        assert_eq!(
            (
                a.remaining_ms,
                a.estimated_finish_unix_ms,
                a.wait_reason.as_deref()
            ),
            (None, None, Some("running_time_unknown"))
        );
        store
            .write(|db| {
                Ok(db.execute_batch(
                    "UPDATE learning_context SET environment='env' WHERE attempt='A'",
                )?)
            })
            .unwrap();
        expected();
        // A's current host has never timed this test. Only a *different*
        // test measured on both hosts may scale the reference runner's time.
        store.write(|db| {
            let reg=serde_json::json!({"host":"C","ssh":"operator@fixture","slots":1,"min_free_bytes":10000000000_u64,"known_hosts":"known_hosts","binary":"shardpacer","state":null});
            db.execute("INSERT INTO runner_hosts(host,registration,pins,mode,reason) VALUES('C',?,'','ready',NULL)",[reg.to_string()])?;
            db.execute_batch("INSERT INTO learning_hosts VALUES('C','model');
                UPDATE learning_latest SET host='C' WHERE test='A'")?;
            Ok(())
        }).unwrap();
        expected();
        store.write(|db|Ok(db.execute_batch(
           "INSERT INTO learning_latest VALUES('comparison','C','model/','env',10,1,1,1),('comparison','A','model/','env',15,1,2,2);
            INSERT INTO learning_latest VALUES('A','C','old/','env',1,1,3,3);")?)).unwrap();
        let projected = view();
        let eta = projected
            .batches
            .iter()
            .find(|b| b.batch_id.as_str() == "A")
            .unwrap();
        assert_eq!(eta.remaining_ms, Some(18 * 60_000));
        assert_eq!(eta.estimated_finish_unix_ms, Some(wall + 18 * 60_000));
        assert_eq!(
            store
                .read()
                .unwrap()
                .query_row(
                    "SELECT count(*) FROM learning_latest WHERE test='A' AND host='A'",
                    [],
                    |r| r.get::<_, usize>(0)
                )
                .unwrap(),
            0
        );
        store
            .write(|db| {
                Ok(db.execute_batch(
            "INSERT INTO learning_latest VALUES('A','A','model/','env',720000000000,1,4,4);")?)
            })
            .unwrap();
        expected();
        store
            .write(|db| {
                Ok(db.execute_batch(
                    "DELETE FROM learning_latest WHERE host='C' OR test='comparison';
            DELETE FROM learning_hosts WHERE host='C';
            DELETE FROM runner_hosts WHERE host='C';",
                )?)
            })
            .unwrap();
        // Disk pressure blocks the queued A. B has already started and keeps its own deadline.
        store.write(|db| {
            let reg=serde_json::json!({"host":"A","ssh":"operator@fixture","slots":1,"min_free_bytes":10000000000_u64,"known_hosts":"known_hosts","binary":"shardpacer","state":null});
            db.execute("INSERT INTO runner_hosts(host,registration,pins,mode,reason) VALUES('A',?,'','disk_reserve','disk_reserve')",[reg.to_string()])?;
            db.execute("INSERT INTO prepared_batches VALUES('A','{}')",[])?;
            db.execute("UPDATE runner_bookings SET active=0 WHERE attempt='A'",[])?;
            Ok(())
        }).unwrap();
        let unavailable = view();
        let a = unavailable
            .batches
            .iter()
            .find(|b| b.batch_id.as_str() == "A")
            .unwrap();
        assert_eq!(
            (
                a.remaining_ms,
                a.estimated_finish_unix_ms,
                a.wait_reason.as_deref()
            ),
            (None, None, Some("disk_reserve"))
        );
        assert_eq!(unavailable.hosts[0].min_free_disk_bytes, 10_000_000_000);
        assert_ne!(unavailable.hosts[0].packet_limit_bytes, 10_000_000_000);
        assert_eq!(
            unavailable
                .batches
                .iter()
                .find(|b| b.batch_id.as_str() == "B")
                .unwrap()
                .remaining_ms,
            Some(240_000)
        );
        store.write(|db|Ok(db.execute_batch("UPDATE runner_hosts SET mode='ready',reason=NULL; UPDATE runner_bookings SET active=1 WHERE attempt='A'")?)).unwrap();
        expected();
    }
}
