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
pub(super) struct Probes(
    Mutex<BTreeMap<HostId, Probe>>,
    Mutex<BTreeMap<String, Instant>>,
);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ActiveTest {
    pub batch: String,
    pub worker: String,
    pub selector: String,
    pub observed_ms: u64,
}

impl Probes {
    // Limit the join to occupied slots. Only started members of a bundle
    // without a result are running. Never walk completed batches for this.
    fn activity(&self, db: &rusqlite::Connection) -> Result<BTreeMap<String, Vec<ActiveTest>>> {
        let mut slots=db.prepare_cached("SELECT host,slot,attempt FROM runner_bookings INDEXED BY runner_live WHERE active ORDER BY host,slot")?;
        let mut detail=db.prepare_cached("SELECT a.batch_id,
            coalesce(json_extract(a.start,'$.selector'),z.selector,json_extract(a.start,'$.identity.logical_path'),a.test_id)
            FROM attempts a LEFT JOIN reservations z ON z.attempt_id=a.attempt_id
            WHERE a.attempt_id=?1
            AND (EXISTS(SELECT 1 FROM permitted_tests WHERE attempt=?1)
                OR EXISTS(SELECT 1 FROM execution_starts WHERE attempt=?1))
            AND NOT EXISTS(SELECT 1 FROM results WHERE attempt_id=?1)
            AND NOT EXISTS(SELECT 1 FROM pending_deliveries WHERE attempt_id=?1)")?;
        let mut rows = slots.query([])?;
        let mut tests = BTreeMap::<String, Vec<ActiveTest>>::new();
        let now = Instant::now();
        let mut clock = self.1.lock().unwrap();
        let mut next = BTreeMap::new();
        while let Some(row) = rows.next()? {
            let leader: String = row.get(2)?;
            let id = crate::monitor::current_member(db, &leader)?.unwrap_or(leader);
            let mut candidates = detail.query([&id])?;
            let Some(r) = candidates.next()? else {
                continue;
            };
            let since = clock.get(&id).copied().unwrap_or(now);
            next.insert(id, since);
            tests.entry(row.get(0)?).or_default().push(ActiveTest {
                batch: r.get(0)?,
                worker: row.get(1)?,
                selector: r.get(1)?,
                observed_ms: now.saturating_duration_since(since).as_millis() as u64,
            });
        }
        *clock = next;
        Ok(tests)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RunnerView {
    #[serde(default)]
    pub controller: bool,
    #[serde(default)]
    pub active_tests: Vec<ActiveTest>,
    #[serde(default)]
    pub last_ack_unix_ms: Option<u64>,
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
    pub(super) fn record_ack(&self, host: &HostId) {
        self.last_acks.lock().unwrap().insert(
            host.clone(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64,
        );
    }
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
        let mut activity = if poll {
            self.probes.activity(db)?
        } else {
            BTreeMap::new()
        };
        let last_acks = self.last_acks.lock().unwrap().clone();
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
            let mut resources = p.and_then(|p| p.sample.clone());
            let controller = resources
                .as_mut()
                .and_then(|sample| sample.resources.clock_domain.take())
                .is_some_and(|id| id == self.store.clock.domain());
            views.push(RunnerView {
                controller,
                active_tests: activity.remove(h.host.as_str()).unwrap_or_default(),
                last_ack_unix_ms: last_acks.get(&h.host).copied(),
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
