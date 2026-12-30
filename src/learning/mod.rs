//! Allocate existing first runs to comparable host series. Claims span the interval
//! from dispatch through the durable result, including preparation before the grant.
use crate::clock::Stamp;
use crate::domain::{Finish, HostId, Outcome, Purpose, Start, TestId, digest};
use crate::store::json;
use crate::{Error, Result};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::BTreeSet;

pub(crate) mod evidence;
pub(crate) mod hardware;
pub mod history;
pub(crate) mod identity;
pub(crate) mod replacement;
pub(crate) mod stops;

pub(crate) const SCHEMA: &str = include_str!("schema.sql");
pub(crate) type Slot = (HostId, String);

pub(crate) struct Candidate {
    pub slot: Slot,
    pub disk_wait: bool,
}

pub(crate) struct Choice {
    pub slot: Slot,
    profile: Option<String>,
    learners: BTreeSet<TestId>,
}

pub(crate) fn environment(env: &crate::adapter::Environment) -> Result<String> {
    if let crate::adapter::Environment::Pytest(py) = env
        && let Some(comparison) = &py.comparison_sha256
    {
        if !crate::domain::is_digest(comparison) {
            return Err(Error::Invalid("invalid comparison fingerprint".into()));
        }
        return Ok(digest(&serde_json::to_vec(&(
            "pytest/runtime-v1",
            py.python,
            &py.pytest,
            &py.abi,
            &py.platform,
            comparison,
        ))?));
    }
    Ok(digest(&serde_json::to_vec(env)?))
}

pub(crate) fn profile(db: &Connection, slot: &Slot) -> Result<Option<String>> {
    Ok(db
        .prepare_cached(
            "SELECT h.hardware || '/' || coalesce(
          (SELECT c.class FROM learning_classes c WHERE c.host=h.host AND c.worker=?2),
          (SELECT c.class FROM learning_classes c WHERE c.host=h.host AND c.worker=''),'')
        FROM learning_hosts h WHERE h.host=?1",
        )?
        .query_row(params![slot.0.as_str(), slot.1], |r| r.get(0))
        .optional()?)
}

#[derive(Default)]
struct Score {
    disk_wait: bool,
    requested: usize,
    gaps: usize,
    known: usize,
    nanos: u128,
}
impl Score {
    fn better_than(&self, other: &Self) -> bool {
        use std::cmp::Reverse;
        (
            self.disk_wait,
            Reverse(self.requested),
            Reverse(self.gaps),
            Reverse(self.known),
        )
            .cmp(&(
                other.disk_wait,
                Reverse(other.requested),
                Reverse(other.gaps),
                Reverse(other.known),
            ))
            .then_with(|| self.nanos.cmp(&other.nanos))
            .is_lt()
    }
}

pub(crate) fn choose(
    db: &Connection,
    candidates: Vec<Candidate>,
    ids: &[TestId],
    env: &str,
) -> Result<Choice> {
    let ids = json(&ids)?;
    let mut gaps = db.prepare_cached(identity::inputs!(
        "SELECT x.id, m.requested, s.duration_ns,
           x.series IS NULL
           OR EXISTS(SELECT 1 FROM learning_claims c WHERE c.test=x.id AND c.host=?2 AND c.profile=?3 AND c.environment=?4)
           OR EXISTS(SELECT 1 FROM runtime_aliases a JOIN learning_claims c ON c.test=a.test_id
                     WHERE a.runtime_key=x.series AND c.host=?2 AND c.profile=?3 AND c.environment=?4)
        FROM inputs x
        LEFT JOIN learning_marks m ON m.test=x.series AND m.host=?2 AND m.profile=?3 AND m.environment=?4
        LEFT JOIN learning_latest s ON s.test=x.series AND s.host=?2 AND s.profile=?3 AND s.environment=?4"
    ))?;
    let multiple: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM learning_hosts l JOIN runner_hosts r USING(host)
        WHERE r.mode IN ('ready','disk_reserve','draining') LIMIT 1 OFFSET 1)",
        [],
        |r| r.get(0),
    )?;
    let mut best: Option<(Score, Choice)> = None;
    for candidate in candidates {
        let series = profile(db, &candidate.slot)?;
        let mut score = Score {
            disk_wait: candidate.disk_wait,
            ..Default::default()
        };
        let mut learners = BTreeSet::new();
        if let Some(key) = &series {
            let mut rows = gaps.query(params![ids, candidate.slot.0.as_str(), key, env])?;
            while let Some(row) = rows.next()? {
                let mark: Option<bool> = row.get(1)?;
                let sample: Option<u64> = row.get(2)?;
                let claimed: bool = row.get(3)?;
                if let Some(nanos) = sample {
                    score.known += 1;
                    score.nanos += u128::from(nanos);
                }
                if !claimed && (mark == Some(true) || (mark.is_none() && sample.is_none())) {
                    score.requested += usize::from(mark == Some(true));
                    score.gaps += 1;
                    if multiple || mark == Some(true) {
                        learners.insert(TestId::try_from(row.get::<_, String>(0)?)?);
                    }
                }
            }
        }
        if best
            .as_ref()
            .is_none_or(|(prior, _)| score.better_than(prior))
        {
            best = Some((
                score,
                Choice {
                    slot: candidate.slot,
                    profile: series,
                    learners,
                },
            ));
        }
    }
    best.map(|(_, choice)| choice)
        .ok_or_else(|| Error::Conflict("no_free_runner".into()))
}

impl Choice {
    pub(crate) fn planned(slot: Slot, profile: String, learners: BTreeSet<TestId>) -> Self {
        Self {
            slot,
            profile: Some(profile),
            learners,
        }
    }
    pub fn claim(
        self,
        db: &Connection,
        batch: &str,
        unit: i64,
        ids: &[TestId],
        env: &str,
    ) -> Result<Slot> {
        if let Some(series) = &self.profile {
            let mut save =
                db.prepare_cached("INSERT INTO learning_claims VALUES(?,?,?,?,?,?,?)")?;
            for id in ids {
                save.execute(params![
                    batch,
                    unit,
                    id.as_str(),
                    self.slot.0.as_str(),
                    series,
                    env,
                    self.learners.contains(id)
                ])?;
            }
        }
        Ok(self.slot)
    }
}

pub(crate) fn block_runtimes(
    db: &Connection,
    grants: &[Start],
    env: &crate::adapter::Environment,
) -> Result<std::collections::BTreeMap<String, u64>> {
    let Some(first) = grants.first() else {
        return Ok(Default::default());
    };
    let slot = (first.host_id.clone(), first.worker_id.as_str().to_owned());
    let Some(series) = profile(db, &slot)? else {
        return Ok(Default::default());
    };
    let ids = grants
        .iter()
        .map(|g| g.key.test_id.as_str())
        .collect::<Vec<_>>();
    let mut query = db.prepare_cached(identity::inputs!(
        "SELECT i.id,s.duration_ns FROM inputs i JOIN learning_latest s ON s.test=i.series
         WHERE s.host=?2 AND s.profile=?3 AND s.environment=?4"
    ))?;
    let rows = query.query_map(
        params![
            json(&ids)?,
            first.host_id.as_str(),
            series,
            environment(env)?
        ],
        |r| Ok((r.get(0)?, r.get::<_, u64>(1)?)),
    )?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub(crate) fn bind(db: &Connection, start: &Start, unit: i64, fallback_env: &str) -> Result<()> {
    let test = start.key.test_id.as_str();
    let series = profile(
        db,
        &(start.host_id.clone(), start.worker_id.as_str().to_owned()),
    )?;
    let claim: Option<(String, String, bool)> = db
        .prepare_cached(
            "SELECT profile,environment,learning FROM learning_claims
        WHERE batch=? AND unit=? AND test=? AND host=?",
        )?
        .query_row(
            params![
                start.key.batch_id.as_str(),
                unit,
                test,
                start.host_id.as_str()
            ],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let env = match claim {
        Some((claimed, env, learning))
            if series.as_deref() == Some(&claimed)
                && learning == (start.purpose == Purpose::Learning) =>
        {
            env
        }
        Some(_) => return Err(Error::Conflict("learning_context_changed".into())),
        None => fallback_env.to_owned(),
    };
    if let Some(key) = series {
        db.prepare_cached("INSERT OR IGNORE INTO learning_context(attempt,test,host,profile,environment,runtime_version)
            SELECT ?1,CASE WHEN r.test_id IS NULL THEN ?2 ELSE r.runtime_key END,?3,?4,?5,1
            FROM (SELECT 1) LEFT JOIN runtime_aliases r ON r.test_id=?2
            WHERE r.test_id IS NULL OR r.runtime_key IS NOT NULL")?
            .execute(params![start.key.attempt_id.as_str(),test,start.host_id.as_str(),key,env])?;
    }
    Ok(())
}

pub(crate) fn started(db: &Connection, start: &Start, at: &Stamp) -> Result<bool> {
    if start.purpose == Purpose::Learning
        && db
            .prepare_cached(
                "UPDATE learning_context SET started=? WHERE attempt=? AND started IS NULL",
            )?
            .execute(params![json(at)?, start.key.attempt_id.as_str()])?
            == 1
    {
        db.prepare_cached("INSERT INTO learning_active VALUES(?)")?
            .execute([start.key.attempt_id.as_str()])?;
        db.prepare_cached(
            "DELETE FROM learning_marks WHERE requested=1 AND (test,host,profile,environment) IN
            (SELECT test,host,profile,environment FROM learning_context WHERE attempt=? AND runtime_version=1)",
        )?
        .execute([start.key.attempt_id.as_str()])?;
        return Ok(true);
    }
    Ok(false)
}

pub(crate) struct UpdatedTiming {
    pub first: bool,
    pub series: String,
    pub host: HostId,
    pub profile: String,
    pub environment: String,
    pub nanos: u64,
    pub order: (i64, i64),
}

/// Keep the same alignment across processes and restarts. A buffered result
/// supplies its own measurement time, never its arrival time on the controller.
fn measured_end(db: &Connection, finish: &Finish) -> Result<i64> {
    let wall = finish
        .adapter_report
        .as_ref()
        .and_then(|report| report.get("measured_end_unix_ns"))
        .and_then(serde_json::Value::as_i64)
        .filter(|t| *t >= 0);
    let Some(end) = finish.phases.last().map(|p| &p.end) else {
        return Ok(wall.unwrap_or(0));
    };
    let tick = i64::try_from(end.nanos).unwrap_or(i64::MAX);
    let origin: Option<i64> = db
        .prepare_cached("SELECT origin_ns FROM learning_clocks WHERE domain=?")?
        .query_row([&end.domain], |r| r.get(0))
        .optional()?;
    if let Some(origin) = origin {
        return Ok(origin.saturating_add(tick));
    }
    if let Some(wall) = wall {
        db.prepare_cached("INSERT INTO learning_clocks VALUES(?,?)")?
            .execute(params![end.domain, wall - tick])?;
        return Ok(wall);
    }
    Ok(tick)
}

pub(crate) fn finished(
    db: &Connection,
    start: &Start,
    finish: &Finish,
) -> Result<Option<UpdatedTiming>> {
    let attempt = start.key.attempt_id.as_str();
    if start.purpose == Purpose::Learning {
        db.prepare_cached("DELETE FROM learning_active WHERE attempt=?")?
            .execute([attempt])?;
        if finish.outcome != Outcome::Aborted || finish.reason.as_deref() != Some(stops::TIMEOUT) {
            db.prepare_cached("DELETE FROM learning_replacements WHERE attempt=?")?
                .execute([attempt])?;
            replacement::discard_unissued(db, attempt)?;
        }
    }
    let changed = if let Some(nanos) = finish.runtime.measured_sample(finish.outcome) {
        let measured = measured_end(db, finish)?;
        db.prepare_cached(
            "INSERT INTO learning_latest(test,host,profile,environment,duration_ns,samples,measured_ns,grant_seq)
            SELECT test,host,profile,environment,?2,1,?3,rowid FROM learning_context WHERE attempt=?1 AND runtime_version=1
            ON CONFLICT(test,host,profile,environment) DO UPDATE SET
                samples=samples+1,
                duration_ns=CASE WHEN (excluded.measured_ns,excluded.grant_seq)>(measured_ns,grant_seq)
                                 THEN excluded.duration_ns ELSE duration_ns END,
                grant_seq=CASE WHEN (excluded.measured_ns,excluded.grant_seq)>(measured_ns,grant_seq)
                               THEN excluded.grant_seq ELSE grant_seq END,
                measured_ns=max(measured_ns,excluded.measured_ns)
                RETURNING profile,environment,duration_ns,measured_ns,grant_seq,test,samples=1",
        )?
        .query_row(params![attempt, nanos.min(i64::MAX as u64), measured], |r| {
            Ok(UpdatedTiming {
                first: r.get(6)?,
                series: r.get(5)?,
                host: start.host_id.clone(),
                profile: r.get(0)?,
                environment: r.get(1)?,
                nanos: r.get(2)?,
                order: (r.get(3)?,r.get(4)?),
            })
        })
        .optional()?
    } else {
        None
    };
    db.prepare_cached("DELETE FROM learning_claims WHERE batch=? AND test=? AND unit=(SELECT unit_no FROM runner_parts WHERE attempt=?)")?
        .execute(params![start.key.batch_id.as_str(),start.key.test_id.as_str(),attempt])?;
    Ok(changed)
}

/// The test-level grant proves that a planned learning run actually started.
pub(crate) fn needs_boundaries(grants: &[Start], maxfail: u64) -> bool {
    if grants
        .first()
        .and_then(|g| crate::adapter::Kind::from_id(&g.identity.adapter))
        .is_some_and(|kind| !kind.is_pytest())
    {
        return false;
    }
    grants.len() > 1
        || maxfail > 0
        || grants
            .first()
            .is_some_and(|g| matches!(g.purpose, Purpose::Learning | Purpose::Copy))
}

#[cfg(test)]
mod tests;
