//! Remote recording windows are measured on the runner. A server timestamp is never
//! used to cut an interval observed by pytest on a different Linux boot.
use crate::clock::{Clock, Interval};
use crate::profile::Policy;
use crate::{Error, Result};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::path::Path;

pub(super) const SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS trace_buffer_receipts(controller TEXT NOT NULL, token TEXT NOT NULL, data TEXT NOT NULL, PRIMARY KEY(controller,token));
    CREATE TABLE IF NOT EXISTS trace_policy(controller TEXT PRIMARY KEY,epoch INTEGER NOT NULL,domain TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS trace_sessions(leader TEXT PRIMARY KEY, controller TEXT NOT NULL, domain TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS trace_windows(controller TEXT NOT NULL, domain TEXT NOT NULL, run INTEGER NOT NULL,
        opened INTEGER NOT NULL, closed INTEGER, CHECK(closed IS NULL OR closed>=opened),
        PRIMARY KEY(controller,domain,run));
    CREATE INDEX IF NOT EXISTS trace_window_time ON trace_windows(controller,domain,opened);";

/// The caller holds the runner's immediate SQLite transaction. A delayed session
/// grant or a second authenticated channel cannot roll a newer policy back.
pub(super) fn apply(db: &Connection, policy: &Policy) -> Result<()> {
    if policy.controller.len() != 32
        || !policy.controller.bytes().all(|c| c.is_ascii_hexdigit())
        || policy.epoch > i64::MAX as u64
    {
        return Err(Error::Invalid("invalid trace policy".into()));
    }
    let previous: Option<(u64, String)> = db
        .prepare_cached("SELECT epoch,domain FROM trace_policy WHERE controller=?")?
        .query_row([&policy.controller], |row| Ok((row.get(0)?, row.get(1)?)))
        .optional()?;
    let clock = Clock::linux()?;
    if previous.as_ref().is_some_and(|(epoch, domain)| {
        *epoch > policy.epoch || (*epoch == policy.epoch && domain == clock.domain())
    }) {
        return Ok(());
    }
    let at = clock.now();
    // An offline runner changes its local recording only when the authenticated
    // policy arrives. Never invent windows for switches the runner did not see.
    db.execute(
        "UPDATE trace_windows SET closed=? WHERE controller=? AND domain=? AND closed IS NULL",
        params![at.nanos, policy.controller, at.domain],
    )?;
    if policy.epoch % 2 == 1 {
        db.execute(
            "INSERT INTO trace_windows(controller,domain,run,opened) VALUES(?,?,?,?)",
            params![
                policy.controller,
                at.domain,
                policy.epoch.div_ceil(2),
                at.nanos
            ],
        )?;
    }
    db.execute("INSERT INTO trace_policy VALUES(?,?,?) ON CONFLICT(controller) DO UPDATE SET epoch=excluded.epoch,domain=excluded.domain",
               params![policy.controller,policy.epoch,at.domain])?;
    Ok(())
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Slice {
    pub run: u64,
    #[serde(flatten)]
    pub interval: Interval,
    pub partial_start: bool,
    pub partial_end: bool,
}

pub(super) fn slices(db: &Connection, leader: &str, observed: &[Interval]) -> Result<Vec<Slice>> {
    let Some(first) = observed.first() else {
        return Ok(Vec::new());
    };
    let domain = &first.start.domain;
    let controller: Option<String> = db
        .prepare_cached("SELECT controller FROM trace_sessions WHERE leader=? AND domain=?")?
        .query_row(params![leader, domain], |r| r.get(0))
        .optional()?;
    match controller {
        Some(id) => clip(db, &id, domain, observed),
        None => Ok(Vec::new()),
    }
}

fn clip(
    db: &Connection,
    controller: &str,
    domain: &str,
    observed: &[Interval],
) -> Result<Vec<Slice>> {
    let low = observed.iter().map(|p| p.start.nanos).min().unwrap();
    let high = observed.iter().map(|p| p.end.nanos).max().unwrap();
    let mut windows = db.prepare_cached(
        "SELECT run,opened,closed FROM trace_windows WHERE controller=? AND domain=?
         AND opened<=? AND (closed IS NULL OR closed>?) ORDER BY opened",
    )?;
    let mut rows = windows.query(params![controller, domain, high, low])?;
    let mut parts = Vec::new();
    while let Some(row) = rows.next()? {
        let run = row.get(0)?;
        let opened: u64 = row.get(1)?;
        let closed: Option<u64> = row.get(2)?;
        for p in observed {
            let (a, b) = (p.start.nanos, p.end.nanos);
            if p.start.domain != domain
                || p.end.domain != domain
                || a > b
                || b < opened
                || (b == opened && a < b)
                || closed.is_some_and(|c| a >= c)
            {
                continue;
            }
            let mut interval = p.clone();
            interval.start.nanos = a.max(opened);
            interval.end.nanos = b.min(closed.unwrap_or(b));
            parts.push(Slice {
                run,
                partial_start: interval.start.nanos > a,
                partial_end: interval.end.nanos < b,
                interval,
            });
        }
    }
    Ok(parts)
}

#[derive(Debug, Serialize, Deserialize)]
pub struct BufferSample {
    #[serde(flatten)]
    pub part: Slice,
    pub payload_bytes: Option<u64>,
    pub buffer_bytes: Option<u64>,
}

// The transfer owns this observation until its payloads have been dropped. The
// runner records actual bytes read, including a short payload on cancellation.
pub(super) struct BufferObservation<'a> {
    root: &'a Path,
    controller: Option<&'a str>,
    token: &'a str,
    start: u64,
    pub received: Cell<u64>,
    pub buffered_at: Option<u64>,
    pub handed_off: bool,
}
impl<'a> BufferObservation<'a> {
    pub fn new(root: &'a Path, controller: Option<&'a str>, token: &'a str) -> Self {
        Self {
            root,
            controller,
            token,
            start: crate::clock::monotonic_nanos(),
            received: Cell::new(0),
            buffered_at: None,
            handed_off: false,
        }
    }
    fn samples(
        &self,
        db: &Connection,
        controller: &str,
        final_phase: &str,
    ) -> Result<Option<String>> {
        let clock = Clock::linux()?;
        let done = crate::clock::monotonic_nanos();
        let phase = |name: &str, a, b| Interval {
            phase: name.to_owned(),
            start: clock.at(a),
            end: clock.at(b),
        };
        let mut spans = vec![phase(
            "prefetch_receive",
            self.start,
            self.buffered_at.unwrap_or(done),
        )];
        if let Some(ready) = self.buffered_at {
            spans.push(phase("prefetch_resident", ready, done));
        }
        spans.push(phase(final_phase, done, done));
        let bytes = self.received.get();
        let samples: Vec<_> = clip(db, controller, clock.domain(), &spans)?
            .into_iter()
            .map(|part| {
                let (total, level) = match part.interval.phase.as_str() {
                    "prefetch_receive" => (
                        (!part.partial_start && !part.partial_end).then_some(bytes),
                        (!part.partial_end).then_some(bytes),
                    ),
                    "prefetch_resident" => (None, Some(bytes)),
                    _ => (Some(bytes), Some(0)),
                };
                BufferSample {
                    part,
                    payload_bytes: total,
                    buffer_bytes: level,
                }
            })
            .collect();
        Ok((!samples.is_empty())
            .then(|| serde_json::to_string(&samples))
            .transpose()?)
    }

    /// The writer publishes this receipt together with the claimed block.
    /// No second commit or post-acknowledgement channel lifetime is needed.
    pub(super) fn handoff(&self, db: &Connection) -> Result<Option<(String, String)>> {
        let Some(controller) = self.controller else {
            return Ok(None);
        };
        Ok(self
            .samples(db, controller, "prefetch_handoff")?
            .map(|data| (controller.to_owned(), data)))
    }

    fn discard(&self, controller: &str) -> Result<()> {
        // This agent has already negotiated the policy. Reuse its schema without
        // running schema upgrades on the release path of an ordinary preview.
        let db = Connection::open_with_flags(
            self.root.join("runner.sqlite3"),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )?;
        if let Some(data) = self.samples(&db, controller, "prefetch_discarded")? {
            super::writer::change(
                &db,
                super::writer::Change::Trace(controller.to_owned(), self.token.to_owned(), data),
            )?;
        }
        Ok(())
    }
}
impl Drop for BufferObservation<'_> {
    fn drop(&mut self) {
        if !self.handed_off
            && let Some(controller) = self.controller
            && let Err(error) = self.discard(controller)
        {
            eprintln!("optional prefetch trace: {error}");
        }
    }
}

pub(super) fn receipt(
    root: &Path,
    db: &Connection,
    controller: &str,
    token: &str,
) -> Result<Vec<BufferSample>> {
    super::prefetch::await_observation(root, token)?;
    let raw: Option<String> = db
        .prepare_cached("SELECT data FROM trace_buffer_receipts WHERE controller=? AND token=?")?
        .query_row(params![controller, token], |r| r.get(0))
        .optional()?;
    match raw {
        Some(json) => Ok(serde_json::from_str(&json)?),
        None => Ok(Vec::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replay_does_not_create_a_window_and_different_clocks_never_match() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(SCHEMA).unwrap();
        let controller = "0123456789abcdef0123456789abcdef".to_owned();
        for epoch in [1, 1, 2, 1, 3, 2, 3] {
            apply(
                &db,
                &Policy {
                    controller: controller.clone(),
                    epoch,
                },
            )
            .unwrap();
        }
        let epoch: u64 = db
            .query_row("SELECT epoch FROM trace_policy", [], |r| r.get(0))
            .unwrap();
        let count: u64 = db
            .query_row("SELECT count(*) FROM trace_windows", [], |r| r.get(0))
            .unwrap();
        assert_eq!((epoch, count), (3, 2));
        db.execute(
            "INSERT INTO trace_sessions SELECT 'job',controller,domain FROM trace_policy",
            [],
        )
        .unwrap();
        let clock = Clock::linux().unwrap();
        let p = Interval {
            phase: "call".into(),
            start: clock.at(0),
            end: clock.now(),
        };
        let parts = slices(&db, "job", std::slice::from_ref(&p)).unwrap();
        assert_eq!(parts.len(), 2);
        assert!(
            parts[0].partial_start
                && parts[0].partial_end
                && parts[1].partial_start
                && !parts[1].partial_end
        );
        db.execute("UPDATE trace_sessions SET domain='another-linux-boot'", [])
            .unwrap();
        assert!(slices(&db, "job", &[p]).unwrap().is_empty());
    }
}
