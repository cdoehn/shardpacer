use super::super::details::USABLE;
use super::*;
use rusqlite::params;

/// Runtime rows can change on a new measurement, cleanup, a change to the set
/// of usable classes or an identity collision during admission. All cursors
/// refer to the read transaction that produced the corresponding test list.
#[derive(PartialEq, Eq)]
pub(super) struct Scope {
    last_admission: i64,
    maintenance: (i64, i64),
    profiles: Vec<(String, String)>,
}

impl Scope {
    fn read(db: &Connection) -> Result<Self> {
        let profiles = db
            .prepare_cached(&format!(
                "{USABLE} SELECT host,profile FROM usable ORDER BY host,profile"
            ))?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Self {
            last_admission: db
                .query_row("SELECT coalesce(max(seq),0) FROM batches", [], |r| r.get(0))?,
            maintenance: db.query_row(
                "SELECT coalesce(max(rowid),0),coalesce(sum(done),0) FROM clean_jobs",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?,
            profiles,
        })
    }
}

impl Book {
    pub(super) fn history(&mut self, db: &Connection) -> Result<()> {
        let Some(env) = &self.environment else {
            return Ok(());
        };
        if self.keys.is_empty() {
            return Ok(());
        }
        let scope = Scope::read(db)?;
        let last = db.query_row("SELECT coalesce(max(rowid),0) FROM results", [], |r| {
            r.get::<_, i64>(0)
        })?;
        let old = self.last_result;
        let rebuild = self.scope.as_ref() != Some(&scope) || last < old;
        self.scope = Some(scope);
        self.last_result = last;
        let mut keys = Vec::new();
        if rebuild {
            self.latest.clear();
            self.exact = 0;
            keys.extend(self.keys.keys().cloned());
        } else if old != last {
            let mut query=db.prepare_cached("SELECT DISTINCT c.test FROM results r CROSS JOIN learning_context c
                ON c.attempt=r.attempt_id WHERE r.rowid>?1 AND c.environment=?2 AND c.runtime_version=1")?;
            for key in query.query_map(params![old, env], |r| r.get::<_, String>(0))? {
                let key = key?;
                if let Some(i) = self.keys.get(&key) {
                    self.latest.remove(i);
                    keys.push(key);
                }
            }
        }
        if keys.is_empty() {
            return Ok(());
        }
        // Restrict the lookup to the changed series of this batch. The current
        // latest measurement, including a replacement, is authoritative.
        let mut stmt = db.prepare_cached(&format!(
            "{USABLE}
            SELECT m.test,m.host,m.duration_ns,a.test_id
            FROM json_each(?1) x CROSS JOIN learning_latest m ON m.test=x.value
            JOIN usable u ON m.host=u.host AND m.profile=u.profile
            JOIN learning_context c ON c.rowid=m.grant_seq AND c.test=m.test AND c.host=m.host
              AND c.environment=m.environment AND c.profile=m.profile AND c.runtime_version=1
            JOIN attempts a ON a.attempt_id=c.attempt
            JOIN runtime_keys k ON k.runtime_key=m.test AND NOT k.blocked
            WHERE m.environment=?2 AND m.samples>0 ORDER BY m.host,m.profile"
        ))?;
        let mut rows = stmt.query(params![serde_json::to_string(&keys)?, env])?;
        while let Some(r) = rows.next()? {
            let key: String = r.get(0)?;
            if let Some(&i) = self.keys.get(&key) {
                self.latest.entry(i).or_default().push(Measurement {
                    runner: r.get(1)?,
                    nanos: r.get(2)?,
                    exact: self.members[i].id == r.get::<_, String>(3)?,
                });
            }
        }
        self.exact = self
            .latest
            .values()
            .filter(|ms| ms.iter().any(|m| m.exact))
            .count();
        Ok(())
    }
}
