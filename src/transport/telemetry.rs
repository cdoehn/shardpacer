//! A slow observer owns a separate multiplexed data channel and never holds
//! the transport lock used for granting work or confirming a result.
use super::{Channel, Runners};
use crate::domain::HostId;
use crate::runner::{AgentReply, HostStatus, Operation, Registration, resources::Resources};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sample {
    pub observed_unix_ms: u64,
    #[serde(flatten)]
    pub resources: Resources,
}
struct Probe {
    busy: bool,
    next: Instant,
    mux: Arc<tempfile::TempDir>,
    channel: Option<Channel>,
    sample: Option<Sample>,
    error: Option<String>,
}
#[derive(Default)]
pub(super) struct Probes(Mutex<BTreeMap<HostId, Probe>>);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RunnerView {
    #[serde(flatten)]
    pub capacity: HostStatus,
    pub min_free_disk_bytes: u64,
    pub packet_limit_bytes: u64,
    pub prefetch_ram_budget_bytes: u64,
    pub resources: Option<Sample>,
    pub observation_error: Option<String>,
}
impl std::ops::Deref for RunnerView {
    type Target = HostStatus;
    fn deref(&self) -> &HostStatus {
        &self.capacity
    }
}

impl Runners {
    pub(crate) fn observed_hosts(
        self: &Arc<Self>,
        db: &rusqlite::Connection,
        hosts: &[HostStatus],
        poll: bool,
    ) -> Result<Vec<RunnerView>> {
        let limits = self.store.transfers.block_limits();
        let mut query = db.prepare_cached("SELECT host,registration FROM runner_hosts")?;
        let regs = query
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .collect::<rusqlite::Result<BTreeMap<_, _>>>()?;
        let mut views = Vec::new();
        let keep = hosts
            .iter()
            .filter(|h| h.status != "removed")
            .map(|h| &h.host)
            .collect::<BTreeSet<_>>();
        let mut probes = self.probes.0.lock().unwrap();
        probes.retain(|host, _| keep.contains(host));
        for h in hosts {
            let reg: Registration = serde_json::from_str(&regs[h.host.as_str()])?;
            let mut reason = None;
            if poll && keep.contains(&h.host) {
                let link = self.link(&h.host);
                if let Ok(guard) = link.try_lock()
                    && let Some(master) = guard.channel.as_ref()
                {
                    if !master.resource_observation {
                        reason = Some("runner_does_not_report_resources".into());
                    } else {
                        let mux = master.mux.clone();
                        // Release the scheduling connection before selecting or starting an observation.
                        drop(guard);
                        let row = probes
                            .entry(h.host.clone())
                            .or_insert_with(|| Probe::new(&mux));
                        if !Arc::ptr_eq(&row.mux, &mux) {
                            *row = Probe::new(&mux);
                        }
                        if !row.busy && Instant::now() >= row.next {
                            row.busy = true;
                            row.next = Instant::now() + crate::monitor::INTERVAL;
                            let old = row.channel.take();
                            let weak = Arc::downgrade(self);
                            let refusals = self.store.ssh.clone();
                            let pins = self.key_path(&h.host);
                            let reg = reg.clone();
                            let mux = mux.clone();
                            std::thread::spawn(move || {
                                let observation = (|| -> Result<_> {
                                    let mut c = match old {
                                        Some(c) => c,
                                        None => Channel::open(
                                            &reg,
                                            &pins,
                                            Some(mux.clone()),
                                            &refusals,
                                            None,
                                        )?,
                                    };
                                    match c.exchange(&Operation::Resources)? {
                                        AgentReply::Resources(v) => Ok((c, *v)),
                                        AgentReply::Failure { message } => {
                                            Err(Error::Conflict(message))
                                        }
                                        _ => Err(Error::Invalid("runner resource response".into())),
                                    }
                                })();
                                let Some(r) = weak.upgrade() else { return };
                                let mut probes = r.probes.0.lock().unwrap();
                                if let Some(row) = probes
                                    .get_mut(&reg.host)
                                    .filter(|p| Arc::ptr_eq(&p.mux, &mux))
                                {
                                    row.busy = false;
                                    match observation {
                                        Ok((channel, resources)) => {
                                            row.channel = Some(channel);
                                            row.error = None;
                                            row.sample = Some(Sample {
                                                observed_unix_ms: SystemTime::now()
                                                    .duration_since(UNIX_EPOCH)
                                                    .unwrap_or_default()
                                                    .as_millis()
                                                    as u64,
                                                resources,
                                            });
                                        }
                                        Err(e) => {
                                            row.error = Some(e.to_string());
                                            row.sample = None;
                                            row.next = Instant::now() + Duration::from_secs(2);
                                        }
                                    }
                                }
                            });
                        }
                    }
                }
            }
            let p = probes.get(&h.host);
            let resources = p.and_then(|p| p.sample.clone());
            views.push(RunnerView {
                capacity: self.capacity.attach(h.clone()),
                min_free_disk_bytes: reg.min_free_bytes,
                packet_limit_bytes: limits.max_bytes,
                prefetch_ram_budget_bytes: limits.ram_bytes,
                resources,
                observation_error: reason.or_else(|| p.and_then(|p| p.error.clone())),
            });
        }
        Ok(views)
    }
}
impl Probe {
    fn new(mux: &Arc<tempfile::TempDir>) -> Self {
        Self {
            busy: false,
            next: Instant::now(),
            mux: mux.clone(),
            channel: None,
            sample: None,
            error: None,
        }
    }
}
