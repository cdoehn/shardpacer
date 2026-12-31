//! A requested diagnostic snapshot is independent of the monitor's live feed.
use super::{BatchView, Reply, Request, Status, local_time, mpsc, service};
use std::path::Path;

pub(super) struct Panel {
    batch: String,
    instance: String,
    requested_ms: u64,
    remaining: u64,
    exit: Option<i32>,
    pending: Option<mpsc::Receiver<Vec<String>>>,
    lines: Vec<String>,
}

impl Panel {
    pub fn loading(&self) -> bool {
        self.pending.is_some()
    }

    pub fn request(socket: &Path, v: &Status, b: &BatchView) -> Self {
        let path = socket.to_owned();
        let id = b.batch_id.clone();
        let (sender, receiver) = mpsc::channel();
        // Keep the terminal responsive while the controller reads a large batch.
        std::thread::spawn(move || {
            let query = Request::BatchDiagnose {
                batch_id: id.clone(),
            };
            let lines = match service::request(&path, &query) {
                Ok(Reply::Diagnosis { report }) if report.batch_id == id => report.summary(),
                _ => vec!["Diagnosis unavailable. Press d to retry.".into()],
            };
            let _ = sender.send(lines);
        });
        Self {
            batch: b.batch_id.as_str().to_owned(),
            instance: v.instance.clone(),
            requested_ms: v.observed_unix_ms,
            remaining: b.remaining_tests,
            exit: b.exit_code,
            pending: Some(receiver),
            lines: vec!["Loading diagnosis…".into()],
        }
    }

    pub fn poll(&mut self) {
        let Some(rx) = &self.pending else {
            return;
        };
        match rx.try_recv() {
            Ok(lines) => self.lines = lines,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.lines = vec!["Diagnosis unavailable. Press d to retry.".into()]
            }
        }
        self.pending = None;
    }

    pub fn lines(&self, v: &Status, b: &BatchView) -> Vec<String> {
        if self.batch != b.batch_id.as_str() || self.instance != v.instance {
            return vec!["Selection or controller changed. Press d to refresh.".into()];
        }
        let status = if self.remaining != b.remaining_tests || self.exit != b.exit_code {
            "Outdated snapshot"
        } else {
            "Snapshot"
        };
        let heading = format!(
            "Diagnosis · {status} requested at {} · d refresh · Esc back",
            local_time(self.requested_ms)
        );
        std::iter::once(heading)
            .chain(self.lines.iter().cloned())
            .collect()
    }
}
