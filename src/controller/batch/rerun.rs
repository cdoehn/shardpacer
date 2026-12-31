//! Derive a new submission exclusively from the durable winners of a closed batch.
//! No caller-supplied selector, environment or group can override the original.
use super::{Batch, Store};
use crate::domain::{BatchId, SnapshotId};
use crate::{
    Error, Result,
    flow::{Inquiry, Program},
};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;

#[derive(Debug, Serialize, Deserialize)]
pub struct Preview {
    pub batch_id: BatchId,
    pub snapshot: SnapshotId,
    pub selection: Vec<String>,
    pub blocked: Option<String>,
}

pub(crate) struct Rerun {
    pub preview: Preview,
    pub batch: Batch,
    pub program: Option<Program>,
}

impl Store {
    pub(crate) fn rerun_plan(&self, id: &BatchId) -> Result<Rerun> {
        let mut db = self.read()?;
        let tx = db.transaction()?;
        Rerun::read(&tx, id)
    }
}

impl Rerun {
    pub(super) fn read(db: &Connection, id: &BatchId) -> Result<Self> {
        let batch = Store::batch_from(db, id)?;
        let key = id.as_str();
        let finished:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM batches b JOIN batch_terminal t USING(batch_id) WHERE b.batch_id=? AND b.open=0)",[key],|r|r.get(0))?;
        let program = db
            .query_row(
                "SELECT program FROM prepared_batches WHERE batch_id=?",
                [key],
                |r| r.get::<_, String>(0),
            )
            .optional()?
            .map(|s| serde_json::from_str::<Program>(&s))
            .transpose()?;
        let mut stmt = db.prepare(
            "SELECT m.selector,json_extract(r.delivery,'$.outcome')
             FROM batch_members m JOIN batch_identities i USING(batch_id,selector)
             JOIN winners w USING(batch_id,test_id)
             JOIN results r USING(attempt_id)
             JOIN attempts a USING(attempt_id,batch_id,test_id)
             WHERE m.batch_id=? AND r.durable IS NOT NULL AND
                NOT EXISTS(SELECT 1 FROM cleaned_attempts z WHERE z.attempt=a.attempt_id)
             ORDER BY m.collection_rank",
        )?;
        let mut results = stmt.query([key])?;
        let mut selection = Vec::new();
        let mut count = 0;
        while let Some(row) = results.next()? {
            let selector: String = row.get(0)?;
            if batch.selection.get(count) != Some(&selector) {
                break;
            }
            count += 1;
            if row.get::<_, String>(1)? == "failed" {
                selection.push(selector);
            }
        }
        let blocked = if !finished {
            Some("The original batch is still running.")
        } else if batch.submission.adapter == crate::adapter::Kind::Script {
            Some("Script jobs need a separate explicit submission with their original inputs.")
        } else if count != batch.selection.len() || program.is_none() {
            Some("The original selection or its confirmed results are incomplete or cleaned.")
        } else if selection.is_empty() {
            Some("No confirmed failed tests.")
        } else if batch.submission.single_session && selection.len() != batch.selection.len() {
            Some("The failed tests would split the original single session.")
        } else if !batch.submission.groups.is_empty()
            || db.query_row(
                "SELECT EXISTS(SELECT 1 FROM grouped_members WHERE batch_id=?)",
                [key],
                |r| r.get::<_, bool>(0),
            )?
        {
            Some("The original invocation groups need an indivisible selection.")
        } else {
            None
        };
        let preview = Preview {
            batch_id: id.clone(),
            snapshot: batch.resolved_snapshot.clone(),
            selection,
            blocked: blocked.map(str::to_owned),
        };
        Ok(Self {
            preview,
            batch,
            program,
        })
    }

    pub(crate) fn inquiry(&self, repo: PathBuf, key: String) -> Result<Inquiry> {
        if self.preview.blocked.is_some() || self.preview.selection.is_empty() {
            return Err(Error::Conflict("no safe rerun selection".into()));
        }
        let mut h = self.batch.submission.clone();
        let members: HashSet<_> = self.preview.selection.iter().collect();
        h.pytest_retry
            .excluded
            .retain(|name| members.contains(name));
        h.pytest_parallel
            .tests
            .retain(|name| members.contains(name));
        h.groups
            .retain(|group| group.iter().all(|name| members.contains(name)));
        Ok(Inquiry {
            repo,
            revision: h.snapshot,
            environment: h.environment,
            git_revision: h.git_revision,
            git_commit_object: h.git_commit_object,
            adapter: h.adapter,
            selection: Some(self.preview.selection.clone()),
            script: None,
            priority: Some(self.batch.priority),
            groups: h.groups,
            single_session: h.single_session,
            request_id: Some(key),
            pytest_retry: h.pytest_retry,
            pytest_parallel: h.pytest_parallel,
        })
    }

    pub(crate) fn verify(&self, program: &Program, selectors: &[String]) -> Result<()> {
        let prior = self
            .program
            .as_ref()
            .ok_or_else(|| Error::Conflict("missing original discovery".into()))?;
        let mut current = program.fingerprint.clone();
        // The random Python hash seed is scoped to one admission.
        if let (
            crate::adapter::Environment::Pytest(old),
            crate::adapter::Environment::Pytest(new),
        ) = (&prior.fingerprint, &mut current)
        {
            new.hash_seed = old.hash_seed;
        }
        if self.preview.blocked.is_some()
            || selectors != self.preview.selection
            || program.snapshot != self.preview.snapshot
            || program.snapshot != prior.snapshot
            || prior.python != program.python
            || prior.git_revision != program.git_revision
            || current != prior.fingerprint
        {
            return Err(Error::Conflict(
                "rerun selection, snapshot or environment changed".into(),
            ));
        }
        Ok(())
    }
}
