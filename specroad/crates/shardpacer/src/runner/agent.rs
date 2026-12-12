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
    db.execute_batch(super::recovery::SCHEMA)?;
    Ok(db)
}

pub(super) fn area(root: &Path, key: &AttemptKey) -> PathBuf {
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
        Operation::Inspect { key, wait } => super::recovery::observe(root, &db, &key, wait)?,
        Operation::Fence { grant } => super::recovery::fence(&mut db, &grant)?,
        Operation::Disk { reserve } => AgentReply::Disk {
            free_bytes: super::recovery::clean_acknowledged(root, &mut db, reserve)?,
        },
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

pub(super) fn record(db: &Connection, key: &AttemptKey) -> Result<(String, Option<Finish>)> {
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
pub(super) fn inspect(db: &Connection, key: &AttemptKey) -> Result<AgentReply> {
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
    super::recovery::ensure_allowed(&tx, grant)?;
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

fn record_error(db: &Connection, grant: &Start, phase: &str, error: &Error) -> Result<()> {
    let reason = match error {
        Error::Io(io) if io.kind() == std::io::ErrorKind::StorageFull => format!("ENOSPC: {io}"),
        _ => error.to_string(),
    };
    store_failure(db, grant, phase, &reason)
}

/// Executed inside the proved namespace. Only this process can acknowledge successful entry.
pub fn exec_pytest(python: &Path, selector: &str) -> Result<()> {
    use std::os::unix::process::CommandExt;
    fs::write("/run/shardpacer-entered", b"entered")?;
    Err(Command::new(python)
        .args(["-m", "pytest", "--", selector])
        .exec()
        .into())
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
    let setup = (|| -> Result<File> {
        sandbox::create(&dir)?;
        let lease = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(dir.join("supervisor.lock"))?;
        lease.lock()?;
        Ok(lease)
    })();
    let _lease = match setup {
        Ok(file) => file,
        Err(e) => {
            record_error(&db, &grant, "prepare", &e)?;
            return Ok(());
        }
    };
    let outcome = (|| -> Result<()> {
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
        let marker = dir.join("entered");
        File::create(&marker)?;
        cmd.arg("--dir")
            .arg("/run")
            .arg("--bind")
            .arg(&marker)
            .arg("/run/shardpacer-entered")
            .arg("--ro-bind")
            .arg(std::env::current_exe()?)
            .arg("/shardpacer")
            .args([
                "--remount-ro",
                "/",
                "--",
                "/shardpacer",
                "runner-exec",
                "--",
            ])
            .arg(&job.python)
            .arg(grant.selector.as_ref().unwrap());
        let start = Instant::now();
        let status = cmd
            .stdin(Stdio::null())
            .stdout(File::create(dir.join("stdout"))?)
            .stderr(File::create(dir.join("stderr"))?)
            .status()?;
        if fs::read(&marker)? != b"entered" {
            return Err(Error::Conflict(format!(
                "namespace or interpreter launch failed: {status}"
            )));
        }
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
        record_error(&db, &grant, "runner_execution", &e)?;
    }
    Ok(())
}

pub(super) fn release(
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
        tx.execute(
            "INSERT OR IGNORE INTO cleanup_order VALUES(?,unixepoch('subsec')*1000)",
            [ack.key.attempt_id.as_str()],
        )?;
        tx.commit()?;
        if let Err(e) = super::recovery::synced_removal(root, &ack.key) {
            db.execute(
                "UPDATE jobs SET phase='cleanup_failed' WHERE attempt=? AND phase='cleanup'",
                [ack.key.attempt_id.as_str()],
            )?;
            return Err(Error::Conflict(format!("cleanup_failed: {e}")));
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn actual_enospc_keeps_attempt_and_phase_until_matching_acknowledgement() {
        let temp = tempfile::tempdir().unwrap();
        let db = database(temp.path()).unwrap();
        let identity = TestIdentity {
            source: "source".into(),
            adapter: "pytest/v1".into(),
            manifest: [("test.py".into(), digest(b"test"))].into(),
            logical_path: "case".into(),
            parameters: Default::default(),
        };
        let key = AttemptKey {
            batch_id: "b".to_string().try_into().unwrap(),
            test_id: identity.id().unwrap(),
            attempt_id: "full".to_string().try_into().unwrap(),
        };
        let grant = Start {
            key: key.clone(),
            identity,
            snapshot_id: "snap".to_string().try_into().unwrap(),
            environment: "linux".into(),
            host_id: "host".to_string().try_into().unwrap(),
            worker_id: "slot".to_string().try_into().unwrap(),
            block_id: "block".to_string().try_into().unwrap(),
            occupancy_id: "occupied".to_string().try_into().unwrap(),
            purpose: Purpose::Regular,
            generation: None,
            selector: Some("case".into()),
            required: vec![],
        };
        db.execute("INSERT INTO jobs(attempt,occupancy,slot,grant,job,phase) VALUES('full','occupied','slot',?,'{}','running')",[serde_json::to_string(&grant).unwrap()]).unwrap();
        let protected = area(temp.path(), &key);
        fs::create_dir(&protected).unwrap();
        fs::write(protected.join("pending"), b"data").unwrap();
        let mut full = OpenOptions::new().write(true).open("/dev/full").unwrap();
        let error = full.write_all(b"write").unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::StorageFull);
        record_error(&db, &grant, "prepare_snapshot", &error.into()).unwrap();
        let (phase, result) = record(&db, &key).unwrap();
        let result = result.unwrap();
        assert_eq!(phase, "finished");
        assert_eq!(result.outcome, Outcome::InfrastructureError);
        assert!(result.reason.unwrap().contains("ENOSPC"));
        assert_eq!(result.phase.as_deref(), Some("prepare_snapshot"));
        assert_eq!(result.key, key);
        assert_eq!(fs::read(protected.join("pending")).unwrap(), b"data");
    }
}
