//! All members of a session share one physical booking and have individual durable records.
use crate::{
    Error, Result,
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
    CREATE INDEX IF NOT EXISTS members_of_session ON jobs(leader,ordinal);
    CREATE TABLE IF NOT EXISTS session_omissions(attempt TEXT PRIMARY KEY,payload TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS session_env(leader TEXT PRIMARY KEY,expected TEXT NOT NULL);")?;
    if legacy {
        tx.execute_batch("INSERT INTO jobs(attempt,occupancy,slot,grant,job,phase,result,ack) SELECT attempt,occupancy,slot,grant,job,phase,result,ack FROM single_jobs; DROP TABLE single_jobs;")?;
    }
    tx.commit()?;
    Ok(())
}
pub fn grants(db: &Connection, leader: &str) -> Result<Vec<Start>> {
    let mut stmt =
        db.prepare("SELECT grant FROM jobs WHERE attempt=?1 OR leader=?1 ORDER BY ordinal")?;
    let rows = stmt.query_map([leader], |r| r.get::<_, String>(0))?;
    rows.map(|row| Ok(serde_json::from_str(&row?)?)).collect()
}
pub fn leader_key(db: &Connection, key: &AttemptKey) -> Result<AttemptKey> {
    let grant:String=db.query_row("SELECT g.grant FROM jobs j JOIN jobs g ON g.attempt=coalesce(j.leader,j.attempt) WHERE j.attempt=?",[key.attempt_id.as_str()],|r|r.get(0))?;
    Ok(serde_json::from_str::<Start>(&grant)?.key)
}
pub fn environment(db: &Connection, leader: &str) -> Result<Option<crate::pytest::Environment>> {
    let raw: Option<String> = db
        .query_row(
            "SELECT expected FROM session_env WHERE leader=?",
            [leader],
            |r| r.get(0),
        )
        .optional()?;
    Ok(raw.map(|s| serde_json::from_str(&s)).transpose()?)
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
pub fn put_expected(db: &Connection, leader: &str, env: &crate::pytest::Environment) -> Result<()> {
    db.execute(
        "INSERT INTO session_env VALUES (?,?)",
        params![leader, serde_json::to_string(env)?],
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
    Ok(raw.map(|s| serde_json::from_str(&s)).transpose()?)
}
