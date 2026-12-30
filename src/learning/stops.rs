//! Only a controller-authorized cutoff confirmed by the runner suspends a series.
use crate::clock::Stamp;
use crate::domain::{Finish, HostId, Outcome, Runtime, Start};
use crate::store::{Store, json};
use crate::{Error, Result};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

pub(crate) const SETTING: &str = "learning_excess_timeout";
pub(crate) const TIMEOUT: &str = "learning_excess_timeout";

#[derive(Debug, Serialize, Deserialize)]
pub struct Reference {
    pub runner: HostId,
    pub performance: String,
    pub nanos: u64,
}

// Keep hardware and worker eligibility identical for a stop reference
// and for forecasts. Their ordering and their evidentiary use differ.
macro_rules! active_profile {
    () => {
        "r.mode IN ('ready','disk_reserve')
          AND ((s.profile=h.hardware||'/'||coalesce((SELECT class FROM learning_classes WHERE host=s.host AND worker=''),'')
                AND (SELECT count(*) FROM learning_classes c WHERE c.host=s.host AND c.worker<>''
                     AND CAST(substr(c.worker,8) AS INTEGER)<=json_extract(r.registration,'$.slots'))<json_extract(r.registration,'$.slots'))
             OR EXISTS(SELECT 1 FROM learning_classes c WHERE c.host=s.host AND c.worker<>'' AND s.profile=h.hardware||'/'||c.class
                 AND CAST(substr(c.worker,8) AS INTEGER)<=json_extract(r.registration,'$.slots')))"
    };
}
pub(crate) use active_profile;

pub(crate) fn reference(
    db: &Connection,
    test: &str,
    target: &str,
    env: &str,
) -> Result<Option<Reference>> {
    let candidate = db
        .prepare_cached(concat!(
            "SELECT s.host,s.profile,s.duration_ns FROM learning_latest s
        JOIN learning_hosts h USING(host) JOIN runner_hosts r USING(host)
        WHERE s.test=?1 AND s.environment=?2 AND s.host<>?3 AND ",
            active_profile!(),
            "
        ORDER BY s.duration_ns,s.host,s.profile LIMIT 1"
        ))?
        .query_row(params![test, env, target], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, u64>(2)?,
            ))
        })
        .optional()?;
    candidate
        .map(|(host, performance, n)| {
            Ok(Reference {
                runner: host.try_into()?,
                performance,
                nanos: n,
            })
        })
        .transpose()
}

pub(crate) fn factor(
    db: &Connection,
    test: &str,
    target: (&str, &str),
    env: &str,
    reference: &Reference,
) -> Result<(Option<f64>, u64)> {
    Ok(db.prepare_cached("SELECT avg(1.0 * dst.duration_ns / src.duration_ns),count(*) FROM learning_latest dst JOIN learning_latest src
        ON src.test=dst.test AND src.environment=dst.environment WHERE dst.host=? AND dst.profile=? AND dst.environment=?
        AND src.host=? AND src.profile=? AND dst.test<>? AND src.duration_ns>0")?.query_row(
            params![target.0,target.1,env,reference.runner.as_str(),reference.performance,test],|r|Ok((r.get(0)?,r.get(1)?)))?)
}

pub(crate) fn limit_nanos(reference: u64, tolerance: u64) -> u128 {
    u128::from(reference) + u128::from(tolerance) * 60_000_000_000u128
}
pub(super) fn due(reference: u64, tolerance: u64, elapsed: u64) -> bool {
    u128::from(elapsed) >= limit_nanos(reference, tolerance)
}
impl Store {
    pub(crate) fn learning_tolerance(&self, value: Option<&str>) -> Result<u64> {
        if let Some(raw) = value {
            let minutes = raw
                .parse::<u64>()
                .ok()
                .filter(|n| *n <= i64::MAX as u64)
                .ok_or_else(|| {
                    Error::Invalid(
                        "learning_excess_timeout requires nonnegative whole minutes".into(),
                    )
                })?;
            self.write(move |db| {
                db.execute(
                    "UPDATE learning_policy SET tolerance_minutes=? WHERE id=1",
                    [minutes],
                )?;
                Ok(())
            })?;
            return Ok(minutes);
        }
        Ok(self.read()?.query_row(
            "SELECT tolerance_minutes FROM learning_policy WHERE id=1",
            [],
            |r| r.get(0),
        )?)
    }

    pub(crate) fn permit_learning_stop(&self, start: &Start, now: Stamp) -> Result<()> {
        self.issue_learning_stop(start, now, None)
    }

    pub(crate) fn issue_learning_stop(
        &self,
        start: &Start,
        now: Stamp,
        checked: Option<super::Slot>,
    ) -> Result<()> {
        let start = start.clone();
        self.write(move |db| {
            let tx = db.transaction()?;
            super::replacement::prune(&tx)?;
            authorize(&tx, &start, &now, &[])?;
            if let Some(target) = super::replacement::target(&tx, &start)?
                && checked.as_ref() != Some(&target)
            {
                return Err(Error::Conflict(
                    "replacement eligibility has changed".into(),
                ));
            }
            tx.execute(
                "INSERT OR IGNORE INTO learning_issued VALUES(?)",
                [start.key.attempt_id.as_str()],
            )?;
            tx.commit()?;
            Ok(())
        })
    }

    pub(crate) fn reserve_learning_stop(
        &self,
        start: &Start,
        now: Stamp,
        free: Vec<super::Slot>,
    ) -> Result<Option<super::Slot>> {
        let start = start.clone();
        self.write(move |db| {
            let tx = db.transaction()?;
            authorize(&tx, &start, &now, &free)?;
            let target = super::replacement::target(&tx, &start)?;
            tx.commit()?;
            Ok(target)
        })
    }
}

fn authorize(db: &Connection, start: &Start, now: &Stamp, free: &[super::Slot]) -> Result<()> {
    let a = start.key.attempt_id.as_str();
    if start.purpose != crate::domain::Purpose::Learning {
        return Err(Error::Conflict("not a learning attempt".into()));
    }
    let bound:Option<(String,String,String,u64,String)> = db.prepare_cached("SELECT c.profile,c.environment,c.started,p.tolerance_minutes,c.test FROM learning_context c
        CROSS JOIN learning_policy p WHERE c.attempt=? AND c.runtime_version=1 AND c.started IS NOT NULL AND NOT EXISTS(SELECT 1 FROM results WHERE attempt_id=c.attempt)")?
        .query_row([a],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?))).optional()?;
    let (profile, env, raw, tolerance, runtime_test) =
        bound.ok_or_else(|| Error::Conflict("no active confirmed learning attempt".into()))?;
    let winner: bool = db
        .prepare_cached("SELECT EXISTS(SELECT 1 FROM winners WHERE batch_id=? AND test_id=?)")?
        .query_row(
            params![start.key.batch_id.as_str(), start.key.test_id.as_str()],
            |r| r.get(0),
        )?;
    let other_work:bool=db.prepare_cached("SELECT EXISTS(SELECT 1 FROM runner_parts sibling
        JOIN runner_parts current ON current.leader=sibling.leader JOIN attempts member ON member.attempt_id=sibling.attempt
        WHERE current.attempt=? AND sibling.attempt<>current.attempt
        AND NOT EXISTS(SELECT 1 FROM results r WHERE r.attempt_id=sibling.attempt)
        AND NOT EXISTS(SELECT 1 FROM batch_omissions o WHERE o.batch_id=sibling.batch_id
                       AND o.selector=json_extract(member.start,'$.selector')))")?.query_row([a],|r|r.get(0))?;
    if other_work {
        return Err(Error::Conflict(
            "shared execution still contains required tests".into(),
        ));
    }
    let since: Stamp = serde_json::from_str(&raw)?;
    let elapsed = now.nanos.saturating_sub(since.nanos);
    let prior: Option<(u64,bool)> = db.prepare_cached(
        "SELECT s.reference_ns, EXISTS(SELECT 1 FROM learning_issued i WHERE i.attempt=s.attempt)
         FROM learning_stops s WHERE s.attempt=?1
         AND (?2 OR EXISTS(SELECT 1 FROM learning_replacements x WHERE x.attempt=s.attempt))")?
        .query_row(params![a, winner], |r| Ok((r.get(0)?,r.get(1)?))).optional()?;
    if let Some((nanos, issued)) = prior {
        if (winner || crate::pytest::execution::can_repeat_active_unit(db, start)?)
            && (issued || (since.domain == now.domain && due(nanos, tolerance, elapsed)))
        {
            return Ok(());
        }
        return Err(Error::Conflict("learning cutoff conditions changed".into()));
    }
    super::replacement::discard_unissued(db, a)?;
    let mut reference = reference(db, &runtime_test, start.host_id.as_str(), &env)?
        .ok_or_else(|| Error::Conflict("no comparable measured reference".into()))?;
    if since.domain != now.domain || !due(reference.nanos, tolerance, elapsed) {
        return Err(Error::Conflict(
            "learning cutoff has not been reached".into(),
        ));
    }
    let reason = if winner {
        "durable_batch_result"
    } else {
        let mut selected = None;
        for slot in free {
            if let Some(available) =
                super::replacement::reserve(db, start, slot, &env, elapsed, tolerance)?
            {
                selected = Some(available);
                break;
            }
        }
        reference = selected.ok_or_else(|| {
            Error::Conflict("current batch has no secured result or reserved replacement".into())
        })?;
        "reserved_sequential_replacement"
    };
    let (factor, samples) = factor(
        db,
        &runtime_test,
        (start.host_id.as_str(), &profile),
        &env,
        &reference,
    )?;
    db.prepare_cached("INSERT OR IGNORE INTO learning_stops(attempt,reference_host,reference_profile,reference_ns,factor,samples,elapsed_ns,reason)
        VALUES(?,?,?,?,?,?,?,?)")?.execute(params![a,reference.runner.as_str(),reference.performance,reference.nanos,factor,samples,elapsed,reason])?;
    db.prepare_cached("INSERT OR IGNORE INTO learning_stop_routes SELECT attempt,host,slot FROM learning_replacements WHERE attempt=?")?
        .execute([a])?;
    Ok(())
}

pub(crate) fn confirm(db: &Connection, finish: &Finish) -> Result<()> {
    if finish.outcome != Outcome::Aborted || finish.reason.as_deref() != Some(TIMEOUT) {
        return Ok(());
    }
    let Runtime::Incomplete { lower_bound_nanos } = finish.runtime else {
        return Ok(());
    };
    let attempt = finish.key.attempt_id.as_str();
    let proof=db.prepare_cached("SELECT reference_host,reference_ns,factor,samples,elapsed_ns FROM learning_stops JOIN learning_issued USING(attempt) WHERE attempt=? AND confirmed=0")?
        .query_row([attempt],|r|Ok((r.get::<_,String>(0)?,r.get::<_,u64>(1)?,r.get::<_,Option<f64>>(2)?,r.get::<_,u64>(3)?,r.get::<_,u64>(4)?))).optional()?;
    let Some((host, reference_nanos, factor, sample_size, elapsed)) = proof else {
        return Ok(());
    };
    let lower_bound_nanos = elapsed.max(lower_bound_nanos);
    let quality = match factor {
        Some(host_factor) => Runtime::Estimated {
            nanos: lower_bound_nanos.max((reference_nanos as f64 * host_factor).round() as u64),
            reference_host: host.try_into()?,
            reference_nanos,
            host_factor,
            sample_size,
            lower_bound_nanos,
        },
        None => Runtime::Incomplete { lower_bound_nanos },
    };
    quality.validate()?;
    // Both an estimate and a bound are stored as JSON. Keep the original
    // receipt evidence when refining the bound after a confirmed stop.
    db.prepare_cached("UPDATE timing_values SET value=? WHERE attempt_id=?")?
        .execute(params![json(&quality)?, attempt])?;
    db.prepare_cached("UPDATE learning_stops SET confirmed=1 WHERE attempt=?")?
        .execute([attempt])?;
    db.prepare_cached("INSERT INTO learning_marks SELECT test,host,profile,environment,0 FROM learning_context WHERE attempt=? AND runtime_version=1
        ON CONFLICT(test,host,profile,environment) DO UPDATE SET requested=0")?.execute([attempt])?;
    Ok(())
}
