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
    let pending = grant(&store, &batch, &first, "first")?;
    let attempt = |start: &Start| store.start(start.clone(), store.clock.now(), store.clock.now());
    assert_eq!(store.set_priority(other.clone(), 9)?.batch_id, Some(other));
    assert!(matches!(attempt(&pending),Err(Error::Conflict(reason)) if reason=="stale_generation"));
    assert_eq!(
        store.set_priority(batch.clone(), 10)?.batch_id,
        Some(batch.clone())
    );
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
