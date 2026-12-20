//! Durable facts distinguish an unused grant, a live attempt and an acknowledged cleanup.
use super::writer::{self, Change};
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

// A stable inode per slot keeps lock files bounded. This lease is separate
// from execution.lock (a process can be lost before its directory exists).
fn handoff_file(root: &Path, grant: &Start) -> Result<File> {
    let locks = root.join("slot-locks");
    crate::service::create_state(&locks)?;
    let slot = digest(grant.worker_id.as_str().as_bytes());
    Ok(File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(locks.join(format!("start-{slot}")))?)
}

pub(super) fn handoff(root: &Path, grant: &Start) -> Result<File> {
    let file = handoff_file(root, grant)?;
    file.lock_shared()?;
    Ok(file)
}

pub fn fence(db: &mut Connection, grant: &Start) -> Result<AgentReply> {
    let dir = db
        .path()
        .and_then(|path| Path::new(path).parent())
        .ok_or_else(|| Error::Invalid("runner state path".into()))?
        .to_owned();
    let root = dir.as_path();
    for cleaned in [false, true] {
        let reply = if writer::remote(db) {
            writer::call(db, Change::Fence(Box::new(grant.clone()), cleaned))?
        } else {
            fence_db(root, db, grant, cleaned)?
        };
        if let Some(reply) = reply {
            return Ok(reply);
        }
        // Revocation has committed. No supervisor can enter running now.
        // Perform disk work outside the SQLite writer. A crash or I/O error
        // leaves the booking in revoking for an idempotent retry.
        for member in super::session::grants(db, grant.key.attempt_id.as_str())? {
            remove_checked(&agent::area(root, &member.key))?;
        }
        File::open(root)?.sync_all()?;
    }
    Err(Error::Conflict("unconfirmed runner cleanup".into()))
}

pub(super) fn fence_db(
    root: &Path,
    db: &mut Connection,
    grant: &Start,
    cleaned: bool,
) -> Result<Option<AgentReply>> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let id = grant.key.attempt_id.as_str();
    let started: Option<(String, String, bool)> = tx
        .query_row(
            "SELECT original,phase,leader IS NULL FROM full_jobs WHERE attempt=?",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let raw = serde_json::to_string(grant)?;
    if let Some((old, phase, leader)) = started {
        if serde_json::from_str::<Start>(&old)? != *grant {
            return Err(Error::Conflict(
                "different content for accepted grant".into(),
            ));
        }
        if !leader || !matches!(phase.as_str(), "accepted" | "revoking") {
            return agent::inspect(&tx, &grant.key).map(Some);
        }
        if phase == "accepted" {
            let lease = handoff_file(root, grant)?;
            match lease.try_lock() {
                Ok(()) => (),
                Err(TryLockError::WouldBlock) => {
                    return Ok(Some(AgentReply::Attempt {
                        state: "start_uncertain".into(),
                        result: None,
                    }));
                }
                Err(TryLockError::Error(e)) => return Err(e.into()),
            }
            // Running and revocation are mutually exclusive whole-unit transitions.
            let members: i64 = tx.query_row(
                "SELECT count(*) FROM jobs WHERE occupancy=?",
                [grant.occupancy_id.as_str()],
                |r| r.get(0),
            )?;
            let n=tx.execute("UPDATE jobs SET phase='revoking' WHERE (attempt=?1 OR leader=?1) AND occupancy=?2 AND phase='accepted' AND result IS NULL AND ack IS NULL",params![id,grant.occupancy_id.as_str()])?;
            if n == 0 || n as i64 != members {
                return Err(Error::Conflict(
                    "incomplete or already started session".into(),
                ));
            }
            tx.commit()?;
            return Ok(None);
        }
        if !cleaned {
            return Ok(None);
        }
        // Retain a fence for every member, including attempts replayed outside
        // their original group. Only the leader needs the complete manifest.
        tx.execute("INSERT INTO revoked SELECT attempt,grant FROM jobs WHERE leader=? AND phase='revoking'",[id])?;
        tx.execute("DELETE FROM abort_requests WHERE attempt IN (SELECT attempt FROM jobs WHERE occupancy=?)",[grant.occupancy_id.as_str()])?;
        tx.execute("DELETE FROM session_env WHERE leader=?", [id])?;
        tx.execute("DELETE FROM trace_sessions WHERE leader=?", [id])?;
        tx.execute(
            "DELETE FROM claimed_blocks WHERE occupancy=?",
            [grant.occupancy_id.as_str()],
        )?;
        tx.execute(
            "DELETE FROM jobs WHERE occupancy=? AND phase='revoking'",
            [grant.occupancy_id.as_str()],
        )?;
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
    Ok(Some(AgentReply::Revoked {
        key: grant.key.clone(),
        occupancy: grant.occupancy_id.clone(),
    }))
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
            let pending = agent::area(root, key).join("sealed-result.json");
            let raw = match fs::read_to_string(pending) {
                Ok(text) => {
                    let stored: Finish = serde_json::from_str(&text)?;
                    if stored.key != *key {
                        return Err(Error::Conflict("pending result identity".into()));
                    }
                    text
                }
                Err(e) if e.kind() == ErrorKind::NotFound => serde_json::to_string(&finish)?,
                Err(e) => return Err(e.into()),
            };
            writer::change(
                db,
                Change::Finish {
                    attempt: key.attempt_id.as_str().into(),
                    raw,
                    only_running: true,
                },
            )?;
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
        writer::change(db, Change::CleanupFailed(key.attempt_id.as_str().into()))?;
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
    if phase == "released" {
        let valid = db.query_row(
            "SELECT ack=? FROM jobs WHERE attempt=?",
            params![ack.binding_sha256, ack.key.attempt_id.as_str()],
            |r| r.get::<_, bool>(0),
        )?;
        if !valid {
            return Err(Error::Conflict("unconfirmed result binding".into()));
        }
        return Ok(AgentReply::Released {
            occupancy: occupancy.clone(),
        });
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
    let (leader, outstanding) = if writer::remote(db) {
        writer::call(db, Change::Ack(ack.clone(), occupancy.clone()))?
    } else {
        acknowledge(db, ack, occupancy)?
    };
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
    writer::change(db, Change::Released(occupancy.clone()))?;
    Ok(AgentReply::Released {
        occupancy: occupancy.clone(),
    })
}

pub(super) fn acknowledge(
    db: &mut Connection,
    ack: &Ack,
    occupancy: &OccupancyId,
) -> Result<(AttemptKey, bool)> {
    let (phase, _) = agent::record(db, &ack.key)?;
    if !db.query_row(
        "SELECT occupancy=? AND (ack IS NULL OR ack=?) FROM jobs WHERE attempt=?",
        params![
            occupancy.as_str(),
            ack.binding_sha256,
            ack.key.attempt_id.as_str()
        ],
        |row| row.get::<_, bool>(0),
    )? {
        return Err(Error::Conflict("stale occupancy or ACK".into()));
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
    Ok((leader, outstanding))
}
pub(super) fn retire(db: &Connection, occupancy: &OccupancyId) -> Result<usize> {
    let tx = db.unchecked_transaction()?;
    let id = [occupancy.as_str()];
    if tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM jobs WHERE occupancy=? AND ack IS NULL)",
        id,
        |r| r.get::<_, bool>(0),
    )? {
        return Err(Error::Conflict("outstanding member".into()));
    }
    super::session::release_job(&tx, occupancy.as_str())?;
    for statement in [
        "DELETE FROM session_env WHERE leader IN (SELECT attempt FROM jobs WHERE occupancy=?)",
        "DELETE FROM cleanup_order WHERE attempt IN (SELECT attempt FROM jobs WHERE occupancy=?)",
        "DELETE FROM abort_requests WHERE attempt IN (SELECT attempt FROM jobs WHERE occupancy=?)",
        "DELETE FROM claimed_blocks WHERE occupancy=?",
    ] {
        tx.execute(statement, id)?;
    }
    // The receipt and identity fence make a duplicate ACK safe. Preserve the
    // optional-artifact declaration until the spool has been collected.
    let n=tx.execute("UPDATE jobs SET phase='released',result=CASE WHEN json_array_length(result,'$.optional_artifacts')>0 THEN result ELSE NULL END WHERE occupancy=? AND ack IS NOT NULL",id)?;
    tx.commit()?;
    Ok(n)
}
