//! Persist the controller's decision before an SSH offer can pin data on a runner.
use super::{AgentReply, Channel, Operation};
use crate::domain::{HostId, SnapshotId};
use crate::runner::SourceReservation;
use crate::store::Store;
use crate::{Error, Result};
use rusqlite::params;

pub(super) struct Offer {
    store: Store,
    pub message: SourceReservation,
    closed: bool,
}

pub(super) fn pending(store: &Store, host: &HostId) -> Result<Vec<String>> {
    let db = store.read()?;
    let mut stmt = db.prepare(
        "SELECT token FROM runner_source_offers o WHERE host=? AND releasing
        AND NOT EXISTS (SELECT 1 FROM runner_bookings b JOIN attempts a ON a.attempt_id=b.attempt
        WHERE b.host=o.host AND b.active AND json_extract(a.start,'$.snapshot_id')=o.snapshot)
        ORDER BY token LIMIT 256",
    )?;
    Ok(stmt
        .query_map([host.as_str()], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?)
}

fn forget(store: &Store, tokens: Vec<String>) -> Result<()> {
    if !tokens.is_empty() {
        let list = serde_json::to_string(&tokens)?;
        store.write(move |db| {
            db.execute(
                "DELETE FROM runner_source_offers WHERE token IN (SELECT value FROM json_each(?))",
                [list],
            )?;
            Ok(())
        })?;
    }
    Ok(())
}

impl Offer {
    pub fn new(store: &Store, host: &HostId, id: &SnapshotId, source: &str) -> Result<Self> {
        let release = pending(store, host)?;
        let host = host.as_str().to_owned();
        let id = id.as_str().to_owned();
        let source = source.to_owned();
        let token=store.write(move|db|{
            let tx=db.transaction()?;
            let token:String=tx.query_row("INSERT INTO runner_source_offers(token,host,snapshot,releasing) VALUES(lower(hex(randomblob(16))),?,?,0) RETURNING token",params![host,id],|r|r.get(0))?;
            tx.execute("INSERT INTO clean_snapshot_use VALUES(?,?,?,?) ON CONFLICT(host,snapshot) DO UPDATE SET token=excluded.token",params![host,id,source,token])?;
            tx.commit()?;Ok(token)
        })?;
        Ok(Self {
            store: store.clone(),
            message: SourceReservation { token, release },
            closed: false,
        })
    }

    pub fn acknowledged(&mut self, received: Option<&str>) -> Result<()> {
        match received {
            Some(token) if token == self.message.token => {
                forget(&self.store, std::mem::take(&mut self.message.release))
            }
            Some(_) => Err(Error::Conflict(
                "source reservation acknowledgement mismatch".into(),
            )),
            // Older runners do not persist a reservation for this offer.
            None => self.done(),
        }
    }

    fn done(&mut self) -> Result<()> {
        forget(&self.store, vec![self.message.token.clone()])?;
        self.closed = true;
        Ok(())
    }

    pub fn release(&mut self, channel: &mut Channel) {
        if !self.closed
            && matches!(channel.exchange(&Operation::ReleaseSource{token:self.message.token.clone()}),
            Ok(AgentReply::SourceReleased{token}) if token==self.message.token)
        {
            let _ = self.done();
        }
    }
}

impl Drop for Offer {
    fn drop(&mut self) {
        if !self.closed {
            let token = self.message.token.clone();
            let _ = self.store.write(move |db| {
                db.execute(
                    "UPDATE runner_source_offers SET releasing=1 WHERE token=?",
                    [token],
                )?;
                Ok(())
            });
        }
    }
}
