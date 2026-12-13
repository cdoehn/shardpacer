//! Optional work uses a separate multiplexed data channel. A free worker always
//! retains the direct path while a speculative transfer is still in flight.
use super::{Channel, Runners};
use crate::domain::{Artifact, HostId, digest};
use crate::runner::{
    AgentReply, Operation,
    prefetch::{Binding, Offer, Policy},
};
use crate::snapshot::Snapshot;
use crate::{Error, Result, protocol};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(super) struct Pending {
    binding: Binding,
    token: String,
    bytes: Option<u64>,
    channel: Option<Channel>,
}

impl Runners {
    pub(crate) fn offer_preview(
        self: &Arc<Self>,
        binding: Binding,
        selection: Vec<u8>,
        source: Option<Arc<Snapshot>>,
        root: PathBuf,
    ) {
        let limits = self.store.transfers.block_limits();
        if !limits.prefetch || selection.len() as u64 > limits.max_bytes.min(limits.ram_bytes) {
            return;
        }
        let mut pending = self.previews.lock().unwrap();
        if pending.get(&binding.host).is_some_and(|s| {
            s.binding.focus_generation == binding.focus_generation
                && s.binding.plan_generation == binding.plan_generation
        }) {
            return;
        }
        let token = match std::fs::read_to_string("/proc/sys/kernel/random/uuid") {
            Ok(id) => id.trim().to_owned(),
            Err(_) => return,
        };
        let old = pending.insert(
            binding.host.clone(),
            Pending {
                binding: binding.clone(),
                token: token.clone(),
                bytes: None,
                channel: None,
            },
        );
        drop(pending);
        drop(old);
        let runners = Arc::clone(self);
        std::thread::spawn(move || {
            let ready =
                runners.send_preview(&binding, &token, &selection, source.as_deref(), &root);
            let mut previews = runners.previews.lock().unwrap();
            if let Some(entry) = previews.get_mut(&binding.host)
                && entry.token == token
            {
                match ready {
                    Ok(Some(channel)) => entry.channel = Some(channel),
                    _ => {
                        previews.remove(&binding.host);
                    }
                }
            }
        });
    }
    fn send_preview(
        &self,
        binding: &Binding,
        token: &str,
        selection: &[u8],
        source: Option<&Snapshot>,
        root: &Path,
    ) -> Result<Option<Channel>> {
        let (_, mut channel) = self.channel(&binding.host, true)?;
        if !channel.block_delivery {
            return Ok(None);
        }
        let mut reply = channel.exchange(&Operation::PrefetchInventory {
            snapshot: binding.snapshot.clone(),
        })?;
        if matches!(reply, AgentReply::SendManifest) {
            let Some(source) = source else {
                return Ok(None);
            };
            protocol::write(&mut channel.input, source)?;
            reply = protocol::read(&mut channel.output)?.ok_or(Error::Closed)?;
        }
        let AgentReply::PrefetchMissing { members } = reply else {
            return Ok(None);
        };
        let files = source
            .into_iter()
            .flat_map(|s| s.manifest.files.values())
            .collect::<Vec<_>>();
        let mut objects = Vec::new();
        let mut bytes = selection.len() as u64;
        for &idx in &members {
            let member = files
                .get(idx)
                .ok_or_else(|| Error::Conflict("unknown inventory member".into()))?;
            bytes = bytes
                .checked_add(member.length)
                .ok_or_else(|| Error::Invalid("block size overflow".into()))?;
            objects.push(Artifact {
                sha256: member.digest.clone(),
                length: member.length,
            });
        }
        let limits = self.store.transfers.block_limits();
        let policy = Policy::from(limits);
        if !limits.prefetch || bytes > limits.ram_bytes.min(limits.max_bytes) {
            return Ok(None);
        }
        {
            let mut previews = self.previews.lock().unwrap();
            let Some(entry) = previews.get_mut(&binding.host).filter(|e| e.token == token) else {
                return Ok(None);
            };
            entry.bytes = Some(bytes);
        }
        let offer = Offer {
            binding: binding.clone(),
            token: token.into(),
            policy,
            selection_bytes: selection.len() as u64,
            objects,
        };
        if !matches!(
            channel.exchange(&Operation::Prefetch {
                offer: Box::new(offer)
            })?,
            AgentReply::PrefetchData
        ) {
            return Ok(None);
        }
        channel.input.write_all(selection)?;
        if !members.is_empty() {
            let Some(source) = source else {
                return Ok(None);
            };
            let mut file = std::fs::File::open(root.join(source.id.as_str()).join("bytes"))?;
            source.send_members(&mut file, &members, &mut channel.input)?;
        }
        channel.input.flush()?;
        match protocol::read(&mut channel.output)? {
            Some(AgentReply::Buffered { bytes: got }) if bytes == got => Ok(Some(channel)),
            _ => Ok(None),
        }
    }

    pub(crate) fn claim_preview(&self, binding: &Binding) -> Result<Option<String>> {
        let (token, mut channel) = {
            let mut map = self.previews.lock().unwrap();
            let Some(e) = map.get_mut(&binding.host) else {
                return Ok(None);
            };
            if &e.binding != binding {
                map.remove(&binding.host);
                return Ok(None);
            }
            let Some(ch) = e.channel.take() else {
                map.remove(&binding.host);
                return Ok(None);
            };
            (e.token.clone(), ch)
        };
        let result = (|| -> Result<_> {
            let (reg, _, _) = self.config(&binding.host)?;
            match channel.exchange(&Operation::ClaimPrefetch {
                binding: binding.clone(),
                token: token.clone(),
                reserve: reg.min_free_bytes,
            })? {
                AgentReply::PrefetchClaimed { selectors, .. }
                    if selectors == binding.selection_sha256 =>
                {
                    Ok(Some(token.clone()))
                }
                _ => Ok(None),
            }
        })();
        let mut map = self.previews.lock().unwrap();
        if map.get(&binding.host).is_some_and(|s| s.token == token) {
            map.remove(&binding.host);
        }
        result
    }

    pub(crate) fn refresh_prefetch_policy(&self) -> Result<()> {
        let policy = Policy::from(self.store.transfers.block_limits());
        // Retain a transferring/claiming entry until its runner has ordered
        // discard versus handoff. No result or execution channel is cancelled.
        let mut hosts = self
            .list()?
            .into_iter()
            .filter(|h| matches!(h.status.as_str(), "ready" | "disk_reserve" | "draining"))
            .map(|h| h.host)
            .collect::<std::collections::BTreeSet<_>>();
        hosts.extend(self.previews.lock().unwrap().keys().cloned());
        // Notify hosts independently so a slow runner cannot hold up the others.
        std::thread::scope(|scope| {
            let mut requests = Vec::with_capacity(hosts.len());
            for host in hosts {
                requests.push(scope.spawn(move || self.apply_host_policy(&host, policy)));
            }
            let mut result = Ok(());
            for request in requests {
                if let Err(e) = request
                    .join()
                    .map_err(|_| Error::Conflict("prefetch policy worker failed".into()))?
                {
                    result = Err(e);
                }
            }
            result
        })
    }

    fn apply_host_policy(&self, host: &HostId, policy: Policy) -> Result<()> {
        let response = self.channel(host, false).and_then(|(_, mut c)| {
            if !c.block_delivery {
                return Ok(());
            }
            match c.exchange(&Operation::PrefetchPolicy { policy })? {
                AgentReply::PrefetchPolicySet => Ok(()),
                _ => Err(Error::Conflict(
                    "runner did not confirm prefetch policy".into(),
                )),
            }
        });
        let mut map = self.previews.lock().unwrap();
        if map
            .get(host)
            .is_some_and(|e| !policy.enabled || e.bytes.is_some_and(|n| n > policy.budget))
        {
            let removed = map.remove(host);
            drop(map);
            drop(removed);
        }
        response
    }
}

pub(crate) fn binding(
    host: &HostId,
    unit_key: (&crate::domain::BatchId, i64),
    program: &crate::flow::Program,
    source: &str,
    generation: u64,
    limits: crate::transfer::BlockLimits,
    items: &[crate::pytest::Item],
) -> Result<(Binding, Vec<u8>)> {
    let (batch, unit) = unit_key;
    let count = items.len().min(limits.max_tests as usize);
    let names = items[..count]
        .iter()
        .map(|i| i.nodeid.as_str())
        .collect::<Vec<_>>();
    let selection = serde_json::to_vec(&names)?;
    Ok((
        Binding {
            batch: batch.clone(),
            host: host.clone(),
            block: format!("block-{}-{unit}", batch.as_str()).try_into()?,
            snapshot: program.snapshot.clone(),
            adapter: "pytest/v1".into(),
            repository: source.into(),
            environment: digest(&serde_json::to_vec(&program.fingerprint)?),
            focus_generation: generation,
            plan_generation: limits.plan_generation,
            selection_sha256: digest(&selection),
        },
        selection,
    ))
}
