//! All members of a session share one physical booking and have individual durable records.
use crate::{
    Error, Result,
    adapter::script::Process,
    domain::{AttemptKey, Start},
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use std::path::{Component, Path, PathBuf};
pub fn upgrade(db: &mut Connection) -> Result<()> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let legacy:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='jobs') AND NOT EXISTS(SELECT 1 FROM pragma_table_info('jobs') WHERE name='leader')",[],|row|row.get(0))?;
    if legacy {
        tx.execute_batch(
            "DROP INDEX IF EXISTS active_slot; ALTER TABLE jobs RENAME TO single_jobs;",
        )?;
    }
    tx.execute_batch("CREATE TABLE IF NOT EXISTS jobs(attempt TEXT PRIMARY KEY, occupancy TEXT NOT NULL,slot TEXT NOT NULL,grant TEXT NOT NULL,job TEXT NOT NULL,phase TEXT NOT NULL,result TEXT,ack TEXT,leader TEXT,ordinal INTEGER NOT NULL DEFAULT 0);
    CREATE UNIQUE INDEX IF NOT EXISTS active_slot ON jobs(slot) WHERE phase!='released' AND leader IS NULL;
    CREATE UNIQUE INDEX IF NOT EXISTS session_occupancy ON jobs(occupancy) WHERE leader IS NULL;
    CREATE INDEX IF NOT EXISTS occupancy_members ON jobs(occupancy,ack);
    CREATE INDEX IF NOT EXISTS members_of_session ON jobs(leader,ordinal);
    CREATE TABLE IF NOT EXISTS session_omissions(attempt TEXT PRIMARY KEY,payload TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS claimed_blocks(token TEXT PRIMARY KEY, binding TEXT NOT NULL, selectors TEXT NOT NULL, bytes INTEGER NOT NULL, occupancy TEXT);
    CREATE TABLE IF NOT EXISTS session_env(leader TEXT PRIMARY KEY,expected TEXT NOT NULL);")?;
    if legacy {
        tx.execute_batch("INSERT INTO jobs(attempt,occupancy,slot,grant,job,phase,result,ack) SELECT attempt,occupancy,slot,grant,job,phase,result,ack FROM single_jobs; DROP TABLE single_jobs;")?;
    }
    crate::storage::compact::install(&tx, true)?;
    // Retire old confirmed rows once, keeping the binding and active obligations.
    let mut receipts = tx.prepare(
        "SELECT occupancy FROM jobs WHERE phase='released' AND leader IS NULL AND ack IS NOT NULL",
    )?;
    let old = receipts
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    drop(receipts);
    for id in old {
        release_job(&tx, &id)?;
    }
    tx.execute_batch("UPDATE jobs SET result=CASE WHEN json_array_length(result,'$.optional_artifacts')>0 THEN result ELSE NULL END WHERE phase='released' AND ack IS NOT NULL;
    DELETE FROM session_env WHERE leader IN (SELECT attempt FROM jobs WHERE phase='released' AND ack IS NOT NULL);
    DELETE FROM claimed_blocks WHERE occupancy IN (SELECT occupancy FROM jobs WHERE phase='released' AND ack IS NOT NULL);
    ")?;
    tx.commit()?;
    Ok(())
}
pub fn grants(db: &Connection, leader: &str) -> Result<Vec<Start>> {
    crate::storage::compact::session(db, leader, crate::storage::compact::Session::Runner)
}
/// One complete JSON line per durable member. Acknowledgements use independent channels.
pub(super) fn write_results(
    root: &Path,
    db: &Connection,
    leader: &AttemptKey,
    out: &mut impl std::io::Write,
) -> Result<()> {
    if leader_key(db, leader)? != *leader {
        return Err(Error::Conflict("invalid result stream owner".into()));
    }
    let ids = {
        let mut stmt = db.prepare("SELECT json_extract(grant,'$.test_id'),attempt FROM jobs WHERE attempt=?1 OR leader=?1 ORDER BY ordinal")?;
        stmt.query_map([leader.attempt_id.as_str()], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?
    };
    for (test, attempt) in &ids {
        let key = AttemptKey {
            batch_id: leader.batch_id.clone(),
            test_id: test.clone().try_into()?,
            attempt_id: attempt.clone().try_into()?,
        };
        let observed = super::recovery::observe(root, db, &key, true)?;
        let observed = if matches!(&observed,super::AgentReply::Attempt{state,result:None} if state=="released")
        {
            let (binding_sha256, occupancy): (String, String) = db.query_row(
                "SELECT ack,occupancy FROM jobs WHERE attempt=? AND phase='released'",
                [attempt],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            super::AgentReply::MemberReceipt {
                ack: crate::domain::Ack {
                    key,
                    binding_sha256,
                },
                occupancy: occupancy.try_into()?,
            }
        } else {
            observed
        };
        crate::protocol::write(out, &observed)?;
    }
    crate::protocol::write(out, &super::AgentReply::UnitResultsEnd { count: ids.len() })
}
/// Keep binary writes from a group with capture disabled, including a partial final item.
pub(super) fn copy_raw_output(
    session: &Path,
    member: &Path,
    span: &crate::pytest::OutputSpan,
) -> Result<()> {
    use std::fs::{File, OpenOptions};
    use std::io::{Read, Seek, SeekFrom};
    for (i, name) in ["stdout", "stderr"].iter().enumerate() {
        let mut source = File::open(session.join(format!("session-{name}")))?;
        let size = source.metadata()?.len();
        let end = span.end.map_or(size, |ends| ends[i]);
        let start = span.start[i];
        if end > size || start > end {
            return Err(Error::Conflict("invalid member output range".into()));
        }
        source.seek(SeekFrom::Start(start))?;
        let mut target = OpenOptions::new()
            .create(true)
            .append(true)
            .open(member.join(name))?;
        if std::io::copy(&mut source.take(end - start), &mut target)? != end - start {
            return Err(Error::Conflict("incomplete member output".into()));
        }
    }
    Ok(())
}
pub fn leader_key(db: &Connection, key: &AttemptKey) -> Result<AttemptKey> {
    let grant:String=db.query_row("SELECT g.grant FROM jobs j JOIN jobs g ON g.attempt=coalesce(j.leader,j.attempt) WHERE j.attempt=?",[key.attempt_id.as_str()],|r|r.get(0))?;
    Ok(serde_json::from_str::<Start>(&grant)?.key)
}
pub fn environment(db: &Connection, leader: &str) -> Result<Option<crate::adapter::Environment>> {
    let raw: Option<String> = db
        .query_row(
            "SELECT expected FROM session_env WHERE leader=?",
            [leader],
            |r| r.get(0),
        )
        .optional()?;
    raw.map(|s| {
        Ok(serde_json::from_str(&crate::storage::compact::text(
            db, s,
        )?)?)
    })
    .transpose()
}
pub fn resolve_python(root: &Path, env: &Path) -> Result<PathBuf> {
    let path = if env.is_absolute() {
        env.to_owned()
    } else {
        if env.components().count() != 1
            || !matches!(env.components().next(), Some(Component::Normal(_)))
        {
            return Err(Error::Invalid("invalid registered environment name".into()));
        }
        root.join("environments").join(env)
    };
    let python = if path.is_dir() {
        path.join("bin/python")
    } else {
        path
    };
    if !python.is_file() {
        return Err(Error::Invalid(format!(
            "runner interpreter unavailable: {}",
            python.display()
        )));
    }
    // A venv's bin/python can point to its base interpreter. Preserve that final name
    // while resolving host-only directory components before entering the namespace.
    let mut python = python;
    // A named registration may point straight to a venv's bin/python. Run that
    // entry under its original prefix so that pyvenv.cfg selects the registered site.
    while python
        .parent()
        .and_then(Path::file_name)
        .is_none_or(|name| name != "bin")
        && std::fs::symlink_metadata(&python)?.is_symlink()
    {
        let target = std::fs::read_link(&python)?;
        python = python
            .parent()
            .ok_or_else(|| Error::Invalid("invalid interpreter alias".into()))?
            .join(target);
    }
    let directory = python
        .parent()
        .ok_or_else(|| Error::Invalid("missing interpreter directory".into()))?;
    let executable = python
        .file_name()
        .ok_or_else(|| Error::Invalid("missing interpreter name".into()))?;
    Ok(directory.canonicalize()?.join(executable))
}
pub fn put_expected(
    db: &Connection,
    leader: &str,
    env: &crate::adapter::Environment,
) -> Result<()> {
    db.execute(
        "INSERT INTO session_env VALUES (?,?)",
        params![
            leader,
            crate::storage::compact::put_text(db, &serde_json::to_string(env)?)?
        ],
    )?;
    Ok(())
}

pub fn omission(db: &Connection, key: &AttemptKey) -> Result<Option<crate::failfast::Omission>> {
    let raw: Option<String> = db
        .query_row(
            "SELECT payload FROM session_omissions WHERE attempt=?",
            [key.attempt_id.as_str()],
            |r| r.get(0),
        )
        .optional()?;
    raw.map(|s| {
        Ok(serde_json::from_str(&crate::storage::compact::text(
            db, s,
        )?)?)
    })
    .transpose()
}

/// Only complete journal records for this exact member count. A finished body
/// can still own its slot while its result or mandatory artifacts are in transit.
pub(super) fn executing(root: &Path, db: &Connection, key: &AttemptKey) -> Result<bool> {
    use std::io::{BufRead, BufReader, ErrorKind};
    let (raw, phase): (String, String) = db.query_row(
        "SELECT grant,phase FROM jobs WHERE attempt=?",
        [key.attempt_id.as_str()],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let grant: Start = serde_json::from_str(&raw)?;
    if grant.key != *key {
        return Err(Error::Conflict("attempt identity".into()));
    }
    if phase != "running" {
        return Ok(false);
    }
    let leader = leader_key(db, key)?;
    if grant.identity.adapter == crate::adapter::Kind::Script.id() {
        return Ok(Process::observe(&super::agent::area(root, &leader)) == Process::Running);
    }
    let input =
        match std::fs::File::open(super::agent::area(root, &leader).join("pytest-events.jsonl")) {
            Ok(input) => input,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(e.into()),
        };
    let mut reader = BufReader::new(input);
    let mut line = Vec::new();
    let mut entered = false;
    while reader.read_until(b'\n', &mut line)? != 0 {
        if line.last() != Some(&b'\n') {
            break;
        }
        let event: serde_json::Value = serde_json::from_slice(&line)?;
        if event["version"] == 1 && event["nodeid"].as_str() == grant.selector.as_deref() {
            match event["type"].as_str() {
                Some("started") => entered = true,
                Some("member_closed") => return Ok(false),
                _ => (),
            }
        }
        line.clear();
    }
    Ok(entered)
}

/// Only an adapter-confirmed process start proves actual execution. A mandatory
/// group binds its other members on entry. An optional session still has
/// independently startable members until every required selector has entered.
pub(super) fn observe_start(
    root: &Path,
    db: &Connection,
    leader: &AttemptKey,
    indivisible: bool,
) -> Result<bool> {
    use std::collections::BTreeSet;
    use std::fs::File;
    use std::io::{BufRead, BufReader, ErrorKind};
    let members = grants(db, leader.attempt_id.as_str())?;
    if members.first().is_none_or(|g| g.key != *leader) {
        return Err(Error::Conflict(
            "invalid execution observation owner".into(),
        ));
    }
    if members[0].identity.adapter == crate::adapter::Kind::Script.id() {
        let dir = super::agent::area(root, leader);
        let path = Process::marker(&dir);
        let lease = dir.join("execution.lock");
        if !dir.is_dir() {
            return Ok(false);
        }
        return super::boundary::until_journal(&dir, Some(&lease), Some(&path), || {
            if let Some(started) = Process::observe(&dir).entered() {
                return Ok(Some(started));
            }
            let live: bool = db.query_row(
                "SELECT EXISTS(SELECT 1 FROM jobs WHERE attempt=?
                 AND phase IN ('accepted','running') AND result IS NULL)",
                [leader.attempt_id.as_str()],
                |r| r.get(0),
            )?;
            Ok((!live).then_some(false))
        });
    }
    let mut waiting = members
        .iter()
        .map(|g| {
            g.selector
                .as_deref()
                .ok_or_else(|| Error::Conflict("expected pytest selector".into()))
        })
        .collect::<Result<BTreeSet<_>>>()?;
    let dir = super::agent::area(root, leader);
    let path = dir.join("pytest-events.jsonl");
    let lease = dir.join("execution.lock");
    let mut reader = None;
    let mut line = Vec::new();
    if !dir.is_dir() {
        return Ok(false);
    }
    super::boundary::until_journal(&dir, Some(&lease), Some(&path), || {
        if reader.is_none() {
            match File::open(&path) {
                Ok(f) => reader = Some(BufReader::new(f)),
                Err(e) if e.kind() == ErrorKind::NotFound => (),
                Err(e) => return Err(e.into()),
            }
        }
        if let Some(input) = &mut reader {
            while input.read_until(b'\n', &mut line)? > 0 {
                if line.last() != Some(&b'\n') {
                    break;
                }
                let event: serde_json::Value = serde_json::from_slice(&line)?;
                if event["version"] == 1
                    && event["type"] == "started"
                    && event["nodeid"].as_str().is_some_and(|s| waiting.remove(s))
                    && (indivisible || waiting.is_empty())
                {
                    return Ok(Some(true));
                }
                line.clear();
            }
        }
        // Per-member receipts may release the leader's result early in a
        // shared session. Look at all members before abandoning the journal.
        let live:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM jobs WHERE (attempt=?1 OR leader=?1) AND phase IN ('accepted','running') AND result IS NULL)",[leader.attempt_id.as_str()],|r|r.get(0))?;
        Ok((!live).then_some(false))
    })
}

pub(super) fn job_receipt(job: &str, env: Option<&crate::adapter::Environment>) -> Result<String> {
    Ok(format!(
        "@{}",
        crate::domain::digest(&serde_json::to_vec(&(job, env))?)
    ))
}
pub(super) fn release_job(db: &Connection, occupancy: &str) -> Result<()> {
    let leader: Option<(String, String)> = db
        .query_row(
            "SELECT attempt,job FROM jobs WHERE occupancy=? AND leader IS NULL",
            [occupancy],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if let Some((id, raw)) = leader
        && !raw.starts_with('@')
    {
        let job = crate::storage::compact::text(db, raw)?;
        let receipt = job_receipt(&job, environment(db, &id)?.as_ref())?;
        db.execute(
            "UPDATE jobs SET job=CASE WHEN leader IS NULL THEN ?1 ELSE '{}' END WHERE occupancy=?2",
            params![receipt, occupancy],
        )?;
    }
    Ok(())
}
