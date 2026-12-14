use crate::{
    Result,
    domain::BatchId,
    history::{self, AttemptSummary},
};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PageRequest {
    pub batch: BatchId,
    pub offset: u64,
    pub limit: u16,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DetailPage {
    pub batch: BatchId,
    pub offset: u64,
    pub total: u64,
    pub tests: Vec<TestDetail>,
    pub more_attempts: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TestDetail {
    pub selector: String,
    pub attempts: Vec<AttemptSummary>,
    pub measured_hosts: Vec<String>,
}

pub(super) fn page(db: &Connection, q: &PageRequest) -> Result<DetailPage> {
    let id = q.batch.as_str();
    let total = db.query_row(
        "SELECT count(*) FROM batch_members WHERE batch_id=?",
        [id],
        |r| r.get::<_, u64>(0),
    )?;
    let offset = q.offset.min(total);
    let mut query = db.prepare_cached(
        "SELECT selector FROM batch_members WHERE batch_id=? ORDER BY selector LIMIT ? OFFSET ?",
    )?;
    let selectors = query
        .query_map(params![id, q.limit.clamp(1, 64), offset], |r| {
            r.get::<_, String>(0)
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut rows = history::attempts(
        db,
        &q.batch,
        history::Filter::Page(&serde_json::to_string(&selectors)?),
    )?;
    let more_attempts = rows.len() > 256;
    rows.truncate(256);
    let mut by_test = BTreeMap::<_, Vec<_>>::new();
    for row in rows {
        if let Some(s) = &row.selector {
            by_test.entry(s.clone()).or_default().push(row);
        }
    }
    let mut coverage=db.prepare_cached("SELECT DISTINCT m.host FROM learning_context c JOIN learning_means m ON m.test=c.test AND m.environment=c.environment
        JOIN learning_hosts h ON h.host=m.host AND substr(m.profile,1,length(h.hardware)+1)=h.hardware||'/'
        WHERE c.attempt=? AND m.samples>0 ORDER BY m.host")?;
    let mut tests = Vec::with_capacity(selectors.len());
    for selector in selectors {
        let attempts = by_test.remove(&selector).unwrap_or_default();
        let mut measured = BTreeSet::new();
        if let Some(attempt) = attempts.iter().find_map(|r| r.attempt_id.as_deref()) {
            for host in coverage.query_map([attempt], |r| r.get::<_, String>(0))? {
                measured.insert(host?);
            }
        }
        tests.push(TestDetail {
            selector,
            attempts,
            measured_hosts: measured.into_iter().collect(),
        });
    }
    Ok(DetailPage {
        batch: q.batch.clone(),
        offset,
        total,
        tests,
        more_attempts,
    })
}
