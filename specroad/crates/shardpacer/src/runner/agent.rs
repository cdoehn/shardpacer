use super::{AgentReply, Job, Operation, sandbox};
use crate::domain::*;
use crate::{Error, Result, protocol};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

fn database(root: &Path) -> Result<Connection> {
    crate::service::create_state(root)?;
    let db = Connection::open(root.join("runner.sqlite3"))?;
    db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;
        CREATE TABLE IF NOT EXISTS settings(id INTEGER PRIMARY KEY CHECK(id=1), draining INTEGER NOT NULL);
        INSERT OR IGNORE INTO settings VALUES(1,0);
        CREATE TABLE IF NOT EXISTS jobs(attempt TEXT PRIMARY KEY, occupancy TEXT NOT NULL UNIQUE,
          slot TEXT NOT NULL, grant TEXT NOT NULL, job TEXT NOT NULL, phase TEXT NOT NULL, result TEXT, ack TEXT);
        CREATE UNIQUE INDEX IF NOT EXISTS active_slot ON jobs(slot) WHERE phase!='released';")?;
    Ok(db)
}

fn area(root: &Path, key: &AttemptKey) -> PathBuf {
    root.join(format!(
        "attempt-{}",
        digest(key.attempt_id.as_str().as_bytes())
    ))
}

fn file_artifact(path: &Path) -> Result<Artifact> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let length = std::io::copy(&mut file, &mut hasher)?;
    Ok(Artifact {
        sha256: format!("{:x}", hasher.finalize()),
        length,
    })
}

fn prepare_source(checkout: &Path, destination: &Path, identity: &TestIdentity) -> Result<()> {
    let source = fs::canonicalize(checkout)?;
    fs::create_dir(destination)?;
    for (name, expected) in &identity.manifest {
        let rel = Path::new(name);
        if !rel.components().all(|c| matches!(c, Component::Normal(_))) {
            return Err(Error::Invalid("invalid path in snapshot".into()));
        }
        let path = fs::canonicalize(source.join(rel))?;
        if !path.starts_with(&source) || !path.is_file() {
            return Err(Error::Invalid(format!(
                "snapshot member is not a regular input: {name}"
            )));
        }
        let target = destination.join(rel);
        fs::create_dir_all(target.parent().unwrap())?;
        fs::copy(path, &target)?;
        if file_artifact(&target)?.sha256 != *expected {
            return Err(Error::Conflict(format!("snapshot content changed: {name}")));
        }
    }
    Ok(())
}

pub fn dispatch(root: &Path, operation: Operation, out: &mut impl Write) -> Result<()> {
    let mut db = database(root)?;
    let response = match operation {
        Operation::Check => {
            let occupied = db.query_row(
                "SELECT count(*) FROM jobs WHERE phase!='released'",
                [],
                |r| r.get(0),
            )?;
            let isolation = sandbox::probe(root);
            AgentReply::Capacity {
                occupied,
                free_bytes: sandbox::free_bytes(root).unwrap_or(0),
                isolation: isolation.is_ok(),
                reason: isolation.err().map(|e| e.to_string()),
            }
        }
        Operation::Enable | Operation::Drain => {
            let draining = matches!(operation, Operation::Drain);
            db.execute("UPDATE settings SET draining=? WHERE id=1", [draining])?;
            let occupied = db.query_row(
                "SELECT count(*) FROM jobs WHERE phase!='released'",
                [],
                |r| r.get(0),
            )?;
            AgentReply::Capacity {
                occupied,
                free_bytes: sandbox::free_bytes(root)?,
                isolation: true,
                reason: None,
            }
        }
        Operation::Start {
            grant,
            job,
            slots,
            reserve,
        } => accept(root, &mut db, &grant, &job, slots, reserve)?,
        Operation::Inspect { key, wait } => {
            if wait && record(&db, &key)?.0 == "running" {
                // A supervisor holds this exclusive lock until its final SQLite commit.
                let lease = File::open(area(root, &key).join("supervisor.lock"))?;
                lease.lock_shared()?;
            }
            inspect(&db, &key)?
        }
        Operation::Fetch { key, name } => {
            let (_, result) = record(&db, &key)?;
            let finish = result.ok_or_else(|| Error::Conflict("result_pending".into()))?;
            let object = finish
                .artifacts
                .get(&name)
                .ok_or_else(|| Error::Missing("artifact".into()))?;
            let path = artifact_path(&area(root, &key), &name)?;
            let mut file = File::open(path)?;
            protocol::write(out, &AgentReply::Bytes(object.clone()))?;
            std::io::copy(&mut file, out)?;
            out.flush()?;
            return Ok(());
        }
        Operation::Confirm { ack, occupancy } => release(root, &mut db, &ack, &occupancy)?,
    };
    protocol::write(out, &response)
}

fn artifact_path(area: &Path, name: &str) -> Result<PathBuf> {
    match name {
        "stdout" | "stderr" => Ok(area.join(name)),
        n if Path::new(n).components().count() == 1
            && matches!(Path::new(n).components().next(), Some(Component::Normal(_))) =>
        {
            let path = area.join("artifacts").join(n);
            if !fs::symlink_metadata(&path)?.is_file() {
                return Err(Error::Invalid("invalid artifact type".into()));
            }
            Ok(path)
        }
        _ => Err(Error::Invalid("invalid artifact name".into())),
    }
}

fn record(db: &Connection, key: &AttemptKey) -> Result<(String, Option<Finish>)> {
    let row: Option<(String, String, Option<String>)> = db
        .query_row(
            "SELECT grant,phase,result FROM jobs WHERE attempt=?",
            [key.attempt_id.as_str()],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let (grant, phase, result) = row.ok_or_else(|| Error::Missing("runner attempt".into()))?;
    if serde_json::from_str::<Start>(&grant)?.key != *key {
        return Err(Error::Conflict("attempt identity".into()));
    }
    Ok((phase, result.map(|s| serde_json::from_str(&s)).transpose()?))
}
fn inspect(db: &Connection, key: &AttemptKey) -> Result<AgentReply> {
    let (state, result) = record(db, key)?;
    Ok(AgentReply::Attempt {
        state,
        result: result.map(Box::new),
    })
}

fn accept(
    root: &Path,
    db: &mut Connection,
    grant: &Start,
    job: &Job,
    slots: u32,
    reserve: u64,
) -> Result<AgentReply> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let key = &grant.key;
    let raw = serde_json::to_string(grant)?;
    let job_json = serde_json::to_string(job)?;
    let previous: Option<(String, String)> = tx
        .query_row(
            "SELECT grant,job FROM jobs WHERE attempt=?",
            [key.attempt_id.as_str()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if let Some((old, old_job)) = previous {
        if old != raw || old_job != job_json {
            return Err(Error::Conflict("different content for runner start".into()));
        }
        return inspect(&tx, key);
    }
    if key.test_id != grant.identity.id()? || grant.selector.is_none() {
        return Err(Error::Invalid("invalid runner start".into()));
    }
    let draining: bool =
        tx.query_row("SELECT draining FROM settings WHERE id=1", [], |r| r.get(0))?;
    let occupied: u32 = tx.query_row(
        "SELECT count(*) FROM jobs WHERE phase!='released'",
        [],
        |r| r.get(0),
    )?;
    if draining || occupied >= slots {
        return Err(Error::Conflict("runner_capacity_or_draining".into()));
    }
    if sandbox::free_bytes(root)? < reserve {
        return Err(Error::Conflict("disk_reserve".into()));
    }
    tx.execute(
        "INSERT INTO jobs(attempt,occupancy,slot,grant,job,phase) VALUES(?,?,?,?,?,'accepted')",
        params![
            key.attempt_id.as_str(),
            grant.occupancy_id.as_str(),
            grant.worker_id.as_str(),
            raw,
            job_json
        ],
    )?;
    tx.commit()?;
    let child = Command::new(std::env::current_exe()?)
        .arg("runner-supervise")
        .arg(root)
        .arg("--")
        .arg(key.attempt_id.as_str())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(e) => {
            store_failure(db, grant, "spawn", &e.to_string())?;
            return inspect(db, key);
        }
    };
    let mut ready = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut ready)?;
    if ready.trim_end() != "READY" {
        let status = child.wait()?;
        if record(db, key)?.1.is_none() {
            store_failure(db, grant, "runner_start", &format!("supervisor {status}"))?;
        }
    } else {
        std::thread::spawn(move || child.wait());
    }
    inspect(db, key)
}

fn store_failure(db: &Connection, grant: &Start, phase: &str, reason: &str) -> Result<()> {
    let finish = Finish {
        key: grant.key.clone(),
        outcome: Outcome::InfrastructureError,
        artifacts: Default::default(),
        runtime: Runtime::Incomplete {
            lower_bound_nanos: 0,
        },
        phases: vec![],
        phase: Some(phase.into()),
        reason: Some(reason.into()),
    };
    db.execute(
        "UPDATE jobs SET phase='finished',result=? WHERE attempt=? AND result IS NULL",
        params![
            serde_json::to_string(&finish)?,
            grant.key.attempt_id.as_str()
        ],
    )?;
    Ok(())
}

pub fn supervise(root: &Path, attempt: &str) -> Result<()> {
    rustix::process::setsid().map_err(std::io::Error::from)?;
    let db = database(root)?;
    let (raw, job): (String, String) = db.query_row(
        "SELECT grant,job FROM jobs WHERE attempt=? AND phase='accepted'",
        [attempt],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let grant: Start = serde_json::from_str(&raw)?;
    let job: Job = serde_json::from_str(&job)?;
    let dir = area(root, &grant.key);
    let outcome = (|| -> Result<()> {
        sandbox::create(&dir)?;
        let lease = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(dir.join("supervisor.lock"))?;
        lease.lock()?;
        let n = db.execute(
            "UPDATE jobs SET phase='running' WHERE attempt=? AND phase='accepted'",
            [attempt],
        )?;
        if n != 1 {
            return Err(Error::Conflict("grant is no longer available".into()));
        }
        println!("READY");
        std::io::stdout().flush()?;
        let source = dir.join("source");
        prepare_source(&job.checkout, &source, &grant.identity)?;
        let mut cmd = sandbox::command(&dir, &source)?;
        sandbox::bind_interpreter(&mut cmd, &job.python)?;
        let start = Instant::now();
        let status = cmd
            .args(["--remount-ro", "/", "--"])
            .arg(&job.python)
            .args(["-m", "pytest", "--"])
            .arg(grant.selector.as_ref().unwrap())
            .stdin(Stdio::null())
            .stdout(File::create(dir.join("stdout"))?)
            .stderr(File::create(dir.join("stderr"))?)
            .status()?;
        let nanos = u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX);
        let mut files = std::collections::BTreeMap::new();
        for name in grant
            .required
            .iter()
            .map(String::as_str)
            .chain(["stdout", "stderr"])
        {
            files.insert(
                name.to_string(),
                file_artifact(&artifact_path(&dir, name)?)?,
            );
        }
        let (outcome, reason) = match status.code() {
            Some(0) => (Outcome::Passed, None),
            Some(1) => (Outcome::Failed, None),
            _ => (
                Outcome::InfrastructureError,
                Some(format!("pytest execution {status}")),
            ),
        };
        let finish = Finish {
            key: grant.key.clone(),
            outcome,
            artifacts: files,
            runtime: if outcome.is_test_result() {
                Runtime::Measured { nanos }
            } else {
                Runtime::Incomplete {
                    lower_bound_nanos: nanos,
                }
            },
            phases: vec![],
            phase: reason.as_ref().map(|_| "execution".into()),
            reason,
        };
        db.execute(
            "UPDATE jobs SET phase='finished',result=? WHERE attempt=?",
            params![serde_json::to_string(&finish)?, attempt],
        )?;
        Ok(())
    })();
    if let Err(e) = outcome {
        store_failure(&db, &grant, "runner_execution", &e.to_string())?;
    }
    Ok(())
}

fn release(
    root: &Path,
    db: &mut Connection,
    ack: &Ack,
    occupancy: &OccupancyId,
) -> Result<AgentReply> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let (phase, result) = record(&tx, &ack.key)?;
    let own: String = tx.query_row(
        "SELECT occupancy FROM jobs WHERE attempt=?",
        [ack.key.attempt_id.as_str()],
        |r| r.get(0),
    )?;
    if own != occupancy.as_str() {
        return Err(Error::Conflict("stale occupancy".into()));
    }
    let finish = result.ok_or_else(|| Error::Conflict("result_pending".into()))?;
    if digest(&serde_json::to_vec(&finish)?) != ack.binding_sha256 {
        return Err(Error::Conflict("unconfirmed result binding".into()));
    }
    if phase != "released" {
        tx.execute(
            "UPDATE jobs SET phase='cleanup',ack=? WHERE attempt=?",
            params![ack.binding_sha256, ack.key.attempt_id.as_str()],
        )?;
        tx.commit()?;
        let dir = area(root, &ack.key);
        match sandbox::remove_tree(&dir) {
            Ok(()) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => {
                db.execute(
                    "UPDATE jobs SET phase='cleanup_failed' WHERE attempt=?",
                    [ack.key.attempt_id.as_str()],
                )?;
                return Err(e.into());
            }
        }
        if dir.try_exists()? {
            return Err(Error::Conflict("cleanup_failed".into()));
        }
        db.execute(
            "UPDATE jobs SET phase='released' WHERE attempt=? AND occupancy=? AND ack=?",
            params![ack.key.attempt_id.as_str(), own, ack.binding_sha256],
        )?;
    }
    Ok(AgentReply::Released {
        occupancy: occupancy.clone(),
    })
}

pub fn serve(root: &Path) -> Result<()> {
    let mut input = BufReader::new(std::io::stdin().lock());
    let mut out = std::io::stdout().lock();
    while let Some(op) = protocol::read(&mut input)? {
        if let Err(e) = dispatch(root, op, &mut out) {
            protocol::write(
                &mut out,
                &AgentReply::Failure {
                    message: e.to_string(),
                },
            )?;
        }
    }
    Ok(())
}
