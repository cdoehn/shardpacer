use crate::domain::*;
use crate::flow::Program;
use crate::runner::{Job, transport::Runners};
use crate::{Error, Result};
use rusqlite::{Connection, OptionalExtension, params};
/// Evaluate the submitted retry policy for the current pytest selection before reserving a replacement.
pub(crate) fn can_repeat_active_unit(db: &Connection, start: &Start) -> Result<bool> {
    let Some(selector) = start.selector.as_deref() else {
        return Ok(false);
    };
    if start.identity.adapter != "pytest/v1" {
        return Ok(false);
    }
    let batch = start.key.batch_id.as_str();
    let allowed: Option<bool>=db.prepare_cached(
        "SELECT member.retry_allowed FROM batches b
         JOIN queue_focus q ON q.batch_id=b.batch_id JOIN reservations r ON r.batch_id=b.batch_id
         JOIN batch_members member ON member.batch_id=b.batch_id AND member.selector=r.selector
         JOIN runner_parts p ON p.attempt=r.attempt_id JOIN prepared_units u ON u.batch_id=p.batch_id AND u.unit_no=p.unit_no
         WHERE b.open AND b.batch_id=? AND r.attempt_id=? AND r.selector=?
           AND (json_array_length(u.items)=1 OR EXISTS(SELECT 1 FROM optional_sessions o WHERE o.batch_id=p.batch_id AND o.unit_no=p.unit_no))
           AND NOT EXISTS(SELECT 1 FROM collection_queue WHERE priority>b.priority)")?
        .query_row(params![batch,start.key.attempt_id.as_str(),selector],|r|r.get(0)).optional()?;
    Ok(allowed.unwrap_or(false) && !crate::failfast::stopped(db, batch)?)
}

/// Run targeted collection on the reserved runner. The test body starts only after
/// the previous occupancy has acknowledged cleanup and a new grant has been issued.
pub(crate) fn check_replacement(
    runners: &Runners,
    host: &HostId,
    checkout: &std::path::Path,
    program: &Program,
    manifest: &crate::domain::IdentityManifest,
    original: &Start,
) -> Result<()> {
    let selector = original
        .selector
        .as_ref()
        .ok_or_else(|| Error::Conflict("missing bound selector".into()))?;
    let crate::adapter::Environment::Pytest(environment) = &program.fingerprint else {
        return Err(Error::Conflict(
            "replacement requires a pytest environment".into(),
        ));
    };
    let result = runners.collect_on(
        host,
        Job {
            gradle_selection: None,
            git_revision: None,
            adapter: Default::default(),
            checkout: checkout.into(),
            python: program.python.clone(),
        },
        format!("replacement-{}", original.key.attempt_id.as_str()),
        original.snapshot_id.clone(),
        vec![selector.clone()],
        crate::transport::Discovery::Replacement(environment),
    )?;
    if let super::Collected::Ready(c) = result
        && c.environment == program.fingerprint
        && let [item] = c.items.as_slice()
        && item.nodeid == *selector
        && item.identity(&original.identity.source, manifest, &program.occurrence)
            == original.identity
    {
        return Ok(());
    }
    Err(Error::Conflict(
        "reserved runner cannot collect this test with the bound environment".into(),
    ))
}
