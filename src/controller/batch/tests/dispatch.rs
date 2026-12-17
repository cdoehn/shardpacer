use super::*;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Instant;

fn count_selection_reads(db: &mut Connection, count: Arc<AtomicUsize>) -> Result<()> {
    db.authorizer(Some(move |ctx: AuthContext<'_>| {
        if let AuthAction::Read {
            table_name: "batches",
            column_name: "selection",
        } = ctx.action
        {
            count.fetch_add(1, Ordering::Relaxed);
        }
        Authorization::Allow
    }))?;
    Ok(())
}

#[test]
fn thirty_thousand_members_need_no_full_read_or_decode_after_preparation() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::open(dir.path())?;
    let names: Vec<_> = (0..30_000)
        .map(|i| {
            format!(
                "suite/test_dispatch.py::test_variant_{i:05}[{}]",
                "sample".repeat(16)
            )
        })
        .collect();
    let batch = submit(&store, names.clone(), Default::default())?;
    let first = item(&names[0]);
    let size = serde_json::to_vec(&names)?.len();
    let mut db = store.read()?;
    let reads = Arc::new(AtomicUsize::new(0));
    count_selection_reads(&mut db, reads.clone())?;
    let mut full = Vec::new();
    let mut selected = Vec::new();
    // Positive control and a comparison against the former dispatch lookup.
    let before = FULL_DECODES.get();
    for _ in 0..7 {
        let start = Instant::now();
        let previous = Store::batch_from(&db, &batch)?;
        full.push(start.elapsed());
        assert_eq!(previous.selection, names);
        let start = Instant::now();
        let unit = unit_context(&db, &batch, std::slice::from_ref(&first))?;
        selected.push(start.elapsed());
        assert_eq!(unit.source, previous.submission.source);
        assert_eq!(unit.environment, previous.submission.environment);
    }
    assert_eq!(reads.load(Ordering::Relaxed), 7);
    assert_eq!(FULL_DECODES.get() - before, 7);
    full.sort();
    selected.sort();
    assert!(selected[3] < full[3]);
    eprintln!(
        "AK-127 selection={size} B median of 7 full={:?} point={:?}",
        full[3], selected[3]
    );
    drop(db);
    drop(store);
    // Reopen the persisted batch. Observe the reader and the writer independently.
    let store = Store::open(dir.path())?;
    let other = submit(
        &store,
        vec!["test.py::urgent".to_owned()],
        Default::default(),
    )?;
    let mut db = store.read()?;
    let count = reads.clone();
    store.write(move |db| count_selection_reads(db, count))?;
    count_selection_reads(&mut db, reads.clone())?;
    reads.store(0, Ordering::Relaxed);
    let initial = FULL_DECODES.get();
    for selector in names.iter().step_by(30) {
        assert!(unit_context(&db, &batch, &[item(selector)])?.repeat_safe);
    }
    let preview = unit_context(&db, &batch, std::slice::from_ref(&first))?;
    assert!(preview.can_claim_preview(&db)?);
    let pending = grant(&store, &batch, &first, "first")?;
    assert_eq!(pending.generation, Some(preview.generation));
    let attempt = |start: &Start| store.start(start.clone(), store.clock.now(), store.clock.now());
    assert_eq!(store.set_priority(other.clone(), 9)?.batch_id, Some(other));
    assert!(!preview.can_claim_preview(&db)?);
    assert!(matches!(attempt(&pending),Err(Error::Conflict(reason)) if reason=="stale_generation"));
    assert_eq!(
        store.set_priority(batch.clone(), 10)?.batch_id,
        Some(batch.clone())
    );
    assert!(!preview.can_claim_preview(&db)?);
    assert!(matches!(attempt(&pending),Err(Error::Conflict(reason)) if reason=="stale_generation"));
    let current = grant(&store, &batch, &first, "first")?;
    let book = |start: &Start| {
        store.record_grants(
            vec![start.clone()],
            store.clock.now(),
            store.clock.now(),
            Some("job".into()),
            None,
        )
    };
    book(&current)?;
    let next = grant(&store, &batch, &item(names.last().unwrap()), "next")?;
    assert!(
        matches!(book(&next),Err(Error::Sql(rusqlite::Error::SqliteFailure(_,Some(msg)))) if msg.contains("runner_bookings.host") && msg.contains("runner_bookings.slot"))
    );
    assert!(store.attempt(&next.key.attempt_id).is_err());
    assert_eq!(store.cancel_batch(batch.clone())?, 4);
    assert!(matches!(attempt(&next),Err(Error::Conflict(reason)) if reason=="batch_finished"));
    assert_eq!(store.attempt(&current.key.attempt_id)?.start, current);
    assert_eq!(reads.load(Ordering::Relaxed), 0);
    assert_eq!(FULL_DECODES.get(), initial);
    eprintln!(
        "AK-127 1000 point lookups after restart, priority, busy slot, cancellation: full reads=0 decodes=0"
    );
    assert_eq!(Store::batch_from(&db, &batch)?.selection, names);
    assert_eq!(reads.load(Ordering::Relaxed), 1);
    assert_eq!(FULL_DECODES.get(), initial + 1);
    Ok(())
}

#[test]
fn admitting_a_group_never_reads_back_the_saved_submission() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::open(dir.path())?;
    let names = vec!["a".to_owned(), "b".to_owned(), "c".to_owned()];
    store.write(forbid_full_reads)?;
    let batch = submit_with_groups(
        &store,
        names.clone(),
        Default::default(),
        vec![names[..2].to_vec(), names[1..].to_vec()],
    )?;
    let members = |store: &Store| -> Result<Vec<String>> {
        let db = store.read()?;
        let mut query =
            db.prepare("SELECT selector FROM grouped_members WHERE batch_id=? ORDER BY selector")?;
        Ok(query
            .query_map([batch.as_str()], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    };
    assert_eq!(members(&store)?, names);
    // Opening a pre-index store must reconstruct the same group binding.
    store.write(|db| {
        db.execute_batch("DELETE FROM batch_contexts; DELETE FROM grouped_members;")?;
        Ok(())
    })?;
    drop(store);
    let reopened = Store::open(dir.path())?;
    assert_eq!(members(&reopened)?, names);
    let attempt = grant(&reopened, &batch, &item(&names[1]), "separate")?;
    assert!(
        matches!(reopened.start(attempt,reopened.clock.now(),reopened.clock.now()), Err(Error::Conflict(reason)) if reason=="group_start_required")
    );
    Ok(())
}

#[test]
fn a_rejected_member_rolls_back_the_entire_grant_and_replays_keep_their_owner() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::open(dir.path())?;
    let batch = submit(&store, vec!["one".into(), "two".into()], Default::default())?;
    let first = grant(&store, &batch, &item("one"), "first")?;
    let second = |name: &str| -> Result<Start> {
        let mut start = grant(&store, &batch, &item(name), "second")?;
        start.block_id = first.block_id.clone();
        start.occupancy_id = first.occupancy_id.clone();
        Ok(start)
    };
    let book = |last: Start| {
        store.record_grants(
            vec![first.clone(), last],
            store.clock.now(),
            store.clock.now(),
            None,
            None,
        )
    };
    let count = || -> Result<(u64, u64)> {
        Ok(store.read()?.query_row(
            "SELECT (SELECT count(*) FROM reservations), (SELECT count(*) FROM attempts)",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?)
    };
    assert!(
        matches!(book(second("outside")?), Err(Error::Conflict(reason)) if reason=="outside batch selection")
    );
    assert_eq!(count()?, (0, 0));
    let mut wrong = second("two")?;
    wrong.identity.source = "other".into();
    wrong.key.test_id = wrong.identity.id()?;
    assert!(
        matches!(book(wrong), Err(Error::Conflict(reason)) if reason=="start differs from bound batch")
    );
    assert_eq!(count()?, (0, 0));
    book(second("two")?)?;
    book(second("two")?)?;
    let replacement = grant(&store, &batch, &item("two"), "other")?;
    assert!(
        matches!(store.start(replacement,store.clock.now(),store.clock.now()), Err(Error::Conflict(reason)) if reason=="already_granted")
    );
    assert_eq!(count()?, (2, 2));
    assert_eq!(store.attempt(&first.key.attempt_id)?.start, first);
    Ok(())
}
