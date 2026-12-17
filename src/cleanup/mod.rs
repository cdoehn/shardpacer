//! Durable, repeatable maintenance orders. Each location works only on its frozen inventory.
mod central;
mod reset;
mod worker;
use crate::{
    Error, Result,
    domain::{BatchId, HostId, TestId},
    store::Store,
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
pub(crate) use worker::Worker;

pub(crate) const SCHEMA:&str="
CREATE TABLE IF NOT EXISTS clean_jobs(id TEXT PRIMARY KEY,request TEXT UNIQUE,scope TEXT NOT NULL,cut INTEGER NOT NULL,done INTEGER DEFAULT 0);
CREATE TABLE IF NOT EXISTS clean_sites(job TEXT NOT NULL,location TEXT NOT NULL,items TEXT NOT NULL,discovered INTEGER NOT NULL,matched INTEGER NOT NULL,state TEXT NOT NULL,removed INTEGER DEFAULT 0,protected INTEGER DEFAULT 0,detail TEXT,PRIMARY KEY(job,location));
CREATE TABLE IF NOT EXISTS clean_retired_objects(hash TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS clean_orphans(hash TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS clean_retired_batches(id TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS cleaned_attempts(attempt TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS clean_generation(id INTEGER PRIMARY KEY CHECK(id=1),generation TEXT NOT NULL);
INSERT OR IGNORE INTO clean_generation VALUES(1,lower(hex(randomblob(16))));
CREATE TABLE IF NOT EXISTS clean_snapshot_use(host TEXT,snapshot TEXT,source TEXT NOT NULL,token TEXT NOT NULL,PRIMARY KEY(host,snapshot));
CREATE TABLE IF NOT EXISTS clean_mark_version(test TEXT,host TEXT,profile TEXT,environment TEXT,token TEXT NOT NULL,created INTEGER NOT NULL,PRIMARY KEY(test,host,profile,environment));
CREATE TRIGGER IF NOT EXISTS mark_clean_insert AFTER INSERT ON learning_marks BEGIN
 INSERT OR REPLACE INTO clean_mark_version VALUES(new.test,new.host,new.profile,new.environment,lower(hex(randomblob(16))),CAST(unixepoch('subsec')*1000 AS INTEGER)); END;
-- A learning UPSERT can override an inner INSERT OR REPLACE. Update the existing
-- token in place, including when a second request keeps requested=1.
DROP TRIGGER IF EXISTS mark_clean_update;
CREATE TRIGGER IF NOT EXISTS mark_clean_refresh AFTER UPDATE ON learning_marks BEGIN
 UPDATE clean_mark_version
    SET test=new.test,host=new.host,profile=new.profile,environment=new.environment,
        token=lower(hex(randomblob(16))),created=CAST(unixepoch('subsec')*1000 AS INTEGER)
  WHERE (test,host,profile,environment)=(old.test,old.host,old.profile,old.environment);
END;
CREATE TRIGGER IF NOT EXISTS mark_clean_drop AFTER DELETE ON learning_marks BEGIN
 DELETE FROM clean_mark_version WHERE (test,host,profile,environment)=(old.test,old.host,old.profile,old.environment); END;
INSERT OR IGNORE INTO clean_mark_version SELECT test,host,profile,environment,lower(hex(randomblob(16))),0 FROM learning_marks;";

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Database,
    Timings,
    Tests,
    Cache,
    Reset,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Scope {
    pub kind: Kind,
    pub all: bool,
    pub batch: Option<BatchId>,
    pub test_id: Option<TestId>,
    pub source: Option<String>,
    pub runner: Option<HostId>,
    /// Exclusive upper bound on millisecond observations. Non-integral CLI bounds round upward.
    pub before_ms: Option<i64>,
    /// Difference between the rounded database bound and the exact filesystem bound.
    #[serde(default, skip_serializing_if = "no_rounding")]
    pub before_roundup_ns: u32,
}
fn no_rounding(value: &u32) -> bool {
    *value == 0
}
impl Scope {
    pub fn validate(&self) -> Result<()> {
        let filtered = self.batch.is_some()
            || self.test_id.is_some()
            || self.source.is_some()
            || self.runner.is_some()
            || self.before_ms.is_some();
        if self.before_roundup_ns >= 1_000_000
            || (self.before_roundup_ns != 0 && self.before_ms.is_none())
            || self.all == filtered
            || (self.kind == Kind::Database
                && (self.batch.is_some()
                    || self.test_id.is_some()
                    || self.source.is_some()
                    || self.before_ms.is_some()))
            || (self.kind == Kind::Reset && !self.all)
            || (self.kind == Kind::Cache && (self.batch.is_some() || self.test_id.is_some()))
        {
            return Err(Error::Invalid(
                "choose --all or one or more applicable filters; reset requires --all".into(),
            ));
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Items {
    #[serde(default)]
    pub blocked: Vec<String>,
    pub attempts: Vec<String>,
    pub marks: Vec<String>,
    pub snapshots: Vec<FileItem>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub legacy_sources: Vec<FileItem>,
    pub objects: Vec<FileItem>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileItem {
    pub id: String,
    pub token: String,
}
impl Items {
    fn len(&self) -> usize {
        self.attempts.len()
            + self.marks.len()
            + self.snapshots.len()
            + self.legacy_sources.len()
            + self.objects.len()
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Counts {
    pub removed: usize,
    pub protected: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Site {
    pub location: String,
    pub state: String,
    pub matched: usize,
    pub removed: usize,
    pub protected: usize,
    pub detail: Option<String>,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Report {
    pub id: Option<String>,
    pub scope: Scope,
    pub state: String,
    pub sites: Vec<Site>,
}

pub(crate) fn now_ms() -> Result<i64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| d.as_millis().try_into().ok())
        .ok_or_else(|| Error::Invalid("wall clock outside supported range".into()))
}

fn active_reset(db: &Connection) -> Result<bool> {
    Ok(db.query_row("SELECT EXISTS(SELECT 1 FROM clean_jobs WHERE NOT done AND json_extract(scope,'$.kind')='reset')",[],|r|r.get(0))?)
}
pub(crate) fn idle(db: &Connection) -> Result<bool> {
    Ok(db.prepare_cached("SELECT NOT (EXISTS(SELECT 1 FROM batches WHERE open) OR EXISTS(SELECT 1 FROM runner_bookings WHERE active)
        OR EXISTS(SELECT 1 FROM pending_deliveries) OR EXISTS(SELECT 1 FROM collection_queue) OR EXISTS(SELECT 1 FROM collection_slots)
        OR EXISTS(SELECT 1 FROM calibrations WHERE active) OR EXISTS(SELECT 1 FROM clean_jobs WHERE NOT done)
        OR EXISTS(SELECT 1 FROM optional_deliveries d LEFT JOIN artifact_refs a USING(attempt_id,name) WHERE a.name IS NULL OR NOT d.remote_done)
        OR EXISTS(SELECT 1 FROM runner_source_offers))")?.query_row([], |r| r.get(0))?)
}

impl Store {
    pub(crate) fn clean_status(&self, id: &str) -> Result<Report> {
        let mut db = self.read()?;
        let tx = db.transaction()?;
        let (raw, done): (String, bool) = tx
            .query_row("SELECT scope,done FROM clean_jobs WHERE id=?", [id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?
            .ok_or_else(|| Error::Missing("cleanup order".into()))?;
        let sites=tx.prepare("SELECT location,state,matched,removed,protected,detail FROM clean_sites WHERE job=? ORDER BY location")?
            .query_map([id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,usize>(2)?,r.get::<_,usize>(3)?,r.get::<_,usize>(4)?,r.get::<_,Option<String>>(5)?)))?
            .map(|r| {let (location,state,matched,removed,protected,detail)=r?;
                Ok(Site{location,state,matched,removed,protected,detail})})
            .collect::<Result<Vec<_>>>()?;
        let failed = sites.iter().any(|s| s.state == "failed");
        Ok(Report {
            id: Some(id.into()),
            scope: serde_json::from_str(&raw)?,
            state: if done {
                "completed"
            } else if failed {
                "failed"
            } else {
                "pending"
            }
            .into(),
            sites,
        })
    }
    pub(crate) fn allow_blob(&self, hash: &str) -> Result<()> {
        let db = self.read()?;
        let stale:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM clean_retired_objects WHERE hash=?1)
            AND NOT EXISTS(SELECT 1 FROM pending_deliveries p,json_each(p.delivery,'$.artifacts') j WHERE json_extract(j.value,'$.sha256')=?1)
            AND NOT EXISTS(SELECT 1 FROM artifact_refs WHERE sha256=?1)",[hash],|r|r.get(0))?;
        if stale {
            return Err(Error::Conflict(
                "object belongs to a reset generation; announce the current delivery first".into(),
            ));
        }
        Ok(())
    }
    pub(crate) fn reset_active(&self) -> Result<bool> {
        active_reset(&self.read()?)
    }
    fn prior_order(&self, key: Option<&str>, scope: &Scope) -> Result<Option<String>> {
        let Some(key) = key else { return Ok(None) };
        let prior = self
            .read()?
            .query_row(
                "SELECT id,scope FROM clean_jobs WHERE request=?",
                [key],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )
            .optional()?;
        match prior {
            Some((id, raw)) if serde_json::from_str::<Scope>(&raw)? == *scope => Ok(Some(id)),
            Some(_) => Err(Error::Conflict(
                "cleanup request ID already bound to another selection".into(),
            )),
            None => Ok(None),
        }
    }
}

pub(crate) fn stamp(meta: &std::fs::Metadata) -> String {
    use std::os::unix::fs::MetadataExt;
    format!(
        "{}:{}:{}:{}",
        meta.dev(),
        meta.ino(),
        meta.mtime(),
        meta.mtime_nsec()
    )
}
pub(crate) fn matches_time(meta: &std::fs::Metadata, scope: &Scope) -> bool {
    use std::os::unix::fs::MetadataExt;
    scope.before_ms.is_none_or(|ms| {
        let file_ns = i128::from(meta.mtime()) * 1_000_000_000 + i128::from(meta.mtime_nsec());
        let bound_ns = i128::from(ms) * 1_000_000 - i128::from(scope.before_roundup_ns);
        file_ns < bound_ns
    })
}
pub(crate) fn directories(path: &Path) -> Result<Vec<std::fs::DirEntry>> {
    match path.read_dir() {
        Ok(entries) => Ok(entries.collect::<std::io::Result<_>>()?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.into()),
    }
}
pub(crate) fn text_rows<const N: usize>(
    db: &Connection,
    sql: &str,
    values: [Option<&str>; N],
) -> Result<Vec<String>> {
    Ok(db
        .prepare(sql)?
        .query_map(rusqlite::params_from_iter(values), |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::FileTimes;
    use std::time::Duration;

    #[test]
    fn exclusive_utc_cut_uses_nanoseconds_on_files_and_accepts_old_scopes() {
        let mut scope: Scope =
            serde_json::from_str(r#"{"kind":"cache","all":false,"before_ms":2}"#).unwrap();
        scope.validate().unwrap();
        let file = tempfile::tempfile().unwrap();
        scope.before_roundup_ns = 400_000;
        for (nanos, selected) in [(1_599_999, true), (1_600_000, false), (1_600_001, false)] {
            file.set_times(FileTimes::new().set_modified(UNIX_EPOCH + Duration::from_nanos(nanos)))
                .unwrap();
            assert_eq!(matches_time(&file.metadata().unwrap(), &scope), selected);
        }
    }
}
