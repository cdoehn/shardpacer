//! Per-runner SQLite owner. Only this process opens a writable handle.
//! SSH sessions, collectors and supervisors send typed mutations over a
//! private Unix socket. A lost reply never causes a speculative second start.
use super::{Operation, SourceBytes, SourceReservation, agent};
use crate::{
    Error, Result,
    domain::*,
    storage::health::{self, DatabaseStats, Metrics},
};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::{BufRead, BufReader, Read, Write},
    os::{
        fd::AsRawFd,
        unix::net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};
static CLIENT: AtomicBool = AtomicBool::new(false);
pub(super) fn client() {
    CLIENT.store(true, Ordering::Relaxed)
}
pub(super) fn is_client() -> bool {
    CLIENT.load(Ordering::Relaxed)
}
#[derive(Serialize, Deserialize)]
pub(crate) enum Change {
    Ready,
    Stats,
    Op(Box<Operation>),
    Admit(Box<agent::Admission>),
    Running(String, usize),
    Fence(Box<Start>, bool),
    Finish {
        attempt: String,
        raw: String,
        only_running: bool,
    },
    Omit(String, String),
    Ack(Ack, OccupancyId),
    Released(OccupancyId),
    CleanupFailed(String),
    Reap,
    BeginDiscovery(String, PathBuf, u32, u64),
    EndDiscovery(String),
    FenceDiscovery(String),
    Release(Vec<String>),
    Reserve(SnapshotId, SourceReservation),
    Source(SourceBytes),
    Evict,
    Bind(String, String),
    Claim(
        String,
        String,
        String,
        u64,
        #[serde(default, skip_serializing_if = "Option::is_none")] Option<(String, String)>,
    ),
    Bytecode(i64, i64, i64),
    Trace(String, String, String),
    Offer(String, String, Artifact),
}
type Response = std::result::Result<Value, String>;
pub(crate) fn remote(db: &Connection) -> bool {
    db.is_readonly(rusqlite::MAIN_DB).unwrap_or(true)
}
fn addr(dir: &File) -> PathBuf {
    PathBuf::from(format!("/proc/self/fd/{}/writer-v1.sock", dir.as_raw_fd()))
}
fn connect(root: &Path) -> Result<UnixStream> {
    let dir = File::open(root)?;
    let path = addr(&dir);
    if let Ok(stream) = UnixStream::connect(&path) {
        return Ok(stream);
    }
    let launch = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(root.join("writer.launch"))?;
    launch.lock()?;
    if let Ok(stream) = UnixStream::connect(&path) {
        return Ok(stream);
    }
    let mut proc = Command::new(std::env::current_exe()?)
        .arg("runner-writer")
        .arg(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut ready = String::new();
    BufReader::new(proc.stdout.take().unwrap()).read_line(&mut ready)?;
    std::thread::spawn(move || proc.wait());
    if ready.trim() != "READY" {
        return Err(Error::Conflict(
            "runner database writer failed to start".into(),
        ));
    }
    Ok(UnixStream::connect(path)?)
}
pub(super) fn stats(root: &Path) -> DatabaseStats {
    let report = (|| -> Result<_> {
        let dir = File::open(root)?;
        let stream = UnixStream::connect(addr(&dir))?;
        stream.set_read_timeout(Some(Duration::from_millis(150)))?;
        send(stream, Change::Stats)
    })();
    report.unwrap_or_else(|_| {
        let mut health = Metrics::default().snapshot(&root.join("runner.sqlite3"));
        health.connected = false;
        health
    })
}
fn send<T: serde::de::DeserializeOwned>(mut stream: UnixStream, change: Change) -> Result<T> {
    stream.write_all(&serde_json::to_vec(&change)?)?;
    stream.shutdown(std::net::Shutdown::Write)?;
    let response: Response = serde_json::from_reader(BufReader::new(stream))?;
    let result = response
        .map_err(|s| Error::Conflict(s.strip_prefix("conflict: ").unwrap_or(&s).to_string()))?;
    Ok(serde_json::from_value(result)?)
}
pub(super) fn ensure(root: &Path) -> Result<()> {
    send(connect(root)?, Change::Ready)
}
pub(crate) fn call<T: serde::de::DeserializeOwned>(db: &Connection, change: Change) -> Result<T> {
    let root = db
        .path()
        .and_then(|p| Path::new(p).parent())
        .ok_or_else(|| Error::Invalid("runner state path".into()))?;
    send(connect(root)?, change)
}
pub(crate) fn change(db: &Connection, change: Change) -> Result<usize> {
    if remote(db) {
        return call(db, change);
    }
    edit(db, change)
}
fn claim(
    db: &Connection,
    token: &str,
    binding: &str,
    names: &str,
    bytes: u64,
    receipt: Option<(String, String)>,
) -> Result<usize> {
    let insert = |db: &Connection| {
        db.execute(
            "INSERT INTO claimed_blocks(token,binding,selectors,bytes) VALUES(?,?,?,?)",
            params![token, binding, names, bytes],
        )
    };
    let Some((controller, data)) = receipt else {
        return Ok(insert(db)?);
    };
    let tx = db.unchecked_transaction()?;
    let n = insert(&tx)?;
    tx.execute(
        "INSERT INTO trace_buffer_receipts(controller,token,data) VALUES(?,?,?)",
        params![controller, token, data],
    )?;
    tx.commit()?;
    Ok(n)
}

fn edit(db: &Connection, c: Change) -> Result<usize> {
    Ok(match c{
 Change::Finish{attempt,raw,only_running}=>db.execute("UPDATE jobs SET phase='finished',result=?1 WHERE attempt=?2 AND result IS NULL AND (phase='running' OR (NOT ?3 AND phase='accepted'))",params![raw,attempt,only_running])?,
 Change::Omit(id,proof)=>{
   let tx=db.unchecked_transaction()?;
   tx.execute("INSERT OR IGNORE INTO session_omissions VALUES(?,?)",params![id,proof])?;
   tx.execute("UPDATE jobs SET phase='finished' WHERE attempt=? AND phase='running'",[id])?;
   tx.commit()?;1
 }
 Change::Running(id,count)=>{
  let tx=db.unchecked_transaction()?;
  let n=tx.execute("UPDATE jobs SET phase='running' WHERE (attempt=?1 OR leader=?1) AND phase='accepted'",[id])?;
  if n!=count{return Err(Error::Conflict("grant is no longer available".into()))}
  tx.commit()?;n
 }
 Change::Released(occupancy)=>super::recovery::retire(db,&occupancy)?,
 Change::CleanupFailed(id)=>db.execute("UPDATE jobs SET phase='cleanup_failed' WHERE attempt=? AND phase='cleanup'",[id])?,
 Change::EndDiscovery(id)=>db.execute("DELETE FROM discoveries WHERE id=?",[id])?,
 Change::Reap=>{super::discovery::reap(db)?;0}
 Change::Bind(occupancy,token)=>db.execute("UPDATE claimed_blocks SET occupancy=? WHERE token=? AND (occupancy IS NULL OR occupancy=?1)",params![occupancy,token])?,
 Change::Claim(token,binding,names,bytes,receipt)=>claim(db,&token,&binding,&names,bytes,receipt)?,
 Change::Offer(attempt,name,obj)=>db.execute("INSERT INTO optional_offers VALUES(?,?,?,?) ON CONFLICT DO NOTHING",params![attempt,name,obj.sha256,obj.length])?,
 Change::Evict=>db.execute("INSERT INTO source_cache_counts(id,evictions) VALUES(1,1) ON CONFLICT(id) DO UPDATE SET evictions=evictions+1",[])?,
 Change::Trace(controller,token,data)=>db.execute("INSERT INTO trace_buffer_receipts VALUES(?,?,?) ON CONFLICT(controller,token) DO NOTHING",params![controller,token,data])?,
 Change::Bytecode(h,m,c)=>{

 db.execute("INSERT INTO snapshot_bytecode_stats VALUES(1,?1,?2,?3)
 ON CONFLICT(id) DO UPDATE SET hits=hits+excluded.hits,misses=misses+excluded.misses,recompilations=recompilations+excluded.recompilations",params![h,m,c])?
 }
 Change::Source(b)=>{
 let tx=db.unchecked_transaction()?;
 tx.execute("INSERT INTO source_cache_bytes(id,transferred,reused) VALUES(1,?,?)
 ON CONFLICT(id) DO UPDATE SET transferred=transferred+excluded.transferred,reused=reused+excluded.reused",params![b.transferred,b.reused])?;
 tx.execute("INSERT INTO source_cache_counts(id,hits,misses) VALUES(1,?,?)
 ON CONFLICT(id) DO UPDATE SET hits=hits+excluded.hits,misses=misses+excluded.misses",params![b.hits,b.misses])?;
 tx.commit()?;1
 }
 _=>return Err(Error::Invalid("invalid runner mutation".into()))
 })
}
fn apply(root: &Path, db: &mut Connection, c: Change) -> Result<Value> {
    Ok(match c {
        Change::Ready => Value::Null,
        Change::Op(op) if routed(&op) => {
            let mut reply = Vec::new();
            agent::dispatch_db(root, db, *op, &mut reply)?;
            crate::protocol::read::<Value>(&mut reply.as_slice())?.ok_or(Error::Closed)?
        }
        Change::Admit(a) => serde_json::to_value(agent::admit(root, db, *a)?)?,
        Change::Fence(grant, cleaned) => {
            serde_json::to_value(super::recovery::fence_db(root, db, &grant, cleaned)?)?
        }
        Change::Ack(ack, occ) => json!(super::recovery::acknowledge(db, &ack, &occ)?),
        Change::BeginDiscovery(id, path, slots, reserve) => {
            super::discovery::register(root, db, &id, &path, slots, reserve)?;
            Value::Null
        }
        Change::FenceDiscovery(id) => json!(super::discovery::fence_db(db, &id)?),
        Change::Release(tokens) => {
            super::cache_space::release(db, &tokens)?;
            Value::Null
        }
        Change::Reserve(id, offer) => {
            super::cache_space::reserve(db, &id, &offer)?;
            Value::Null
        }
        other => json!(edit(db, other)?),
    })
}
pub(super) fn routed(op: &Operation) -> bool {
    matches!(
        op,
        Operation::CleanLocation { .. }
            | Operation::ProfilePolicy { .. }
            | Operation::Enable
            | Operation::Drain
            | Operation::Abort { .. }
            | Operation::ConfirmOptional { .. }
    )
}
struct Message {
    channel: UnixStream,
    request: Change,
}
fn reply(mut conn: UnixStream, result: Response) {
    let _ = conn.set_write_timeout(Some(Duration::from_secs(5)));
    if let Ok(data) = serde_json::to_vec(&result) {
        let _ = conn.write_all(&data);
    }
}
/// No waiting to form batches. Combining only adjacent independent finishes
/// preserves ordering with respect to fences, starts and acknowledgements.
fn process(root: &Path, mut db: Connection, rx: mpsc::Receiver<Message>, metrics: Arc<Metrics>) {
    health::activate(&metrics);
    let mut deferred = None;
    while let Some(Message { channel, request }) = deferred.take().or_else(|| rx.recv().ok()) {
        let start = metrics.start();
        if matches!(request, Change::Finish { .. }) {
            let mut group = vec![(channel, request)];
            while group.len() < 32 {
                match rx.try_recv() {
                    Ok(Message {
                        channel,
                        request: request @ Change::Finish { .. },
                    }) => {
                        metrics.start();
                        group.push((channel, request))
                    }
                    Ok(next) => {
                        deferred = Some(next);
                        break;
                    }
                    Err(_) => break,
                }
            }
            let mut responses = Vec::with_capacity(group.len());
            let result = (|| -> Result<()> {
                let mut tx = db.transaction()?;
                for (_, req) in &mut group {
                    // A rejected update must neither roll back an unrelated
                    // finish nor turn a failed COMMIT into a positive reply.
                    let sp = tx.savepoint()?;
                    match edit(&sp, std::mem::replace(req, Change::Ready)) {
                        Ok(n) => {
                            sp.commit()?;
                            responses.push(Ok(json!(n)));
                        }
                        Err(Error::Sql(e))
                            if e.sqlite_error_code()
                                == Some(rusqlite::ErrorCode::ConstraintViolation) =>
                        {
                            sp.finish()?;
                            responses.push(Err(format!("result rejected by constraint: {e}")));
                        }
                        Err(e) => return Err(e),
                    }
                }
                tx.commit()?;
                Ok(())
            })();
            metrics.completed(start);
            let mut replies = responses.into_iter();
            for (conn, _) in group {
                reply(
                    conn,
                    match &result {
                        Ok(()) => replies.next().expect("one outcome per committed update"),
                        Err(e) => Err(e.to_string()),
                    },
                );
            }
        } else {
            let result = apply(root, &mut db, request);
            metrics.completed(start);
            reply(channel, result.map_err(|e| e.to_string()));
        }
    }
    let _ = health::checkpoint(&db);
}
pub fn serve(root: &Path) -> Result<()> {
    rustix::process::setsid().map_err(std::io::Error::from)?;
    let lease = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(root.join("writer.owner"))?;
    lease.lock()?;
    let dir = File::open(root)?;
    let path = addr(&dir);
    if path.exists() {
        fs::remove_file(&path)?;
    }
    let listener = UnixListener::bind(&path)?;
    let metrics = Arc::new(Metrics::default());
    let (tx, rx) = mpsc::sync_channel::<Message>(128);
    let owned = root.to_owned();
    let state = metrics.clone();
    let worker = std::thread::spawn(move || -> Result<()> {
        health::activate(&state);
        let mut db = agent::open_writer(&owned)?;
        crate::storage::wal::observe_passive(&mut db, &state)?;
        state.clear();
        process(&owned, db, rx, state);
        Ok(())
    });
    println!("READY");
    std::io::stdout().flush()?;
    loop {
        use rustix::event::{PollFd, PollFlags, Timespec, poll};
        let mut list = [PollFd::new(&listener, PollFlags::IN)];
        match poll(
            &mut list,
            Some(&Timespec {
                tv_sec: 15,
                tv_nsec: 0,
            }),
        ) {
            Ok(0) => {
                if !root.join("writer.owner").exists() || metrics.waiting() == 0 {
                    break;
                } else {
                    continue;
                }
            }
            Ok(_) => {}
            Err(rustix::io::Errno::INTR) => continue,
            Err(e) => return Err(std::io::Error::from(e).into()),
        }
        let (channel, _) = listener.accept()?;
        channel.set_read_timeout(Some(Duration::from_secs(5)))?;
        let mut data = Vec::new();
        if (&channel)
            .take(512 * 1024 * 1024)
            .read_to_end(&mut data)
            .is_err()
        {
            continue;
        }
        let Ok(request) = serde_json::from_slice::<Change>(&data) else {
            continue;
        };
        if matches!(request, Change::Stats) {
            reply(
                channel,
                Ok(json!(metrics.snapshot(&root.join("runner.sqlite3")))),
            );
            continue;
        }
        if matches!(request, Change::Admit(_) | Change::BeginDiscovery(..))
            && metrics.waiting() >= 1000
        {
            reply(channel, Err("runner_capacity_or_draining".into()));
            continue;
        }
        metrics.enqueue();
        if tx.send(Message { channel, request }).is_err() {
            break;
        }
    }
    fs::remove_file(path).ok();
    drop(tx);
    drop(listener);
    worker.join().map_err(|_| Error::Closed)?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prefetch_claim_and_receipt_are_atomic_and_legacy_claims_still_work() -> Result<()> {
        let root = tempfile::tempdir()?;
        let db = agent::open_writer(root.path())?;
        let original = r#"{"Claim":["plain","{}","[]",2]}"#;
        let old: Change = serde_json::from_str(original)?;
        assert_eq!(serde_json::to_string(&old)?, original);
        assert_eq!(edit(&db, old)?, 1);
        db.execute_batch(
            "CREATE TEMP TRIGGER fail_receipt BEFORE INSERT ON trace_buffer_receipts
            BEGIN SELECT RAISE(ABORT,'receipt write interrupted'); END;",
        )?;
        let record = || {
            Change::Claim(
                "with-trace".into(),
                "{}".into(),
                "[]".into(),
                2,
                Some(("owner".into(), "[]".into())),
            )
        };
        assert!(edit(&db, record()).is_err());
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM claimed_blocks WHERE token='with-trace'",
                [],
                |r| r.get::<_, usize>(0)
            )?,
            0
        );
        db.execute_batch("DROP TRIGGER fail_receipt;")?;
        assert_eq!(edit(&db, record())?, 1);
        assert_eq!(db.query_row("SELECT count(*) FROM claimed_blocks JOIN trace_buffer_receipts USING(token) WHERE controller='owner'",[],|r|r.get::<_,usize>(0))?,1);
        Ok(())
    }
}
