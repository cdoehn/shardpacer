use crate::clock::Stamp;
use crate::domain::{BatchId, SnapshotId};
use crate::store::{Store, json};
use crate::{Error, Result};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

pub(crate) const SCHEMA:&str="
CREATE TABLE IF NOT EXISTS batches(
 seq INTEGER PRIMARY KEY, batch_id TEXT NOT NULL UNIQUE,
 source TEXT NOT NULL, request_id TEXT, requested TEXT NOT NULL, snapshot TEXT NOT NULL,
 selection TEXT NOT NULL, priority INTEGER NOT NULL,received TEXT NOT NULL, open INTEGER NOT NULL DEFAULT 1,
 UNIQUE(source,request_id)
);
CREATE INDEX IF NOT EXISTS batch_rank ON batches(open, priority DESC, seq);
CREATE TABLE IF NOT EXISTS queue_focus(singleton INTEGER PRIMARY KEY CHECK(singleton=1), batch_id TEXT, generation INTEGER NOT NULL);
INSERT OR IGNORE INTO queue_focus VALUES(1,NULL,0);";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Submission {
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
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Batch {
    pub batch_id: BatchId,
    pub submission: Submission,
    pub resolved_snapshot: SnapshotId,
    pub selection: Vec<String>,
    pub priority: i64,
    pub received: Stamp,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Focus {
    pub batch_id: Option<BatchId>,
    pub generation: u64,
}
/// Collected only for the lifetime of one upload connection.
pub struct Upload {
    pub header: Submission,
    pub requested: Vec<String>,
    pub resolved: Vec<String>,
    pub received: Stamp,
}
#[derive(Serialize, Deserialize)]
struct Binding {
    header: Submission,
    selectors: Vec<String>,
}

/// Group membership is a transitive equivalence relation. Preserve collection order separately.
fn normalized_groups(groups: &[Vec<String>]) -> Result<Vec<Vec<String>>> {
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
fn read_focus(db: &Connection) -> Result<Focus> {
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
fn rerank(db: &Connection) -> Result<()> {
    let candidate:Option<String>=db.prepare_cached("SELECT batch_id FROM batches WHERE open=1 ORDER BY priority DESC, batch_id IS (SELECT batch_id FROM queue_focus WHERE singleton=1) DESC,seq ASC LIMIT 1")?.query_row([],|r|r.get(0)).optional()?;
    db.prepare_cached("UPDATE queue_focus SET batch_id=?1,generation=generation+1 WHERE singleton=1 AND batch_id IS NOT ?1")?.execute([candidate])?;
    Ok(())
}
impl Store {
    pub fn accept(&self, mut upload: Upload, resolved_snapshot: SnapshotId) -> Result<BatchId> {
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
            header: upload.header,
            selectors: upload.requested,
        };
        self.write(move |db|{
            let tx=db.transaction()?;
            let submitted=json(&binding)?;
            let h=&binding.header;
            if let Some(key)=&h.request_id {
                let found:Option<(String,String)>=tx.prepare_cached("SELECT batch_id,requested FROM batches WHERE source=? AND request_id=?")?.query_row(params![h.source,key],|r|Ok((r.get(0)?,r.get(1)?))).optional()?;
                if let Some((id,old))=found {
                    if submitted!=old{return Err(Error::Conflict("request ID has different original submission".into()));}
                    return id.try_into();
                }
            }
            if upload.resolved.is_empty() || upload.resolved.iter().any(String::is_empty){return Err(Error::Invalid("empty or incomplete selection".into()));}
            let members:HashSet<_>=upload.resolved.iter().collect();
            if h.groups.iter().flatten().any(|id|!members.contains(id)){return Err(Error::Invalid("group member is outside collection".into()));}
            let id:String=tx.query_row("SELECT 'b-' || lower(hex(randomblob(16)))",[],|r|r.get(0))?;
            tx.prepare_cached("INSERT INTO batches(batch_id,source,request_id,requested,snapshot,selection,priority,received) VALUES(?,?,?,?,?,?,?,?)")?
              .execute(params![id,h.source,h.request_id,submitted,resolved_snapshot.as_str(),json(&upload.resolved)?,h.priority,json(&upload.received)?])?;
            rerank(&tx)?;
            tx.commit()?;id.try_into()
        })
    }
    pub fn focus(&self) -> Result<Focus> {
        read_focus(&self.read()?)
    }
    pub fn batch(&self, id: &BatchId) -> Result<Batch> {
        let conn = self.read()?;
        let (header,snapshot,ids,priority,received)=conn.query_row("SELECT requested,snapshot,selection,priority,received FROM batches WHERE batch_id=?", [id.as_str()],|r|
            Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,i64>(3)?,r.get::<_,String>(4)?))
        ).optional()?.ok_or_else(||Error::Missing("batch".into()))?;
        Ok(Batch {
            batch_id: id.clone(),
            submission: serde_json::from_str::<Binding>(&header)?.header,
            resolved_snapshot: snapshot.try_into()?,
            selection: serde_json::from_str(&ids)?,
            priority,
            received: serde_json::from_str(&received)?,
        })
    }
}
