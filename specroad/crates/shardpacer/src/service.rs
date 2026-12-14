use crate::clock::Clock;
use crate::domain::Artifact;
use crate::protocol::{self, Reply, Request};
use crate::store::Store;
use crate::{Error, Result};
use std::collections::BTreeMap;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{BufReader, ErrorKind, Read, Write};
use std::net::Shutdown;
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

pub fn create_state(path: &Path) -> Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(path)?;
    Ok(())
}
pub struct Service {
    store: Store,
    runners: std::sync::Arc<crate::runner::transport::Runners>,
    engine: std::sync::Arc<crate::flow::Engine>,
    clock: Clock,
    socket: PathBuf,
    closing: AtomicBool,
    stops: Mutex<Vec<UnixStream>>,
    policy_changes: Mutex<()>,
}
impl Service {
    fn connection(&self, mut output: UnixStream) -> Result<()> {
        let mut reader = BufReader::new(output.try_clone()?);
        let mut upload = None;
        while !self.closing.load(Ordering::Acquire) {
            let req = match protocol::read::<Request>(&mut reader) {
                Ok(Some(req)) => req,
                Ok(None) => break,
                Err(e @ Error::Io(_)) => return Err(e),
                Err(e) => {
                    if upload.is_some() {
                        protocol::write(&mut output, &Reply::from(e))?;
                        return Ok(());
                    }
                    protocol::write(&mut output, &Reply::from(e))?;
                    continue;
                }
            };
            let received = self.clock.now();
            match req {
                Request::BatchBegin(header) if upload.is_none() => {
                    upload = Some(crate::batch::Upload {
                        sequence: self.store.next_sequence(),
                        header,
                        received,
                        requested: vec![],
                        resolved: vec![],
                    });
                }
                Request::BatchChunk {
                    requested,
                    resolved,
                } if upload.is_some() => {
                    let current = upload.as_mut().unwrap();
                    current.requested.extend(requested);
                    current.resolved.extend(resolved);
                }
                Request::BatchEnd { resolved_snapshot } if upload.is_some() => {
                    let result = self
                        .store
                        .accept(upload.take().unwrap(), resolved_snapshot)
                        .map(|batch_id| Reply::Accepted { batch_id });
                    protocol::write(&mut output, &result.unwrap_or_else(Reply::from))?;
                }
                Request::CollectionError {
                    collection_id,
                    snapshot,
                    origin,
                    diagnosis,
                } if upload.is_some() => {
                    protocol::write(
                        &mut output,
                        &Reply::CollectionFailed {
                            code: 2,
                            collection_id,
                            snapshot,
                            origin,
                            diagnosis,
                        },
                    )?;
                    return Ok(());
                }
                _ if upload.is_some() => {
                    protocol::write(
                        &mut output,
                        &Reply::from(Error::Invalid("unexpected frame during submission".into())),
                    )?;
                    return Ok(());
                }
                Request::Stop => {
                    self.engine.stop();
                    self.stops.lock().unwrap().push(output.try_clone()?);
                    self.closing.store(true, Ordering::Release);
                    let _wake = UnixStream::connect(&self.socket)?;
                    return Ok(());
                }
                Request::ArtifactUpload(obj) => {
                    let r = {
                        let _transfer = self.store.transfers.acquire();
                        self.store
                            .objects()
                            .receive(&obj, &mut reader)
                            .map(|()| Reply::ArtifactStored(obj))
                    };
                    protocol::write(&mut output, &r.unwrap_or_else(Reply::from))?;
                    return Ok(());
                }
                Request::ArtifactGet { sha256 } => {
                    match self.store.objects().file(&sha256) {
                        Ok(mut f) => {
                            let length = f.metadata()?.len();
                            protocol::write(
                                &mut output,
                                &Reply::ArtifactData(Artifact { sha256, length }),
                            )?;
                            std::io::copy(&mut f, &mut output)?;
                        }
                        Err(e) => protocol::write(&mut output, &Reply::from(e))?,
                    }
                    return Ok(());
                }
                request => {
                    let changes = matches!(
                        &request,
                        Request::CalibrationRun(_)
                            | Request::CalibrationCancel { .. }
                            | Request::RunnerAdd(_)
                            | Request::RunnerSlots { .. }
                            | Request::RunnerRemove { .. }
                            | Request::RunnerCheck { .. }
                            | Request::RunnerReconcile { .. }
                            | Request::BatchSetPriority { .. }
                            | Request::Result(_)
                    );
                    let response = self.handle(request, received).unwrap_or_else(Reply::from);
                    if changes {
                        self.engine.notify();
                    }
                    let sent = self.clock.now();
                    protocol::write(&mut output, &response)?;
                    if let Reply::Start(start) = response {
                        self.store.sent(start.key.attempt_id, sent)?;
                    }
                }
            }
        }
        Ok(())
    }
    fn handle(&self, request: Request, received: crate::clock::Stamp) -> Result<Reply> {
        match request {
            Request::Inquire(q) => self.engine.inquire(q, received),
            Request::Status => Ok(Reply::Status { running: true }),
            Request::Config { key, value } => {
                let updates_prefetch = value.is_some()
                    && matches!(
                        key.as_deref(),
                        Some("prefetch_enabled" | "prefetch_host_ram_budget")
                    );
                // A later enable must not overtake an unacknowledged disable.
                // Results, test boundaries and reads do not take this lock.
                let updates_profile =
                    value.is_some() && key.as_deref() == Some("profiling_enabled");
                let _ordered = (updates_prefetch || updates_profile)
                    .then(|| self.policy_changes.lock().unwrap());
                let values = self
                    .store
                    .transfer_settings(key.as_deref(), value.as_deref())?;
                if value.is_some() {
                    if updates_prefetch {
                        self.runners.refresh_prefetch_policy()?;
                    }
                    if updates_profile {
                        self.runners.refresh_profile_policy()?;
                    }
                    self.engine.notify();
                }
                Ok(Reply::Settings { values })
            }
            Request::BatchSetPriority { batch_id, priority } => {
                let focus = self.store.set_priority(batch_id.clone(), priority)?;
                self.engine.inventory_changed();
                Ok(Reply::PrioritySet {
                    focus,
                    batch_id,
                    batch_priority: priority,
                })
            }
            Request::Eligibility {
                batch_id,
                generation,
            } => Ok(Reply::Eligibility(
                self.store.eligibility(&batch_id, generation)?,
            )),
            Request::QueueFocus => Ok(Reply::Focus(self.store.focus()?)),
            Request::TimingList {
                source,
                test,
                runner,
            } => Ok(Reply::Timings {
                entries: self
                    .store
                    .timing_list(&source, test.as_deref(), runner.as_ref())?,
            }),
            Request::TimingRemeasure {
                source,
                test,
                runner,
                worker,
                environment,
            } => {
                let mark = self
                    .store
                    .remeasure(source, test, runner, worker, environment)?;
                self.engine.inventory_changed();
                Ok(Reply::Remeasurement(mark))
            }
            Request::RunnerPerformance {
                host,
                worker,
                class,
            } => {
                self.store
                    .set_performance(host.clone(), worker.clone(), class.clone())?;
                self.engine.inventory_changed();
                Ok(Reply::Performance {
                    host,
                    worker,
                    profile: class,
                })
            }
            Request::CalibrationRun(inputs) => Ok(Reply::CalibrationStarted {
                calibration_id: self.engine.start_calibration(inputs)?,
            }),
            Request::CalibrationShow { calibration_id } => Ok(Reply::Calibration {
                run: self.store.calibration(&calibration_id)?,
            }),
            Request::CalibrationList => Ok(Reply::Calibrations {
                runs: self.store.calibrations()?,
            }),
            Request::CalibrationCancel { calibration_id } => {
                self.store.cancel_calibration(calibration_id.clone())?;
                Ok(Reply::Calibration {
                    run: self.store.calibration(&calibration_id)?,
                })
            }
            Request::RunnerAdd(reg) => Ok(Reply::Runner(self.runners.add(reg)?)),
            Request::RunnerShow { host } => Ok(Reply::Runner(self.runners.show(&host)?)),
            Request::RunnerCheck { host } => Ok(Reply::Runner(self.runners.check(&host)?)),
            Request::RunnerList => Ok(Reply::Runners {
                hosts: self.runners.list()?,
            }),
            Request::RunnerSlots { host, slots } => {
                Ok(Reply::Runner(self.runners.slots(&host, slots)?))
            }
            Request::RunnerRemove { host } => Ok(Reply::Runner(self.runners.remove(&host)?)),
            Request::RunnerStart { grant, job } => Ok(Reply::RunnerAttempt {
                response: self.runners.start(*grant, job, received, &self.clock)?,
            }),
            Request::RunnerAbort { attempt_id, reason } => Ok(Reply::RunnerAttempt {
                response: self.runners.abort(&attempt_id, reason)?,
            }),
            Request::RunnerReconcile { attempt_id } => Ok(Reply::RunnerAttempt {
                response: self.runners.reconcile(&attempt_id)?,
            }),
            Request::BatchAttempts { batch_id, test } => Ok(Reply::Attempts {
                attempts: self.store.batch_attempts(&batch_id, test.as_deref())?,
                batch_id,
            }),
            Request::BatchTests { batch_id } => Ok(Reply::Tests {
                tests: self.store.batch_tests(&batch_id)?,
                batch_id,
            }),
            Request::BatchWait { batch_id } => Ok(Reply::BatchFinished {
                exit_code: self.store.wait_batch(&batch_id)?,
                batch_id,
            }),
            Request::BatchShow { batch_id } => Ok(Reply::Batch {
                batch: Box::new(self.store.batch_status(&batch_id, &self.engine)?),
            }),
            Request::RequestStart(start) => {
                self.store
                    .start(start.clone(), received, self.clock.now())?;
                Ok(Reply::Start(Box::new(start)))
            }
            Request::Result(finish) => {
                let ack = self.store.finish(finish)?;
                self.store.wake_waiters();
                Ok(Reply::Ack(ack))
            }
            Request::OptionalArtifact { key, name, object } => {
                self.store.bind_optional(&key, &name, &object)?;
                Ok(Reply::ArtifactStored(object))
            }
            Request::AttemptArtifacts { attempt_id } => self.store.attempt_artifacts(&attempt_id),
            Request::AttemptShow { attempt_id } => Ok(Reply::Attempt {
                record: Box::new(self.store.attempt(&attempt_id)?),
            }),
            _ => Err(Error::Invalid("invalid request on control channel".into())),
        }
    }
}

pub(crate) fn bind(path: &Path) -> Result<UnixListener> {
    match UnixListener::bind(path) {
        Ok(listener) => Ok(listener),
        Err(e)
            if e.kind() == ErrorKind::AddrInUse
                && fs::symlink_metadata(path)?.file_type().is_socket() =>
        {
            match UnixStream::connect(path) {
                Err(connect) if connect.kind() == ErrorKind::ConnectionRefused => {
                    fs::remove_file(path)?;
                    Ok(UnixListener::bind(path)?)
                }
                _ => Err(e.into()),
            }
        }
        Err(e) => Err(e.into()),
    }
}

pub fn serve(state: &Path, socket: &Path, ready: impl FnOnce() -> Result<()>) -> Result<()> {
    create_state(state)?;
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(state.join("service.lock"))?;
    lock.try_lock().map_err(|e| {
        Error::Conflict(format!(
            "service is already active or cannot lock state: {e}"
        ))
    })?;
    let store = Store::open(state)?;
    let runners = std::sync::Arc::new(crate::runner::transport::Runners::new(
        state,
        store.clone(),
    )?);
    let engine = crate::flow::Engine::new(state, store.clone(), runners.clone(), Clock::linux()?)?;
    let status = crate::monitor::Server::start(socket, store.clone(), engine.clone())?;
    let service = Service {
        engine: engine.clone(),
        runners,
        store,
        clock: Clock::linux()?,
        socket: socket.into(),
        closing: AtomicBool::new(false),
        stops: Mutex::new(Vec::new()),
        policy_changes: Mutex::new(()),
    };
    let listener = bind(socket)?;
    fs::set_permissions(socket, fs::Permissions::from_mode(0o600))?;
    let clients = Mutex::new(BTreeMap::<u64, UnixStream>::new());
    let run = std::thread::scope(|scope| -> Result<()> {
        ready()?;
        // Refresh persisted discoveries independently, including registrations from older controllers.
        for host in service
            .runners
            .list()?
            .into_iter()
            .filter(|h| matches!(h.status.as_str(), "ready" | "disk_reserve"))
        {
            let engine = engine.clone();
            scope.spawn(move || {
                if let Err(e) = engine.runners.observe_performance(&host.host) {
                    eprintln!("runner performance check: {e}");
                }
                engine.notify();
            });
        }
        scope.spawn(move || engine.run());
        let sidecars = service.runners.clone();
        scope.spawn(move || sidecars.deliver_optional());
        for (i, s) in listener.incoming().enumerate() {
            let stream = s?;
            if service.closing.load(Ordering::Acquire) {
                break;
            }
            clients
                .lock()
                .unwrap()
                .insert(i as u64, stream.try_clone()?);
            let svc = &service;
            let sessions = &clients;
            scope.spawn(move || {
                if let Err(error) = svc.connection(stream)
                    && !matches!(&error, Error::Io(io) if matches!(io.kind(), ErrorKind::BrokenPipe | ErrorKind::ConnectionReset | ErrorKind::UnexpectedEof))
                {
                    eprintln!("connection: {error}");
                }
                sessions.lock().unwrap().remove(&(i as u64));
            });
        }
        service.engine.stop();
        service.runners.stop_optional();
        for stream in clients.lock().unwrap().values() {
            let _ = stream.shutdown(Shutdown::Read);
        }
        Ok(())
    });
    drop(status);
    drop(listener);
    fs::remove_file(socket)?;
    let replies = service.stops.lock().unwrap().drain(..).collect::<Vec<_>>();
    drop(service);
    drop(lock);
    for mut stream in replies {
        let _ = protocol::write(&mut stream, &Reply::Stopped);
    }
    run
}

pub fn request(socket: &Path, req: &Request) -> Result<Reply> {
    let mut stream = UnixStream::connect(socket)?;
    protocol::write(&mut stream, req)?;
    protocol::read(&mut BufReader::new(stream))?
        .ok_or_else(|| Error::Io(ErrorKind::UnexpectedEof.into()))
}
pub fn download(socket: &Path, hash: String, path: &Path) -> Result<()> {
    let mut stream = UnixStream::connect(socket)?;
    protocol::write(
        &mut stream,
        &Request::ArtifactGet {
            sha256: hash.clone(),
        },
    )?;
    let mut reader = BufReader::new(stream);
    match protocol::read(&mut reader)? {
        Some(Reply::ArtifactData(meta)) if meta.sha256 == hash => {
            let mut temp = tempfile::NamedTempFile::new_in(
                path.parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .unwrap_or(Path::new(".")),
            )?;
            use sha2::{Digest, Sha256};
            let mut digest = Sha256::new();
            let mut source = reader.take(meta.length);
            let mut buf = [0; 65536];
            loop {
                let n = source.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                digest.update(&buf[..n]);
                temp.write_all(&buf[..n])?;
            }
            if source.limit() != 0 || format!("{:x}", digest.finalize()) != hash {
                return Err(Error::Conflict(
                    "artifact transfer incomplete or corrupt".into(),
                ));
            }
            temp.persist(path).map_err(|e| e.error)?;
            Ok(())
        }
        Some(Reply::Error { message, .. }) => Err(Error::Missing(message)),
        _ => Err(Error::Io(ErrorKind::InvalidData.into())),
    }
}
pub fn log(state: &Path) -> Result<File> {
    Ok(OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(state.join("service.log"))?)
}

/// Submit an adapter's successful collection. The final frame atomically accepts the batch.
pub fn submit_collected(
    socket: &Path,
    header: crate::batch::Submission,
    requested: &[String],
    resolved: &[String],
    snapshot: crate::domain::SnapshotId,
) -> Result<crate::domain::BatchId> {
    let mut stream = UnixStream::connect(socket)?;
    {
        let mut writer = std::io::BufWriter::new(&mut stream);
        protocol::write(&mut writer, &Request::BatchBegin(header))?;
        for chunk in requested.chunks(512) {
            protocol::write(
                &mut writer,
                &Request::BatchChunk {
                    requested: chunk.to_vec(),
                    resolved: vec![],
                },
            )?;
        }
        for chunk in resolved.chunks(512) {
            protocol::write(
                &mut writer,
                &Request::BatchChunk {
                    requested: vec![],
                    resolved: chunk.to_vec(),
                },
            )?;
        }
        protocol::write(
            &mut writer,
            &Request::BatchEnd {
                resolved_snapshot: snapshot,
            },
        )?;
    }
    match protocol::read(&mut BufReader::new(stream))? {
        Some(Reply::Accepted { batch_id }) => Ok(batch_id),
        Some(Reply::Error { message, .. }) => Err(Error::Invalid(message)),
        _ => Err(std::io::Error::from(ErrorKind::UnexpectedEof).into()),
    }
}
