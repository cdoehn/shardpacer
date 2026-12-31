use super::*;
use crate::domain::{Finish, Outcome, Runtime};

// Use real admission, durable receipt, replay and winner selection. Only the
// invocation membership is supplied here instead of starting a separate runner.
fn record(
    store: &Store,
    batch: &BatchId,
    selector: &str,
    attempt: &str,
    phase: &str,
    reason: &str,
) -> Result<()> {
    let start = grant(store, batch, &item(selector), attempt)?;
    store.start(start.clone(), store.clock.now(), store.clock.now())?;
    let key = start.key.clone();
    store.write(move |db| {
        db.execute(
            "INSERT INTO runner_parts VALUES(?1,?1,?2,0)",
            params![key.attempt_id.as_str(), key.batch_id.as_str()],
        )?;
        Ok(())
    })?;
    let result = Finish {
        key: start.key,
        outcome: Outcome::Failed,
        runtime: Runtime::Measured { nanos: 1 },
        adapter_report: Some(serde_json::json!({"nodeid":selector, "outcome":phase})),
        reason: Some(reason.into()),
        artifacts: Default::default(),
        optional_artifacts: Default::default(),
        phase: None,
        phases: vec![],
    };
    store.finish(result.clone())?;
    store.finish(result)?;
    Ok(())
}

#[test]
fn pytest_session_advice_requires_distinct_winners_with_one_file_phase_and_cause() -> Result<()> {
    for (other, phase, cause, expected) in [
        ("other.py::two", "setup_error", "same", false),
        ("test.py::two", "setup_error", "different", false),
        ("test.py::two", "teardown_error", "same", false),
        ("test.py::two", "failed", "same", false),
        ("test.py::two", "xpass_strict", "same", false),
        ("test.py::two[param]", "setup_error", "same", true),
    ] {
        let root = tempfile::tempdir()?;
        let store = Store::open(root.path())?;
        let first = "test.py::one";
        let batch = submit(&store, vec![first.into(), other.into()], Default::default())?;
        record(&store, &batch, first, "first", "setup_error", "same")?;
        let mut db = store.read()?;
        forbid_full_reads(&mut db)?;
        assert!(
            session::advice(&db, batch.as_str())?.is_none(),
            "one result replayed"
        );
        record(&store, &batch, other, "second", phase, cause)?;
        assert_eq!(
            session::advice(&db, batch.as_str())?.is_some(),
            expected,
            "{other} {phase} {cause}"
        );
        if expected {
            for code in [None, Some(0), Some(2), Some(3), Some(4)] {
                assert!(session::for_exit(&db, batch.as_str(), code)?.is_none());
            }
            store.write(|db| {
                db.execute(
                    "UPDATE runner_parts SET leader='first' WHERE attempt='second'",
                    [],
                )?;
                Ok(())
            })?;
            assert!(
                session::advice(&db, batch.as_str())?.is_none(),
                "one shared invocation"
            );
        }
    }
    Ok(())
}

#[test]
fn pytest_session_advice_rejects_missing_or_truncated_evidence_and_unrelated_batches() -> Result<()>
{
    let root = tempfile::tempdir()?;
    let store = Store::open(root.path())?;
    let db = store.read()?;
    for (i, reason) in ["", "  ", &"ä".repeat(crate::pytest::REASON_LIMIT)]
        .iter()
        .enumerate()
    {
        let names = ["test.py::one", "test.py::two"];
        let batch = submit(
            &store,
            names.map(str::to_owned).to_vec(),
            Default::default(),
        )?;
        for (n, name) in names.into_iter().enumerate() {
            record(
                &store,
                &batch,
                name,
                &format!("a-{i}-{n}"),
                "failed",
                reason,
            )?;
        }
        assert!(session::advice(&db, batch.as_str())?.is_none());
    }
    for n in 0..2 {
        let name = format!("test.py::case_{n}");
        let batch = submit(&store, vec![name.clone()], Default::default())?;
        record(
            &store,
            &batch,
            &name,
            &format!("b-{n}"),
            "failed",
            "AssertionError: same",
        )?;
        assert!(session::advice(&db, batch.as_str())?.is_none());
    }
    Ok(())
}

#[test]
fn diagnostics_prioritize_runner_conditions_over_session_boundaries() -> Result<()> {
    for reason in [
        "bwrap: creating namespace failed: ENOSPC",
        "program or its sandbox reported an error",
        "Check the program and bubblewrap support.",
        "Permission denied",
        "ENOSPC",
    ] {
        let root = tempfile::tempdir()?;
        let store = Store::open(root.path())?;
        let batch = submit(
            &store,
            vec!["x.py::a".into(), "x.py::b".into()],
            Default::default(),
        )?;
        for (selector, attempt) in [("x.py::a", "first"), ("x.py::b", "second")] {
            record(&store, &batch, selector, attempt, "failed", reason)?;
        }
        let hint = session::for_exit(&store.read()?, batch.as_str(), Some(1))?.unwrap();
        assert!(
            !hint.contains("--single-session") && !hint.contains("no space left on device"),
            "{hint}"
        );
    }
    Ok(())
}

#[test]
fn diagnostics_keep_failed_tests_distinct_from_runner_write_errors() -> Result<()> {
    for (reason, fact) in [
        ("runner storage write: ENOSPC", "Resource limit reported"),
        (
            "ModuleNotFoundError: No module named 'alpha.beta'",
            "Missing Python module alpha.beta",
        ),
        ("/bin/sh: 1: render: not found", "Missing executable render"),
        (
            "tool: error while loading shared libraries: libimage.so.2: cannot open shared object file: No such file or directory",
            "Missing shared library libimage.so.2",
        ),
        ("ModuleNotFoundError: No module named 'private_token'", ""),
    ] {
        let root = tempfile::tempdir()?;
        let store = Store::open(root.path())?;
        let batch = submit(&store, vec!["x.py::a".into()], Default::default())?;
        record(&store, &batch, "x.py::a", "first", "failed", reason)?;
        let attempts = store.batch_attempts(&batch, None)?;
        assert_eq!(attempts.len(), 1);
        assert_eq!(attempts[0].outcome.as_deref(), Some("failed"));
        let diagnosis = attempts[0].diagnosis.as_deref().unwrap();
        assert!(diagnosis.starts_with("pytest test failed"));
        if fact.is_empty() {
            assert_eq!(diagnosis, "pytest test failed");
        } else {
            assert!(diagnosis.contains(fact), "{diagnosis}");
        }
    }
    Ok(())
}

#[test]
fn batch_diagnosis_counts_winners_once_and_preserves_attempt_ids() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::open(dir.path())?;
    let id = submit(
        &store,
        vec!["x.py::a".into(), "x.py::b".into(), "x.py::c".into()],
        Default::default(),
    )?;
    assert!(store.diagnose(&id)?.groups.is_empty());
    for (selector, attempt, cause) in [
        ("x.py::a", "first", "Permission denied: private/test"),
        ("x.py::b", "second", "Permission denied: private/test"),
        ("x.py::c", "third", "some other error"),
    ] {
        record(&store, &id, selector, attempt, "failed", cause)?;
    }
    let report = store.diagnose(&id)?;
    assert_eq!(report.groups.len(), 2);
    assert_eq!(report.confirmed_tests, 3);
    let g = report.groups.iter().find(|g| g.tests == 2).unwrap();
    assert_eq!(g.runners.len(), 1);
    assert_eq!(g.runners[0].tests, 2);
    let json = serde_json::to_string(&report)?;
    assert!(!json.contains("private/test"));
    assert!(json.contains("first") && json.contains("second"));
    assert!(g.diagnosis.contains("Access denied"));
    Ok(())
}

#[test]
fn batch_diagnosis_keeps_incomplete_evidence_separate_and_counts_hosts() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = Store::open(dir.path())?;
    let selectors = (0..6)
        .map(|i| format!("x.py::test_{i}"))
        .collect::<Vec<_>>();
    let id = submit(&store, selectors.clone(), Default::default())?;
    let truncated = "x".repeat(crate::pytest::REASON_LIMIT);
    for (i, sel) in selectors.iter().enumerate() {
        let reason = if i < 3 {
            "Permission denied"
        } else if i < 5 {
            &truncated
        } else {
            "different"
        };
        record(&store, &id, sel, &format!("attempt{i}"), "failed", reason)?;
        if i == 1 {
            let partial = store.diagnose(&id)?;
            assert_eq!(partial.exit_code, None);
            assert_eq!(partial.confirmed_tests, 2);
            assert_eq!(partial.selected_tests, 6);
        }
    }
    store.write(|db|{
        db.execute("UPDATE attempts SET start=json_set(start,'$.host_id','other') WHERE attempt_id='attempt1'",[])?;
        db.execute("UPDATE attempts SET start=json_remove(start,'$.host_id') WHERE attempt_id='attempt5'",[])?;
        Ok(())
    })?;
    let report = store.diagnose(&id)?;
    assert_eq!(report.groups.len(), 4);
    let known = report.groups.iter().find(|g| g.tests == 3).unwrap();
    let mut counts = known.runners.iter().map(|r| r.tests).collect::<Vec<_>>();
    counts.sort();
    assert_eq!(counts, [1, 2]);
    assert_eq!(
        report
            .groups
            .iter()
            .filter(|g| g.evidence == "insufficient detail")
            .count(),
        2
    );
    assert!(report.groups.iter().any(|g| g.runners[0].host_id.is_none()));
    store.write(|db| {
        db.execute(
            "INSERT INTO cleaned_attempts SELECT attempt_id FROM attempts",
            [],
        )?;
        Ok(())
    })?;
    let cleaned = store.diagnose(&id)?;
    assert!(cleaned.groups.is_empty());
    assert_eq!(cleaned.cleaned_attempts, 6);
    Ok(())
}
