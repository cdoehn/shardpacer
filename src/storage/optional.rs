//! The result receipt and later deliveries have independent durable bindings.
use crate::domain::{Artifact, AttemptId, AttemptKey, Start, optional_leaf};
use crate::protocol::Reply;
use crate::store::Store;
use crate::{Error, Result};
use rusqlite::{OptionalExtension, params};
use std::collections::BTreeMap;

pub(crate) const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS optional_deliveries(
    attempt_id TEXT NOT NULL REFERENCES results, name TEXT NOT NULL, ready INTEGER NOT NULL DEFAULT 0, remote_done INTEGER NOT NULL DEFAULT 0,
    failures INTEGER NOT NULL DEFAULT 0, retry_ms INTEGER NOT NULL DEFAULT 0, problem TEXT,
    PRIMARY KEY(attempt_id,name));
    CREATE INDEX IF NOT EXISTS pending_optional ON optional_deliveries(retry_ms,attempt_id,name) WHERE remote_done=0;";

fn existing(db: &rusqlite::Connection, key: &AttemptKey, name: &str) -> Result<Option<Artifact>> {
    db.query_row(
        "SELECT r.sha256,r.length FROM optional_deliveries d JOIN attempts a USING(attempt_id)
        LEFT JOIN artifact_refs r USING(attempt_id,name)
        WHERE d.attempt_id=?1 AND a.batch_id=?2 AND a.test_id=?3 AND d.name=?4",
        params![
            key.attempt_id.as_str(),
            key.batch_id.as_str(),
            key.test_id.as_str(),
            name
        ],
        |r| {
            let hash: Option<String> = r.get(0)?;
            let length: Option<u64> = r.get(1)?;
            Ok(hash
                .zip(length)
                .map(|(sha256, length)| Artifact { sha256, length }))
        },
    )
    .optional()?
    .ok_or_else(|| Error::Conflict("optional artifact not declared for this attempt".into()))
}

fn agrees(stored: Option<Artifact>, offered: &Artifact) -> Result<bool> {
    match stored {
        Some(stored) if &stored != offered => Err(Error::Conflict(
            "different content for optional artifact".into(),
        )),
        prior => Ok(prior.is_some()),
    }
}
impl Store {
    pub(crate) fn bind_optional(
        &self,
        key: &AttemptKey,
        name: &str,
        object: &Artifact,
    ) -> Result<()> {
        optional_leaf(name)?;
        let already = agrees(existing(&self.read()?, key, name)?, object)?;
        self.objects().require(object)?;
        if already {
            return Ok(());
        }
        let (key, name, object) = (key.clone(), name.to_owned(), object.clone());
        self.write(move |db| {
            let tx = db.transaction()?;
            if !agrees(existing(&tx, &key, &name)?, &object)? {
                tx.execute(
                    "INSERT INTO artifact_refs VALUES(?,?,?,?)",
                    params![key.attempt_id.as_str(), name, object.sha256, object.length],
                )?;
            }
            Ok(tx.commit()?)
        })
    }

    pub(crate) fn attempt_logs(&self, id: &AttemptId) -> Result<Reply> {
        let reply = self.attempt_artifacts(id)?;
        let Reply::Artifacts {
            key, mut artifacts, ..
        } = reply
        else {
            return Ok(reply);
        };
        artifacts.retain(|name, _| matches!(name.as_str(), "stdout" | "stderr"));
        Ok(Reply::Logs {
            key,
            logs: artifacts,
        })
    }
    pub(crate) fn attempt_artifacts(&self, id: &AttemptId) -> Result<Reply> {
        let mut db = self.read()?;
        let tx = db.transaction()?;
        let start = tx
            .query_row(
                "SELECT original FROM full_attempts WHERE attempt_id=?",
                [id.as_str()],
                |r| r.get::<_, String>(0),
            )
            .optional()?
            .ok_or_else(|| Error::Missing("attempt".into()))?;
        let start: Start = serde_json::from_str(&start)?;
        if tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM cleaned_attempts WHERE attempt=?)",
            [id.as_str()],
            |r| r.get::<_, bool>(0),
        )? {
            return Ok(Reply::CleanedDetails { key: start.key });
        }
        let artifacts = tx
            .prepare(
                "SELECT name,sha256,length FROM artifact_refs WHERE attempt_id=? ORDER BY name",
            )?
            .query_map([id.as_str()], |r| {
                Ok((
                    r.get(0)?,
                    Artifact {
                        sha256: r.get(1)?,
                        length: r.get(2)?,
                    },
                ))
            })?
            .collect::<rusqlite::Result<BTreeMap<_, _>>>()?;
        let pending_optional=tx.prepare("SELECT d.name FROM optional_deliveries d LEFT JOIN artifact_refs a USING(attempt_id,name)
            WHERE d.attempt_id=? AND a.name IS NULL ORDER BY d.name")?
            .query_map([id.as_str()],|r|r.get(0))?.collect::<rusqlite::Result<Vec<String>>>()?;
        Ok(Reply::Artifacts {
            key: start.key,
            artifacts,
            pending_optional,
        })
    }
}
