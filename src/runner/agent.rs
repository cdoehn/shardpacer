use super::writer::{self, Change};
use super::{AgentReply, Job, Operation, sandbox};
use crate::adapter::MemberResult;
use crate::domain::*;
use crate::{Error, Result, protocol};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::fd::AsRawFd;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

pub(crate) fn database(root: &Path) -> Result<Connection> {
    if !writer::is_client() {
        return open_writer(root);
    }
    let path = root.join("runner.sqlite3");
    let read = || Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY);
    if let Ok(db) = read()
        && db.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))? == 102
    {
        return Ok(db);
    }
    crate::service::create_state(root)?;
    writer::ensure(root)?;
    Ok(read()?)
}
pub(super) fn open_writer(root: &Path) -> Result<Connection> {
    crate::service::create_state(root)?;
    let mut db = Connection::open(root.join("runner.sqlite3"))?;
    crate::storage::health::configure(&mut db)?;
    if db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? == 102 {
        return Ok(db);
    }
    db.execute_batch("
        CREATE TABLE IF NOT EXISTS settings(id INTEGER PRIMARY KEY CHECK(id=1), draining INTEGER NOT NULL);
        INSERT OR IGNORE INTO settings VALUES(1,0);")?;
    super::session::upgrade(&mut db)?;
    db.execute_batch(super::profiling::SCHEMA)?;
    db.execute_batch(super::recovery::SCHEMA)?;
    db.execute_batch(super::sidecar::SCHEMA)?;
    db.execute_batch(super::control::SCHEMA)?;
    db.execute_batch(super::discovery::SCHEMA)?;
    db.execute_batch(super::cache_space::SCHEMA)?;
    db.execute_batch(super::clean::SCHEMA)?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS snapshot_bytecode_stats (id INTEGER PRIMARY KEY CHECK(id=1), hits INTEGER NOT NULL, misses INTEGER NOT NULL,recompilations INTEGER NOT NULL);
    CREATE INDEX IF NOT EXISTS released_jobs ON jobs(phase);
    PRAGMA user_version=102;")?;
    Ok(db)
}

pub(super) fn area(root: &Path, key: &AttemptKey) -> PathBuf {
    root.join(format!(
        "attempt-{}",
        digest(key.attempt_id.as_str().as_bytes())
    ))
}

pub(crate) fn file_artifact(path: &Path) -> Result<Artifact> {
    let mut file = File::open(path)?;
    let (length, sha256) = crate::payload::copy_hashed(&mut file, &mut std::io::sink(), |_| {})?;
    Ok(Artifact { sha256, length })
}

fn prepare_source(checkout: &Path, destination: &Path, identity: &TestIdentity) -> Result<()> {
    let source = fs::canonicalize(checkout)?;
    fs::create_dir(destination)?;
    for (name, expected) in identity.manifest.iter() {
        let rel = Path::new(name);
        if !rel.components().all(|c| matches!(c, Component::Normal(_))) {
            return Err(Error::Invalid("invalid path in snapshot".into()));
        }
        let path = source.join(rel);
        if !fs::canonicalize(path.parent().unwrap())?.starts_with(&source) {
            return Err(Error::Invalid("source parent outside snapshot".into()));
        }
        let target = destination.join(rel);
        fs::create_dir_all(target.parent().unwrap())?;
        let meta = fs::symlink_metadata(&path)?;
        let sha = if meta.is_symlink() {
            let link = fs::read_link(path)?;
            let text = link
                .to_str()
                .ok_or_else(|| Error::Invalid("non-UTF8 symlink".into()))?;
            crate::snapshot::safe_link(rel, text)?;
            std::os::unix::fs::symlink(&link, &target)?;
            crate::snapshot::identity_digest(0o120000, &digest(text.as_bytes()))
        } else if meta.is_file() {
            use std::os::unix::fs::PermissionsExt;
            fs::copy(&path, &target)?;
            let hash = file_artifact(&target)?.sha256;
            crate::snapshot::identity_digest(
                if meta.permissions().mode() & 0o111 != 0 {
                    0o100755
                } else {
                    0o100644
                },
                &hash,
            )
        } else {
            return Err(Error::Invalid(format!(
                "unsupported snapshot member: {name}"
            )));
        };
        if sha != *expected {
            return Err(Error::Conflict(format!("snapshot content changed: {name}")));
        }
    }
    Ok(())
}

pub fn dispatch(root: &Path, operation: Operation, out: &mut impl Write) -> Result<()> {
    let mut db = database(root)?;
    if writer::remote(&db) && writer::routed(&operation) {
        let response: AgentReply = writer::call(&db, Change::Op(Box::new(operation)))?;
        return protocol::write(out, &response);
    }
    dispatch_db(root, &mut db, operation, out)
}
pub(super) fn dispatch_db(
    root: &Path,
    db: &mut Connection,
    operation: Operation,
    out: &mut impl Write,
) -> Result<()> {
    let response = match operation {
        Operation::Preflight { query } => AgentReply::Preflight {
            report: super::preflight::run(root, &query)?,
        },
        Operation::ToolProfile {
            adapter,
            environment,
            expected,
        } => AgentReply::ToolProfile {
            reason: super::tools::check(root, adapter, environment, expected.as_deref())
                .err()
                .map(|e| e.to_string()),
        },
        Operation::ScriptProfile { environment } => AgentReply::ScriptProfile {
            profile: crate::adapter::script::fingerprint(root, &environment).ok(),
        },
        Operation::CleanInventory { scope, candidates } => {
            super::clean::inspect(root, db, &scope, candidates)?
        }
        Operation::CleanLocation {
            order,
            kind,
            items,
            blocked,
        } => super::clean::apply(root, db, order, kind, items, blocked)?,
        Operation::ProfilePolicy { policy } => {
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            super::profiling::apply(&tx, &policy)?;
            tx.commit()?;
            AgentReply::ProfilePolicySet
        }
        Operation::PrefetchReceipt { controller, token } => AgentReply::PrefetchReceipt {
            samples: super::profiling::receipt(root, db, &controller, &token)?,
        },
        Operation::PrefetchState => AgentReply::PrefetchStatus {
            reservation: super::prefetch::status(root)?,
        },
        Operation::PrefetchPolicy { policy } => {
            super::prefetch::apply_policy(root, policy)?;
            AgentReply::PrefetchPolicySet
        }
        Operation::Prefetch { .. }
        | Operation::ClaimPrefetch { .. }
        | Operation::PrefetchInventory { .. }
        | Operation::Boundaries { .. }
        | Operation::Source { .. }
        | Operation::BlockSession { .. } => {
            return Err(Error::Invalid("binary snapshot requires a stream".into()));
        }
        Operation::FenceCollection { collection_id } => {
            super::discovery::fence(db, &collection_id)?;
            AgentReply::CollectionDrained { collection_id }
        }
        Operation::Collect {
            calibration,
            hash_seed,
            configuration,
            mut job,
            collection_id,
            snapshot,
            selectors,
            reserve,
            slots,
        } => {
            let pin = super::source_cache::pin_checkout(root, &job.checkout, &snapshot)?;
            if pin.is_none() && job.checkout != crate::snapshot::source_dir(root, &snapshot)? {
                return Err(Error::Conflict(
                    "collection source differs from bound snapshot".into(),
                ));
            }
            let _slot = super::discovery::acquire(root, db, &collection_id, slots, reserve)?;
            if job.adapter == crate::adapter::Kind::Script {
                return Err(Error::Invalid("script jobs do not collect tests".into()));
            }
            if job.adapter.is_gradle() {
                return protocol::write(
                    out,
                    &AgentReply::Collected(Box::new(crate::adapter::android::collect(
                        root,
                        &job,
                        &collection_id,
                        &snapshot,
                    ))),
                );
            }
            if job.adapter.is_node() {
                return protocol::write(
                    out,
                    &AgentReply::Collected(Box::new(crate::adapter::node::collect(
                        root,
                        &job,
                        &collection_id,
                        &snapshot,
                    ))),
                );
            }
            if job.adapter == crate::adapter::Kind::Go {
                return protocol::write(
                    out,
                    &AgentReply::Collected(Box::new(crate::adapter::go::collect(
                        root,
                        &job,
                        &collection_id,
                        &snapshot,
                    ))),
                );
            }
            if job.adapter == crate::adapter::Kind::Flutter {
                return protocol::write(
                    out,
                    &AgentReply::Collected(Box::new(crate::adapter::flutter::collect(
                        root,
                        &job,
                        &collection_id,
                        &snapshot,
                    ))),
                );
            }
            if job.adapter == crate::adapter::Kind::Ctest {
                return protocol::write(
                    out,
                    &AgentReply::Collected(Box::new(crate::adapter::ctest::collect(
                        root,
                        &job,
                        &collection_id,
                        &snapshot,
                        selectors,
                    ))),
                );
            }
            if job.adapter == crate::adapter::Kind::Cargo {
                return protocol::write(
                    out,
                    &AgentReply::Collected(Box::new(crate::cargo::collect(
                        root,
                        &job,
                        &collection_id,
                        &snapshot,
                    ))),
                );
            }
            match super::session::resolve_python(root, &job.python) {
                Ok(python) => job.python = python,
                Err(e) => {
                    return protocol::write(
                        out,
                        &AgentReply::Collected(Box::new(crate::pytest::Collected::Failed(
                            crate::pytest::CollectionError {
                                timing: Default::default(),
                                collection_id,
                                snapshot_id: snapshot,
                                origin: "interpreter".into(),
                                diagnostic: e.to_string(),
                            },
                        ))),
                    );
                }
            }
            AgentReply::Collected(Box::new(crate::pytest::collect_with_cache(
                root,
                &job,
                &collection_id,
                &snapshot,
                &selectors,
                crate::pytest::CollectionSettings {
                    shared_bytecode: !calibration,
                    hash_seed,
                    configuration: configuration.as_deref(),
                },
            )?))
        }
        Operation::Resources => {
            return Err(Error::Invalid(
                "resource observation expects a dedicated channel".into(),
            ));
        }
        Operation::Check => {
            super::discovery::reap(db)?;
            let occupied = db.query_row(super::discovery::OCCUPIED, [], |r| r.get(0))?;
            let isolation = sandbox::probe(root);
            AgentReply::Capacity {
                resource_observation: true,
                calibration: true,
                calibration_recovery: true,
                hardware: crate::learning::hardware::fingerprint(),
                live_profile: true,
                start_observation: true,
                member_observation: true,
                copy_boundary: true,
                block_delivery: true,
                reusable_block_sessions: true,
                tool_profiles: true,
                preflight: true,
                occupied,
                free_bytes: sandbox::free_bytes(root).unwrap_or(0),
                isolation: isolation.is_ok(),
                reason: isolation.err().map(|e| e.to_string()),
            }
        }
        Operation::Enable | Operation::Drain => {
            let draining = matches!(operation, Operation::Drain);
            db.execute("UPDATE settings SET draining=? WHERE id=1", [draining])?;
            let occupied = db.query_row(super::discovery::OCCUPIED, [], |r| r.get(0))?;
            AgentReply::Capacity {
                resource_observation: true,
                calibration: true,
                calibration_recovery: true,
                hardware: crate::learning::hardware::fingerprint(),
                live_profile: true,
                start_observation: true,
                member_observation: true,
                copy_boundary: true,
                block_delivery: true,
                reusable_block_sessions: true,
                tool_profiles: true,
                preflight: true,
                occupied,
                free_bytes: sandbox::free_bytes(root)?,
                isolation: true,
                reason: None,
            }
        }
        Operation::Start {
            grant,
            job,
            slots,
            reserve,
        } => accept(
            root,
            db,
            std::slice::from_ref(&grant),
            &job,
            slots,
            reserve,
            (None, None),
        )?,
        Operation::Unit {
            grants,
            mut job,
            slots,
            reserve,
            expected,
        } => {
            if job.adapter.is_pytest() {
                job.python = super::session::resolve_python(root, &job.python)?;
            }
            accept(
                root,
                db,
                &grants,
                &job,
                slots,
                reserve,
                (Some(&expected), None),
            )?
        }
        Operation::UnitResults { leader } => {
            return super::session::write_results(root, db, &leader, out);
        }
        Operation::MemberExecuting { key } => AgentReply::MemberExecution {
            executing: super::session::executing(root, db, &key)?,
            key,
        },
        Operation::ObserveUnitStart {
            leader,
            indivisible,
        } => AgentReply::UnitStart {
            entered: super::session::observe_start(root, db, &leader, indivisible)?,
            leader,
        },
        Operation::Inspect { key, wait } => super::recovery::observe(root, db, &key, wait)?,
        Operation::Abort {
            key,
            occupancy,
            reason,
        } => super::control::request(root, db, &key, &occupancy, &reason)?,
        Operation::Fence { grant } => super::recovery::fence(db, &grant)?,
        Operation::ReleaseSource { token } => {
            super::cache_space::release(db, std::slice::from_ref(&token))?;
            AgentReply::SourceReleased { token }
        }
        Operation::Disk { reserve, release } => {
            super::cache_space::release(db, &release)?;
            AgentReply::Disk {
                free_bytes: super::recovery::clean_acknowledged(root, db, reserve)?,
            }
        }
        Operation::Fetch { key, name, .. } => {
            let (file, object) = match open_artifact(root, db, &key, &name) {
                Ok(pair) => pair,
                Err(e) => return failure(out, &e),
            };
            return stream_artifact(file, object, out);
        }
        Operation::ConfirmOptional { key, name, object } => {
            super::sidecar::confirm(root, db, &key, &name, &object)?;
            AgentReply::OptionalStored { key, name, object }
        }
        Operation::Confirm { ack, occupancy } => {
            super::recovery::release(root, db, &ack, &occupancy)?
        }
    };
    protocol::write(out, &response)
}

fn open_artifact(
    root: &Path,
    db: &Connection,
    key: &AttemptKey,
    name: &str,
) -> Result<(File, Artifact)> {
    let (_, result) = record(db, key)?;
    let mut finish = result.ok_or_else(|| Error::Conflict("result_pending".into()))?;
    if finish.optional_artifacts.contains(name) {
        return super::sidecar::open(root, db, key, name);
    }
    let object = finish
        .artifacts
        .remove(name)
        .ok_or_else(|| Error::Missing("artifact".into()))?;
    let file = File::open(artifact_path(&area(root, key), name)?)?;
    if file.metadata()?.len() != object.length {
        return Err(Error::Conflict("runner artifact length changed".into()));
    }
    Ok((file, object))
}

fn stream_artifact(file: impl Read, object: Artifact, out: &mut impl Write) -> Result<()> {
    let length = object.length;
    protocol::write(out, &AgentReply::Bytes(object.clone()))?;
    let (sent, hash) = crate::payload::copy_hashed(&mut file.take(length), out, |_| {})?;
    if sent != length {
        return Err(Error::Io(std::io::ErrorKind::UnexpectedEof.into()));
    }
    if hash != object.sha256 {
        return Err(Error::Conflict("runner artifact digest changed".into()));
    }
    Ok(out.flush()?)
}

fn failure(out: &mut impl Write, e: &Error) -> Result<()> {
    protocol::write(
        out,
        &AgentReply::Failure {
            message: e.to_string(),
        },
    )
}

fn artifact_path(area: &Path, name: &str) -> Result<PathBuf> {
    match name {
        "stdout" | "stderr" => Ok(area.join(name)),
        n if n.starts_with("results/") => {
            crate::adapter::script::artifact_path(area, &n["results/".len()..])
        }
        n if Path::new(n).components().count() == 1
            && matches!(Path::new(n).components().next(), Some(Component::Normal(_))) =>
        {
            let path = area.join("artifacts").join(n);
            if !fs::symlink_metadata(&path)?.is_file() {
                return Err(Error::Invalid("invalid artifact type".into()));
            }
            Ok(path)
        }
        _ => Err(Error::Invalid("invalid artifact name".into())),
    }
}

pub(super) fn record(db: &Connection, key: &AttemptKey) -> Result<(String, Option<Finish>)> {
    let row: Option<(String, String, Option<String>)> = db
        .query_row(
            "SELECT grant,phase,result FROM jobs WHERE attempt=?",
            [key.attempt_id.as_str()],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let (grant, phase, result) = row.ok_or_else(|| Error::Missing("runner attempt".into()))?;
    if serde_json::from_str::<Start>(&grant)?.key != *key {
        return Err(Error::Conflict("attempt identity".into()));
    }
    Ok((phase, result.map(|s| serde_json::from_str(&s)).transpose()?))
}
pub(super) fn inspect(db: &Connection, key: &AttemptKey) -> Result<AgentReply> {
    let (state, result) = record(db, key)?;
    if let Some(proof) = super::session::omission(db, key)? {
        return Ok(AgentReply::Omitted(proof));
    }
    Ok(AgentReply::Attempt {
        state,
        result: result.map(Box::new),
    })
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct Admission {
    grants: Vec<Start>,
    job: Job,
    slots: u32,
    reserve: u64,
    environment: Option<crate::adapter::Environment>,
    policy: Option<crate::profile::Policy>,
}
fn accept(
    root: &Path,
    db: &mut Connection,
    grants: &[Start],
    job: &Job,
    slots: u32,
    reserve: u64,
    options: (
        Option<&crate::adapter::Environment>,
        Option<&crate::profile::Policy>,
    ),
) -> Result<AgentReply> {
    let (environment, policy) = options;
    if environment.is_some_and(|env| {
        env.adapter() != job.adapter
            || grants
                .iter()
                .any(|g| g.identity.adapter != job.adapter.id())
    }) || (!job.adapter.is_pytest() && environment.is_none())
        || (matches!(
            job.adapter,
            crate::adapter::Kind::Cargo
                | crate::adapter::Kind::Flutter
                | crate::adapter::Kind::Go
                | crate::adapter::Kind::Vitest
                | crate::adapter::Kind::Jest
                | crate::adapter::Kind::Script
        ) && grants.len() != 1)
    {
        return Err(Error::Conflict(
            "adapter or unit differs from collection".into(),
        ));
    }
    let grant = grants
        .first()
        .ok_or_else(|| Error::Invalid("empty session".into()))?;
    if let Some(crate::adapter::Environment::Gradle(build)) = environment {
        crate::adapter::android::validate_grants(build, grants)?;
    }
    let _pin = super::source_cache::pin_checkout(root, &job.checkout, &grant.snapshot_id)?;
    let key = &grant.key;
    if grants
        .iter()
        .any(|g| g.identity.manifest != grant.identity.manifest)
    {
        return Err(Error::Conflict("mixed source manifests".into()));
    }
    // Send a single manifest even for a long shared session.
    let admission = Admission {
        grants: grants
            .iter()
            .enumerate()
            .map(|(index, g)| {
                if index == 0 {
                    g.clone()
                } else {
                    crate::storage::compact::projection(g)
                }
            })
            .collect(),
        job: job.clone(),
        slots,
        reserve,
        environment: environment.cloned(),
        policy: policy.cloned(),
    };
    // Hold the slot's shared handoff lease before the admission can be committed.
    // The supervisor takes its own lease before touching the attempt directories.
    let _handoff = super::recovery::handoff(root, grant)?;
    let previous = if writer::remote(db) {
        writer::call(db, Change::Admit(Box::new(admission)))?
    } else {
        admit(root, db, admission)?
    };
    if let Some(reply) = previous {
        return Ok(reply);
    }
    let child = Command::new(std::env::current_exe()?)
        .arg("runner-supervise")
        .arg(root)
        .arg("--")
        .arg(key.attempt_id.as_str())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(e) => {
            for item in grants {
                store_failure(db, item, "spawn", &e.to_string())?;
            }
            return inspect(db, key);
        }
    };
    let mut ready = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut ready)?;
    if ready.trim_end() != "READY" {
        let status = child.wait()?;
        if record(db, key)?.1.is_none() {
            for item in grants {
                store_failure(db, item, "runner_start", &format!("supervisor {status}"))?;
            }
        }
    } else {
        std::thread::spawn(move || child.wait());
    }
    inspect(db, key)
}

fn store_failure(db: &Connection, grant: &Start, phase: &str, reason: &str) -> Result<()> {
    let finish = Finish {
        key: grant.key.clone(),
        outcome: Outcome::InfrastructureError,
        optional_artifacts: Default::default(),
        artifacts: Default::default(),
        runtime: Runtime::Incomplete {
            lower_bound_nanos: 0,
        },
        adapter_report: None,
        phases: vec![],
        phase: Some(phase.into()),
        reason: Some(reason.into()),
    };
    writer::change(
        db,
        Change::Finish {
            attempt: grant.key.attempt_id.as_str().into(),
            raw: serde_json::to_string(&finish)?,
            only_running: false,
        },
    )?;
    Ok(())
}

fn record_error(db: &Connection, grant: &Start, phase: &str, error: &Error) -> Result<()> {
    if let Some(root) = db.path().and_then(|p| Path::new(p).parent())
        && area(root, &grant.key).join("sealed-result.json").exists()
    {
        return Ok(());
    }
    let reason = match error {
        Error::Io(io)
            if io.kind() == std::io::ErrorKind::StorageFull
                && matches!(phase, "prepare" | "prepare_snapshot") =>
        {
            crate::adapter::diagnostics::cause::WRITE_FULL.into()
        }
        Error::Io(io) if io.kind() == std::io::ErrorKind::StorageFull => format!("ENOSPC: {io}"),
        _ => error.to_string(),
    };
    // An invalid command or an unsafe result is a definitive rejection.
    // Replaying the same descriptor cannot resolve it.
    let phase = if grant.identity.adapter == crate::adapter::Kind::Script.id()
        && matches!(error, Error::Invalid(_))
    {
        crate::adapter::script::INVALID_PHASE
    } else {
        phase
    };
    store_failure(db, grant, phase, &reason)
}

/// Executed inside the proved namespace. Only this process can acknowledge successful entry.
pub fn exec_pytest(python: &Path, selectors: &[String]) -> Result<()> {
    use std::os::unix::process::CommandExt;
    fs::write("/run/shardpacer-entered", b"entered")?;
    crate::pytest::profile_marker(
        Path::new("/run/shardpacer/events"),
        "workspace_materialized",
        crate::clock::monotonic_nanos(),
    )?;
    Err(crate::pytest::execute(python, selectors)?.exec().into())
}

pub(super) enum MemberEnd<'a> {
    AtBoundary,
    Session(std::process::ExitStatus, u64),
    Aborted(&'a str, u64),
}

impl MemberEnd<'_> {
    fn has_reports(&self) -> bool {
        matches!(self, Self::AtBoundary)
            || matches!(self,Self::Session(s,_) if matches!(s.code(),Some(0|1)))
    }
    fn status(&self) -> Option<std::process::ExitStatus> {
        match self {
            Self::Session(s, _) => Some(*s),
            _ => None,
        }
    }
    fn elapsed(&self) -> u64 {
        match self {
            Self::Session(_, n) | Self::Aborted(_, n) => *n,
            Self::AtBoundary => 0,
        }
    }
}

/// Keep the immutable outcome and its artifact bytes identical for early and
/// end-of-process delivery. A replay must never recreate an acknowledged file.
pub(super) fn save_member(
    root: &Path,
    db: &Connection,
    grants: &[Start],
    member: &Start,
    session: &crate::pytest::Session,
    end: MemberEnd<'_>,
) -> Result<()> {
    let sealed: bool = db.query_row(
        "SELECT result IS NOT NULL FROM jobs WHERE attempt=?",
        [member.key.attempt_id.as_str()],
        |r| r.get(0),
    )?;
    if sealed {
        return Ok(());
    }
    let dir = area(root, &grants[0].key);
    let private = area(root, &member.key);
    let mut phases = Vec::new();
    let mut adapter_report = None;
    let (outcome, reason, runtime) = if let MemberEnd::Aborted(reason, nanos) = end {
        (
            Outcome::Aborted,
            Some(reason.to_owned()),
            Runtime::Incomplete {
                lower_bound_nanos: nanos,
            },
        )
    } else if session.explicit_exit.is_some() || end.has_reports() {
        let (mut report, outcome, intervals, runtime) = session.for_grant(member)?;
        let interrupted = report.session_exit.is_some();
        if grants.len() > 1 || interrupted {
            for name in ["stdout", "stderr"] {
                let mut file = OpenOptions::new()
                    .create(true)
                    .write(true)
                    .append(grants.len() == 1)
                    .truncate(grants.len() > 1)
                    .open(private.join(name))?;
                if interrupted
                    && let Some(sections) = session.interrupted_output.get(&report.nodeid)
                {
                    for (_, kind, data) in sections {
                        if kind == name {
                            file.write_all(data.as_bytes())?;
                        }
                    }
                } else if grants.len() > 1 {
                    let mut seen = std::collections::BTreeSet::new();
                    for (label, data) in report.reports.iter().flat_map(|r| &r.sections) {
                        if label.starts_with(&format!("Captured {name} ")) && seen.insert(label) {
                            file.write_all(data.as_bytes())?;
                        }
                    }
                }
            }
        }
        phases = intervals;
        let reason = report
            .session_exit
            .as_ref()
            .map(|exit| format!("pytest.exit: {}", exit.reason))
            .or_else(|| report.reason());
        // A repository hook may exit after reporting the last item in this unit.
        // Deliver that report first, so a fully completed batch keeps its regular code.
        if grants.last().is_some_and(|last| last.key == member.key) {
            report.session_exit = session.explicit_exit.clone();
        }
        let mut report = serde_json::to_value(report)?;
        // Project the runner's actual phase end onto its wall clock before
        // spooling. Delayed uploads and session exit order must not date a sample.
        if let Some(end) = phases.last().map(|p| p.end.nanos) {
            let since = crate::clock::monotonic_nanos().saturating_sub(end);
            if let Ok(now) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
                let stamp = now.as_nanos().saturating_sub(u128::from(since));
                if let Ok(stamp) = i64::try_from(stamp) {
                    report["measured_end_unix_ns"] = stamp.into();
                }
            }
        }
        adapter_report = Some(report);
        (outcome, reason, runtime)
    } else {
        (
            Outcome::InfrastructureError,
            Some(format!(
                "pytest execution {}",
                end.status().expect("failed child")
            )),
            Runtime::Incomplete {
                lower_bound_nanos: end.elapsed(),
            },
        )
    };
    if let Some(span) = member
        .selector
        .as_ref()
        .and_then(|id| session.raw_output.get(id))
    {
        super::session::copy_raw_output(&dir, &private, span)?;
    }
    if let Some(selector) = member.selector.as_deref() {
        let leader = &grants[0].key;
        if member.key == *leader
            && let Some(report) = adapter_report.as_mut()
        {
            report["invocation_timing"] = serde_json::to_value(session.invocation_timing(None))?;
        }
        let slices = (|| {
            let mut observed = session.profile_intervals(selector, member.key == *leader)?;
            observed.extend(session.execution_intervals(selector)?);
            super::profiling::slices(db, leader.attempt_id.as_str(), &observed)
        })();
        match slices {
            Ok(parts) if !parts.is_empty() => {
                let report = adapter_report.get_or_insert_with(|| serde_json::json!({}));
                report["profile_slices"] = serde_json::to_value(parts)?;
            }
            Err(error) => eprintln!("optional runner profiling: {error}"),
            _ => {}
        }
    }
    seal(
        db,
        member,
        &private,
        MemberResult {
            outcome,
            reason,
            runtime,
            phases,
            adapter_report,
        },
    )
}

fn seal(db: &Connection, member: &Start, private: &Path, result: MemberResult) -> Result<()> {
    seal_files(db, member, private, result, &[])
}
fn seal_files(
    db: &Connection,
    member: &Start,
    private: &Path,
    result: MemberResult,
    outputs: &[String],
) -> Result<()> {
    let MemberResult {
        outcome,
        reason,
        runtime,
        phases,
        adapter_report,
    } = result;
    let mut files = std::collections::BTreeMap::new();
    let cache = if outputs.is_empty() {
        None
    } else {
        let root = private
            .parent()
            .ok_or_else(|| Error::Invalid("missing runner state".into()))?;
        let pin = super::cache_space::transfer(root)?;
        Some((
            pin,
            crate::artifacts::Objects::open(&root.join("code-cache"))?,
        ))
    };
    for name in member
        .required
        .iter()
        .chain(outputs)
        .filter(|_| outcome.is_test_result())
        .map(String::as_str)
        .chain(["stdout", "stderr"])
    {
        let path = artifact_path(private, name)?;
        if !path.exists() && matches!(name, "stdout" | "stderr") {
            File::create(&path)?;
        }
        let object = match &cache {
            Some((_, objects)) if name.starts_with("results/") => objects.seal_output(&path)?,
            _ => file_artifact(&path)?,
        };
        files.insert(name.to_owned(), object);
    }
    let finish = Finish {
        key: member.key.clone(),
        outcome,
        optional_artifacts: super::sidecar::discover(private).unwrap_or_else(|error| {
            eprintln!("optional artifact discovery: {error}");
            Default::default()
        }),
        artifacts: files,
        runtime,
        phases,
        adapter_report,
        phase: reason.as_ref().map(|_| "execution".into()),
        reason,
    };
    let raw = serde_json::to_string(&finish)?;
    let durable = private.join("sealed-result.json");
    // A kill between seal and COMMIT must not turn a completed test into a retry.
    let mut pending = tempfile::NamedTempFile::new_in(private)?;
    pending.write_all(raw.as_bytes())?;
    pending.as_file().sync_data()?;
    pending.persist(&durable).map_err(|e| e.error)?;
    File::open(private)?.sync_all()?;
    let saved = writer::change(
        db,
        Change::Finish {
            attempt: member.key.attempt_id.as_str().into(),
            raw,
            only_running: true,
        },
    );
    if matches!(&saved,Err(Error::Conflict(message)) if message.starts_with("result rejected by constraint:"))
    {
        // An explicitly invalid row is different from a lost writer reply.
        // Leave the actual process outcome available for diagnosis.
        fs::rename(&durable, private.join("rejected-result.json"))?;
        File::open(private)?.sync_all()?;
    }
    saved.map(|_| ())
}

fn run_child(
    mut cmd: Command,
    namespace_lease: File,
    dir: &Path,
    db: &Connection,
    grant: &Start,
    shared: bool,
) -> Result<(std::process::ExitStatus, Option<String>, u64)> {
    let listener = super::control::AbortListener::bind(dir)?;
    let start = Instant::now();
    rustix::io::fcntl_setfd(&namespace_lease, rustix::io::FdFlags::empty())
        .map_err(std::io::Error::from)?;
    let output = |name: &str| {
        if shared {
            dir.join(format!("session-{name}"))
        } else {
            dir.join(name)
        }
    };
    let child = cmd
        .stdin(Stdio::null())
        .stdout(File::create(output("stdout"))?)
        .stderr(File::create(output("stderr"))?)
        .spawn()?;
    drop(namespace_lease);
    let status = listener.wait(child, super::control::reason(db, &grant.key)?.is_some())?;
    let aborted = super::control::reason(db, &grant.key)?;
    let nanos = u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX);
    Ok((status, aborted, nanos))
}

pub fn supervise(root: &Path, attempt: &str) -> Result<()> {
    writer::client();
    rustix::process::setsid().map_err(std::io::Error::from)?;
    let db = database(root)?;
    let (job,profile):(String,bool)=db.query_row("SELECT job,p.controller IS NOT NULL FROM jobs j LEFT JOIN trace_sessions p ON p.leader=j.attempt WHERE j.attempt=? AND phase='accepted'",
        [attempt], |r|Ok((r.get(0)?,r.get(1)?)))?;
    let job: Job = serde_json::from_str(&crate::storage::compact::text(&db, job)?)?;
    let grants = std::sync::Arc::new(super::session::grants(&db, attempt)?);
    let grant = grants
        .first()
        .filter(|g| g.key.attempt_id.as_str() == attempt)
        .cloned()
        .ok_or_else(|| Error::Conflict("missing session leader".into()))?;
    let handoff = super::recovery::handoff(root, &grant)?;
    // A delayed supervisor can have read its first snapshot before a revocation.
    if record(&db, &grant.key)?.0 != "accepted" {
        return Err(Error::Conflict("start grant no longer available".into()));
    }
    let expected = super::session::environment(&db, attempt)?;
    let dir = area(root, &grant.key);
    let materializing = profile.then(crate::clock::monotonic_nanos);
    let setup = (|| -> Result<File> {
        for item in grants.iter() {
            sandbox::create(&area(root, &item.key))?;
        }
        let lease = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(dir.join("execution.lock"))?;
        lease.lock()?;
        Ok(lease)
    })();
    let lease = match setup {
        Ok(file) => file,
        Err(e) => {
            for item in grants.iter() {
                record_error(&db, item, "prepare", &e)?;
            }
            return Ok(());
        }
    };
    let outcome = (|| -> Result<()> {
        writer::change(&db, Change::Running(attempt.to_owned(), grants.len()))?;
        drop(handoff);
        let gate = expected
            .as_ref()
            .filter(|env| crate::learning::needs_boundaries(&grants, env.maxfail()))
            .map(|_| super::boundary::Gate::open(root, &dir, grants.clone()))
            .transpose()?;
        println!("READY");
        std::io::stdout().flush()?;
        let source = if super::source_cache::bound(root, &job.checkout, &grant)? {
            job.checkout.clone()
        } else {
            let private = dir.join("source");
            prepare_source(&job.checkout, &private, &grant.identity)?;
            private
        };
        let mut cmd = if job.adapter == crate::adapter::Kind::Script {
            sandbox::script_command(&dir, &source)?
        } else if grants.len() > 1 {
            // Each member owns its SHARDPACER_ARTIFACTS. An absolute path in
            // the common namespace remains usable by the group until its end.
            let shared_artifacts = dir.join("session-artifacts");
            sandbox::create_private(&shared_artifacts)?;
            sandbox::command_with_artifacts(&dir, &source, &shared_artifacts)?
        } else {
            sandbox::command(&dir, &source)?
        };
        job.mount_revision(&mut cmd, root, &dir, &grant.snapshot_id)?;
        // Bubblewrap keeps this same open-file description in its namespace supervisor.
        // A reconnect can acquire the lock only after both supervisors have let it go.
        let namespace_lease = lease.try_clone()?;
        cmd.arg("--sync-fd")
            .arg(namespace_lease.as_raw_fd().to_string());
        if job.adapter == crate::adapter::Kind::Script {
            let Some(crate::adapter::Environment::Script(runtime)) = &expected else {
                return Err(Error::Conflict("missing script runtime binding".into()));
            };
            let task =
                crate::adapter::script::prepare(&mut cmd, root, &dir, &job, runtime, &grants)?;
            let child = run_child(cmd, namespace_lease, &dir, &db, &grant, false)?;
            let (result, files) = crate::adapter::script::finish(&dir, &task, child)?;
            return seal_files(&db, &grant, &dir, result, &files);
        }
        if let Some(crate::adapter::Environment::Node(build)) = &expected {
            use crate::adapter::node;
            node::prepare(&mut cmd, root, &dir, &job, build, &grant)?;
            let child = run_child(cmd, namespace_lease, &dir, &db, &grant, false)?;
            let result = node::result(&dir, &grant, build, job.git_revision.as_deref(), child)?;
            return seal(&db, &grant, &dir, result);
        }
        if let Some(crate::adapter::Environment::Go(build)) = &expected {
            use crate::adapter::go;
            go::prepare(&mut cmd, root, &dir, &job, build, &grant)?;
            let child = run_child(cmd, namespace_lease, &dir, &db, &grant, false)?;
            let result = go::result(&dir, &grant, build, job.git_revision.as_deref(), child)?;
            return seal(&db, &grant, &dir, result);
        }
        if let Some(crate::adapter::Environment::Flutter(build)) = &expected {
            use crate::adapter::flutter;
            let file = flutter::prepare(&mut cmd, root, &dir, &job, build, &grant)?;
            let child = run_child(cmd, namespace_lease, &dir, &db, &grant, false)?;
            let result = flutter::result(&dir, file, build, job.git_revision.as_deref(), child)?;
            return seal(&db, &grant, &dir, result);
        }
        let seal_native = |results: Vec<MemberResult>| -> Result<()> {
            if results.len() != grants.len() {
                return Err(Error::Conflict(
                    "native result count differs from grants".into(),
                ));
            }
            for (member, result) in grants.iter().zip(results) {
                let private = area(root, &member.key);
                if grants.len() > 1 {
                    for stream in ["stdout", "stderr"] {
                        fs::hard_link(dir.join(format!("session-{stream}")), private.join(stream))?;
                    }
                }
                seal(&db, member, &private, result)?;
            }
            Ok(())
        };
        match &expected {
            Some(crate::adapter::Environment::Gradle(build)) => {
                use crate::adapter::android;
                let invocation = android::prepare(&mut cmd, root, &dir, &job, build, &grants)?;
                let child = run_child(cmd, namespace_lease, &dir, &db, &grant, grants.len() > 1)?;
                return seal_native(android::results(&dir, &invocation, build, child)?);
            }
            Some(crate::adapter::Environment::Ctest(build)) => {
                use crate::adapter::ctest;
                ctest::prepare(&mut cmd, root, &dir, &job, build, &grants)?;
                let child = run_child(cmd, namespace_lease, &dir, &db, &grant, grants.len() > 1)?;
                return seal_native(ctest::results(
                    &dir,
                    &grants,
                    build,
                    job.git_revision.as_deref(),
                    child,
                )?);
            }
            _ => (),
        }
        if let Some(crate::adapter::Environment::Cargo(build)) = &expected {
            let selector = crate::cargo::prepare(&mut cmd, &dir, &job, build, &grants)?;
            let child = run_child(cmd, namespace_lease, &dir, &db, &grant, false)?;
            let result =
                crate::cargo::result(&dir, selector, build, job.git_revision.as_deref(), child)?;
            return seal(&db, &grant, &dir, result);
        }
        crate::pytest::mount_environment(&mut cmd, &dir, &job.python)?;
        if let Some(crate::adapter::Environment::Pytest(env)) = &expected {
            crate::pytest::set_hash_seed(&mut cmd, env.hash_seed);
        }
        if let Some(start) = materializing {
            crate::pytest::profile_marker(&dir.join("pytest-events.jsonl"), "materialize", start)?;
            cmd.args(["--setenv", "SHARDPACER_PROFILE", "1"]);
        }
        let cache = if grant.purpose == crate::domain::Purpose::Calibration {
            None
        } else {
            super::bytecode::Cache::mount(root, &source, &grant.snapshot_id, &mut cmd)?
        };
        if let Some(gate) = &gate {
            gate.mount(&mut cmd);
            if grants.len() > 1 {
                cmd.args(["--setenv", "SHARDPACER_CHECK_TEARDOWN", "1"]);
            }
        }
        let selectors: Vec<_> = grants.iter().filter_map(|g| g.selector.clone()).collect();
        if let Some(env) = expected.as_ref() {
            cmd.args(["--setenv", "SHARDPACER_EXPECT_ENV"])
                .arg(serde_json::to_string(env)?);
        }
        crate::pytest::bind_inputs(&mut cmd, &dir, &grants, expected.is_some())?;
        if grants.len() > 1 {
            for (index, g) in grants.iter().enumerate() {
                cmd.arg("--bind")
                    .arg(area(root, &g.key).join("artifacts"))
                    .arg(crate::pytest::artifact_path(grants.len(), index));
            }
        }
        let binding = match &expected {
            Some(crate::adapter::Environment::Pytest(env)) => env.configuration.as_deref(),
            _ => None,
        };
        let execution =
            crate::pytest::execution_selectors(&mut cmd, &dir, &selectors, expected.is_some())?;
        let selected = crate::pytest::arguments(&mut cmd, &execution, binding)?;
        let arguments = crate::pytest::selector_file(&mut cmd, &dir, &selected)?;
        let marker = dir.join("entered");
        File::create(&marker)?;
        cmd.arg("--bind")
            .arg(&marker)
            .arg("/run/shardpacer-entered")
            .arg("--ro-bind")
            .arg(std::env::current_exe()?)
            .arg("/shardpacer")
            .args([
                "--remount-ro",
                "/",
                "--",
                "/shardpacer",
                "runner-exec",
                "--",
            ])
            .arg(&job.python)
            .args(arguments.iter());
        let (status, aborted, nanos) =
            run_child(cmd, namespace_lease, &dir, &db, &grant, grants.len() > 1)?;
        if aborted.is_none() && fs::read(&marker)? != b"entered" {
            return Err(Error::Conflict(format!(
                "namespace or interpreter launch failed: {status}"
            )));
        }

        let session = crate::pytest::read_events(&dir.join("pytest-events.jsonl"))?;
        if let Some(cache) = cache
            && let Err(error) = cache.finish(&dir, &job.python, &session.imports)
        {
            eprintln!("optional snapshot bytecode: {error}");
        }
        for member in grants.iter() {
            if aborted.is_none()
                && (session.explicit_exit.is_some()
                    || session.deferred
                    || (session.stopped_at_limit && session.code == Some(1)))
                && member
                    .selector
                    .as_ref()
                    .is_some_and(|id| !session.started.contains(id))
            {
                let proof = crate::failfast::Omission {
                    key: member.key.clone(),
                    session_exit: session.explicit_exit.clone(),
                    reason: if session.explicit_exit.is_some() {
                        crate::failfast::SESSION_EXIT
                    } else if session.deferred {
                        crate::failfast::DEFERRED
                    } else {
                        crate::failfast::REASON
                    }
                    .into(),
                };
                writer::change(
                    &db,
                    Change::Omit(
                        member.key.attempt_id.as_str().into(),
                        serde_json::to_string(&proof)?,
                    ),
                )?;
                continue;
            }
            let end = match aborted.as_deref() {
                Some(reason) => MemberEnd::Aborted(reason, nanos),
                None => MemberEnd::Session(status, nanos),
            };
            let result = save_member(root, &db, &grants, member, &session, end);
            if let Err(e) = result {
                record_error(&db, member, "runner_execution", &e)?;
            }
        }
        Ok(())
    })();
    if let Err(e) = outcome {
        for member in grants.iter() {
            record_error(&db, member, "runner_execution", &e)?;
        }
    }
    Ok(())
}

fn receive_source(
    root: &Path,
    id: &SnapshotId,
    metadata_length: u64,
    length: u64,
    input: &mut impl BufRead,
    out: &mut impl Write,
) -> Result<()> {
    let _transfer = super::cache_space::transfer(root)?;
    let dst = crate::snapshot::source_dir(root, id)?;
    let target = dst.parent().unwrap();
    let cache = target.parent().unwrap();
    crate::service::create_state(cache)?;
    if dst.is_dir() {
        File::open(&dst)?.set_modified(std::time::SystemTime::now())?;
        return protocol::write(
            out,
            &AgentReply::Source {
                path: dst,
                reservation: None,
                bytes: None,
            },
        );
    }
    let tmp = tempfile::Builder::new()
        .prefix("receiving-")
        .tempdir_in(cache)?;
    protocol::write(out, &AgentReply::SendSource)?;
    let mut metadata = input.take(metadata_length);
    let snap: crate::snapshot::Snapshot = serde_json::from_reader(&mut metadata)?;
    if metadata.limit() != 0 || snap.id != *id {
        return Err(Error::Conflict("incorrect source envelope".into()));
    }
    let mut data = input.take(length);
    crate::snapshot::unpack(&snap, &mut data, &tmp.path().join("tree"))?;
    if data.limit() != 0 {
        return Err(Error::Invalid("source payload length mismatch".into()));
    }
    File::open(tmp.path())?.sync_all()?;
    match fs::rename(tmp.path(), target) {
        Ok(()) => File::open(cache)?.sync_all()?,
        Err(e) if e.kind() == std::io::ErrorKind::DirectoryNotEmpty && dst.is_dir() => (),
        Err(e) => return Err(e.into()),
    };
    protocol::write(
        out,
        &AgentReply::Source {
            path: dst,
            reservation: None,
            bytes: None,
        },
    )
}

pub fn serve(root: &Path) -> Result<()> {
    writer::client();
    let mut input = BufReader::new(std::io::stdin().lock());
    let mut out = std::io::stdout().lock();
    let mut _source_pin = None;
    let mut monitor_db = None;
    let mut inventory = super::resources::Inventory::default();
    let mut manifest_at_handoff = false;
    loop {
        let op = match protocol::read(&mut input) {
            Ok(Some(op)) => op,
            Ok(None) => return Ok(()),
            Err(e @ (Error::Invalid(_) | Error::Json(_))) => return failure(&mut out, &e),
            Err(e) => return Err(e),
        };
        if matches!(op, Operation::Resources) {
            let read = (|| -> Result<_> {
                if monitor_db.is_none() {
                    monitor_db = Some(Connection::open_with_flags(
                        root.join("runner.sqlite3"),
                        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
                    )?);
                }
                Ok(AgentReply::Resources(Box::new(
                    inventory.observe(root, monitor_db.as_ref().unwrap())?,
                )))
            })();
            match read {
                Ok(report) => protocol::write(&mut out, &report)?,
                Err(e) => failure(&mut out, &e)?,
            }
            continue;
        }
        if let Operation::Prefetch {
            offer,
            profile_owner,
        } = op
        {
            if let Err(e) = super::prefetch::receive(
                root,
                &offer,
                profile_owner.as_deref(),
                manifest_at_handoff,
                &mut input,
                &mut out,
            ) {
                failure(&mut out, &e)?;
            }
            return Ok(());
        }
        if let Operation::PrefetchInventory {
            snapshot,
            manifest_at_handoff: supported,
        } = op
        {
            manifest_at_handoff = supported;
            if let Err(e) =
                super::prefetch::inventory(root, &snapshot, supported, &mut input, &mut out)
            {
                failure(&mut out, &e)?;
                return Ok(());
            }
            continue;
        }
        if let Operation::BlockSession {
            profile,
            claimed,
            template,
            count,
            mut job,
            slots,
            reserve,
            expected,
        } = op
        {
            // The first complete block must also carry the session owner. A
            // disconnected sender never publishes a partially received group.
            let received = (|| -> Result<()> {
                if count == 0 {
                    return Err(Error::Invalid("empty block session".into()));
                }
                protocol::write(&mut out, &AgentReply::SendBlocks)?;
                let fingerprint = digest(&serde_json::to_vec(&expected)?);
                let mut db = database(root)?;
                let mut grants = Vec::new();
                let mut ids = std::collections::BTreeSet::new();
                while grants.len() < count {
                    let mut block: super::blocks::Manifest =
                        protocol::read(&mut input)?.ok_or(Error::Closed)?;
                    if block.members.len() > count - grants.len()
                        || !ids.insert(block.block_id.clone())
                    {
                        return Err(Error::Conflict(
                            "invalid membership of block session".into(),
                        ));
                    }
                    if grants.is_empty()
                        && let Some(token) = &claimed
                    {
                        block.use_claim(&db, token)?;
                    }
                    block.restore(&template, &fingerprint, &mut grants)?;
                }
                if grants.first() != Some(&template) {
                    return Err(Error::Conflict("different block session owner".into()));
                }
                if job.adapter.is_pytest() {
                    job.python = super::session::resolve_python(root, &job.python)?;
                }
                let response = accept(
                    root,
                    &mut db,
                    &grants,
                    &job,
                    slots,
                    reserve,
                    (Some(&expected), profile.as_ref()),
                )?;
                protocol::write(&mut out, &response)
            })();
            if let Err(e) = received {
                failure(&mut out, &e)?;
                // A failed session can leave unread blocks on this channel.
                return Ok(());
            }
            // All blocks consumed, reply flushed and session database dropped.
            continue;
        }
        if let Operation::Boundaries { leader } = op {
            if let Err(e) = super::boundary::drive(root, &leader, &mut input, &mut out) {
                failure(&mut out, &e)?;
            }
            return Ok(());
        }
        if let Operation::Source {
            ref snapshot,
            metadata_length,
            length,
            incremental,
            parts,
            reserve,
            max_payload: packet_limit,
            ref reservation,
        } = op
        {
            _source_pin.take();
            let received = if incremental {
                super::source_cache::receive_wire(
                    root,
                    snapshot,
                    metadata_length,
                    length,
                    super::source_cache::SourceWire {
                        reservation: reservation.as_ref(),
                        packet_limit,
                        parts,
                        reserve,
                        input: &mut input,
                    },
                    &mut out,
                )
                .map(|pin| _source_pin = Some(pin))
            } else {
                receive_source(
                    root,
                    snapshot,
                    metadata_length,
                    length,
                    &mut input,
                    &mut out,
                )
            };
            if let Err(e) = received {
                if matches!(&e, Error::Io(io) if io.kind()==std::io::ErrorKind::StorageFull) {
                    failure(&mut out, &Error::Conflict("disk_reserve".into()))?;
                } else {
                    failure(&mut out, &e)?;
                }
                return Ok(());
            }
            continue;
        }
        if let Operation::Fetch {
            ref key,
            ref name,
            part_limit: Some(maximum),
        } = op
        {
            let pair = open_artifact(root, &database(root)?, key, name);
            let (mut file, object) = match pair {
                Ok(pair) => pair,
                Err(e) => {
                    failure(&mut out, &e)?;
                    continue;
                }
            };
            if object.length > crate::artifacts::parts::PART {
                protocol::write(&mut out, &AgentReply::FileParts(object.clone()))?;
                crate::artifacts::parts::Wire {
                    maximum,
                    stream: None,
                }
                .send(&object, &mut file, &mut input, &mut out)?;
            } else {
                stream_artifact(file, object, &mut out)?;
            }
            continue;
        }
        let binary_response = matches!(op, Operation::Fetch { .. });
        if let Err(e) = dispatch(root, op, &mut out) {
            if binary_response {
                // A short binary payload ends the channel at EOF. JSON would be read as payload.
                return Err(e);
            }
            failure(&mut out, &e)?;
        }
    }
}

pub(super) fn admit(
    root: &Path,
    db: &mut Connection,
    request: Admission,
) -> Result<Option<AgentReply>> {
    let Admission {
        grants,
        job,
        slots,
        reserve,
        environment,
        policy,
    } = request;
    let policy = policy.as_ref();
    let environment = environment.as_ref();
    let job = &job;
    let grants = &grants;
    let grant = grants
        .first()
        .ok_or_else(|| Error::Invalid("empty grant".into()))?;

    let prefix = IdentityPrefix::new(
        &grant.identity.source,
        &grant.identity.manifest,
        &grant.identity.adapter,
    )?;
    for item in grants {
        if item.key.test_id != prefix.id(&item.identity.logical_path, &item.identity.parameters)?
            || item.identity.adapter != grant.identity.adapter
            || item.selector.is_none()
            || item.occupancy_id != grant.occupancy_id
            || item.identity.source != grant.identity.source
            || (!item.identity.manifest.is_empty()
                && item.identity.manifest != grant.identity.manifest)
            || item.snapshot_id != grant.snapshot_id
            || item.worker_id != grant.worker_id
            || item.key.batch_id != grant.key.batch_id
        {
            return Err(Error::Conflict("invalid session member".into()));
        }
    }
    let key = &grant.key;
    let manifest = crate::storage::compact::Manifest::new(grant)?;
    let raw = crate::storage::compact::prepare(grant, 0)?.1;
    let job_json = serde_json::to_string(job)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    super::discovery::reap(&tx)?;
    for item in grants {
        super::recovery::ensure_allowed(&tx, item)?;
    }
    let previous: Option<(String, String)> = tx
        .query_row(
            "SELECT grant,job FROM jobs WHERE attempt=?",
            [key.attempt_id.as_str()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if let Some((old, old_job)) = previous {
        let same_job = if old_job.starts_with('@') {
            super::session::job_receipt(&job_json, environment)? == old_job
        } else {
            crate::storage::compact::text(&tx, old_job)? == job_json
                && super::session::environment(&tx, grant.key.attempt_id.as_str())?.as_ref()
                    == environment
        };
        if old != raw
            || !same_job
            || super::session::grants(&tx, grant.key.attempt_id.as_str())?
                .iter()
                .enumerate()
                .map(|(n, g)| {
                    if n == 0 {
                        g.clone()
                    } else {
                        crate::storage::compact::projection(g)
                    }
                })
                .ne(grants.iter().cloned())
        {
            return Err(Error::Conflict("different content for runner start".into()));
        }
        return inspect(&tx, key).map(Some);
    }
    let draining: bool =
        tx.query_row("SELECT draining FROM settings WHERE id=1", [], |r| r.get(0))?;
    let occupied: u32 = tx.query_row(super::discovery::OCCUPIED, [], |r| r.get(0))?;
    if draining || occupied >= slots {
        return Err(Error::Conflict("runner_capacity_or_draining".into()));
    }
    if sandbox::free_bytes(root)? < reserve {
        return Err(Error::Conflict("disk_reserve".into()));
    }
    let manifest = manifest.store(&tx)?;
    let job_json = crate::storage::compact::put_text(&tx, &job_json)?;
    for (number, item) in grants.iter().enumerate() {
        tx.execute("INSERT INTO jobs(attempt,occupancy,slot,grant,job,phase,leader,ordinal) VALUES(?,?,?,?,?,'accepted',?,?)",
        params![item.key.attempt_id.as_str(),item.occupancy_id.as_str(),item.worker_id.as_str(),crate::storage::compact::store(&tx,item,manifest)?,job_json,(number>0).then_some(key.attempt_id.as_str()),number as i64])?;
    }
    if let Some(policy) = policy {
        super::profiling::apply(&tx, policy)?;
        tx.execute("INSERT INTO trace_sessions(leader,controller,domain) SELECT ?,controller,domain FROM trace_policy WHERE controller=?",
                   params![key.attempt_id.as_str(),policy.controller])?;
    }
    if let Some(environment) = environment {
        super::session::put_expected(&tx, key.attempt_id.as_str(), environment)?;
    }
    tx.commit()?;
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn binary_transfer_obeys_its_header_when_the_file_changes_during_read() {
        let content = b"abc";
        let meta = Artifact {
            sha256: digest(content),
            length: 3,
        };
        for (input, delivered, complete) in [
            (&b"ab"[..], &b"ab"[..], false),
            (&b"abd"[..], &b"abd"[..], false),
            (&b"abc"[..], &b"abc"[..], true),
            (&b"abcde"[..], &b"abc"[..], true),
        ] {
            let mut wire = vec![];
            let result = stream_artifact(input, meta.clone(), &mut wire);
            assert_eq!(result.is_ok(), complete);
            let mut wire = wire.as_slice();
            assert!(
                matches!(protocol::read(&mut wire).unwrap(), Some(AgentReply::Bytes(header)) if header == meta)
            );
            assert_eq!(wire, delivered);
        }
    }

    #[test]
    fn actual_enospc_keeps_attempt_and_phase_until_matching_acknowledgement() {
        let temp = tempfile::tempdir().unwrap();
        let db = database(temp.path()).unwrap();
        let identity = TestIdentity {
            source: "source".into(),
            adapter: "pytest/v1".into(),
            manifest: [("test.py".into(), digest(b"test"))].into(),
            logical_path: "case".into(),
            parameters: Default::default(),
        };
        let key = AttemptKey {
            batch_id: "b".to_string().try_into().unwrap(),
            test_id: identity.id().unwrap(),
            attempt_id: "full".to_string().try_into().unwrap(),
        };
        let grant = Start {
            key: key.clone(),
            identity,
            snapshot_id: "snap".to_string().try_into().unwrap(),
            environment: "linux".into(),
            host_id: "host".to_string().try_into().unwrap(),
            worker_id: "slot".to_string().try_into().unwrap(),
            block_id: "block".to_string().try_into().unwrap(),
            occupancy_id: "occupied".to_string().try_into().unwrap(),
            purpose: Purpose::Regular,
            generation: None,
            selector: Some("case".into()),
            required: vec![],
        };
        db.execute("INSERT INTO jobs(attempt,occupancy,slot,grant,job,phase) VALUES('full','occupied','slot',?,'{}','running')",[serde_json::to_string(&grant).unwrap()]).unwrap();
        let protected = area(temp.path(), &key);
        fs::create_dir(&protected).unwrap();
        fs::write(protected.join("pending"), b"data").unwrap();
        let mut full = OpenOptions::new().write(true).open("/dev/full").unwrap();
        let error = full.write_all(b"write").unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::StorageFull);
        record_error(&db, &grant, "prepare_snapshot", &error.into()).unwrap();
        let (phase, result) = record(&db, &key).unwrap();
        let result = result.unwrap();
        assert_eq!(phase, "finished");
        assert_eq!(result.outcome, Outcome::InfrastructureError);
        assert!(result.reason.as_deref().unwrap().contains("ENOSPC"));
        let summary = crate::adapter::diagnostics::summary(
            result.phase.as_deref(),
            result.reason.as_deref(),
            None,
        );
        assert!(summary.contains("no space left on device"), "{summary}");
        assert_eq!(result.phase.as_deref(), Some("prepare_snapshot"));
        assert_eq!(result.key, key);
        assert_eq!(fs::read(protected.join("pending")).unwrap(), b"data");
    }
}
