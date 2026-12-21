//! Count the two payload buffers of each SSH stream together. A permit is
//! acquired before the sender may transmit bytes and is released on any exit.
//! The existing delivery queue also covers local clients waiting for an ACK.
use super::Transfers;
use std::io::{self, Read, Write};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

pub(super) const KEY: &str = "transfer_buffer_budget";
pub(super) const PER_STREAM: u64 = 2 * crate::payload::BUFFER_BYTES as u64;

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BufferStatus {
    pub budget_bytes: u64,
    pub reserved_bytes: u64,
    pub peak_bytes: u64,
    pub active: u32,
    pub waiting: u32,
    pub sent_bytes: u64,
    pub received_bytes: u64,
}

#[derive(Default)]
pub(super) struct Counters {
    sent: AtomicU64,
    received: AtomicU64,
}

impl Transfers {
    pub(crate) fn stream(&self) -> Stream<'_> {
        let mut state = self.state.lock().unwrap();
        state.buffers.waiting += 1;
        state = self
            .stream_available
            .wait_while(state, |s| {
                s.buffers.active >= s.limit
                    || s.buffers.budget_bytes - s.buffers.reserved_bytes < PER_STREAM
            })
            .unwrap();
        let usage = &mut state.buffers;
        usage.waiting -= 1;
        usage.active += 1;
        usage.reserved_bytes += PER_STREAM;
        usage.peak_bytes = usage.peak_bytes.max(usage.reserved_bytes);
        Stream(self)
    }

    pub(crate) fn buffer_status(&self) -> BufferStatus {
        let mut status = self.state.lock().unwrap().buffers.clone();
        status.sent_bytes = self.counters.sent.load(Relaxed);
        status.received_bytes = self.counters.received.load(Relaxed);
        status
    }
}

pub(crate) struct Stream<'a>(&'a Transfers);

impl Stream<'_> {
    pub(crate) fn sender<'a, W: Write>(&'a self, output: &'a mut W) -> impl Write + 'a {
        Counted(output, &self.0.counters.sent)
    }
    pub(crate) fn receiver<'a, R: Read>(&'a self, input: &'a mut R) -> impl Read + 'a {
        Counted(input, &self.0.counters.received)
    }
}

impl Drop for Stream<'_> {
    fn drop(&mut self) {
        let mut state = self.0.state.lock().unwrap();
        let usage = &mut state.buffers;
        usage.active -= 1;
        usage.reserved_bytes -= PER_STREAM;
        if usage.waiting != 0 {
            self.0.stream_available.notify_one();
        }
    }
}

// Count successful I/O inside framing, including partial transfers. Control
// records, packet headers, cache hits and the client's downloads add no bytes.
struct Counted<'a, T>(&'a mut T, &'a AtomicU64);
impl<W: Write> Write for Counted<'_, W> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let n = self.0.write(data)?;
        self.1.fetch_add(n as u64, Relaxed);
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}
impl<R: Read> Read for Counted<'_, R> {
    fn read(&mut self, data: &mut [u8]) -> io::Result<usize> {
        let n = self.0.read(data)?;
        self.1.fetch_add(n as u64, Relaxed);
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;
    use std::thread;
    use std::time::{Duration, Instant};

    #[test]
    fn both_directions_share_one_live_budget_and_release_it_after_errors() {
        let home = tempfile::tempdir().unwrap();
        let db = Store::open(home.path()).unwrap();
        let set = |key: &str, n: u64| db.transfer_settings(Some(key), Some(&n.to_string()));
        assert!(set(KEY, PER_STREAM - 1).is_err());
        assert!(set(KEY, u64::MAX).is_err());
        set(KEY, PER_STREAM).unwrap();
        let transfers = &db.transfers;
        let wait = || {
            let end = Instant::now() + Duration::from_secs(8);
            while transfers.buffer_status().waiting != 1 {
                assert!(Instant::now() < end);
                thread::yield_now();
            }
        };
        thread::scope(|scope| {
            let sending = transfers.stream();
            let mut out = io::sink();
            sending.sender(&mut out).write_all(b"input").unwrap();
            let receiving = scope.spawn(|| {
                let stream = transfers.stream();
                let mut pending = &b"part"[..];
                let error = stream
                    .receiver(&mut pending)
                    .read_exact(&mut [0; 8])
                    .unwrap_err();
                assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);
                stream
            });
            wait();
            assert_eq!(transfers.buffer_status().reserved_bytes, PER_STREAM);
            set(KEY, 2 * PER_STREAM).unwrap();
            let received = receiving.join().unwrap();
            let peak = transfers.buffer_status();
            assert_eq!((peak.active, peak.peak_bytes), (2, 2 * PER_STREAM));
            assert!(set(KEY, PER_STREAM).is_err());
            drop(received);
            set(super::super::KEY, 1).unwrap();
            let next = scope.spawn(|| drop(transfers.stream()));
            wait();
            drop(sending);
            next.join().unwrap();
        });
        let final_state = transfers.buffer_status();
        assert_eq!((final_state.sent_bytes, final_state.received_bytes), (5, 4));
        assert_eq!((final_state.reserved_bytes, final_state.waiting), (0, 0));
        drop(db);
        let reopened = Store::open(home.path()).unwrap();
        let status = reopened.transfers.buffer_status();
        assert_eq!(status.budget_bytes, 2 * PER_STREAM);
        assert_eq!((status.peak_bytes, status.active), (0, 0));
    }
}
