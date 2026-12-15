//! Durable facts distinguish an unused grant, a live attempt and an acknowledged cleanup.
use super::{AgentReply, agent, sandbox};
use crate::domain::{Ack, AttemptKey, Finish, OccupancyId, Outcome, Runtime, Start, digest};
use crate::{Error, Result};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use std::fs::TryLockError;
use std::fs::{self, File};
use std::io::ErrorKind;
use std::path::Path;

pub const SCHEMA: &str =
    "CREATE TABLE IF NOT EXISTS revoked(attempt TEXT PRIMARY KEY,grant TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS cleanup_order(attempt TEXT PRIMARY KEY, acknowledged INTEGER NOT NULL);";

pub fn ensure_allowed(db: &Connection, grant: &Start) -> Result<()> {
    if db.query_row(
        "SELECT EXISTS(SELECT 1 FROM clean_grants WHERE attempt=?)",
        [grant.key.attempt_id.as_str()],
        |r| r.get::<_, bool>(0),
    )? {
        return Err(Error::Conflict("attempt was cleaned".into()));
    }
    let old: Option<String> = db
        .query_row(
            "SELECT grant FROM revoked WHERE attempt=?",
            [grant.key.attempt_id.as_str()],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(raw) = old {
        return Err(Error::Conflict(
            if serde_json::from_str::<Start>(&raw)? == *grant {
                "grant_revoked"
            } else {
                "different content for revoked grant"
            }
            .into(),
        ));
    }
    Ok(())
}

pub fn fence(db: &mut Connection, grant: &Start) -> Result<AgentReply> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let id = grant.key.attempt_id.as_str();
    let started: Option<String> = tx
        .query_row("SELECT grant FROM jobs WHERE attempt=?", [id], |r| r.get(0))
        .optional()?;
    let raw = serde_json::to_string(grant)?;
    if let Some(old) = started {
        if old != raw {
            return Err(Error::Conflict(
                "different content for accepted grant".into(),
            ));
        }
        return agent::inspect(&tx, &grant.key);
    }
    tx.execute(
        "INSERT OR IGNORE INTO revoked VALUES(?,?)",
        params![id, raw],
    )?;
    if tx.query_row("SELECT grant FROM revoked WHERE attempt=?", [id], |r| {
        r.get::<_, String>(0)
    })? != raw
    {
        return Err(Error::Conflict("different content for unused grant".into()));
    }
    tx.commit()?;
    Ok(AgentReply::Revoked {
        key: grant.key.clone(),
        occupancy: grant.occupancy_id.clone(),
    })
}

pub fn observe(root: &Path, db: &Connection, key: &AttemptKey, wait: bool) -> Result<AgentReply> {
    let (state, result) = agent::record(db, key)?;
    if state == "accepted" {
        return Ok(AgentReply::Attempt {
            state: "start_uncertain".into(),
            result: None,
        });
    }
    if state != "running" || result.is_some() {
        return agent::inspect(db, key);
    }
    let dir = agent::area(root, &super::session::leader_key(db, key)?);
    let (file, proves_process_exit) = match File::open(dir.join("execution.lock")) {
        Ok(file) => (file, true),
        Err(e) if e.kind() == ErrorKind::NotFound => {
            match File::open(dir.join("supervisor.lock")) {
                Ok(file) => (file, false),
                Err(e) if e.kind() == ErrorKind::NotFound => return agent::inspect(db, key),
                Err(e) => return Err(e.into()),
            }
        }
        Err(e) => return Err(e.into()),
    };
    if wait {
        file.lock_shared()?;
    } else {
        match file.try_lock_shared() {
            Ok(()) => (),
            Err(TryLockError::WouldBlock) => return agent::inspect(db, key),
            Err(TryLockError::Error(e)) => return Err(e.into()),
        }
    }
    let (state, result) = agent::record(db, key)?;
    if state == "running" && result.is_none() {
        if proves_process_exit {
            let mut artifacts = std::collections::BTreeMap::new();
            for name in ["stdout", "stderr"] {
                match agent::file_artifact(&agent::area(root, key).join(name)) {
                    Ok(object) => {
                        artifacts.insert(name.to_owned(), object);
                    }
                    Err(Error::Io(e)) if e.kind() == ErrorKind::NotFound => (),
                    Err(e) => return Err(e),
                }
            }
            let finish = Finish {
                key: key.clone(),
                outcome: Outcome::InfrastructureError,
                optional_artifacts: Default::default(),
                artifacts,
                runtime: Runtime::Incomplete {
                    lower_bound_nanos: 0,
                },
                phases: vec![],
                adapter_report: None,
                phase: Some("runner_recovery".into()),
                reason: Some("execution ended without a durable pytest outcome".into()),
            };
            db.execute("UPDATE jobs SET phase='finished',result=? WHERE attempt=? AND phase='running' AND result IS NULL",
                params![serde_json::to_string(&finish)?,key.attempt_id.as_str()])?;
            return agent::inspect(db, key);
        }
        // A legacy lease covered only the supervising process.
        return Ok(AgentReply::Attempt {
            state: "process_outcome_unknown".into(),
            result: None,
        });
    }
    agent::inspect(db, key)
}

pub fn clean_acknowledged(root: &Path, db: &mut Connection, reserve: u64) -> Result<u64> {
    let mut free = sandbox::free_bytes(root)?;
    if free >= reserve {
        return Ok(free);
    }
    let cleanup = {
        let mut stmt = db.prepare(
            "SELECT grant,ack,coalesce(result,payload) FROM jobs JOIN cleanup_order USING(attempt) LEFT JOIN session_omissions USING(attempt)
            WHERE phase IN ('cleanup','cleanup_failed') AND ack IS NOT NULL AND coalesce(result,payload) IS NOT NULL
            ORDER BY acknowledged,attempt",
        )?;
        stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?
    };
    for (raw, ack, result) in cleanup {
        let grant: Start = serde_json::from_str(&raw)?;
        if digest(result.as_bytes()) != ack {
            continue;
        }
        let confirmed = crate::domain::Ack {
            key: grant.key.clone(),
            binding_sha256: ack,
        };
        if release(root, db, &confirmed, &grant.occupancy_id).is_ok() {
            free = sandbox::free_bytes(root)?;
            if free >= reserve {
                break;
            }
        }
    }
    if free < reserve {
        return super::cache_space::reclaim(root, db, reserve);
    }
    Ok(free)
}
pub fn synced_removal(root: &Path, grant: &AttemptKey) -> Result<()> {
    remove_checked(&agent::area(root, grant))?;
    File::open(root)?.sync_all()?;
    Ok(())
}

fn remove_checked(path: &Path) -> Result<()> {
    match sandbox::remove_tree(path) {
        Ok(()) => (),
        Err(e) if e.kind() == ErrorKind::NotFound => (),
        Err(e) => return Err(e.into()),
    }
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
        Ok(_) => Err(Error::Conflict("cleanup_failed".into())),
    }
}

// The first grant also owns the shared namespace, its journal and its lease.
fn clean_member(root: &Path, key: &AttemptKey, keep_session: bool) -> Result<()> {
    if !keep_session {
        return synced_removal(root, key);
    }
    let dir = agent::area(root, key);
    for name in ["stdout", "stderr", "artifacts"] {
        remove_checked(&dir.join(name))?;
    }
    File::open(dir)?.sync_all()?;
    Ok(())
}

fn record_cleanup(db: &Connection, key: &AttemptKey, cleanup: Result<()>) -> Result<()> {
    if let Err(e) = cleanup {
        db.execute(
            "UPDATE jobs SET phase='cleanup_failed' WHERE attempt=? AND phase='cleanup'",
            [key.attempt_id.as_str()],
        )?;
        return Err(Error::Conflict(format!("cleanup_failed: {e}")));
    }
    Ok(())
}

pub(super) fn release(
    root: &Path,
    db: &mut Connection,
    ack: &Ack,
    occupancy: &OccupancyId,
) -> Result<AgentReply> {
    let slot: String = db.query_row(
        "SELECT slot FROM jobs WHERE attempt=?",
        [ack.key.attempt_id.as_str()],
        |r| r.get(0),
    )?;
    let locks = root.join("slot-locks");
    crate::service::create_state(&locks)?;
    let guard = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(locks.join(digest(slot.as_bytes())))?;
    guard.lock()?;
    // The slot lock serializes release and retries. File flushes must not own the
    // runner database writer while another slot is ready to persist its ACK.
    let (phase, result) = agent::record(db, &ack.key)?;
    let (own, acknowledged): (String, bool) = db.query_row(
        "SELECT occupancy,ack IS NOT NULL FROM jobs WHERE attempt=?",
        [ack.key.attempt_id.as_str()],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    if own != occupancy.as_str() {
        return Err(Error::Conflict("stale occupancy".into()));
    }
    let binding = if let Some(finish) = &result {
        digest(&serde_json::to_vec(finish)?)
    } else {
        super::session::omission(db, &ack.key)?
            .ok_or_else(|| Error::Conflict("result_pending".into()))?
            .binding()?
    };
    if binding != ack.binding_sha256 {
        return Err(Error::Conflict("unconfirmed result binding".into()));
    }
    if !acknowledged
        && let Some(finish) = &result
        && !finish.optional_artifacts.is_empty()
    {
        super::sidecar::preserve(root, finish)?;
    }
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let leader = super::session::leader_key(&tx, &ack.key)?;
    if phase != "released" {
        tx.execute(
            "UPDATE jobs SET phase='cleanup',ack=? WHERE attempt=?",
            params![ack.binding_sha256, ack.key.attempt_id.as_str()],
        )?;
        tx.execute(
            "INSERT OR IGNORE INTO cleanup_order VALUES(?,unixepoch('subsec')*1000)",
            [ack.key.attempt_id.as_str()],
        )?;
    }
    let outstanding: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM jobs WHERE (attempt=?1 OR leader=?1) AND ack IS NULL)",
        [leader.attempt_id.as_str()],
        |r| r.get(0),
    )?;
    tx.commit()?;
    if outstanding {
        record_cleanup(
            db,
            &ack.key,
            clean_member(root, &ack.key, ack.key == leader),
        )?;
        return Ok(AgentReply::Confirmed {
            occupancy: occupancy.clone(),
        });
    }
    let members = super::session::grants(db, leader.attempt_id.as_str())?;
    for member in &members {
        record_cleanup(db, &member.key, synced_removal(root, &member.key))?;
    }
    if let Some(first) = members.first() {
        super::bytecode::cleanup(root, &first.snapshot_id)?;
    }
    db.execute(
        "UPDATE jobs SET phase='released' WHERE occupancy=? AND ack IS NOT NULL",
        [occupancy.as_str()],
    )?;
    Ok(AgentReply::Released {
        occupancy: occupancy.clone(),
    })
}
