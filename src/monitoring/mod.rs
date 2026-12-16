//! A read-only local status stream. The controller publishes one immutable frame
//! for all readers. A client requests the next version after consuming its frame.
mod details;
mod projection;
use crate::{Error, Result, flow::Engine, store::Store};
pub use details::{DetailPage, PageRequest, TestDetail};
pub(crate) use projection::batch_completion;
pub use projection::{BatchView, FocusChange, Status};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::Shutdown;
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub(crate) const SCHEMA: &str = include_str!("schema.sql");
pub const INTERVAL: Duration = Duration::from_millis(500);
pub fn socket_path(control: &Path) -> PathBuf {
    let mut name = control.as_os_str().to_os_string();
    name.push(".status");
    let path = PathBuf::from(name);
    if path
        .file_name()
        .is_some_and(|leaf| leaf.as_bytes().len() > 85)
    {
        let digest = crate::domain::digest(control.as_os_str().as_bytes());
        return control.with_file_name(format!(".sp-status-{}", &digest[..24]));
    }
    path
}
// A valid control path can already fill sockaddr_un. Resolve its parent via
// a directory descriptor in that case; the on-disk status filename is identical.
fn socket_call<T>(path: &Path, op: impl FnOnce(&Path) -> Result<T>) -> Result<T> {
    if path.as_os_str().as_bytes().len() < 108 {
        return op(path);
    }
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let dir = fs::File::open(if parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        parent
    })?;
    let leaf = path
        .file_name()
        .ok_or_else(|| Error::Invalid("missing status socket name".into()))?;
    op(&PathBuf::from(format!("/proc/self/fd/{}", dir.as_raw_fd())).join(leaf))
}
struct Frame {
    version: u64,
    bytes: Arc<[u8]>,
    pages: BTreeMap<PageRequest, Option<DetailPage>>,
    status: Status,
    ticking: bool,
}
impl Frame {
    fn build(
        store: &Store,
        engine: &Engine,
        version: u64,
        poll: bool,
        instance: &str,
        requests: BTreeSet<PageRequest>,
    ) -> Result<Self> {
        let snapshot = store.read()?;
        snapshot.execute_batch("BEGIN DEFERRED")?;
        let status = Status::observe(&snapshot, store, engine, version, poll, instance)?;
        // A live read transaction in the last published frame would prevent
        // WAL reuse even with no subscribers. Materialize only pending pages,
        // once per distinct request and from the same snapshot as the overview.
        let mut pages = BTreeMap::new();
        for request in requests {
            let page = details::page(&snapshot, &request)
                .map_err(|e| {
                    eprintln!("status detail: {e}");
                })
                .ok();
            pages.insert(request, page);
        }
        drop(snapshot);
        let ticking = status.batches.iter().any(|b| {
            b.open
                && (b.wait_reason.as_deref() == Some("required_artifacts")
                    || b.estimated_finish_unix_ms.is_some() && b.running_attempts != 0
                    || status.focus.batch_id.as_ref() != Some(&b.batch_id)
                        && b.waiting_without_focus_ms.is_some())
        });
        let mut bytes = serde_json::to_vec(&status)?;
        bytes.push(b'\n');
        Ok(Self {
            version,
            bytes: bytes.into(),
            pages,
            status,
            ticking,
        })
    }
    fn render(&self, selection: Option<&PageRequest>) -> Result<Arc<[u8]>> {
        let Some(request) = selection else {
            return Ok(self.bytes.clone());
        };
        let detail = self
            .pages
            .get(request)
            .and_then(Option::as_ref)
            .ok_or_else(|| Error::Missing("status detail".into()))?;
        #[derive(serde::Serialize)]
        struct Visible<'a> {
            #[serde(flatten)]
            status: &'a Status,
            detail: &'a DetailPage,
        }
        let mut bytes = serde_json::to_vec(&Visible {
            status: &self.status,
            detail,
        })?;
        bytes.push(b'\n');
        Ok(bytes.into())
    }
}
struct Shared {
    instance: String,
    latest: Mutex<Option<Arc<Frame>>>,
    changed: Condvar,
    clients: Mutex<BTreeMap<u64, UnixStream>>,
    poll_requested: AtomicBool,
    requested: Mutex<BTreeMap<u64, PageRequest>>,
    dirty: mpsc::SyncSender<()>,
}
impl Shared {
    fn send(&self, id: u64, stream: UnixStream) -> Result<()> {
        let mut stream = BufReader::new(stream);
        let mut seen = 0;
        let mut first = true;
        let mut selection: Option<PageRequest> = None;
        let mut poll = false;
        loop {
            if let Some(request) = &selection {
                self.requested.lock().unwrap().insert(id, request.clone());
            }
            if poll {
                self.request_poll();
            } else if !first {
                // Even an idle controller must advance an overview-only reader.
                let _ = self.dirty.try_send(());
            }
            let frame = {
                let latest = self
                    .changed
                    .wait_while(self.latest.lock().unwrap(), |v| {
                        v.as_ref().is_some_and(|f| {
                            f.version == seen
                                || selection.as_ref().is_some_and(|q| !f.pages.contains_key(q))
                        })
                    })
                    .unwrap();
                let Some(f) = latest.as_ref() else {
                    return Ok(());
                };
                f.clone()
            };
            if selection.is_some() {
                self.requested.lock().unwrap().remove(&id);
            }
            seen = frame.version;
            let bytes = frame.render(selection.as_ref())?;
            // A stalled kernel write can retain one wire frame, never a WAL read transaction.
            drop(frame);
            stream.get_mut().write_all(&bytes)?;
            drop(bytes);
            match stream.fill_buf()?.first().copied() {
                Some(1) => {
                    stream.consume(1);
                    poll = true;
                }
                Some(3) => {
                    stream.consume(1);
                    selection = None;
                    poll = false;
                }
                Some(2) => {
                    poll = true;
                    stream.consume(1);
                    let mut line = Vec::new();
                    (&mut stream).take(4097).read_until(b'\n', &mut line)?;
                    if line.len() > 4096 || line.last() != Some(&b'\n') {
                        return Ok(());
                    }
                    selection = serde_json::from_slice::<Option<PageRequest>>(&line)?;
                    seen = 0;
                }
                // A one-shot status reader consumed its frame and closed
                // cleanly. Refresh the cached telemetry once for the next
                // status command. A blocked reader cannot reach this path.
                None if first => {
                    self.request_poll();
                    return Ok(());
                }
                _ => return Ok(()),
            }
            first = false;
        }
    }
    fn listen(&self, listener: UnixListener) {
        thread::scope(|scope| {
            for (id, stream) in listener.incoming().enumerate() {
                let mut clients = self.clients.lock().unwrap();
                if self.latest.lock().unwrap().is_none() {
                    break;
                }
                let Ok(stream) = stream else {
                    break;
                };
                let Ok(close) = stream.try_clone() else {
                    continue;
                };
                clients.insert(id as u64, close);
                scope.spawn(move || {
                    let _ = self.send(id as u64, stream);
                    self.clients.lock().unwrap().remove(&(id as u64));
                });
            }
        });
    }
    // A socket alone is not a request for more data. Collapse all
    // consumption signals for the next frame into one round of probes.
    fn request_poll(&self) {
        if !self.poll_requested.swap(true, Ordering::Release) {
            let _ = self.dirty.try_send(());
        }
    }
    fn pending_pages(&self) -> BTreeSet<PageRequest> {
        self.requested.lock().unwrap().values().cloned().collect()
    }
    fn publish(&self, store: Store, engine: Arc<Engine>, dirty: mpsc::Receiver<()>) {
        let mut last = Instant::now();
        let mut version = 1;
        loop {
            let ticking = self
                .latest
                .lock()
                .unwrap()
                .as_ref()
                .is_some_and(|f| f.ticking);
            let next = last + INTERVAL;
            if ticking {
                if dirty.recv_timeout(next.saturating_duration_since(Instant::now()))
                    == Err(mpsc::RecvTimeoutError::Disconnected)
                {
                    return;
                }
            } else if dirty.recv().is_err() {
                return;
            }
            if self.latest.lock().unwrap().is_none() {
                return;
            }
            while let Some(left) = next.checked_duration_since(Instant::now()) {
                if dirty.recv_timeout(left).is_err() {
                    break;
                }
                if self.latest.lock().unwrap().is_none() {
                    return;
                }
            }
            if self.latest.lock().unwrap().is_none() {
                return;
            }
            last = Instant::now();
            match Frame::build(
                &store,
                &engine,
                version + 1,
                self.poll_requested.swap(false, Ordering::Acquire),
                &self.instance,
                self.pending_pages(),
            ) {
                Ok(frame) => {
                    let mut current = self.latest.lock().unwrap();
                    if current.is_none() {
                        return;
                    }
                    version = frame.version;
                    *current = Some(Arc::new(frame));
                    self.changed.notify_all();
                }
                Err(e) => eprintln!("status projection: {e}"),
            }
        }
    }
}
pub(crate) struct Server {
    shared: Arc<Shared>,
    dirty: mpsc::SyncSender<()>,
    path: PathBuf,
    jobs: Vec<JoinHandle<()>>,
}
impl Server {
    pub fn start(control: &Path, store: Store, engine: Arc<Engine>) -> Result<Self> {
        let (dirty, rx) = mpsc::sync_channel(1);
        store
            .status_changed
            .set(dirty.clone())
            .map_err(|_| Error::Conflict("status publisher already running".into()))?;
        let started = store.clock.now();
        let instance = format!(
            "{}-{}-{}",
            started.domain,
            std::process::id(),
            started.nanos
        );
        let initial = Frame::build(&store, &engine, 1, false, &instance, BTreeSet::new())?;
        let path = socket_path(control);
        let listener = socket_call(&path, crate::service::bind)?;
        let shared = Arc::new(Shared {
            instance,
            latest: Mutex::new(Some(Arc::new(initial))),
            changed: Condvar::new(),
            clients: Mutex::new(BTreeMap::new()),
            poll_requested: AtomicBool::new(false),
            requested: Mutex::new(BTreeMap::new()),
            dirty: dirty.clone(),
        });
        let mut server = Self {
            shared: shared.clone(),
            dirty,
            path,
            jobs: Vec::new(),
        };
        fs::set_permissions(&server.path, fs::Permissions::from_mode(0o600))?;
        let publisher = shared.clone();
        server.jobs.push(
            thread::Builder::new()
                .name("status-publisher".into())
                .spawn(move || publisher.publish(store, engine, rx))?,
        );
        server.jobs.push(
            thread::Builder::new()
                .name("status-listener".into())
                .spawn(move || shared.listen(listener))?,
        );
        Ok(server)
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        *self.shared.latest.lock().unwrap() = None;
        self.shared.changed.notify_all();
        let _ = self.dirty.try_send(());
        for stream in self.shared.clients.lock().unwrap().values() {
            let _ = stream.shutdown(Shutdown::Both);
        }
        let _ = socket_call(&self.path, |p| Ok(UnixStream::connect(p)?));
        for job in self.jobs.drain(..) {
            let _ = job.join();
        }
        let _ = fs::remove_file(&self.path);
    }
}
pub struct Reader {
    stream: BufReader<UnixStream>,
    first: bool,
}
impl Reader {
    pub fn connect(control: &Path) -> Result<Self> {
        Ok(Self {
            stream: BufReader::new(socket_call(&socket_path(control), |p| {
                Ok(UnixStream::connect(p)?)
            })?),
            first: true,
        })
    }
    pub fn set_read_timeout(&self, timeout: Option<Duration>) -> std::io::Result<()> {
        self.stream.get_ref().set_read_timeout(timeout)
    }
    pub fn receive(&mut self) -> Result<Status> {
        if !self.first {
            self.stream.get_mut().write_all(&[1])?;
        }
        self.read_frame()
    }
    /// Advance the controller view without scheduling remote resource probes.
    pub fn overview(&mut self) -> Result<Status> {
        if !self.first {
            self.stream.get_mut().write_all(&[3])?;
        }
        self.read_frame()
    }
    pub fn page(&mut self, query: Option<&PageRequest>) -> Result<Status> {
        if self.first {
            self.receive()?;
        }
        self.stream.get_mut().write_all(&[2])?;
        serde_json::to_writer(self.stream.get_mut(), &query)?;
        self.stream.get_mut().write_all(b"\n")?;
        self.read_frame()
    }
    fn read_frame(&mut self) -> Result<Status> {
        self.first = false;
        let mut raw = Vec::new();
        if self.stream.read_until(b'\n', &mut raw)? == 0 {
            return Err(Error::Closed);
        }
        Ok(serde_json::from_slice(&raw)?)
    }
}

pub(crate) mod profile;
pub mod progress;
