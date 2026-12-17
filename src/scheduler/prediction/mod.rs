//! Project the scheduler's host-dependent costs without consuming its live queues.
use super::planning::{Agenda, Available, history};
use super::{Engine, Program, Slot};
use crate::Result;
use crate::clock::Stamp;
use crate::domain::BatchId;
use crate::runner::HostStatus;
use rusqlite::{Connection, OptionalExtension};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(crate) struct Forecast {
    // Includes work on another batch and lingering bookings whose release is unknown.
    lanes: BTreeMap<Slot, Option<u64>>,
    logical: BTreeMap<String, BTreeMap<String, Option<u64>>>,
    gate: Option<u64>,
}

impl Forecast {
    pub fn observe(db: &Connection, now: &Stamp) -> Result<Self> {
        let mut f = Self {
            gate: Some(0),
            ..Default::default()
        };
        // Sort the few live slots. An ordered walk of the attempt primary
        // key would visit every completed booking for each status frame.
        let mut query=db.prepare("SELECT b.host,b.slot,a.batch_id,a.test_id,a.ready,c.profile,c.environment,
                w.attempt_id IS NOT NULL,b.attempt
            FROM runner_bookings b INDEXED BY runner_live LEFT JOIN runner_parts p ON p.leader=b.attempt
            JOIN attempts a ON a.attempt_id=coalesce(p.attempt,b.attempt) LEFT JOIN learning_context c ON c.attempt=a.attempt_id
            LEFT JOIN winners w ON w.batch_id=a.batch_id AND w.test_id=a.test_id
            WHERE b.active ORDER BY b.attempt,a.rowid")?;
        let mut rows = query.query([])?;
        let mut pending = Vec::new();
        let mut series = BTreeMap::<_, BTreeSet<String>>::new();
        while let Some(row) = rows.next()? {
            let slot: Slot = (row.get::<_, String>(0)?.try_into()?, row.get(1)?);
            let id: String = row.get(3)?;
            let key = row
                .get::<_, Option<String>>(5)?
                .zip(row.get::<_, Option<String>>(6)?)
                .map(|(class, env)| (slot.0.clone(), class, env));
            if let Some(key) = &key {
                series.entry(key.clone()).or_default().insert(id.clone());
            }
            let start: Stamp = serde_json::from_str(&row.get::<_, String>(4)?)?;
            pending.push((
                row.get::<_, String>(8)?,
                slot,
                row.get::<_, String>(2)?,
                id,
                start,
                key,
                row.get::<_, bool>(7)?,
            ));
        }
        let mut costs = BTreeMap::new();
        for (key, ids) in series {
            let samples = history(db, &serde_json::to_string(&ids)?, &key.0, &key.1, &key.2)?;
            costs.insert(key, samples);
        }
        let mut previous = String::new();
        let mut exec = Some(0_u64);
        let mut overhead = 0;
        let mut unfinished = false;
        for (leader, slot, batch, test, start, key, won) in pending {
            if previous != leader {
                previous = leader;
                exec = Some(0);
                overhead = 0;
                unfinished = false;
            }
            // One group shares startup and delivery. Later members' deadlines
            // also contain the executed work of their predecessors.
            let sample = key.as_ref().and_then(|k| costs[k].get(&test));
            exec = exec.zip(sample).map(|(a, b)| a.saturating_add(b.nanos));
            overhead = overhead.max(sample.and_then(|m| m.overhead).unwrap_or(0));
            let elapsed = if start.domain == now.domain {
                now.nanos.saturating_sub(start.nanos)
            } else {
                0
            };
            let left = exec.map(|n| n.saturating_add(overhead).saturating_sub(elapsed));
            // The last durable result can precede release. With no remaining work
            // its cleanup duration is unknown and cannot supply another batch a free lane.
            unfinished |= !won;
            f.lanes.insert(slot, if unfinished { left } else { None });
            if !won {
                f.logical
                    .entry(batch)
                    .or_default()
                    .entry(test)
                    .and_modify(|v| {
                        *v = match (*v, left) {
                            (Some(a), Some(b)) => Some(a.min(b)),
                            (a, b) => a.or(b),
                        }
                    })
                    .or_insert(left);
            }
        }
        let mut other=db.prepare("SELECT host,slot FROM collection_slots UNION SELECT host,slot FROM learning_replacements")?;
        for slot in other.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (host, worker) = slot?;
            f.lanes.entry((host.try_into()?, worker)).or_insert(None);
        }
        Ok(f)
    }

    pub fn batch(
        &mut self,
        engine: &Engine,
        db: &Connection,
        id: &BatchId,
        hosts: &[HostStatus],
        remaining: u64,
    ) -> Result<std::result::Result<u64, &'static str>> {
        let running = self.logical.get(id.as_str());
        let unfinished = running.map_or(0, BTreeMap::len) as u64;
        let running_end = running
            .into_iter()
            .flat_map(|m| m.values().copied())
            .try_fold(0_u64, |end, v| v.map(|n| end.max(n)));
        if remaining == unfinished {
            return Ok(running_end.ok_or("running_time_unknown"));
        }
        let Some(gate) = self.gate else {
            return Ok(Err("higher_priority_work"));
        };
        let raw: Option<String> = db
            .query_row(
                "SELECT program FROM prepared_batches WHERE batch_id=?",
                [id.as_str()],
                |r| r.get(0),
            )
            .optional()?;
        let Some(raw) = raw else {
            self.gate = None;
            return Ok(Err("awaiting_dispatch"));
        };
        let ready = hosts
            .iter()
            .filter(|h| h.status == "ready")
            .cloned()
            .collect::<Vec<_>>();
        if ready.is_empty() {
            self.gate = None;
            return Ok(Err(
                if hosts.iter().any(|h| {
                    h.status == "disk_reserve" || h.reason.as_deref() == Some("disk_reserve")
                }) {
                    "disk_reserve"
                } else {
                    "no_ready_runner"
                },
            ));
        }
        let program: Program = serde_json::from_str(&raw)?;
        let env = crate::learning::environment(&program.fingerprint)?;
        if !db.query_row(
            "SELECT EXISTS(SELECT 1 FROM learning_latest WHERE environment=?)",
            [env],
            |r| r.get::<_, bool>(0),
        )? {
            self.gate = None;
            return Ok(Err("missing_comparable_history"));
        }
        let mut occupied = Available::new();
        for host in &ready {
            occupied.entry(host.host.clone()).or_default();
        }
        for (host, worker) in self.lanes.keys() {
            occupied
                .entry(host.clone())
                .or_default()
                .insert(worker.clone());
        }
        let generation = db.query_row("SELECT generation FROM queue_focus", [], |r| r.get(0))?;
        let agenda = match Agenda::load(engine, db, id, generation, &program, &ready, &occupied) {
            Ok(agenda) => agenda,
            Err(crate::Error::Missing(_)) => {
                self.gate = None;
                return Ok(Err("awaiting_snapshot"));
            }
            Err(crate::Error::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => {
                self.gate = None;
                return Ok(Err("awaiting_snapshot"));
            }
            Err(other) => return Err(other),
        };
        let count = agenda
            .entries
            .iter()
            .map(|e| e.ids.len() as u64)
            .sum::<u64>();
        if unfinished.saturating_add(count) != remaining || count == 0 || !agenda.cold.is_empty() {
            self.gate = None;
            return Ok(Err(if agenda.cold.is_empty() {
                "awaiting_dispatch"
            } else {
                "missing_comparable_history"
            }));
        }
        let mut end = 0;
        let mut last_start = gate;
        for (lane, (slot, _)) in agenda.slots.iter().enumerate() {
            let Some((sum, last)) = agenda.schedule.queued_costs(lane) else {
                continue;
            };
            let Some(from) = self.lanes.get(slot).copied().unwrap_or(Some(0)) else {
                self.gate = None;
                return Ok(Err("slot_release_unknown"));
            };
            let finish = gate.max(from).saturating_add(sum);
            last_start = last_start.max(finish.saturating_sub(last));
            end = end.max(finish);
            self.lanes.insert(slot.clone(), Some(finish));
        }
        self.gate = Some(last_start);
        Ok(running_end
            .map(|v| v.max(end))
            .ok_or("running_time_unknown"))
    }
}
