//! A read-only, demand-driven projection for interactive test lists.
//! A window is always cut after filtering and ordering the whole batch.
mod evidence;
mod history;
mod load;
use super::TestDetail;
use crate::{Result, domain::BatchId};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use std::time::Instant;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
pub enum Column {
    Status,
    Test,
    Runner,
    Worker,
    #[default]
    Total,
    Elapsed,
    Setup,
    Call,
    Teardown,
    Start,
    End,
}
impl Column {
    pub const ALL: [Self; 11] = [
        Self::Status,
        Self::Test,
        Self::Runner,
        Self::Worker,
        Self::Total,
        Self::Elapsed,
        Self::Setup,
        Self::Call,
        Self::Teardown,
        Self::Start,
        Self::End,
    ];
}

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Filters {
    pub text: String,
    pub status: String,
    pub runner: String,
    pub minimum_ns: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TestQuery {
    pub batch: BatchId,
    pub column: Column,
    pub ascending: bool,
    pub filters: Filters,
    pub offset: usize,
    pub limit: u16,
    /// Pin the selection by proof identity across global reordering.
    pub anchor: Option<String>,
    pub inspect: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct TestRow {
    pub id: String,
    pub selector: String,
    pub status: String,
    pub runner: Option<String>,
    pub worker: Option<String>,
    pub total: Option<u64>,
    pub elapsed: Option<u64>,
    pub partial: bool,
    pub phases: [Option<u64>; 3],
    pub start: Option<u64>,
    pub end: Option<u64>,
    pub bundle: Option<(usize, usize)>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TestInfo {
    pub test: TestDetail,
    pub group: String,
    pub missing: Vec<String>,
    pub unresolved: Vec<String>,
    pub measurements: Vec<Measurement>,
    pub evidence: Vec<Proof>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Measurement {
    pub runner: String,
    pub nanos: u64,
    pub exact: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Proof {
    pub attempt: String,
    pub times: TestRow,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub errors: Vec<String>,
    pub artifacts: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TestWindow {
    pub request: TestQuery,
    pub total: usize,
    pub matches: usize,
    pub running: usize,
    pub failed: usize,
    #[serde(default)]
    pub totals: crate::domain::OutcomeTotals,
    pub exact: usize,
    pub reused: usize,
    pub first: usize,
    pub rows: Vec<TestRow>,
    pub info: Option<TestInfo>,
    pub workers: Vec<Bundle>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Bundle {
    pub runner: String,
    pub worker: String,
    pub position: usize,
    pub size: usize,
}

#[derive(Default)]
pub(super) struct Cache(BTreeMap<BatchId, Book>);

struct Order {
    column: Column,
    ascending: bool,
    filters: Filters,
    indices: Vec<usize>,
    running: usize,
    totals: crate::domain::OutcomeTotals,
}
#[derive(Default)]
struct Book {
    order: Option<Order>,
    members: Vec<TestRow>,
    names: HashMap<String, usize>,
    keys: HashMap<String, usize>,
    environment: Option<String>,
    watermark: i64,
    cleaned: i64,
    counts: HashMap<String, usize>,
    positions: HashMap<String, (usize, usize)>,
    waiting: HashMap<String, Instant>,
    chosen: HashMap<usize, (bool, i64)>,
    latest: HashMap<usize, Vec<Measurement>>,
    exact: usize,
    workers: Vec<Bundle>,
    initialized: bool,
    seen: Option<u64>,
    scope: Option<history::Scope>,
    last_result: i64,
}

impl Cache {
    pub(super) fn expire(&mut self, version: u64) {
        // Overview and list requests come from separate streams. An intervening
        // overview must not evict the last ready list on every other tick.
        self.0
            .retain(|_, b| b.seen.is_some_and(|v| version.saturating_sub(v) <= 4));
    }
    pub(super) fn window(
        &mut self,
        db: &Connection,
        q: &TestQuery,
        version: u64,
    ) -> Result<TestWindow> {
        let book = self.0.entry(q.batch.clone()).or_default();
        if book.seen != Some(version) {
            if let Err(e) = book.refresh(db, &q.batch) {
                self.0.remove(&q.batch);
                return Err(e);
            }
            book.seen = Some(version);
        }
        let mut page = book.window(q);
        if q.inspect
            && let Some(anchor) = &q.anchor
            && let Some(row) = page.rows.iter().find(|r| &r.id == anchor)
        {
            page.info = Some(book.info(db, &q.batch, row)?);
        }
        Ok(page)
    }
}

fn compare<T: Ord>(a: Option<T>, b: Option<T>, ascending: bool) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) => {
            if ascending {
                a.cmp(&b)
            } else {
                b.cmp(&a)
            }
        }
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        _ => Ordering::Equal,
    }
}
impl TestRow {
    fn cmp(&self, b: &Self, q: &TestQuery) -> Ordering {
        use Column::*;
        let asc = q.ascending;
        match q.column {
            Status => compare(Some(&self.status), Some(&b.status), asc),
            Test => compare(Some(&self.selector), Some(&b.selector), asc),
            Runner => compare(self.runner.as_ref(), b.runner.as_ref(), asc),
            Worker => compare(self.worker.as_ref(), b.worker.as_ref(), asc),
            Total => compare(self.total, b.total, asc),
            Elapsed => compare(self.elapsed, b.elapsed, asc),
            Setup => compare(self.phases[0], b.phases[0], asc),
            Call => compare(self.phases[1], b.phases[1], asc),
            Teardown => compare(self.phases[2], b.phases[2], asc),
            Start => compare(self.start, b.start, asc),
            End => compare(self.end, b.end, asc),
        }
        .then_with(|| self.selector.cmp(&b.selector))
        .then_with(|| self.id.cmp(&b.id))
    }
}
impl Book {
    fn order(&self, q: &TestQuery) -> Order {
        let filters = &q.filters;
        let needle = filters.text.to_lowercase();
        let mut running = 0;
        let mut totals = crate::domain::OutcomeTotals::default();
        let mut matches: Vec<_> = self
            .members
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                running += usize::from(r.status == "Running");
                let failure = matches!(r.status.as_str(), "Failed" | "XPass (strict)");
                totals.record(&r.status);
                (filters.status.is_empty()
                    || r.status.eq_ignore_ascii_case(&filters.status)
                    || (failure && filters.status.eq_ignore_ascii_case("Failed")))
                    && (filters.runner.is_empty()
                        || r.runner
                            .as_ref()
                            .is_some_and(|x| x.eq_ignore_ascii_case(&filters.runner)))
                    && filters
                        .minimum_ns
                        .is_none_or(|n| r.total.is_some_and(|t| t >= n))
                    && (needle.is_empty() || r.selector.to_lowercase().contains(&needle))
            })
            .map(|(i, _)| i)
            .collect();
        matches.sort_unstable_by(|&a, &b| self.members[a].cmp(&self.members[b], q));
        Order {
            column: q.column,
            ascending: q.ascending,
            filters: filters.clone(),
            indices: matches,
            running,
            totals,
        }
    }

    fn window(&mut self, q: &TestQuery) -> TestWindow {
        if self.order.as_ref().is_none_or(|o| {
            o.column != q.column || o.ascending != q.ascending || o.filters != q.filters
        }) {
            self.order = Some(self.order(q));
        }
        let order = self.order.as_ref().expect("prepared order");
        let matches = &order.indices;
        let size = usize::from(q.limit.clamp(1, 256));
        let mut first = q.offset.min(matches.len().saturating_sub(size));
        if let Some(id) = &q.anchor
            && let Some(i) = matches.iter().position(|&i| &self.members[i].id == id)
        {
            first = first.min(i).max((i + 1).saturating_sub(size));
        }
        let rows = matches
            .iter()
            .skip(first)
            .take(size)
            .map(|&i| self.members[i].clone())
            .collect();
        let exact = self.exact;
        TestWindow {
            request: q.clone(),
            total: self.members.len(),
            matches: matches.len(),
            running: order.running,
            failed: order.totals.failures(),
            totals: order.totals,
            exact,
            reused: self.latest.len() - exact,
            first,
            rows,
            info: None,
            workers: self.workers.clone(),
        }
    }
}

#[cfg(test)]
mod tests;
