use crate::{
    Result,
    domain::BatchId,
    history::{self, AttemptSummary},
};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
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
    #[serde(default)]
    pub coverage_known: bool,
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
    // Keep historical observations, but only count classes of currently configured slots.
    let mut coverage=db.prepare_cached(&format!("{USABLE} SELECT DISTINCT m.host FROM learning_context c JOIN learning_latest m ON m.test=c.test AND m.environment=c.environment
      JOIN usable u ON u.host=m.host AND u.profile=m.profile WHERE c.attempt=? AND c.runtime_version=1 AND m.samples>0 ORDER BY m.host"))?;
    let mut tests = Vec::with_capacity(selectors.len());
    for selector in selectors {
        let attempts = by_test.remove(&selector).unwrap_or_default();
        let mut measured = BTreeSet::new();
        let bound = attempts.iter().find_map(|r| r.attempt_id.as_deref());
        let coverage_known = if let Some(attempt) = bound {
            db.query_row(
                "SELECT EXISTS(SELECT 1 FROM learning_context WHERE attempt=? AND runtime_version=1)",
                [attempt],
                |r| r.get(0),
            )?
        } else {
            false
        };
        if let Some(attempt) = bound {
            for host in coverage.query_map([attempt], |r| r.get::<_, String>(0))? {
                measured.insert(host?);
            }
        }
        tests.push(TestDetail {
            selector,
            attempts,
            measured_hosts: measured.into_iter().collect(),
            coverage_known,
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

pub(super) const USABLE:&str="WITH classes AS (
        SELECT h.host,h.hardware,CAST(json_extract(r.registration,'$.slots') AS INTEGER) slots,
            coalesce((SELECT class FROM learning_classes c WHERE c.host=h.host AND c.worker=''),'') base
        FROM learning_hosts h JOIN runner_hosts r USING(host) WHERE r.mode<>'removed'
    ), overrides AS (
        SELECT h.host,c.class FROM classes h JOIN learning_classes c ON c.host=h.host
        WHERE c.worker=printf('worker-%d',CAST(substr(c.worker,8) AS INTEGER))
            AND CAST(substr(c.worker,8) AS INTEGER) BETWEEN 1 AND h.slots
    ), usable AS (
        SELECT h.host,h.hardware||'/'||o.class AS profile FROM classes h JOIN overrides o USING(host)
        UNION SELECT h.host,h.hardware||'/'||h.base FROM classes h
            WHERE h.slots>(SELECT count(*) FROM overrides o WHERE o.host=h.host)
    )";
