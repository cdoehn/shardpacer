//! Optional files use an independent SSH stream after the runner has preserved them.
use super::{AgentReply, Operation, Runners};
use crate::domain::{Artifact, AttemptId, Start};
use crate::{Error, Result};
use rusqlite::{OptionalExtension, params};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

#[derive(Default)]
pub(super) struct Wake {
    state: Mutex<(u64, bool)>,
    changed: Condvar,
}
impl Wake {
    fn signal(&self, stop: bool) {
        let mut state = self.state.lock().unwrap();
        state.0 = state.0.wrapping_add(1);
        state.1 |= stop;
        self.changed.notify_one();
    }
    fn wait(&self, epoch: u64, delay: Option<Duration>) {
        let state = self.state.lock().unwrap();
        let same = |s: &mut (u64, bool)| !s.1 && s.0 == epoch;
        if let Some(delay) = delay {
            drop(self.changed.wait_timeout_while(state, delay, same).unwrap());
        } else {
            drop(self.changed.wait_while(state, same).unwrap());
        }
    }
}
struct Delivery {
    start: Start,
    name: String,
    stored: Option<Artifact>,
    delay_ms: i64,
}

impl Runners {
    pub(crate) fn stop_optional(&self) {
        self.optional.signal(true);
    }
    pub(super) fn optional_ready(&self, attempt: &AttemptId) -> Result<()> {
        let id = attempt.as_str().to_owned();
        self.store.write(move |db| {
            db.execute(
                "UPDATE optional_deliveries SET ready=1 WHERE attempt_id=? AND ready=0",
                [id],
            )?;
            Ok(())
        })?;
        self.optional.signal(false);
        Ok(())
    }
    fn next_optional(&self) -> Result<Option<Delivery>> {
        let db = self.store.read()?;
        let row=db.query_row("SELECT a.original,d.name,r.sha256,r.length,d.retry_ms-CAST(unixepoch('subsec')*1000 AS INTEGER)
            FROM optional_deliveries d JOIN full_attempts a USING(attempt_id)
            LEFT JOIN runner_parts p ON p.attempt=a.attempt_id JOIN runner_bookings k ON k.attempt=coalesce(p.leader,a.attempt_id)
            LEFT JOIN artifact_refs r USING(attempt_id,name)
            WHERE d.remote_done=0 AND (d.ready OR NOT k.active) ORDER BY d.retry_ms,d.attempt_id,d.name LIMIT 1",[],|row|{
            let hash:Option<String>=row.get(2)?;
            let length:Option<u64>=row.get(3)?;
            Ok((row.get::<_,String>(0)?,row.get(1)?,hash.zip(length).map(|(sha256,length)|Artifact{sha256,length}),row.get(4)?))
        }).optional()?;
        row.map(|(raw, name, stored, delay_ms)| {
            Ok(Delivery {
                start: serde_json::from_str(&raw)?,
                name,
                stored,
                delay_ms,
            })
        })
        .transpose()
    }
    pub(crate) fn deliver_optional(&self) {
        loop {
            let (epoch, stopped) = *self.optional.state.lock().unwrap();
            if stopped {
                return;
            }
            let job = match self.next_optional() {
                Ok(Some(job)) if job.delay_ms <= 0 => job,
                Ok(next) => {
                    self.optional.wait(
                        epoch,
                        next.map(|job| Duration::from_millis(job.delay_ms as u64)),
                    );
                    continue;
                }
                Err(e) => {
                    eprintln!("optional delivery queue: {e}");
                    self.optional.wait(epoch, Some(Duration::from_secs(1)));
                    continue;
                }
            };
            let result = self.send_optional(&job);
            let id = job.start.key.attempt_id.as_str().to_owned();
            let updated=self.store.write(move|db|{
                match result {
                    Ok(())=>{db.execute("UPDATE optional_deliveries SET remote_done=1,problem=NULL WHERE attempt_id=? AND name=?",params![id,job.name])?;}
                    Err(e)=>{db.execute("UPDATE optional_deliveries SET failures=failures+1,problem=?3,
                        retry_ms=CAST(unixepoch('subsec')*1000 AS INTEGER)+min(30000,1000 << min(failures,5))
                        WHERE attempt_id=?1 AND name=?2",params![id,job.name,e.to_string()])?;}
                }
                Ok(())
            });
            if let Err(e) = updated {
                eprintln!("optional delivery state: {e}");
                self.optional.wait(epoch, Some(Duration::from_secs(1)));
            }
        }
    }
    fn send_optional(&self, job: &Delivery) -> Result<()> {
        let key = &job.start.key;
        let mut data = self
            .channel(
                &job.start.host_id,
                false,
                Some(job.start.key.batch_id.as_str()),
            )?
            .1;
        let object = match &job.stored {
            Some(object) if self.store.objects().require(object).is_ok() => object.clone(),
            _ => {
                let _permit = self.store.transfers.acquire_optional();
                let stream = self.store.transfers.stream();
                let response = data.exchange(&Operation::Fetch {
                    key: key.clone(),
                    name: job.name.clone(),
                })?;
                let AgentReply::Bytes(object) = response else {
                    return Err(Error::Conflict(format!("optional transfer: {response:?}")));
                };
                if job.stored.as_ref().is_some_and(|stored| *stored != object) {
                    return Err(Error::Conflict("changed optional artifact binding".into()));
                }
                self.store
                    .objects()
                    .receive(&object, &mut stream.receiver(&mut data.output))?;
                self.store.bind_optional(key, &job.name, &object)?;
                object
            }
        };
        let response = data.exchange(&Operation::ConfirmOptional {
            key: key.clone(),
            name: job.name.clone(),
            object: object.clone(),
        })?;
        if matches!(response,AgentReply::OptionalStored{key:k,name,object:o} if k==*key && name==job.name && o==object)
        {
            Ok(())
        } else {
            Err(Error::Conflict("optional receipt unconfirmed".into()))
        }
    }
}
