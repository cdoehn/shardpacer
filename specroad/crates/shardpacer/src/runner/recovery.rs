//! Durable facts distinguish an unused grant, a live attempt and an acknowledged cleanup.
use super::{AgentReply, agent, sandbox};
use crate::domain::{Ack, AttemptKey, OccupancyId, Start, digest};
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
    let file = match File::open(
        agent::area(root, &super::session::leader_key(db, key)?).join("supervisor.lock"),
    ) {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::NotFound => return agent::inspect(db, key),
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
        // Loss of the supervisor cannot prove where a test stopped. Keep its booking
        // and any original files until an authoritative outcome can be recovered.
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
    Ok(free)
}
pub fn synced_removal(root: &Path, grant: &AttemptKey) -> Result<()> {
    let path = agent::area(root, grant);
    match sandbox::remove_tree(&path) {
        Ok(()) => (),
        Err(e) if e.kind() == ErrorKind::NotFound => (),
        Err(e) => return Err(e.into()),
    }
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == ErrorKind::NotFound => (),
        Err(e) => return Err(e.into()),
        Ok(_) => return Err(Error::Conflict("cleanup_failed".into())),
    }
    File::open(root)?.sync_all()?;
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
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let (phase, result) = agent::record(&tx, &ack.key)?;
    let own: String = tx.query_row(
        "SELECT occupancy FROM jobs WHERE attempt=?",
        [ack.key.attempt_id.as_str()],
        |r| r.get(0),
    )?;
    if own != occupancy.as_str() {
        return Err(Error::Conflict("stale occupancy".into()));
    }
    let binding = if let Some(finish) = result {
        digest(&serde_json::to_vec(&finish)?)
    } else {
        super::session::omission(&tx, &ack.key)?
            .ok_or_else(|| Error::Conflict("result_pending".into()))?
            .binding()?
    };
    if binding != ack.binding_sha256 {
        return Err(Error::Conflict("unconfirmed result binding".into()));
    }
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
        if ack.key != leader {
            synced_removal(root, &ack.key)?;
        }
        return Ok(AgentReply::Confirmed {
            occupancy: occupancy.clone(),
        });
    }
    for member in super::session::grants(db, leader.attempt_id.as_str())? {
        if let Err(e) = synced_removal(root, &member.key) {
            db.execute(
                "UPDATE jobs SET phase='cleanup_failed' WHERE attempt=? AND phase='cleanup'",
                [member.key.attempt_id.as_str()],
            )?;
            return Err(Error::Conflict(format!("cleanup_failed: {e}")));
        }
    }
    db.execute(
        "UPDATE jobs SET phase='released' WHERE occupancy=? AND ack IS NOT NULL",
        [occupancy.as_str()],
    )?;
    Ok(AgentReply::Released {
        occupancy: occupancy.clone(),
    })
}
