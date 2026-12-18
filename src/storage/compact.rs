//! The wire representation stays complete. Only cold reads hydrate immutable
//! evidence; scheduling and monitoring query the small per-attempt projection.
use crate::{
    Error, Result,
    domain::{Start, TestIdentity, digest},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

const SCHEMA:&str="
CREATE TABLE IF NOT EXISTS evidence_pool(id INTEGER PRIMARY KEY, sha TEXT UNIQUE NOT NULL, payload TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS test_proofs(test_id TEXT PRIMARY KEY,identity TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS evidence_version(version INTEGER PRIMARY KEY);
";
#[derive(Serialize, Deserialize)]
pub(crate) struct Manifest {
    sha: String,
    body: String,
}
impl Manifest {
    pub fn new(start: &Start) -> Result<Self> {
        let body = serde_json::to_string(&start.identity.manifest)?;
        Ok(Self {
            sha: digest(body.as_bytes()),
            body,
        })
    }
    pub fn store(&self, db: &Connection) -> Result<i64> {
        intern(db, &self.sha, &self.body)
    }
}
fn intern(db: &Connection, sha: &str, body: &str) -> Result<i64> {
    if let Some(id) = db
        .prepare_cached("SELECT id FROM evidence_pool WHERE sha=?")?
        .query_row([sha], |r| r.get(0))
        .optional()?
    {
        return Ok(id);
    }
    db.prepare_cached("INSERT INTO evidence_pool(sha,payload) VALUES(?,?)")?
        .execute(params![sha, body])?;
    Ok(db.last_insert_rowid())
}
pub(crate) fn put_text(db: &Connection, body: &str) -> Result<String> {
    Ok(intern(db, &digest(body.as_bytes()), body)?.to_string())
}
pub(crate) fn text(db: &Connection, raw: String) -> Result<String> {
    match raw.parse::<i64>() {
        Ok(id) => Ok(db
            .prepare_cached("SELECT payload FROM evidence_pool WHERE id=?")?
            .query_row([id], |r| r.get(0))?),
        Err(_) => Ok(raw),
    }
}
pub(crate) fn prepare(s: &Start, manifest: i64) -> Result<(String, String)> {
    let i = &s.identity;
    let proof = serde_json::to_string(
        &serde_json::json!({"source":i.source,"manifest":manifest,"adapter":i.adapter,
     "logical_path":i.logical_path,"parameters":i.parameters}),
    )?;
    let mut hot = projection(s);
    hot.identity.parameters.clear();
    Ok((proof, serde_json::to_string(&hot)?))
}
pub(crate) fn projection(s: &Start) -> Start {
    let i = &s.identity;
    Start {
        identity: TestIdentity {
            source: i.source.clone(),
            manifest: Default::default(),
            adapter: i.adapter.clone(),
            logical_path: i.logical_path.clone(),
            parameters: i.parameters.clone(),
        },
        key: s.key.clone(),
        snapshot_id: s.snapshot_id.clone(),
        environment: s.environment.clone(),
        host_id: s.host_id.clone(),
        worker_id: s.worker_id.clone(),
        block_id: s.block_id.clone(),
        occupancy_id: s.occupancy_id.clone(),
        purpose: s.purpose,
        generation: s.generation,
        selector: s.selector.clone(),
        required: s.required.clone(),
    }
}
pub(crate) fn store(db: &Connection, s: &Start, manifest: i64) -> Result<String> {
    let (proof, raw) = prepare(s, manifest)?;
    let id = s.key.test_id.as_str();
    let n = db
        .prepare_cached("INSERT INTO test_proofs VALUES(?,?) ON CONFLICT DO NOTHING")?
        .execute(params![id, proof])?;
    if n == 0
        && !db
            .prepare_cached("SELECT identity=?2 FROM test_proofs WHERE test_id=?1")?
            .query_row(params![id, proof], |r| r.get::<_, bool>(0))?
    {
        return Err(Error::Conflict("test identity evidence".into()));
    }
    Ok(raw)
}
/// Restore an occupancy without asking SQLite to expand the entire snapshot
/// into each JSON row. Legacy rows still carry their own complete proof.
pub(crate) enum Session {
    Controller,
    Runner,
}

pub(crate) fn session(db: &Connection, leader: &str, side: Session) -> Result<Vec<Start>> {
    let sql = match side {
        Session::Controller => {
            "SELECT a.start,CASE WHEN json_type(p.identity,'$.manifest')='integer' THEN p.identity END
            FROM runner_parts m JOIN attempts a ON a.attempt_id=m.attempt
            LEFT JOIN test_proofs p ON p.test_id=a.test_id WHERE m.leader=? ORDER BY a.rowid"
        }
        Session::Runner => {
            "SELECT j.grant,CASE WHEN json_type(p.identity,'$.manifest')='integer' THEN p.identity END FROM jobs j
            LEFT JOIN test_proofs p ON p.test_id=json_extract(j.grant,'$.test_id')
            WHERE j.attempt=?1 OR j.leader=?1 ORDER BY j.ordinal"
        }
    };
    #[derive(Deserialize)]
    struct Proof {
        source: String,
        adapter: String,
        logical_path: String,
        parameters: std::collections::BTreeMap<String, crate::domain::Parameter>,
        manifest: i64,
    }
    let mut q = db.prepare_cached(sql)?;
    let mut rows = q.query([leader])?;
    let mut evidence = std::collections::BTreeMap::<i64, crate::domain::IdentityManifest>::new();
    let mut grants = Vec::new();
    while let Some(row) = rows.next()? {
        let mut grant: Start = serde_json::from_str(&row.get::<_, String>(0)?)?;
        if let Some(raw) = row.get::<_, Option<String>>(1)? {
            let proof: Proof = serde_json::from_str(&raw)?;
            let files = match evidence.entry(proof.manifest) {
                std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::btree_map::Entry::Vacant(e) => {
                    let body: String = db
                        .prepare_cached("SELECT payload FROM evidence_pool WHERE id=?")?
                        .query_row([proof.manifest], |r| r.get(0))?;
                    e.insert(serde_json::from_str(&body)?)
                }
            };
            grant.identity = TestIdentity {
                source: proof.source,
                adapter: proof.adapter,
                logical_path: proof.logical_path,
                parameters: proof.parameters,
                manifest: files.clone(),
            };
        }
        if grant.key.test_id != grant.identity.id()? {
            return Err(Error::Conflict("session identity evidence".into()));
        }
        grants.push(grant);
    }
    Ok(grants)
}

/// Versioned, transactional conversion of v1.0.1 rows. Page through row IDs
/// to avoid retaining all old manifests in memory at once.
pub(crate) fn install(db: &Connection, runner: bool) -> Result<()> {
    db.execute_batch(SCHEMA)?;
    let (table, col) = if runner {
        ("jobs", "grant")
    } else {
        ("attempts", "start")
    };
    let view = if runner { "full_jobs" } else { "full_attempts" };
    db.execute_batch(&format!(
        "CREATE VIEW IF NOT EXISTS {view} AS SELECT a.rowid AS rowid,a.*,
 CASE WHEN json_type(p.identity,'$.manifest')='integer' THEN
  json_set(a.{col},'$.identity',json_set(p.identity,'$.manifest',json(m.payload)))
 ELSE a.{col} END AS original
 FROM {table} a LEFT JOIN test_proofs p ON p.test_id=json_extract(a.{col},'$.test_id')
 LEFT JOIN evidence_pool m ON m.id=json_extract(p.identity,'$.manifest')"
    ))?;
    if db.query_row(
        "SELECT EXISTS(SELECT 1 FROM evidence_version WHERE version=1)",
        [],
        |r| r.get::<_, bool>(0),
    )? {
        return Ok(());
    }
    if !runner {
        let mut cursor = 0;
        loop {
            let Some((id, raw)) = db
                .query_row(
                    "SELECT rowid,identity FROM test_proofs WHERE rowid>? ORDER BY rowid LIMIT 1",
                    [cursor],
                    |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
                )
                .optional()?
            else {
                break;
            };
            cursor = id;
            let mut proof: serde_json::Value = serde_json::from_str(&raw)?;
            if proof["manifest"].is_object() {
                let body = proof["manifest"].to_string();
                proof["manifest"] = intern(db, &digest(body.as_bytes()), &body)?.into();
                db.execute(
                    "UPDATE test_proofs SET identity=? WHERE rowid=?",
                    params![proof.to_string(), id],
                )?;
            }
        }
    }
    let mut cursor = 0;
    let mut next = db.prepare(&format!(
        "SELECT rowid,json_extract({col},'$.identity.manifest'),
         json_set({col},'$.identity.manifest',json('{{}}')) FROM {table} WHERE rowid>? ORDER BY rowid LIMIT 1"
    ))?;
    let mut update = db.prepare(&format!("UPDATE {table} SET {col}=? WHERE rowid=?"))?;
    while let Some((id, body, raw)) = next
        .query_row([cursor], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, String>(2)?,
            ))
        })
        .optional()?
    {
        cursor = id;
        let Some(body) = body else {
            continue;
        };
        let s: Start = serde_json::from_str(&raw)?;
        let raw = store(db, &s, intern(db, &digest(body.as_bytes()), &body)?)?;
        update.execute(params![raw, id])?;
    }
    db.execute("INSERT INTO evidence_version VALUES(1)", [])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::Store;
    use serde_json::json;

    #[test]
    fn bounded_evidence_and_lossless_legacy_conversion() -> Result<()> {
        let home = tempfile::tempdir()?;
        let path = home.path().join("shardpacer.sqlite3");
        let db = Connection::open(&path)?;
        db.execute_batch(crate::storage::SCHEMA)?;
        let manifest: std::collections::BTreeMap<_, _> = (0..4000)
            .map(|i| (format!("source/{i}.py"), digest(i.to_string().as_bytes())))
            .collect();
        let identity = TestIdentity {
            source: "repo".into(),
            adapter: "pytest/v1".into(),
            logical_path: "tests/unit.py::a".into(),
            parameters: Default::default(),
            manifest: manifest.into(),
        };
        let original: Start = serde_json::from_value(
            json!({"batch_id":"b","test_id":identity.id()?,"attempt_id":"a","identity":identity,"snapshot_id":"s","environment":"env","host_id":"h","worker_id":"w","block_id":"q","occupancy_id":"o","purpose":"regular","required":["report"]}),
        )?;
        let legacy = serde_json::to_string(&original)?;
        db.execute(
            "INSERT INTO test_proofs VALUES(?,?)",
            params![
                original.key.test_id.as_str(),
                serde_json::to_string(&identity)?
            ],
        )?;
        db.execute(
            "INSERT INTO attempts VALUES('a','b',?,?,'{}','{}',NULL)",
            params![original.key.test_id.as_str(), legacy],
        )?;
        db.execute("INSERT INTO results VALUES('a','{}','b',NULL,0)", [])?;
        db.execute(
            "INSERT INTO timings VALUES('a',?)",
            [r#"{"quality":"measured","nanos":789}"#],
        )?;
        drop(db);
        let store = Store::open(home.path())?;
        let mut db = Connection::open(&path)?;
        let full = |db: &Connection| -> Result<Start> {
            let raw: String = db.query_row(
                "SELECT original FROM full_attempts WHERE attempt_id='a'",
                [],
                |r| r.get(0),
            )?;
            Ok(serde_json::from_str(&raw)?)
        };
        assert_eq!(full(&db)?, original);
        assert_eq!(
            db.query_row(
                "SELECT value FROM timing_values WHERE attempt_id='a'",
                [],
                |r| r.get::<_, u64>(0)
            )?,
            789
        );
        let count =
            std::env::var("SHARDPACER_GROWTH_ATTEMPTS").map_or(250, |n| n.parse::<u64>().unwrap());
        let mut v = original.clone();
        let manifest = Manifest::new(&v)?.store(&db)?;
        let tx = db.transaction()?;
        for index in 1..=count {
            v.key.attempt_id = format!("attempt-{index}").try_into()?;
            let a = v.key.attempt_id.as_str();
            let raw = super::store(&tx, &v, manifest)?;
            tx.prepare_cached("INSERT INTO attempts VALUES(?,'b',?,?,'{}','{}',NULL)")?
                .execute(params![a, v.key.test_id.as_str(), raw])?;
            tx.prepare_cached("INSERT INTO results VALUES(?,'{}','binding',NULL,0)")?
                .execute([a])?;
            tx.prepare_cached(
                "INSERT INTO timings VALUES(?,json_object('quality','measured','nanos',?))",
            )?
            .execute(params![a, index])?;
        }
        tx.commit()?;
        assert_eq!(
            db.query_row("SELECT count(*) FROM evidence_pool", [], |row| row
                .get::<_, usize>(0))?,
            1
        );
        assert_eq!(
            db.query_row(
                "SELECT sum(json_extract(runtime,'$.nanos')) FROM timings",
                [],
                |row| row.get::<_, u64>(0)
            )?,
            789 + count * (count + 1) / 2
        );
        crate::storage::maintenance::compact_controller(&mut db, "growth-test")?;
        let bytes: u64 = db.query_row(
            "SELECT page_size*page_count FROM pragma_page_size,pragma_page_count",
            [],
            |r| r.get(0),
        )?;
        eprintln!(
            "growth: {count} extra attempts, previous grant bytes per attempt {}, database bytes {bytes}",
            legacy.len()
        );
        assert!(bytes < 4_000_000 + count * 2500);
        assert_eq!(full(&db)?, original);
        assert_eq!(
            db.query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0))?,
            "ok"
        );
        drop(store);
        Ok(())
    }
}

#[cfg(test)]
mod measure;
