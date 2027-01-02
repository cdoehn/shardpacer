use crate::clock::Stamp;
use crate::domain::{BatchId, SnapshotId, Start};
use crate::store::{Store, json};
use crate::{Error, Result};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

mod gradle;
mod rerun;
mod saved;
pub use rerun::Preview as RerunPreview;
pub(crate) use rerun::Rerun;
pub use saved::SavedProfile;
pub(super) mod session;

pub(crate) const SCHEMA:&str="
CREATE TABLE IF NOT EXISTS saved_batch_profiles(name TEXT PRIMARY KEY,settings TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS batches(
 seq INTEGER PRIMARY KEY, batch_id TEXT NOT NULL UNIQUE,
 source TEXT NOT NULL, request_id TEXT, requested TEXT NOT NULL, snapshot TEXT NOT NULL,
 selection TEXT NOT NULL, priority INTEGER NOT NULL,received TEXT NOT NULL, open INTEGER NOT NULL DEFAULT 1,
 UNIQUE(source,request_id)
);
CREATE INDEX IF NOT EXISTS batch_rank ON batches(open, priority DESC, seq);
CREATE TABLE IF NOT EXISTS queue_focus(singleton INTEGER PRIMARY KEY CHECK(singleton=1), batch_id TEXT, generation INTEGER NOT NULL);
INSERT OR IGNORE INTO queue_focus VALUES(1,NULL,0);
CREATE TABLE IF NOT EXISTS batch_identities(batch_id TEXT,selector TEXT,test_id TEXT NOT NULL,PRIMARY KEY(batch_id,selector));
CREATE TABLE IF NOT EXISTS batch_members(batch_id TEXT NOT NULL,selector TEXT NOT NULL,
    retry_allowed INTEGER NOT NULL DEFAULT 1,collection_rank INTEGER,PRIMARY KEY(batch_id,selector));
CREATE TABLE IF NOT EXISTS batch_work(batch_id TEXT PRIMARY KEY,remaining INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS reservations(batch_id TEXT NOT NULL,selector TEXT NOT NULL,attempt_id TEXT UNIQUE NOT NULL,PRIMARY KEY(batch_id,selector));
CREATE TABLE IF NOT EXISTS batch_contexts(batch_id TEXT PRIMARY KEY,environment TEXT NOT NULL,single_session INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS grouped_members(batch_id TEXT NOT NULL,selector TEXT NOT NULL,PRIMARY KEY(batch_id,selector));";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Submission {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub git_revision: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub git_commit_object: bool,
    #[serde(default, skip_serializing_if = "crate::adapter::Kind::is_pytest")]
    pub adapter: crate::adapter::Kind,
    pub source: String,
    pub snapshot: String,
    pub environment: String,
    #[serde(default)]
    pub priority: i64,
    pub request_id: Option<String>,
    #[serde(default)]
    pub groups: Vec<Vec<String>>,
    #[serde(default)]
    pub single_session: bool,
    #[serde(
        default,
        skip_serializing_if = "crate::pytest::RetryPolicy::is_default"
    )]
    pub pytest_retry: crate::pytest::RetryPolicy,
    #[serde(
        default,
        skip_serializing_if = "crate::pytest::ParallelPolicy::is_default"
    )]
    pub pytest_parallel: crate::pytest::ParallelPolicy,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Batch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagnosis: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timing: Option<Box<crate::monitor::BatchTiming>>,
    pub batch_id: BatchId,
    pub submission: Submission,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completion: Option<crate::progress::Completion>,
    pub resolved_snapshot: SnapshotId,
    pub selection: Vec<String>,
    #[serde(rename = "batch_priority")]
    pub priority: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pytest_exit: Option<crate::pytest::SessionExit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub infrastructure_failure: Option<InfrastructureFailure>,
    pub received: Stamp,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct InfrastructureFailure {
    pub attempt_id: String,
    pub reason: String,
    pub phase: String,
    pub retry_block: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Focus {
    pub batch_id: Option<BatchId>,
    pub generation: u64,
}
/// Collected only for the lifetime of one upload connection.
pub struct Upload {
    pub sequence: i64,
    pub header: Submission,
    pub requested: Vec<String>,
    pub resolved: Vec<String>,
    pub received: Stamp,
}
#[derive(Serialize, Deserialize)]
struct Binding {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rerun_of: Option<BatchId>,
    header: Submission,
    selectors: Vec<String>,
}

/// Group membership is a transitive equivalence relation. Preserve collection order separately.
pub(crate) fn normalized_groups(groups: &[Vec<String>]) -> Result<Vec<Vec<String>>> {
    fn root(parent: &mut [usize], mut n: usize) -> usize {
        while parent[n] != n {
            parent[n] = parent[parent[n]];
            n = parent[n];
        }
        n
    }
    let mut names: HashMap<&str, usize> = HashMap::new();
    let mut parent = Vec::new();
    for group in groups {
        if group.is_empty() {
            return Err(Error::Invalid("empty group".into()));
        }
        let mut first = None;
        for member in group {
            if member.is_empty() {
                return Err(Error::Invalid("empty group member".into()));
            }
            let i = *names.entry(member.as_str()).or_insert_with(|| {
                let i = parent.len();
                parent.push(i);
                i
            });
            let current = root(&mut parent, i);
            if let Some(head) = first {
                let r = root(&mut parent, head);
                parent[current] = r;
            } else {
                first = Some(current);
            }
        }
    }
    let mut parts: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    for (name, i) in names {
        parts
            .entry(root(&mut parent, i))
            .or_default()
            .push(name.to_owned());
    }
    let mut result: Vec<_> = parts.into_values().collect();
    for g in &mut result {
        g.sort();
    }
    result.sort();
    Ok(result)
}
pub(crate) fn read_focus(db: &Connection) -> Result<Focus> {
    let (id, generation): (Option<String>, u64) = db.query_row(
        "SELECT batch_id,generation FROM queue_focus WHERE singleton=1",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    Ok(Focus {
        batch_id: id.map(TryInto::try_into).transpose()?,
        generation,
    })
}
pub(crate) fn rerank(db: &Connection, cause: &str) -> Result<()> {
    let candidate: Option<String> = db
        .prepare_cached(&format!("{} LIMIT 1", crate::flow::frontier::RANK))?
        .query_row([], |row| row.get(0))
        .optional()?;
    let previous = read_focus(db)?;
    let change = "UPDATE queue_focus SET batch_id=?1, generation=generation+1
                  WHERE singleton=1 AND batch_id IS NOT ?1";
    if db.prepare_cached(change)?.execute([candidate.as_deref()])? != 0 {
        db.prepare_cached("INSERT INTO monitor_focus(generation,previous,batch_id,cause,at_ms)
            SELECT generation,?1,batch_id,?2,CAST(unixepoch('subsec')*1000 AS INTEGER) FROM queue_focus")?
            .execute(params![previous.batch_id.as_ref().map(BatchId::as_str),cause])?;
        if let Some(batch) = candidate {
            crate::profile::decision(db, &batch, None, "focus_changed")?;
        }
    }
    Ok(())
}
impl Store {
    pub fn original_submission(
        &self,
        header: &Submission,
        selectors: &[String],
    ) -> Result<Option<BatchId>> {
        self.original_for(header, selectors, None)
    }
    pub(crate) fn original_for(
        &self,
        header: &Submission,
        selectors: &[String],
        origin: Option<&BatchId>,
    ) -> Result<Option<BatchId>> {
        let Some(k) = &header.request_id else {
            return Ok(None);
        };
        let db = self.read()?;
        let original: Option<(String, String)> = db
            .query_row(
                "SELECT batch_id,requested FROM batches WHERE source=? AND request_id=?",
                params![header.source, k],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((id, raw)) = original else {
            return Ok(None);
        };
        let mut h = header.clone();
        h.groups = normalized_groups(&h.groups)?;
        if raw
            != json(&Binding {
                rerun_of: origin.cloned(),
                header: h,
                selectors: selectors.to_vec(),
            })?
        {
            return Err(Error::Conflict(
                "request ID has different original submission".into(),
            ));
        }
        Ok(Some(id.try_into()?))
    }
    pub fn accept(&self, upload: Upload, resolved_snapshot: SnapshotId) -> Result<BatchId> {
        self.accept_prepared(upload, resolved_snapshot, None)
    }
    pub fn accept_prepared(
        &self,
        upload: Upload,
        resolved_snapshot: SnapshotId,
        prepared: Option<crate::flow::Prepared>,
    ) -> Result<BatchId> {
        self.accept_origin(upload, resolved_snapshot, prepared, None)
    }
    pub(crate) fn accept_origin(
        &self,
        mut upload: Upload,
        resolved_snapshot: SnapshotId,
        prepared: Option<crate::flow::Prepared>,
        origin: Option<BatchId>,
    ) -> Result<BatchId> {
        let h = &mut upload.header;
        if [
            h.source.as_str(),
            h.snapshot.as_str(),
            h.environment.as_str(),
        ]
        .iter()
        .any(|s| s.trim().is_empty())
            || h.request_id.as_deref().is_some_and(|s| s.trim().is_empty())
            || upload.requested.is_empty()
            || upload.requested.iter().any(String::is_empty)
        {
            return Err(Error::Invalid("incomplete submission".into()));
        }
        h.groups = normalized_groups(&h.groups)?;
        let binding = Binding {
            rerun_of: origin,
            header: upload.header,
            selectors: upload.requested,
        };
        let (batch, invalidated) = self.write(move |db| {
            let mut invalidated = false;
            let tx = db.transaction()?;
            let submitted = json(&binding)?;
            let header = &binding.header;
            if let Some(key) = &header.request_id {
                let lookup =
                    "SELECT batch_id, requested FROM batches WHERE source=? AND request_id=?";
                let found: Option<(String, String)> = tx
                    .prepare_cached(lookup)?
                    .query_row(params![header.source, key], |row| {
                        Ok((row.get(0)?, row.get(1)?))
                    })
                    .optional()?;
                if let Some((id, original)) = found {
                    if submitted != original {
                        return Err(Error::Conflict(
                            "request ID has different original submission".into(),
                        ));
                    }
                    return Ok((BatchId::try_from(id)?,false));
                }
            }
            if let Some(origin)=&binding.rerun_of {
                // Cleanup may have raced discovery. Re-read inside the admission transaction.
                let current=Rerun::read(&tx,origin)?;
                let checked=prepared.as_ref().ok_or_else(|| Error::Conflict("missing rerun preparation".into()))?;
                current.verify(&checked.program,&upload.resolved)?;
                current.check_units(checked)?;
            }
            if upload.resolved.is_empty() || upload.resolved.iter().any(String::is_empty) {
                return Err(Error::Invalid("empty or incomplete selection".into()));
            }
            let members: HashSet<_> = upload.resolved.iter().collect();
            if header
                .pytest_retry
                .excluded
                .iter()
                .any(|id| !members.contains(id))
                || (header.pytest_retry.disabled && !header.pytest_retry.excluded.is_empty())
            {
                return Err(Error::Invalid(
                    "invalid retry exclusion for the batch selection".into(),
                ));
            }
            if (header.pytest_parallel.all && !header.pytest_parallel.tests.is_empty())
                || header
                    .pytest_parallel
                    .tests
                    .iter()
                    .any(|id| !members.contains(id))
            {
                return Err(Error::Invalid(
                    "invalid parallel permission for the batch selection".into(),
                ));
            }
            if header
                .groups
                .iter()
                .flatten()
                .any(|id| !members.contains(id))
            {
                return Err(Error::Invalid("group member is outside collection".into()));
            }
            let id: String =
                tx.query_row("SELECT 'b-' || lower(hex(randomblob(16)))", [], |row| {
                    row.get(0)
                })?;
            let selection = json(&upload.resolved)?;
            let insert = "INSERT INTO batches(seq,batch_id,source,request_id,requested,snapshot,
                          selection,priority,received) VALUES(?,?,?,?,?,?,?,?,?)";
            tx.prepare_cached(insert)?.execute(params![
                upload.sequence,
                id,
                header.source,
                header.request_id,
                submitted,
                resolved_snapshot.as_str(),
                selection,
                header.priority,
                json(&upload.received)?
            ])?;
            if let Some(crate::flow::Prepared {
                discovery,
                identities,
                calibration,
                program,
                units,
                optional_sessions,
            }) = prepared
            {
                tx.execute("INSERT INTO batch_identities SELECT ?1,json_extract(value,'$[0]'),json_extract(value,'$[1]') FROM json_each(?2)",params![id,json(&identities)?])?;
                invalidated=crate::learning::identity::register(&tx,&header.source,program.fingerprint.adapter(),&identities,&units)?;
                if program.fingerprint.adapter().is_pytest() { crate::monitor::invocations::admitted(&tx,&id)?; }
                if let Some(binding) = calibration {
                    binding.admit(&tx, &id)?;
                }
                tx.execute(
                    "INSERT INTO batch_failfast(batch_id,maximum) VALUES(?,?)",
                    params![id, program.fingerprint.maxfail()],
                )?;
                // Store one observation on admission. Keep it out of the
                // scheduler's Program, which is cloned for every dispatch.
                #[derive(Serialize)]
                struct Admission<'a> {
                    #[serde(flatten)]
                    program: &'a crate::flow::Program,
                    #[serde(skip_serializing_if="Option::is_none")]
                    discovery: Option<crate::monitor::InvocationTiming>,
                }
                tx.execute(
                    "INSERT INTO prepared_batches VALUES(?,?)",
                    params![id, json(&Admission{program:&program, discovery})?],
                )?;
                let mut stmt = tx.prepare_cached(
                    "INSERT INTO prepared_units(batch_id,unit_no,items) VALUES(?,?,?)",
                )?;
                let mut allow_copy =
                    tx.prepare_cached("INSERT INTO end_copy_members VALUES(?,?)")?;
                let grouped: std::collections::BTreeSet<_> =
                    header.groups.iter().flatten().collect();
                for (i, u) in units.iter().enumerate() {
                    if !header.single_session
                        && !header.pytest_parallel.is_default()
                        && (u.len() == 1 || optional_sessions.contains(&i))
                    {
                        for item in u {
                            if !grouped.contains(&item.nodeid)
                                && header.pytest_parallel.allows(&item.nodeid)
                            {
                                allow_copy.execute(params![id, item.nodeid])?;
                            }
                        }
                    }
                    // Preserve native constraints without changing the user request
                    // used for idempotent submissions.
                    if !header.adapter.is_pytest() && u.len() > 1 {
                        let mut member = tx.prepare_cached(
                            "INSERT INTO grouped_members(batch_id,selector) VALUES(?,?)",
                        )?;
                        for item in u {
                            member.execute(params![id, item.nodeid])?;
                        }
                    }
                    stmt.execute(params![id, i as i64, json(u)?])?;
                    if optional_sessions.contains(&i) {
                        tx.execute(
                            "INSERT INTO optional_sessions VALUES(?,?)",
                            params![id, i as i64],
                        )?;
                    }
                }
            }
            index_members(&tx, &id, &selection)?;
            if header.adapter == crate::adapter::Kind::Script {
                index_script(&tx, &id, &upload.resolved, header.pytest_retry.disabled)?;
            } else {
                index_retry_policy(&tx, &id, &header.pytest_retry)?;
            }
            index_context(&tx, &id, &header.environment, header.single_session, &header.groups)?;
            rerank(&tx, "batch_admitted")?;
            tx.commit()?;
            Ok((BatchId::try_from(id)?,invalidated))
        })?;
        if invalidated
            && let Some(scheduler) = self.scheduler.get().and_then(std::sync::Weak::upgrade)
        {
            scheduler.inventory_changed();
        }
        Ok(batch)
    }
    pub fn focus(&self) -> Result<Focus> {
        read_focus(&self.read()?)
    }
    pub fn batch(&self, id: &BatchId) -> Result<Batch> {
        Self::batch_from(&self.read()?, id)
    }
    pub(crate) fn batch_status(&self, id: &BatchId, engine: &crate::flow::Engine) -> Result<Batch> {
        let mut db = self.read()?;
        let tx = db.transaction()?;
        let mut batch = Self::batch_from(&tx, id)?;
        batch.timing = Some(Box::new(crate::monitor::BatchTiming::read(
            &tx,
            id.as_str(),
            Some((&batch.received, batch.submission.single_session)),
        )?));
        let completion = crate::monitor::batch_completion(&tx, self, engine, id)?;
        batch.diagnosis = session::for_exit(&tx, id.as_str(), completion.exit_code)?;
        batch.completion = Some(completion);
        Ok(batch)
    }
    fn batch_from(conn: &Connection, id: &BatchId) -> Result<Batch> {
        let select = "SELECT requested, snapshot, selection, priority, received FROM batches WHERE batch_id=?";
        let (header, snapshot, ids, priority, received) = conn
            .query_row(select, [id.as_str()], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, String>(4)?,
                ))
            })
            .optional()?
            .ok_or_else(|| Error::Missing("batch".into()))?;
        let selection = serde_json::from_str(&ids)?;
        #[cfg(test)]
        tests::FULL_DECODES.set(tests::FULL_DECODES.get() + 1);
        Ok(Batch {
            diagnosis: None,
            timing: None,
            completion: None,
            batch_id: id.clone(),
            submission: serde_json::from_str::<Binding>(&header)?.header,
            resolved_snapshot: snapshot.try_into()?,
            selection,
            priority,
            received: serde_json::from_str(&received)?,
            infrastructure_failure: conn.prepare_cached(
                "SELECT f.attempt_id, json_extract(r.delivery,'$.reason'), json_extract(r.delivery,'$.phase'), f.retry_block
                 FROM batch_infrastructure_failures f JOIN results r USING(attempt_id) WHERE f.batch_id=?"
            )?.query_row([id.as_str()], |row| Ok(InfrastructureFailure {
                attempt_id:row.get(0)?, reason:row.get(1)?, phase:row.get(2)?, retry_block:row.get(3)?
            })).optional()?,
            pytest_exit: conn
                .query_row(
                    "SELECT code,reason FROM batch_pytest_exits WHERE batch_id=?",
                    [id.as_str()],
                    |r| {
                        Ok(crate::pytest::SessionExit {
                            code: r.get(0)?,
                            reason: r.get(1)?,
                        })
                    },
                )
                .optional()?,
        })
    }
}

pub(crate) fn upgrade_identities(db: &Connection, snapshots: &std::path::Path) -> Result<()> {
    let mut programs=db.prepare("SELECT p.batch_id,p.program,b.source FROM prepared_batches p JOIN batches b USING(batch_id)")?;
    let mut units =
        db.prepare("SELECT items FROM prepared_units WHERE batch_id=? ORDER BY unit_no")?;
    let mut save = db.prepare("INSERT OR IGNORE INTO batch_identities VALUES(?,?,?)")?;
    for row in programs.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
        ))
    })? {
        let (batch, raw, source) = row?;
        let program: crate::flow::Program = serde_json::from_str(&raw)?;
        if !snapshots
            .join(program.snapshot.as_str())
            .join("manifest")
            .is_file()
        {
            continue;
        }
        let snapshot = crate::snapshot::Snapshot::load(snapshots, &program.snapshot)?;
        let prefix = crate::domain::IdentityPrefix::new(
            &source,
            &snapshot.identity_manifest(),
            program.fingerprint.adapter().id(),
        )?;
        for raw in units.query_map([&batch], |r| r.get::<_, String>(0))? {
            for item in serde_json::from_str::<Vec<crate::pytest::Item>>(&raw?)? {
                let id = prefix.id(
                    &item.logical_path,
                    &item.identity_parameters(&program.occurrence),
                )?;
                save.execute(params![batch, item.nodeid, id.as_str()])?;
            }
        }
    }
    Ok(())
}

fn index_context(
    db: &Connection,
    id: &str,
    environment: &str,
    single_session: bool,
    groups: &[Vec<String>],
) -> Result<()> {
    db.prepare_cached(
        "INSERT INTO batch_contexts(batch_id,environment,single_session) VALUES(?,?,?)",
    )?
    .execute(params![id, environment, single_session])?;
    if !groups.is_empty() {
        let mut member =
            db.prepare_cached("INSERT INTO grouped_members(batch_id,selector) VALUES(?,?)")?;
        for selector in groups.iter().flatten() {
            member.execute(params![id, selector])?;
        }
    }
    Ok(())
}

/// Store script permissions on the same immutable member rows used when
/// granting replacements and end copies. Bind the identity only once the
/// scheduler knows the runner's actual profile.
fn index_script(db: &Connection, id: &str, selectors: &[String], disabled: bool) -> Result<()> {
    use crate::adapter::script;
    let (repeat, parallel) = script::task(selectors)?.permissions();
    if disabled || !repeat {
        db.execute(
            "UPDATE batch_members SET retry_allowed=0 WHERE batch_id=?",
            [id],
        )?;
    } else if parallel {
        db.execute(
            "INSERT INTO end_copy_members VALUES(?,?)",
            params![id, selectors[0]],
        )?;
    }
    db.execute(
        "INSERT INTO batch_failfast(batch_id,maximum) VALUES(?,0)",
        [id],
    )?;
    db.execute(
        "INSERT INTO prepared_units(batch_id,unit_no,items,reason) VALUES(?,0,'[]',?)",
        [id, script::MISSING_PROFILE],
    )?;
    Ok(())
}

fn index_retry_policy(
    db: &Connection,
    id: &str,
    policy: &crate::pytest::RetryPolicy,
) -> Result<()> {
    // The policy is immutable. Keep its decision on the existing selector row.
    if policy.disabled {
        db.prepare_cached("UPDATE batch_members SET retry_allowed=0 WHERE batch_id=?")?
            .execute([id])?;
    } else if !policy.excluded.is_empty() {
        let mut exclude = db.prepare_cached(
            "UPDATE batch_members SET retry_allowed=0 WHERE batch_id=? AND selector=?",
        )?;
        for selector in &policy.excluded {
            exclude.execute(params![id, selector])?;
        }
    }
    Ok(())
}

fn index_members(db: &Connection, id: &str, selection: &str) -> Result<()> {
    db.prepare_cached(
        "INSERT OR IGNORE INTO batch_members(batch_id,selector,collection_rank) SELECT ?1,value,key FROM json_each(?2)",
    )?
    .execute(params![id, selection])?;
    db.prepare_cached(
        "INSERT INTO batch_work SELECT ?, count(*) FROM batch_members WHERE batch_id=?1",
    )?
    .execute([id])?;
    Ok(())
}
fn restore_retry_policy(db: &Connection, id: &str) -> Result<()> {
    let policy: Option<String> = db
        .prepare_cached(
            "SELECT json_extract(requested,'$.header.pytest_retry') FROM batches WHERE batch_id=?",
        )?
        .query_row([id], |r| r.get(0))?;
    if let Some(raw) = policy {
        index_retry_policy(db, id, &serde_json::from_str(&raw)?)?;
    }
    Ok(())
}

// An adapter may report an invocation error (for example failed fixture
// cleanup) independently of a successful member. Only winning deliveries
// contribute, both on normal completion and on controller recovery.
const FAILED_RESULT: &str = "(json_extract(r.delivery,'$.outcome')='failed'
    OR json_type(r.delivery,'$.adapter_report.invocation_failed')='true')";

// A Flutter file can be selected before the SDK has applied its VM filter.
// A batch made up solely of such files is an empty selection (exit 2).
// Use the same rule for normal completion and reconstruction of terminal rows.
// The first nonempty winner ends the second check, even for large batches.
fn terminal_code_sql(batch: &str) -> String {
    format!("CASE
        WHEN EXISTS(SELECT 1 FROM winners w JOIN results r USING(attempt_id)
                WHERE w.batch_id={batch} AND {FAILED_RESULT})
             OR EXISTS(SELECT 1 FROM batch_failfast WHERE batch_id={batch} AND stopped) THEN 1
        WHEN EXISTS(SELECT 1 FROM winners WHERE batch_id={batch})
             AND NOT EXISTS(SELECT 1 FROM winners w JOIN results r USING(attempt_id)
                WHERE w.batch_id={batch} AND (json_extract(r.delivery,'$.outcome') IS NOT 'skipped'
                    OR json_extract(r.delivery,'$.adapter_report.flutter.no_vm_tests') IS NOT 1)) THEN 2
        ELSE 0 END")
}

pub(crate) fn upgrade(db: &Connection) -> Result<i64> {
    let legacy: bool = db.query_row(
        "SELECT NOT EXISTS(SELECT 1 FROM pragma_table_info('batch_members') WHERE name='retry_allowed')",
        [], |r|r.get(0),
    )?;
    if legacy {
        db.execute_batch(
            "ALTER TABLE batch_members ADD COLUMN retry_allowed INTEGER NOT NULL DEFAULT 1",
        )?;
    }
    // An interrupted session can be split into fresh unit numbers. Preserve
    // the adapter's original order independently of those mutable numbers.
    if !db.column_exists(None, "batch_members", "collection_rank")? {
        db.execute_batch(
            "ALTER TABLE batch_members ADD COLUMN collection_rank INTEGER;
             UPDATE batch_members AS m SET collection_rank=j.key
             FROM batches b, json_each(b.selection) j
             WHERE b.open AND m.batch_id=b.batch_id AND m.selector=j.value",
        )?;
    }
    let mut statement = db.prepare(
        "SELECT batch_id FROM batches WHERE batch_id NOT IN (SELECT batch_id FROM batch_work)",
    )?;
    let ids = statement
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for id in ids {
        let selection: String = db.query_row(
            "SELECT selection FROM batches WHERE batch_id=?",
            [&id],
            |r| r.get(0),
        )?;
        index_members(db, &id, &selection)?;
        if !legacy {
            restore_retry_policy(db, &id)?;
        }
        // 02.W recorded the logical path in the identity before adapter selection keys were explicit.
        db.prepare_cached("INSERT OR IGNORE INTO reservations(batch_id,selector,attempt_id)
            SELECT a.batch_id, m.selector, a.attempt_id FROM attempts a
            JOIN batch_members m ON a.batch_id=m.batch_id AND m.selector=json_extract(a.start,'$.identity.logical_path')
            WHERE a.batch_id=? ORDER BY a.rowid")?.execute([&id])?;
        db.prepare_cached(
            "UPDATE batch_work SET remaining=remaining-(SELECT count(*) FROM reservations r
            JOIN winners w USING(attempt_id) WHERE r.batch_id=?1) WHERE batch_id=?1",
        )?
        .execute([&id])?;
        db.prepare_cached("UPDATE batches SET open=0 WHERE batch_id=?1 AND (SELECT remaining FROM batch_work WHERE batch_id=?1)=0")?.execute([&id])?;
    }
    if legacy {
        // The schema change and backfill share the controller's startup transaction.
        let mut batches = db.prepare("SELECT batch_id FROM batches")?;
        for id in batches.query_map([], |r| r.get::<_, String>(0))? {
            restore_retry_policy(db, &id?)?;
        }
    }
    // Only upgrades need the submitted header. New batches already have it in memory.
    let mut missing = db.prepare(
        "SELECT batch_id,json_extract(requested,'$.header.environment'),
                json_extract(requested,'$.header.single_session'),
                coalesce(json_extract(requested,'$.header.groups'),'[]')
         FROM batches WHERE batch_id NOT IN (SELECT batch_id FROM batch_contexts)",
    )?;
    let mut rows = missing.query([])?;
    while let Some(row) = rows.next()? {
        let groups: Vec<Vec<String>> = serde_json::from_str(&row.get::<_, String>(3)?)?;
        index_context(
            db,
            &row.get::<_, String>(0)?,
            &row.get::<_, String>(1)?,
            row.get(2)?,
            &groups,
        )?;
    }
    db.execute_batch(&format!(
        "INSERT OR IGNORE INTO batch_terminal
         SELECT b.batch_id, {}
         FROM batches b WHERE b.open=0 AND NOT EXISTS(
             SELECT 1 FROM batch_terminal t WHERE t.batch_id=b.batch_id)",
        terminal_code_sql("b.batch_id")
    ))?;
    rerank(db, "controller_recovered")?;
    Ok(
        db.query_row("SELECT COALESCE(max(seq),0) FROM batches", [], |row| {
            row.get(0)
        })?,
    )
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Eligibility {
    pub generation: u64,
    pub wait_reason: Option<String>,
}
/// One execution unit and the focus generation used to prepare its preview.
/// The writer still checks live eligibility, reservations and the slot.
pub(crate) struct UnitContext {
    pub batch_id: BatchId,
    pub generation: u64,
    pub source: String,
    pub environment: String,
    pub repeat_safe: bool,
    pub parallel_safe: bool,
}

impl UnitContext {
    pub(crate) fn can_claim_preview(&self, db: &Connection) -> Result<bool> {
        Ok(dispatch_state(db, &self.batch_id, Some(self.generation))?
            .eligibility
            .wait_reason
            .is_none())
    }
}

pub(crate) fn unit_context(
    db: &Connection,
    id: &BatchId,
    items: &[crate::adapter::Item],
) -> Result<UnitContext> {
    let batch = id.as_str();
    let (source, environment, generation) = db
        .prepare_cached(
            "SELECT b.source,c.environment,q.generation
             FROM batches b JOIN batch_contexts c USING(batch_id) CROSS JOIN queue_focus q
             WHERE b.batch_id=? AND q.singleton=1",
        )?
        .query_row([batch], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .optional()?
        .ok_or_else(|| Error::Missing("batch".into()))?;
    // end_copy_members already excludes mandatory groups and single sessions.
    let mut permission = db.prepare_cached(
        "SELECT retry_allowed, CASE WHEN ?3 THEN EXISTS(
             SELECT 1 FROM end_copy_members WHERE batch_id=?1 AND selector=?2)
             ELSE 0 END FROM batch_members WHERE batch_id=?1 AND selector=?2",
    )?;
    let mut repeat_safe = true;
    let mut parallel_safe = false;
    for item in items {
        let (retry, copy): (bool, bool) = permission
            .query_row(params![batch, item.nodeid, items.len() == 1], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?
            .ok_or_else(|| Error::Conflict("outside batch selection".into()))?;
        repeat_safe &= retry;
        parallel_safe = copy;
    }
    Ok(UnitContext {
        batch_id: id.clone(),
        generation,
        source,
        environment,
        repeat_safe,
        parallel_safe,
    })
}

struct DispatchState {
    eligibility: Eligibility,
    source: String,
    snapshot: String,
    environment: String,
    single_session: bool,
}
fn dispatch_state(
    db: &Connection,
    batch: &BatchId,
    generation: Option<u64>,
) -> Result<DispatchState> {
    let sql =
        "SELECT b.open,q.batch_id,q.generation,b.source,b.snapshot,c.environment,c.single_session,
                    b.priority,(SELECT priority FROM collection_queue WHERE priority IS NOT NULL
                    ORDER BY priority DESC,sequence LIMIT 1),
                    EXISTS(SELECT 1 FROM calibration_work w WHERE w.batch_id=b.batch_id)
             FROM batches b JOIN batch_contexts c USING(batch_id) CROSS JOIN queue_focus q
             WHERE b.batch_id=? AND q.singleton=1";
    let (
        open,
        active,
        current,
        source,
        snapshot,
        environment,
        single_session,
        priority,
        pending,
        calibration,
    ) = db
        .prepare_cached(sql)?
        .query_row([batch.as_str()], |r| {
            Ok((
                r.get::<_, bool>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, u64>(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
                r.get(7)?,
                r.get(8)?,
                r.get::<_, bool>(9)?,
            ))
        })
        .optional()?
        .ok_or_else(|| Error::Missing("batch".into()))?;
    let reason = if !open {
        Some("batch_finished")
    } else if crate::failfast::stopped(db, batch.as_str())? {
        Some(crate::failfast::REASON)
    } else if calibration {
        None
    } else if generation != Some(current) {
        Some("stale_generation")
    } else if crate::flow::frontier::yields_to_discovery(priority, pending) {
        Some("higher_priority_collection")
    } else if active.as_deref() != Some(batch.as_str())
        && !crate::flow::frontier::reachable(db, batch.as_str())?
    {
        Some("not_in_focus")
    } else {
        None
    };
    Ok(DispatchState {
        eligibility: Eligibility {
            generation: current,
            wait_reason: reason.map(str::to_owned),
        },
        source,
        snapshot,
        environment,
        single_session,
    })
}
pub(crate) fn current_grant(db: &Connection, start: &Start) -> Result<bool> {
    Ok(dispatch_state(db, &start.key.batch_id, start.generation)?
        .eligibility
        .wait_reason
        .is_none())
}
impl Store {
    pub fn eligibility(&self, batch: &BatchId, generation: u64) -> Result<Eligibility> {
        Ok(dispatch_state(&self.read()?, batch, Some(generation))?.eligibility)
    }
    pub fn set_priority(&self, batch: BatchId, priority: i64) -> Result<Focus> {
        self.write(move |db| {
            let tx = db.transaction()?;
            if tx
                .prepare_cached("UPDATE batches SET priority=? WHERE batch_id=? AND open=1")?
                .execute(params![priority, batch.as_str()])?
                == 0
            {
                return Err(Error::Conflict("batch is missing or finished".into()));
            }
            rerank(&tx, "priority_changed")?;
            let focus = read_focus(&tx)?;
            crate::profile::decision(&tx, batch.as_str(), None, "priority_changed")?;
            tx.commit()?;
            Ok(focus)
        })
    }
}
/// All members are granted atomically. Check the live queue once inside the
/// writer transaction, then verify every member against that same batch.
pub(crate) fn reserve(db: &Connection, grants: &[Start], bound_unit: bool) -> Result<()> {
    let first = grants
        .first()
        .ok_or_else(|| Error::Invalid("empty start unit".into()))?;
    let batch = &first.key.batch_id;
    let context = dispatch_state(db, batch, first.generation)?;
    if let Some(reason) = context.eligibility.wait_reason {
        return Err(Error::Conflict(reason));
    }
    if crate::adapter::Kind::from_id(&first.identity.adapter)
        .is_some_and(crate::adapter::Kind::is_gradle)
    {
        let session_size = if context.single_session {
            if !bound_unit {
                return Err(Error::Conflict("group_start_required".into()));
            }
            Some(
                db.prepare_cached("SELECT count(*) FROM batch_members WHERE batch_id=?")?
                    .query_row([batch.as_str()], |row| row.get(0))?,
            )
        } else {
            None
        };
        crate::adapter::android::check_scope(grants, session_size)?;
    }
    let mut membership = db.prepare_cached(
        "SELECT EXISTS(SELECT 1 FROM batch_members WHERE batch_id=?1 AND selector=?2),
                CASE WHEN ?3 THEN 0 ELSE EXISTS(
                    SELECT 1 FROM grouped_members WHERE batch_id=?1 AND selector=?2) END",
    )?;
    let mut insert =
        db.prepare_cached("INSERT INTO reservations VALUES(?,?,?) ON CONFLICT DO NOTHING")?;
    for start in grants {
        if &start.key.batch_id != batch
            || start.generation != first.generation
            || start.snapshot_id.as_str() != context.snapshot
            || start.identity.source != context.source
            || start.environment != context.environment
        {
            return Err(Error::Conflict("start differs from bound batch".into()));
        }
        let selector = start
            .selector
            .as_deref()
            .ok_or_else(|| Error::Invalid("missing adapter selection key".into()))?;
        let (selected, grouped): (bool, bool) = membership
            .query_row(params![batch.as_str(), selector, bound_unit], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?;
        if (context.single_session || grouped) && !bound_unit {
            return Err(Error::Conflict("group_start_required".into()));
        }
        if !selected {
            return Err(Error::Conflict("outside batch selection".into()));
        }
        if start.purpose == crate::domain::Purpose::Copy {
            // The copy retains the original selector reservation.
            continue;
        }
        let attempt = start.key.attempt_id.as_str();
        if insert.execute(params![batch.as_str(), selector, attempt])? == 0 {
            let same: bool = db
                .prepare_cached(
                    "SELECT EXISTS(SELECT 1 FROM reservations
                        WHERE batch_id=? AND selector=? AND attempt_id=?)",
                )?
                .query_row(params![batch.as_str(), selector, attempt], |r| r.get(0))?;
            if !same {
                return Err(Error::Conflict("already_granted".into()));
            }
        }
    }
    Ok(())
}
/// Persist the first terminal decision in the caller's writer transaction.
pub(crate) fn cancel_open(db: &Connection, id: &str) -> Result<bool> {
    let open: bool = db
        .query_row("SELECT open FROM batches WHERE batch_id=?", [id], |r| {
            r.get(0)
        })
        .optional()?
        .ok_or_else(|| Error::Missing("batch".into()))?;
    if !open || db.execute("INSERT OR IGNORE INTO batch_terminal VALUES(?,4)", [id])? == 0 {
        return Ok(false);
    }
    db.execute("UPDATE batches SET open=0 WHERE batch_id=?", [id])?;
    crate::failfast::stop_after_terminal(db, id, "batch_cancelled")?;
    Ok(true)
}

pub(crate) fn complete(db: &Connection, start: &Start) -> Result<()> {
    complete_count(db, start.key.batch_id.as_str(), 1)
}
pub(crate) fn complete_count(db: &Connection, b: &str, count: usize) -> Result<()> {
    if count == 0 {
        return Ok(());
    }
    let remaining:Option<i64>=db.prepare_cached("UPDATE batch_work SET remaining=remaining-?2 WHERE batch_id=?1 AND remaining>=?2 RETURNING remaining")?.query_row(params![b,count],|r|r.get(0)).optional()?;
    if remaining == Some(0) {
        db.prepare_cached(&format!(
            "INSERT OR IGNORE INTO batch_terminal
             SELECT ?1, {}",
            terminal_code_sql("?1")
        ))?
        .execute([b])?;
        db.prepare_cached("UPDATE batches SET open=0 WHERE batch_id=?")?
            .execute([b])?;
        rerank(db, "batch_completed")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
