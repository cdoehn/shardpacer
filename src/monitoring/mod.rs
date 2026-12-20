//! A read-only local status stream. The controller publishes one immutable frame
//! for all readers. A client requests the next version after consuming its frame.
mod details;
mod table;
pub use table::{Bundle, Column, Filters, TestInfo, TestQuery, TestRow, TestWindow};
pub(crate) mod invocations;
pub use invocations::PytestCounts;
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
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub(crate) const SCHEMA: &str = include_str!("schema.sql");
pub const INTERVAL: Duration = Duration::from_millis(500);
/// A permission survives until cleanup. The last Pytest boundary identifies
/// the member still executing while earlier results wait for a shared fixture.
pub(crate) fn current_member(
    db: &rusqlite::Connection,
    leader: &str,
) -> crate::Result<Option<String>> {
    use rusqlite::OptionalExtension;
    let member = db
        .prepare_cached(
            "SELECT CASE WHEN json_extract(request,'$.notice.type')='session_exit'
                OR (NOT allow AND json_extract(request,'$.notice.type')='start')
                THEN '' ELSE json_extract(request,'$.key.attempt_id') END
         FROM boundary_decisions WHERE leader=? ORDER BY number DESC LIMIT 1",
        )?
        .query_row([leader], |row| row.get::<_, String>(0))
        .optional()?;
    Ok(member)
}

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
#[derive(serde::Deserialize, Debug, Clone, PartialOrd, Ord, PartialEq, Eq)]
#[serde(untagged)]
enum Selection {
    Page(PageRequest),
    Tests(TestQuery),
}

#[derive(serde::Serialize)]
#[serde(rename_all = "snake_case")]
enum VisiblePage {
    Detail(DetailPage),
    Tests(Box<TestWindow>),
}

struct Frame {
    version: u64,
    bytes: Arc<[u8]>,
    pages: BTreeMap<Selection, Option<VisiblePage>>,
    status: Status,
    started: Instant,
}
impl Frame {
    fn build(
        store: &Store,
        engine: &Engine,
        version: u64,
        poll: bool,
        instance: &str,
        requests: BTreeSet<Selection>,
        cache: &mut table::Cache,
    ) -> Result<Self> {
        let started = Instant::now();
        let snapshot = store.read()?;
        snapshot.execute_batch("BEGIN DEFERRED")?;
        let status = Status::observe(&snapshot, store, engine, version, poll, instance)?;
        // A live read transaction in the last published frame would prevent
        // WAL reuse even with no subscribers. Materialize only pending pages,
        // once per distinct request and from the same snapshot as the overview.
        let mut pages = BTreeMap::new();
        cache.expire(version);
        for request in requests {
            let page = match &request {
                Selection::Page(q) => details::page(&snapshot, q).map(VisiblePage::Detail),
                Selection::Tests(q) => cache
                    .window(&snapshot, q, version)
                    .map(Box::new)
                    .map(VisiblePage::Tests),
            }
            .map_err(|e| {
                eprintln!("status detail: {e}");
            })
            .ok();
            pages.insert(request, page);
        }
        drop(snapshot);
        let mut bytes = serde_json::to_vec(&status)?;
        bytes.push(b'\n');
        Ok(Self {
            version,
            bytes: bytes.into(),
            pages,
            status,
            started,
        })
    }
    fn render(&self, selection: Option<&Selection>) -> Result<Arc<[u8]>> {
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
            #[serde(flatten)]
            detail: &'a VisiblePage,
        }
        let mut bytes = serde_json::to_vec(&Visible {
            status: &self.status,
            detail,
        })?;
        bytes.push(b'\n');
        Ok(bytes.into())
    }
}
// The stream is pull-driven. An open socket or a database commit alone
// never asks the controller to reconstruct the remaining schedule.
struct Publication {
    latest: Option<Arc<Frame>>,
    requests: BTreeMap<u64, Option<Selection>>,
    poll: bool,
}
struct Shared {
    instance: String,
    publication: Mutex<Publication>,
    demand: Condvar,
    changed: Condvar,
    clients: Mutex<BTreeMap<u64, UnixStream>>,
}
impl Shared {
    fn frame(
        &self,
        id: u64,
        mut seen: u64,
        selection: Option<&Selection>,
        poll: bool,
    ) -> Option<Arc<Frame>> {
        let mut state = self.publication.lock().unwrap();
        let latest = state.latest.as_ref()?;
        // Never replay an old idle frame to a new or returning reader. Its
        // interval has already elapsed, so a refresh needs no timer delay.
        if latest.started.elapsed() >= INTERVAL {
            seen = latest.version;
        }
        if poll {
            state.poll = true;
            self.demand.notify_one();
        }
        loop {
            let frame = state.latest.as_ref()?;
            if frame.version != seen && selection.is_none_or(|p| frame.pages.contains_key(p)) {
                return Some(frame.clone());
            }
            state.requests.insert(id, selection.cloned());
            self.demand.notify_one();
            state = self.changed.wait(state).unwrap();
        }
    }

    fn send(&self, id: u64, stream: UnixStream) -> Result<()> {
        let mut stream = BufReader::new(stream);
        let mut seen = 0;
        let mut first = true;
        let mut selection: Option<Selection> = None;
        let mut poll = false;
        loop {
            let Some(frame) = self.frame(id, seen, selection.as_ref(), poll) else {
                return Ok(());
            };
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
                    selection = serde_json::from_slice::<Option<Selection>>(&line)?;
                    if matches!(selection, Some(Selection::Tests(_))) {
                        poll = false;
                    }
                    seen = 0;
                }
                // A one-shot status reader consumed its frame and closed
                // cleanly. Refresh the cached telemetry once for the next
                // status command. A blocked reader cannot reach this path.
                None if first => {
                    self.publication.lock().unwrap().poll = true;
                    self.demand.notify_one();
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
                if self.publication.lock().unwrap().latest.is_none() {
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
    fn publish(&self, store: Store, engine: Arc<Engine>) {
        let mut state = self.publication.lock().unwrap();
        let mut due = Instant::now();
        let mut cache = table::Cache::default();
        while let Some(frame) = state.latest.as_ref() {
            if state.requests.is_empty() && !state.poll {
                state = self.demand.wait(state).unwrap();
                continue;
            }
            let next = due.max(frame.started + INTERVAL);
            if let Some(delay) = next.checked_duration_since(Instant::now()) {
                state = self.demand.wait_timeout(state, delay).unwrap().0;
                continue;
            }
            let version = frame.version + 1;
            let pages = state.requests.values().flatten().cloned().collect();
            let poll = std::mem::take(&mut state.poll);
            drop(state);
            // Keep the cadence on errors too. No shared lock spans the read
            // transaction, a telemetry request, serialization or a socket write.
            due = Instant::now() + INTERVAL;
            let result = Frame::build(
                &store,
                &engine,
                version,
                poll,
                &self.instance,
                pages,
                &mut cache,
            );
            state = self.publication.lock().unwrap();
            if state.latest.is_none() {
                break;
            }
            match result {
                Ok(frame) => {
                    // Requests arriving during the build can use this frame,
                    // unless they need a page we have not materialized.
                    state.requests.retain(|_, page| {
                        page.as_ref().is_some_and(|p| !frame.pages.contains_key(p))
                    });
                    state.latest = Some(Arc::new(frame));
                    self.changed.notify_all();
                }
                Err(e) => eprintln!("status projection: {e}"),
            }
        }
    }
}
pub(crate) struct Server {
    shared: Arc<Shared>,
    path: PathBuf,
    jobs: Vec<JoinHandle<()>>,
}
impl Server {
    pub fn start(control: &Path, store: Store, engine: Arc<Engine>) -> Result<Self> {
        store
            .status_publisher
            .set(())
            .map_err(|_| Error::Conflict("status publisher already running".into()))?;
        let started = store.clock.now();
        let instance = format!(
            "{}-{}-{}",
            started.domain,
            std::process::id(),
            started.nanos
        );
        let initial = Frame::build(
            &store,
            &engine,
            1,
            false,
            &instance,
            BTreeSet::new(),
            &mut table::Cache::default(),
        )?;
        let path = socket_path(control);
        let listener = socket_call(&path, crate::service::bind)?;
        let shared = Arc::new(Shared {
            instance,
            publication: Mutex::new(Publication {
                latest: Some(Arc::new(initial)),
                requests: BTreeMap::new(),
                poll: false,
            }),
            demand: Condvar::new(),
            changed: Condvar::new(),
            clients: Mutex::new(BTreeMap::new()),
        });
        let mut server = Self {
            shared: shared.clone(),
            path,
            jobs: Vec::new(),
        };
        fs::set_permissions(&server.path, fs::Permissions::from_mode(0o600))?;
        let publisher = shared.clone();
        server.jobs.push(
            thread::Builder::new()
                .name("status-publisher".into())
                .spawn(move || publisher.publish(store, engine))?,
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
        self.shared.publication.lock().unwrap().latest = None;
        self.shared.changed.notify_all();
        self.shared.demand.notify_one();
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
    /// Fetch only the requested window without scheduling SSH probes.
    pub fn tests(&mut self, query: &TestQuery) -> Result<Status> {
        if self.first {
            self.overview()?;
        }
        self.stream.get_mut().write_all(&[2])?;
        serde_json::to_writer(self.stream.get_mut(), query)?;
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
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{clock::Clock, runner::transport::Runners};
    use rusqlite::StatementStatus;

    #[test]
    fn inventory_skips_closed_bookings_after_upgrade() {
        let home = tempfile::tempdir().unwrap();
        let store = Store::open(home.path()).unwrap();
        store
            .write(|db| {
                db.execute_batch(
                    "DROP INDEX IF EXISTS runner_live;
                 DROP INDEX IF EXISTS resume_units;
                 INSERT INTO runner_hosts VALUES('host','{\"slots\":2}','{}','ready',NULL);
                 WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<4096)
                 INSERT INTO runner_bookings SELECT i,'host','worker-1',i,'{}',0 FROM n;
                 INSERT INTO runner_bookings VALUES('now','host','worker-1','live','{}',1);
                 INSERT INTO runner_waits VALUES('now','waiting'),('1','old');
                 INSERT INTO prepared_units(batch_id,unit_no,items,state)
                    SELECT 'past',rowid,'[]','done' FROM runner_bookings;
                 INSERT INTO prepared_units VALUES('current',1,'[]','resume',NULL);",
                )?;
                Ok(())
            })
            .unwrap();
        drop(store);
        let reopened = Store::open(home.path()).unwrap();
        let db = reopened.read().unwrap();
        let mut inventory = db
            .prepare("SELECT occupied,reason FROM runner_inventory WHERE host='host'")
            .unwrap();
        let status: (i64, String) = inventory
            .query_row([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap();
        assert_eq!(status, (1, "waiting".into()));
        let mut resume = db
            .prepare("SELECT batch_id FROM prepared_units WHERE state='resume'")
            .unwrap();
        assert_eq!(
            resume
                .query_map([], |row| row.get::<_, String>(0))
                .unwrap()
                .collect::<rusqlite::Result<Vec<_>>>()
                .unwrap(),
            ["current"]
        );
        let steps = [
            inventory.get_status(StatementStatus::FullscanStep),
            resume.get_status(StatementStatus::FullscanStep),
        ];
        assert!(
            steps.iter().all(|n| *n < 32),
            "scanned historical rows {steps:?}"
        );
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM runner_bookings WHERE active=0",
                [],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
            4096
        );
    }

    #[test]
    fn idle_publisher_skips_writes_and_refreshes_on_demand() {
        let home = tempfile::tempdir().unwrap();
        let store = Store::open(home.path()).unwrap();
        let runners = Arc::new(Runners::new(home.path(), store.clone()).unwrap());
        let engine =
            Engine::new(home.path(), store.clone(), runners, Clock::linux().unwrap()).unwrap();
        let path = home.path().join("control");
        let server = Server::start(&path, store.clone(), engine).unwrap();
        let version = || {
            server
                .shared
                .publication
                .lock()
                .unwrap()
                .latest
                .as_ref()
                .unwrap()
                .version
        };
        let stamp = serde_json::to_string(&store.clock.now()).unwrap();
        store.write(move |db| {
            db.execute("INSERT INTO batches(batch_id,source,requested,snapshot,selection,priority,received) VALUES('batch','src','[]','snap','[]',1,?)",[stamp])?;
            db.execute("INSERT INTO batch_work VALUES('batch',1)",[])?;
            Ok(())
        }).unwrap();
        thread::sleep(INTERVAL * 2);
        assert_eq!(version(), 1, "a write alone published a new status");
        let mut reader = Reader::connect(&path).unwrap();
        reader.set_read_timeout(Some(INTERVAL * 8)).unwrap();
        let first = reader.overview().unwrap();
        assert_eq!(first.version, 2);
        assert_eq!(first.batches[0].priority, 1);
        store
            .write(|db| Ok(db.execute_batch("UPDATE batches SET priority=5")?))
            .unwrap();
        thread::sleep(INTERVAL * 2);
        assert_eq!(version(), first.version, "a passive reader triggered work");
        let next = reader.overview().unwrap();
        assert_eq!(next.version, first.version + 1);
        assert_eq!(next.batches[0].priority, 5);
        let again = reader.overview().unwrap();
        assert!(again.version > next.version, "idle overview stalled");
    }
}
