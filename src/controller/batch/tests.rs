use super::*;
use crate::adapter::Item;
use crate::domain::{AttemptKey, Purpose, digest};
use crate::runner::boundary::{Event, Notice};
use rusqlite::hooks::{AuthAction, AuthContext, Authorization};

fn item(selector: &str) -> Item {
    Item {
        nodeid: selector.into(),
        logical_path: selector.into(),
        compatible_module: None,
        parameters: Default::default(),
    }
}

fn submit(store: &Store, names: Vec<String>, retry: crate::pytest::RetryPolicy) -> Result<BatchId> {
    submit_with_groups(store, names, retry, vec![])
}

fn submit_with_groups(
    store: &Store,
    names: Vec<String>,
    retry: crate::pytest::RetryPolicy,
    groups: Vec<Vec<String>>,
) -> Result<BatchId> {
    let submission = Submission {
        git_revision: false,
        git_commit_object: false,
        adapter: Default::default(),
        source: "repo".into(),
        snapshot: "WORKTREE".into(),
        environment: "python".into(),
        priority: 0,
        request_id: None,
        groups,
        single_session: false,
        pytest_retry: retry,
        pytest_parallel: Default::default(),
    };
    store.accept(
        Upload {
            sequence: store.next_sequence(),
            header: submission,
            requested: names.clone(),
            resolved: names,
            received: store.clock.now(),
        },
        "snap".to_owned().try_into()?,
    )
}

fn grant(store: &Store, batch: &BatchId, selector: &Item, attempt: &str) -> Result<Start> {
    let identity = selector.identity(
        "repo",
        &BTreeMap::from([("test.py".to_owned(), digest(b"source"))]).into(),
        "",
    );
    Ok(Start {
        key: AttemptKey {
            batch_id: batch.clone(),
            test_id: identity.id()?,
            attempt_id: attempt.to_owned().try_into()?,
        },
        identity,
        snapshot_id: "snap".to_owned().try_into()?,
        environment: "python".into(),
        host_id: "host".to_owned().try_into()?,
        worker_id: "worker-1".to_owned().try_into()?,
        block_id: format!("block-{attempt}").try_into()?,
        occupancy_id: format!("occ-{attempt}").try_into()?,
        purpose: Purpose::Regular,
        generation: Some(store.focus()?.generation),
        selector: Some(selector.nodeid.clone()),
        required: vec![],
    })
}

fn forbid_full_reads(db: &mut Connection) -> Result<()> {
    db.authorizer(Some(|ctx: AuthContext<'_>| match ctx.action {
        AuthAction::Read {
            table_name: "batches",
            column_name: "requested" | "selection",
        }
        | AuthAction::Read {
            table_name: "test_proofs" | "full_attempts" | "evidence_pool",
            ..
        } => Authorization::Deny,
        _ => Authorization::Allow,
    }))?;
    Ok(())
}

#[test]
fn dispatch_reads_only_selected_members_and_boundary_uses_compact_starts() -> Result<()> {
    let root = tempfile::tempdir()?;
    let store = Store::open(root.path())?;
    let names = vec!["test.py::one".to_owned(), "test.py::two".to_owned()];
    let batch = submit(
        &store,
        names.clone(),
        crate::pytest::RetryPolicy {
            disabled: false,
            excluded: [names[1].clone()].into(),
        },
    )?;
    let mut db = store.read()?;
    forbid_full_reads(&mut db)?;
    assert!(Store::batch_from(&db, &batch).is_err());
    let mut starts = Vec::new();
    for (n, name) in names.iter().enumerate() {
        let selected = item(name);
        let unit = unit_context(&db, &batch, std::slice::from_ref(&selected))?;
        assert_eq!(
            (unit.source.as_str(), unit.environment.as_str()),
            ("repo", "python")
        );
        assert_eq!(unit.repeat_safe, n == 0);
        assert!(!unit.parallel_safe);
        let start = grant(&store, &batch, &selected, &format!("attempt-{n}"))?;
        store.start(start.clone(), store.clock.now(), store.clock.now())?;
        let key = start.key.clone();
        store.write(move |db| {
            db.execute(
                "INSERT INTO runner_parts VALUES(?1,?1,?2,?3)",
                params![key.attempt_id.as_str(), key.batch_id.as_str(), n],
            )?;
            Ok(())
        })?;
        starts.push(start);
    }
    assert!(unit_context(&db, &batch, &[item("outside")]).is_err());
    store.write(forbid_full_reads)?;
    for start in starts {
        let event = Event {
            completed_test_ns: None,
            number: 1,
            key: start.key.clone(),
            notice: Notice::Start {
                nodeid: start.selector.clone().unwrap(),
            },
        };
        assert!(store.boundary(start.key.attempt_id.clone(), event)?.allow());
        assert_eq!(store.attempt(&start.key.attempt_id)?.start, start);
    }
    assert_eq!(store.batch(&batch)?.selection, names);
    Ok(())
}

#[test]
fn legacy_retry_settings_are_indexed_at_upgrade_and_survive_reopening() -> Result<()> {
    let root = tempfile::tempdir()?;
    let store = Store::open(root.path())?;
    let names = vec!["first".to_owned(), "second".to_owned()];
    let partial = submit(
        &store,
        names.clone(),
        crate::pytest::RetryPolicy {
            disabled: false,
            excluded: [names[0].clone()].into(),
        },
    )?;
    let disabled = submit(
        &store,
        names.clone(),
        crate::pytest::RetryPolicy {
            disabled: true,
            ..Default::default()
        },
    )?;
    let default = submit(&store, names.clone(), Default::default())?;
    store.write(|db| {
        db.execute_batch("ALTER TABLE batch_members DROP COLUMN retry_allowed")?;
        Ok(())
    })?;
    drop(store);
    for _ in 0..2 {
        let store = Store::open(root.path())?;
        let mut db = store.read()?;
        forbid_full_reads(&mut db)?;
        for (batch, expected) in [
            (&partial, [false, true]),
            (&disabled, [false, false]),
            (&default, [true, true]),
        ] {
            for (name, allowed) in names.iter().zip(expected) {
                assert_eq!(
                    unit_context(&db, batch, &[item(name)])?.repeat_safe,
                    allowed
                );
            }
        }
        assert!(!unit_context(&db, &partial, &[item("first"), item("second")])?.repeat_safe);
    }
    Ok(())
}

thread_local! {
    pub(super) static FULL_DECODES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

mod boundary;
mod dispatch;

mod advice;

#[test]
fn saved_profile_rejects_unfinished_batches_and_unsafe_stored_values() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::open(dir.path())?;
    let id = submit(&store, vec!["test.py::one".into()], Default::default())?;
    assert!(matches!(
        store.save_batch_profile(id, "pending".into()),
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        store.batch_profile("pending"),
        Err(Error::Missing(_))
    ));
    for (name, env) in [
        ("ok", "https://user:password@example.invalid"),
        ("ok", "python3\nTOKEN=example"),
        ("ok", "user@localhost"),
        ("displaced", "python3"),
    ] {
        let value = serde_json::json!({"name":name,"environment":env,"adapter":"pytest","git_revision":false,"git_commit_object":false,"single_session":false,"no_retry":false});
        store.write(move |db| {
            db.execute(
                "INSERT OR REPLACE INTO saved_batch_profiles VALUES('ok',?)",
                [value.to_string()],
            )?;
            Ok(())
        })?;
        let failure = store.batch_profile("ok").unwrap_err();
        assert!(!failure.to_string().contains(env));
    }
    Ok(())
}

#[test]
fn android_session_reservation_requires_an_intact_selection_for_cross_task_starts() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::open(dir.path())?;
    let names = vec![
        ":one:testDebugUnitTest#probe.A.test".to_owned(),
        ":two:testDebugUnitTest#probe.A.test".to_owned(),
    ];
    let batch = submit(&store, names.clone(), Default::default())?;
    let mut starts = Vec::new();
    for (n, name) in names.iter().enumerate() {
        let mut start = grant(&store, &batch, &item(name), &format!("jvm-{n}"))?;
        start.identity.adapter = crate::adapter::Kind::AndroidJvm.id().into();
        start.key.test_id = start.identity.id()?;
        starts.push(start);
    }
    starts[1].occupancy_id = starts[0].occupancy_id.clone();
    store.write(move |db|{
        let tx=db.transaction()?;
        assert!(matches!(reserve(&tx,&starts,true), Err(Error::Conflict(ref msg)) if msg.contains("--single-session")));
        tx.execute("UPDATE batch_contexts SET single_session=1 WHERE batch_id=?",[batch.as_str()])?;
        for selection in [&starts[..1],&[starts[0].clone(), starts[0].clone()][..]] {
            assert!(matches!(reserve(&tx,selection,true), Err(Error::Conflict(ref msg)) if msg.contains("full Gradle selection")));
        }
        assert!(reserve(&tx,&starts,false).is_err());
        assert_eq!(tx.query_row("SELECT count(*) FROM reservations",[], |r|r.get::<_,usize>(0))?,0);
        reserve(&tx,&starts,true)?;
        Ok(())
    })
}

#[test]
fn collection_rank_survives_legacy_upgrade_and_reopening() -> Result<()> {
    let root = tempfile::tempdir()?;
    let store = Store::open(root.path())?;
    let names = vec!["z".to_owned(), "a".to_owned(), "middle".to_owned()];
    let batch = submit(&store, names.clone(), Default::default())?;
    store.write(|db| {
        db.execute_batch("ALTER TABLE batch_members DROP COLUMN collection_rank")?;
        Ok(())
    })?;
    drop(store);
    for _ in 0..2 {
        let store = Store::open(root.path())?;
        let mut db = store.read()?;
        forbid_full_reads(&mut db)?;
        let mut q=db.prepare("SELECT selector,collection_rank FROM batch_members WHERE batch_id=? ORDER BY collection_rank")?;
        let actual = q
            .query_map([batch.as_str()], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, usize>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        assert_eq!(actual, names.iter().cloned().zip(0..).collect::<Vec<_>>());
    }
    Ok(())
}
