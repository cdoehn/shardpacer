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
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

#[derive(Debug, Serialize, Deserialize)]
pub struct Preview {
    pub batch_id: BatchId,
    pub snapshot: SnapshotId,
    pub selection: Vec<String>,
    pub groups: Vec<Vec<String>>,
    pub single_session: bool,
    pub blocked: Option<String>,
}

pub(crate) struct Rerun {
    pub preview: Preview,
    pub batch: Batch,
    program: Option<Program>,
    failed_ids: HashMap<String, String>,
}

impl Store {
    pub(crate) fn rerun_plan(&self, id: &BatchId) -> Result<Rerun> {
        let mut db = self.read()?;
        let tx = db.transaction()?;
        Rerun::read(&tx, id)
    }
}

// Group membership must come from the original invocation rules. Automatic
// scheduler bundles may be split. Adapter-required groups may not.
fn required_groups(db: &Connection, b: &Batch) -> Result<Vec<Vec<String>>> {
    if b.submission.single_session {
        return Ok(vec![b.selection.clone()]);
    }
    if b.submission.adapter.is_pytest() {
        return super::normalized_groups(&b.submission.groups);
    }
    let mut groups = Vec::new();
    let mut stmt = db.prepare(
        "SELECT u.items FROM prepared_units u
         LEFT JOIN optional_sessions o USING(batch_id,unit_no)
         WHERE u.batch_id=? AND o.batch_id IS NULL AND json_array_length(u.items)>1
         ORDER BY u.unit_no",
    )?;
    let mut rows = stmt.query([b.batch_id.as_str()])?;
    while let Some(row) = rows.next()? {
        let items: Vec<crate::adapter::Item> = serde_json::from_str(&row.get::<_, String>(0)?)?;
        groups.push(items.into_iter().map(|item| item.nodeid).collect());
    }
    super::normalized_groups(&groups)
}

fn check_groups(groups: &[Vec<String>], selection: &[String]) -> bool {
    let selected: HashSet<_> = selection.iter().collect();
    groups.iter().all(|group| {
        let n = group.iter().filter(|name| selected.contains(*name)).count();
        n == 0 || n == group.len()
    })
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
            "SELECT m.selector,json_extract(r.delivery,'$.outcome'),i.test_id,m.collection_rank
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
        let mut failed_ids = HashMap::new();
        let mut complete = true;
        let mut count = 0;
        while let Some(row) = results.next()? {
            let selector: String = row.get(0)?;
            let rank = row.get::<_, Option<usize>>(3)?;
            complete &= rank == Some(count) && batch.selection.get(count) == Some(&selector);
            count += 1;
            match row.get::<_, String>(1)?.as_str() {
                "failed" => {
                    failed_ids.insert(selector.clone(), row.get(2)?);
                    selection.push(selector);
                }
                "passed" | "skipped" => (),
                _ => complete = false,
            }
        }
        let groups = required_groups(db, &batch)?;
        if !batch.submission.single_session {
            let recorded: HashSet<_> = db
                .prepare("SELECT selector FROM grouped_members WHERE batch_id=?")?
                .query_map([key], |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<_>>()?;
            complete &=
                recorded.iter().collect::<HashSet<_>>() == groups.iter().flatten().collect();
        }
        let blocked = if !finished {
            Some("The original batch is still running.")
        } else if batch.submission.adapter == crate::adapter::Kind::Script {
            Some("Script jobs need a separate explicit submission with their original inputs.")
        } else if !complete || count != batch.selection.len() || program.is_none() {
            Some("The original selection or its confirmed results are incomplete or cleaned.")
        } else if selection.is_empty() {
            Some("No confirmed failed tests.")
        } else if batch.submission.single_session && selection.len() != batch.selection.len() {
            Some("The failed tests would split the original single session.")
        } else if !check_groups(&groups, &selection) {
            Some("The failed tests would split a required invocation group.")
        } else {
            None
        };
        let preview = Preview {
            batch_id: id.clone(),
            snapshot: batch.resolved_snapshot.clone(),
            groups: groups
                .into_iter()
                .filter(|g| g.iter().any(|name| failed_ids.contains_key(name)))
                .collect(),
            single_session: batch.submission.single_session,
            selection,
            blocked: blocked.map(str::to_owned),
        };
        Ok(Self {
            preview,
            failed_ids,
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

    pub(super) fn check_units(&self, prepared: &crate::flow::Prepared) -> Result<()> {
        if prepared.identities.len() != self.failed_ids.len()
            || prepared.identities.iter().any(|(name, id)| {
                self.failed_ids.get(name).map(String::as_str) != Some(id.as_str())
            })
        {
            return Err(Error::Conflict(
                "rerun identity changed during discovery".into(),
            ));
        }
        let got: Vec<Vec<String>> = prepared
            .units
            .iter()
            .filter(|u| u.len() > 1)
            .map(|unit| unit.iter().map(|item| item.nodeid.clone()).collect())
            .collect();
        let expected: Vec<Vec<String>> = self
            .preview
            .groups
            .iter()
            .filter(|g| g.len() > 1)
            .cloned()
            .collect();
        if super::normalized_groups(&got)? != super::normalized_groups(&expected)? {
            return Err(Error::Conflict(
                "rerun invocation boundaries changed".into(),
            ));
        }
        Ok(())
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
