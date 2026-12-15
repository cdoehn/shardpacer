//! Keep a block's metadata stream independent of byte transfers and remote cleanup.
use super::Engine;
use crate::domain::{AttemptId, Finish};
use crate::runner::transport::Confirmations;
use crate::store::PendingReceipt;
use crate::{Error, Result};
use std::sync::{Mutex, mpsc};

enum Member {
    Submitted(PendingReceipt),
    Pending(AttemptId),
}

impl Engine {
    pub(super) fn with_reports(
        &self,
        members: usize,
        collect: impl FnOnce(&mut dyn FnMut(Finish) -> Result<()>) -> Result<()>,
    ) -> Result<()> {
        if members <= 1 {
            return collect(&mut |finish| self.report(finish));
        }
        // Keep reading metadata while remote cleanup is blocked. The queue
        // holds receipt handles only, never the artifact streams.
        let (ready, ready_ids) = mpsc::channel();
        let (missing, missing_ids) = mpsc::channel();
        let ready_ids = Mutex::new(ready_ids);
        let missing_ids = Mutex::new(missing_ids);
        let mut final_exit = None;
        let mut first_error = None;
        std::thread::scope(|scope| {
            let mut workers = Vec::new();
            let stream = collect(&mut |finish| {
                // A useful final report can also carry pytest.exit. Its meaning depends on
                // whether the preceding test results have already completed the batch.
                if finish.outcome.is_test_result()
                    && crate::pytest::SessionExit::from_finish(&finish)?.is_some()
                {
                    if final_exit.replace(finish).is_some() {
                        return Err(Error::Conflict(
                            "multiple final pytest exits in a unit".into(),
                        ));
                    }
                    return Ok(());
                }
                if workers.is_empty() {
                    workers.push(scope.spawn(|| self.deliver_members(&ready_ids)));
                    for _ in 0..members.min(2) {
                        workers.push(scope.spawn(|| self.deliver_members(&missing_ids)));
                    }
                }
                let id = finish.key.attempt_id.clone();
                match self.store.announce_member(finish) {
                    Ok(Some(receipt)) => ready
                        .send(Member::Submitted(receipt))
                        .map_err(|_| Error::Closed)?,
                    Ok(None) => missing
                        .send(Member::Pending(id))
                        .map_err(|_| Error::Closed)?,
                    Err(error) => {
                        first_error.get_or_insert(error);
                    }
                }
                Ok(())
            });
            drop((ready, missing));
            for worker in workers {
                if let Err(error) = worker.join().map_err(|_| Error::Closed).and_then(|r| r) {
                    first_error.get_or_insert(error);
                }
            }
            stream
        })?;
        if let Some(error) = first_error {
            return Err(error);
        }
        if let Some(finish) = final_exit {
            self.report(finish)?;
        }
        Ok(())
    }

    fn deliver_members(&self, ids: &Mutex<mpsc::Receiver<Member>>) -> Result<()> {
        let mut first_error = None;
        let mut confirmations = Confirmations::default();
        loop {
            let next = ids.lock().unwrap().recv();
            let Ok(member) = next else {
                break;
            };
            let delivered = match member {
                Member::Submitted(receipt) => receipt
                    .wait(&self.store)
                    .and_then(|r| self.runners.confirm_member(r, &mut confirmations))
                    .map(drop),
                Member::Pending(id) => self.deliver_pending(&id, &mut confirmations),
            };
            if let Err(error) = delivered {
                first_error.get_or_insert(error);
            }
        }
        first_error.map_or(Ok(()), Err)
    }

    fn deliver_pending(&self, id: &AttemptId, confirmations: &mut Confirmations) -> Result<()> {
        let record = self.store.attempt(id)?;
        let finish = record
            .result
            .or(record.pending_delivery)
            .ok_or_else(|| Error::Missing("announced block member".into()))?;
        self.deliver_report(&record.start, finish, confirmations)
    }
}
