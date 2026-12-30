//! Controller elapsed times for an explicitly requested single session.
//! Keep different grants separate, even when a retry uses the same runner.
use super::PhaseTotal;
use crate::clock::Stamp;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionTiming {
    pub leader: String,
    pub runner: String,
    pub members: u64,
    pub confirmed: u64,
    pub wait_ns: Option<u64>,
    pub elapsed_ns: Option<u64>,
    pub execution: PhaseTotal,
}

struct Session {
    report: SessionTiming,
    grant: Option<Stamp>,
    leader_seen: bool,
    complete: bool,
}

#[derive(Default)]
pub(super) struct Sessions(BTreeMap<String, Session>);

impl Sessions {
    pub(super) fn observe(
        &mut self,
        row: &rusqlite::Row<'_>,
        nanos: Option<u64>,
    ) -> rusqlite::Result<()> {
        let leader = row.get::<_, String>("leader")?;
        let runner = row.get::<_, String>("runner")?;
        let stamp = |name: &str| -> rusqlite::Result<Option<Stamp>> {
            Ok(row
                .get_ref(name)?
                .as_str()
                .ok()
                .and_then(|v| serde_json::from_str(v).ok()))
        };
        let grant = stamp("grant_sent")?;
        let session = self.0.entry(leader).or_insert_with_key(|key| Session {
            report: SessionTiming {
                leader: key.clone(),
                runner: runner.clone(),
                ..Default::default()
            },
            grant: grant.clone(),
            leader_seen: false,
            complete: true,
        });
        let report = &mut session.report;
        session.leader_seen |= row.get::<_, bool>(0)?;
        if session.grant != grant || report.runner != runner {
            session.grant = None;
        }
        report.members += 1;
        report.execution.add(nanos);
        if row.get::<_, bool>("winner")? {
            report.confirmed += 1;
            if let Some(duration) =
                stamp("durable")?.and_then(|end| end.elapsed_since(session.grant.as_ref()?))
            {
                report.elapsed_ns = Some(report.elapsed_ns.unwrap_or(0).max(duration));
            } else {
                session.complete = false;
            }
        }
        Ok(())
    }

    pub(super) fn finish(self, received: &Stamp) -> Vec<SessionTiming> {
        self.0
            .into_values()
            .map(|session| {
                let mut report = session.report;
                if session.leader_seen {
                    report.wait_ns = session
                        .grant
                        .as_ref()
                        .and_then(|grant| grant.elapsed_since(received));
                }
                if !session.leader_seen || !session.complete || report.confirmed != report.members {
                    report.elapsed_ns = None;
                }
                report
            })
            .collect()
    }
}
