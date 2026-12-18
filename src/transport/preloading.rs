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
use rustix::process::{Pid, PidfdFlags, Signal, pidfd_open, pidfd_send_signal};
use std::io::Write;
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(super) struct Pending {
    runner: std::sync::Weak<Runners>,
    observation: Option<crate::profile::Span>,
    binding: Binding,
    token: String,
    bytes: Option<u64>,
    channel: Option<Channel>,
    transfer: Option<OwnedFd>,
    source: Option<Arc<Snapshot>>,
}

impl Drop for Pending {
    fn drop(&mut self) {
        // The pidfd identifies only the optional SSH channel, even after a PID is reused.
        if let Some(fd) = self.transfer.take() {
            let _ = pidfd_send_signal(fd, Signal::KILL);
        }
        drop(self.channel.take());
        if let (Some(span), Some(runners)) = (self.observation.take(), self.runner.upgrade())
            && span.observed(&runners.store)
        {
            let binding = self.binding.clone();
            let token = self.token.clone();
            // The optional receipt uses its own SSH channel. A free slot never waits for it.
            std::thread::spawn(move || {
                if let Err(error) = runners.collect_buffer_receipt(&binding, &token) {
                    eprintln!("optional prefetch receipt: {error}");
                }
            });
        }
    }
}

impl Runners {
    pub(crate) fn ready_previews(&self) -> std::collections::BTreeMap<HostId, Binding> {
        self.previews
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, p)| p.channel.is_some())
            .map(|(h, p)| (h.clone(), p.binding.clone()))
            .collect()
    }
    pub(crate) fn discard_stale_previews(&self, focus_generation: u64, plan_generation: u64) {
        let removed = self
            .previews
            .lock()
            .unwrap()
            .extract_if(.., |_, entry| {
                entry.binding.focus_generation != focus_generation
                    || entry.binding.plan_generation != plan_generation
            })
            .collect::<Vec<_>>();
        drop(removed);
    }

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
                runner: Arc::downgrade(self),
                observation: None,
                binding: binding.clone(),
                token: token.clone(),
                bytes: None,
                channel: None,
                transfer: None,
                source: source.clone(),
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
        let (_, mut channel) = self.channel(&binding.host, true, Some(binding.batch.as_str()))?;
        if !channel.block_delivery {
            return Ok(None);
        }
        let transfer = pidfd_open(Pid::from_child(&channel.child), PidfdFlags::empty())
            .map_err(std::io::Error::from)?;
        {
            let mut previews = self.previews.lock().unwrap();
            let Some(entry) = previews.get_mut(&binding.host).filter(|e| e.token == token) else {
                return Ok(None);
            };
            entry.transfer = Some(transfer);
            entry.observation = channel.live_profile.then(|| self.store.span());
        }
        let mut reply = channel.exchange(&Operation::PrefetchInventory {
            manifest_at_handoff: true,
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
                profile_owner: channel
                    .live_profile
                    .then(|| self.store.profile.policy().controller),
                offer: Box::new(offer)
            })?,
            AgentReply::PrefetchData
        ) {
            return Ok(None);
        }
        let span = self.store.span();
        let metadata = |n| crate::profile::Detail {
            bytes: Some(n),
            buffer: Some(n),
            focus: Some(binding.focus_generation),
            plan: Some(binding.plan_generation),
            correlation: Some(token),
            ..Default::default()
        };
        span.mark(&self.store, binding.into(), "prefetch_started", metadata(0));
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
            Some(AgentReply::Buffered { bytes: got }) if bytes == got => {
                span.record(
                    &self.store,
                    binding.into(),
                    "prefetch_buffered",
                    metadata(got),
                );
                Ok(Some(channel))
            }
            _ => Ok(None),
        }
    }

    fn collect_buffer_receipt(&self, binding: &Binding, token: &str) -> Result<()> {
        let owner = self.store.profile.policy().controller;
        let (_, mut channel) = self.channel(&binding.host, false, Some(binding.batch.as_str()))?;
        if !channel.live_profile {
            return Ok(());
        }
        let reply = channel.exchange(&Operation::PrefetchReceipt {
            controller: owner,
            token: token.to_owned(),
        })?;
        let AgentReply::PrefetchReceipt { samples } = reply else {
            return Err(Error::Conflict("missing prefetch receipt".into()));
        };
        self.store.buffer_trace(binding, token, samples)
    }

    pub(crate) fn claim_preview(&self, binding: &Binding) -> Result<Option<String>> {
        let (token, mut channel, source) = {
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
            e.transfer.take();
            (e.token.clone(), ch, e.source.take())
        };
        let result = (|| -> Result<_> {
            let (reg, _, _) = self.config(&binding.host)?;
            let mut reply = channel.exchange(&Operation::ClaimPrefetch {
                binding: binding.clone(),
                token: token.clone(),
                reserve: reg.min_free_bytes,
            })?;
            if matches!(reply, AgentReply::SendManifest) {
                let Some(snapshot) = source else {
                    return Ok(None);
                };
                protocol::write(&mut channel.input, snapshot.as_ref())?;
                reply = protocol::read(&mut channel.output)?.ok_or(Error::Closed)?;
            }
            match reply {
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
        self.notify_hosts(hosts, |host| self.apply_host_policy(host, policy))
    }

    pub(crate) fn refresh_profile_policy(&self) -> Result<()> {
        let policy = self.store.profile.policy();
        let hosts = self
            .list()?
            .into_iter()
            .filter(|h| matches!(h.status.as_str(), "ready" | "disk_reserve" | "draining"))
            .map(|h| h.host)
            .collect();
        self.notify_hosts(hosts, |host| {
            self.channel(host, false, None)?
                .1
                .set_profile(policy.clone())
        })
    }

    fn notify_hosts(
        &self,
        hosts: std::collections::BTreeSet<HostId>,
        apply: impl Fn(&HostId) -> Result<()> + Sync,
    ) -> Result<()> {
        std::thread::scope(|scope| {
            let apply = &apply;
            let requests: Vec<_> = hosts
                .iter()
                .map(|host| scope.spawn(move || apply(host)))
                .collect();
            let mut result = Ok(());
            for request in requests {
                if let Err(error) = request
                    .join()
                    .map_err(|_| Error::Conflict("runner policy worker failed".into()))?
                {
                    result = Err(error);
                }
            }
            result
        })
    }

    fn apply_host_policy(&self, host: &HostId, policy: Policy) -> Result<()> {
        let response = self.channel(host, false, None).and_then(|(_, mut c)| {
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

/// The same selector and binding are used by the planner, sender and claimant.
pub(crate) fn selection(
    batch: &crate::domain::BatchId,
    unit: i64,
    limits: crate::transfer::BlockLimits,
    items: &[crate::pytest::Item],
) -> Result<(crate::domain::BlockId, Vec<u8>)> {
    let count = items.len().min(limits.max_tests as usize);
    let names = items[..count]
        .iter()
        .map(|i| i.nodeid.as_str())
        .collect::<Vec<_>>();
    Ok((
        format!("block-{}-{unit}", batch.as_str()).try_into()?,
        serde_json::to_vec(&names)?,
    ))
}

pub(crate) fn expected(
    host: &HostId,
    batch: &crate::domain::BatchId,
    program: &crate::flow::Program,
    source: &str,
    generation: u64,
    plan_generation: u64,
    selector: (&crate::domain::BlockId, &str),
) -> Result<Binding> {
    Ok(Binding {
        batch: batch.clone(),
        host: host.clone(),
        block: selector.0.clone(),
        snapshot: program.snapshot.clone(),
        adapter: program.fingerprint.adapter().id().into(),
        repository: source.into(),
        environment: digest(&serde_json::to_vec(&program.fingerprint)?),
        focus_generation: generation,
        plan_generation,
        selection_sha256: selector.1.into(),
    })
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
    let (block, bytes) = selection(batch, unit, limits, items)?;
    let needed = expected(
        host,
        batch,
        program,
        source,
        generation,
        limits.plan_generation,
        (&block, &digest(&bytes)),
    )?;
    Ok((needed, bytes))
}
