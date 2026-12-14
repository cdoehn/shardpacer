//! Transport blocks identify the immutable source manifest by its content
//! address. The session owns the slot; each member owns its result and ACK.
use crate::domain::*;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Member {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    purpose: Option<Purpose>,
    attempt_id: AttemptId,
    test_id: TestId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    selector: Option<String>,
    logical_path: String,
    parameters: BTreeMap<String, Parameter>,
    required: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Manifest {
    pub block_id: BlockId,
    pub batch_id: BatchId,
    pub host_id: HostId,
    pub occupancy_id: OccupancyId,
    pub generation: Option<u64>,
    pub snapshot_id: SnapshotId,
    pub source: String,
    pub adapter: String,
    pub environment: String,
    pub fingerprint: String,
    pub members: Vec<Member>,
}

impl Manifest {
    pub fn from_grants(grants: &[Start], fingerprint: &str) -> Result<Self> {
        let first = grants
            .first()
            .ok_or_else(|| Error::Invalid("empty transport block".into()))?;
        let members = grants
            .iter()
            .map(|g| {
                if g.block_id != first.block_id
                    || g.key.batch_id != first.key.batch_id
                    || g.identity.adapter != first.identity.adapter
                    || g.identity.source != first.identity.source
                    || g.snapshot_id != first.snapshot_id
                    || g.environment != first.environment
                    || g.occupancy_id != first.occupancy_id
                    || g.host_id != first.host_id
                    || g.generation != first.generation
                {
                    return Err(Error::Conflict("mixed transport block".into()));
                }
                Ok(Member {
                    purpose: Some(g.purpose),
                    attempt_id: g.key.attempt_id.clone(),
                    test_id: g.key.test_id.clone(),
                    selector: Some(
                        g.selector
                            .clone()
                            .ok_or_else(|| Error::Invalid("missing adapter selector".into()))?,
                    ),
                    logical_path: g.identity.logical_path.clone(),
                    parameters: g.identity.parameters.clone(),
                    required: g.required.clone(),
                })
            })
            .collect::<Result<_>>()?;
        Ok(Self {
            block_id: first.block_id.clone(),
            batch_id: first.key.batch_id.clone(),
            host_id: first.host_id.clone(),
            occupancy_id: first.occupancy_id.clone(),
            generation: first.generation,
            snapshot_id: first.snapshot_id.clone(),
            source: first.identity.source.clone(),
            adapter: first.identity.adapter.clone(),
            environment: first.environment.clone(),
            fingerprint: fingerprint.to_owned(),
            members,
        })
    }

    pub(super) fn omit_selectors(&mut self) {
        for m in &mut self.members {
            m.selector = None;
        }
    }
    pub(super) fn use_claim(&mut self, db: &rusqlite::Connection, token: &str) -> Result<()> {
        let (raw,names):(String,String)=db.query_row("SELECT binding,selectors FROM claimed_blocks WHERE token=? AND (occupancy IS NULL OR occupancy=?)",
            rusqlite::params![token,self.occupancy_id.as_str()],|r|Ok((r.get(0)?,r.get(1)?)))?;
        let key: super::prefetch::Binding = serde_json::from_str(&raw)?;
        let names: Vec<String> = serde_json::from_str(&names)?;
        if names.len() != self.members.len()
            || key.selection_sha256 != digest(&serde_json::to_vec(&names)?)
            || key.batch != self.batch_id
            || key.host != self.host_id
            || key.snapshot != self.snapshot_id
            || key.block != self.block_id
            || key.adapter != self.adapter
            || key.repository != self.source
            || key.environment != self.fingerprint
        {
            return Err(Error::Conflict(
                "claimed selection differs from current delivery".into(),
            ));
        }
        let count=db.execute("UPDATE claimed_blocks SET occupancy=? WHERE token=? AND (occupancy IS NULL OR occupancy=?1)",rusqlite::params![self.occupancy_id.as_str(),token])?;
        if count != 1 {
            return Err(Error::Conflict(
                "prefetch already bound to another occupancy".into(),
            ));
        }
        for (m, name) in self.members.iter_mut().zip(names) {
            m.selector = Some(name);
        }
        Ok(())
    }

    pub(super) fn restore(
        self,
        template: &Start,
        fingerprint: &str,
        output: &mut Vec<Start>,
    ) -> Result<()> {
        if self.members.is_empty()
            || self.batch_id != template.key.batch_id
            || self.host_id != template.host_id
            || self.occupancy_id != template.occupancy_id
            || self.generation != template.generation
            || self.snapshot_id != template.snapshot_id
            || self.source != template.identity.source
            || self.adapter != template.identity.adapter
            || self.environment != template.environment
            || self.fingerprint != fingerprint
        {
            return Err(Error::Conflict(
                "transport block does not match the assigned session".into(),
            ));
        }
        for member in self.members {
            let item = Start {
                key: AttemptKey {
                    batch_id: self.batch_id.clone(),
                    test_id: member.test_id,
                    attempt_id: member.attempt_id,
                },
                identity: TestIdentity {
                    source: self.source.clone(),
                    adapter: self.adapter.clone(),
                    manifest: template.identity.manifest.clone(),
                    logical_path: member.logical_path,
                    parameters: member.parameters,
                },
                selector: Some(
                    member
                        .selector
                        .ok_or_else(|| Error::Invalid("missing block selection".into()))?,
                ),
                purpose: member.purpose.unwrap_or(template.purpose),
                required: member.required,
                block_id: self.block_id.clone(),
                snapshot_id: self.snapshot_id.clone(),
                environment: self.environment.clone(),
                generation: self.generation,
                occupancy_id: self.occupancy_id.clone(),
                worker_id: template.worker_id.clone(),
                host_id: self.host_id.clone(),
            };
            output.push(item);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn manifest_preserves_an_opaque_adapter_selector_on_the_wire() {
        let identity = TestIdentity {
            source: "repo".into(),
            manifest: BTreeMap::from([("source".into(), digest(b"data"))]),
            adapter: "example/v1".into(),
            logical_path: "task-1".into(),
            parameters: BTreeMap::new(),
        };
        let mut grant: Start = serde_json::from_value(serde_json::json!({
            "batch_id":"b","test_id":identity.id().unwrap(),"attempt_id":"a",
            "snapshot_id":"s","identity":identity,"environment":"env",
            "host_id":"h","worker_id":"w","block_id":"packet","occupancy_id":"booking",
            "purpose":"regular","generation":7,"selector":"Fall +|[α] / Teil 2","required":["answer"]
        })).unwrap();
        let fingerprint = digest(b"environment");
        let block = Manifest::from_grants(std::slice::from_ref(&grant), &fingerprint).unwrap();
        let mut wire = vec![];
        crate::protocol::write(&mut wire, &block).unwrap();
        let mut restored = vec![];
        let reader = || {
            crate::protocol::read::<Manifest>(&mut wire.as_slice())
                .unwrap()
                .unwrap()
        };
        reader()
            .restore(&grant, &fingerprint, &mut restored)
            .unwrap();
        assert_eq!(restored, [grant.clone()]);
        grant.generation = Some(8);
        assert!(reader().restore(&grant, &fingerprint, &mut vec![]).is_err());
    }
}
