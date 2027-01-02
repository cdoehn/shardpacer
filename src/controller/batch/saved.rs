//! A controller-local preset is an allowlist, never a copy of the batch
//! header, test names, job arguments, credentials or a resolved environment.
use super::*;
use crate::adapter::Kind;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SavedProfile {
    pub name: String,
    pub adapter: Kind,
    pub environment: String,
    pub git_revision: bool,
    pub git_commit_object: bool,
    pub single_session: bool,
    pub no_retry: bool,
}

fn check_name(name: &str) -> Result<()> {
    if name.len() > 64
        || !name.starts_with(|c: char| c.is_ascii_alphanumeric())
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'_'))
    {
        return Err(Error::Invalid("profile name must start with an ASCII letter or digit and use at most 64 letters, digits, dots, underscores or hyphens".into()));
    }
    Ok(())
}

impl SavedProfile {
    fn validate(&self) -> Result<()> {
        check_name(&self.name)?;
        let env = &self.environment;
        if env.is_empty()
            || env.trim() != env
            || env.len() > 4096
            || !env
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '/' | ' ' | '.' | '-' | '_' | '+'))
        {
            return Err(Error::Invalid(
                "only a runner environment name or a local tool path can be saved".into(),
            ));
        }
        if (self.git_commit_object && !self.git_revision)
            || (self.git_revision && matches!(self.adapter, Kind::Pytest | Kind::Script))
            || ((self.single_session || self.no_retry)
                && !matches!(
                    self.adapter,
                    Kind::Pytest | Kind::AndroidJvm | Kind::GradleJvm
                ))
        {
            return Err(Error::Invalid("inconsistent batch profile settings".into()));
        }
        Ok(())
    }
}

impl Store {
    pub(crate) fn save_batch_profile(&self, batch: BatchId, name: String) -> Result<SavedProfile> {
        check_name(&name)?;
        self.write(move |db| {
            let tx = db.transaction()?;
            // Extract the header on the controller. Large selections and
            // script arguments must never enter the profile or its reply.
            let (raw, exit): (String, Option<i32>) = tx
                .query_row(
                    "SELECT json_extract(b.requested,'$.header'), t.exit_code
                     FROM batches b LEFT JOIN batch_terminal t USING(batch_id)
                     WHERE b.batch_id=?",
                    [batch.as_str()],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?
                .ok_or_else(|| Error::Missing("batch".into()))?;
            if exit != Some(0) {
                return Err(Error::Invalid(
                    "only a successfully finished batch can supply a profile".into(),
                ));
            }
            let h = serde_json::from_str::<Submission>(&raw)?;
            let profile = SavedProfile {
                name,
                adapter: h.adapter,
                environment: h.environment,
                git_revision: h.git_revision,
                git_commit_object: h.git_commit_object,
                single_session: h.single_session,
                no_retry: h.pytest_retry.disabled,
            };
            profile.validate()?;
            let saved = tx.execute(
                "INSERT INTO saved_batch_profiles(name, settings) VALUES(?,?)
                 ON CONFLICT(name) DO NOTHING",
                params![profile.name, json(&profile)?],
            )?;
            if saved != 1 {
                return Err(Error::Conflict(
                    "batch profile already exists, choose another name".into(),
                ));
            }
            tx.commit()?;
            Ok(profile)
        })
    }

    pub(crate) fn batch_profile(&self, name: &str) -> Result<SavedProfile> {
        check_name(name)?;
        let raw: String = self
            .read()?
            .query_row(
                "SELECT settings FROM saved_batch_profiles WHERE name=?",
                [name],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| Error::Missing("batch profile".into()))?;
        let p: SavedProfile = serde_json::from_str(&raw)
            .map_err(|_| Error::Conflict("invalid stored batch profile".into()))?;
        if p.name != name {
            return Err(Error::Conflict("batch profile name mismatch".into()));
        }
        p.validate()?;
        Ok(p)
    }
}
