use super::*;
use shardpacer::batch::{Batch, Focus, Submission};
use std::io::BufWriter;
use std::path::Path;
fn header(source: &str, request: Option<&str>, priority: i64) -> Submission {
    Submission {
        git_revision: false,
        git_commit_object: false,
        adapter: Default::default(),
        source: source.into(),
        snapshot: "refs/heads/main".into(),
        environment: "linux".into(),
        priority,
        request_id: request.map(str::to_owned),
        groups: vec![],
        single_session: false,
        pytest_retry: Default::default(),
        pytest_parallel: Default::default(),
    }
}
fn transmit(
    socket: &Path,
    h: Submission,
    requested: &[String],
    resolved: &[String],
    snapshot: &str,
) -> Reply {
    let s = UnixStream::connect(socket).unwrap();
    let mut w = BufWriter::new(&s);
    protocol::write(&mut w, &Request::BatchBegin(h)).unwrap();
    for block in requested.chunks(512) {
        protocol::write(
            &mut w,
            &Request::BatchChunk {
                requested: block.to_vec(),
                resolved: vec![],
            },
        )
        .unwrap();
    }
    for block in resolved.chunks(512) {
        protocol::write(
            &mut w,
            &Request::BatchChunk {
                requested: vec![],
                resolved: block.to_vec(),
            },
        )
        .unwrap();
    }
    protocol::write(
        &mut w,
        &Request::BatchEnd {
            resolved_snapshot: snapshot.to_string().try_into().unwrap(),
        },
    )
    .unwrap();
    drop(w);
    protocol::read(&mut BufReader::new(s)).unwrap().unwrap()
}
fn accepted(reply: Reply) -> BatchId {
    if let Reply::Accepted { batch_id } = reply {
        batch_id
    } else {
        panic!("{reply:?}")
    }
}
fn show(c: &Controller, id: &BatchId) -> Batch {
    if let Reply::Batch { batch } = c.call(Request::BatchShow {
        batch_id: id.clone(),
    }) {
        *batch
    } else {
        panic!("missing batch")
    }
}
fn focus(c: &Controller) -> Focus {
    if let Reply::Focus(f) = c.call(Request::QueueFocus) {
        f
    } else {
        panic!("no focus")
    }
}
#[test]
fn accepts_two_independent_streams_of_thirty_thousand_node_ids() {
    let c = Controller::new();
    let mut ids: Vec<_> = (0..45_000)
        .map(|i| format!("tests/mod.py::case[param {i},next]"))
        .collect();
    ids[20_000] = "tests/utf8/prüfen.py::test[ä, x]".into();
    let a = &ids[..30_000];
    let b = &ids[15_000..];
    let groups = vec![
        vec![ids[0].clone(), ids[1].clone()],
        vec![ids[1].clone(), ids[20_000].clone()],
    ];
    let mut h = header("repo", None, 0);
    h.groups = groups;
    let (a_id, b_id) = std::thread::scope(|scope| {
        let first = scope.spawn(|| accepted(transmit(&c.socket, h, a, a, "commit-1")));
        let second = scope.spawn(|| {
            accepted(transmit(
                &c.socket,
                header("repo", None, 8),
                b,
                b,
                "commit-2",
            ))
        });
        (first.join().unwrap(), second.join().unwrap())
    });
    assert_ne!(a_id, b_id);
    assert_eq!(focus(&c).batch_id, Some(b_id.clone()));
    let got = show(&c, &a_id);
    assert_eq!(got.selection, a);
    assert_eq!(got.submission.groups.len(), 1);
    assert_eq!(got.submission.groups[0].len(), 3);
    assert_eq!(got.priority, 0);
    c.cli(&["server", "stop"]);
    c.cli(&["server", "start"]);
    assert_eq!(show(&c, &a_id), got);
    let got_b = show(&c, &b_id);
    assert_eq!(got_b.selection, b);
    assert_eq!(got_b.priority, 8);
}
fn set(c: &Controller, id: &BatchId, priority: i64) {
    let out = c.cli(&["batch", "set-priority", id.as_str(), &priority.to_string()]);
    let saved: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(saved["batch_priority"], priority);
    let shown: Value = serde_json::from_slice(&c.cli(&["batch", "show", id.as_str()])).unwrap();
    assert_eq!(shown["batch_priority"], priority);
}
fn grant_for(c: &Controller, b: &BatchId, selector: &str, attempt: &str, generation: u64) -> Start {
    let batch = show(c, b);
    let mut s = start();
    s.key.batch_id = b.clone();
    s.key.attempt_id = attempt.to_owned().try_into().unwrap();
    s.identity.source = batch.submission.source;
    s.identity.logical_path = selector.into();
    s.key.test_id = s.identity.id().unwrap();
    s.snapshot_id = batch.resolved_snapshot;
    s.environment = batch.submission.environment;
    s.selector = Some(selector.to_owned());
    s.generation = Some(generation);
    s.required.clear();
    s
}
fn action(c: &Controller, s: &Start) -> String {
    match c.call(Request::RequestStart(s.clone())) {
        Reply::Start(a) => {
            assert_eq!(*a, *s);
            "start".into()
        }
        Reply::Error { message, .. } => message
            .strip_prefix("conflict: ")
            .unwrap_or(&message)
            .into(),
        other => panic!("{other:?}"),
    }
}
#[test]
fn focus_transcript_has_both_ties_replay_and_original_order() {
    let c = Controller::new();
    let ids = ["one".to_owned(), "two".to_owned(), "three".to_owned()];
    let submit = |h| accepted(transmit(&c.socket, h, &ids, &ids, "snapshot-1"));
    let a = submit(header("same", Some("key"), 0));
    let b = submit(header("same", None, 0));
    let d = submit(header("other", None, -1));
    let fa = focus(&c);
    assert_eq!(fa.batch_id, Some(a.clone()));
    let mut trace = vec![];
    let a1 = grant_for(&c, &a, "one", "a1", fa.generation);
    trace.push(action(&c, &a1));
    let standby = grant_for(&c, &b, "one", "b1", fa.generation);
    trace.push(action(&c, &standby));
    set(&c, &b, 2);
    let fb = focus(&c);
    assert_eq!(fb.batch_id, Some(b.clone()));
    trace.push(action(&c, &grant_for(&c, &a, "two", "a2", fa.generation)));
    trace.push(action(&c, &grant_for(&c, &b, "one", "b1", fb.generation)));
    set(&c, &a, 2);
    assert_eq!(focus(&c), fb);
    set(&c, &d, 3);
    assert_eq!(focus(&c).batch_id, Some(d.clone()));
    set(&c, &d, -1);
    let again = focus(&c);
    assert_eq!(again.batch_id, Some(a.clone()));
    trace.push(action(
        &c,
        &grant_for(&c, &a, "one", "a1-copy", again.generation),
    ));
    let late = Finish {
        key: a1.key.clone(),
        outcome: Outcome::Passed,
        optional_artifacts: Default::default(),
        artifacts: Default::default(),
        runtime: Runtime::Measured { nanos: 12 },
        adapter_report: None,
        phases: vec![],
        phase: None,
        reason: None,
    };
    assert!(matches!(
        c.call(Request::Result(late.clone())),
        Reply::Ack(_)
    ));
    trace.push(action(
        &c,
        &grant_for(&c, &a, "two", "a2", again.generation),
    ));
    assert_eq!(show(&c, &b).priority, 2);
    assert_eq!(show(&c, &d).priority, -1);
    c.cli(&["server", "stop"]);
    c.cli(&["server", "start"]);
    assert_eq!(focus(&c), again);
    assert!(matches!(c.call(Request::Result(late)), Reply::Ack(_)));
    let repeat = accepted(transmit(
        &c.socket,
        header("same", Some("key"), 0),
        &ids,
        &["now different".into()],
        "snapshot-2",
    ));
    assert_eq!(a, repeat);
    assert_eq!(show(&c, &a).resolved_snapshot.as_str(), "snapshot-1");
    assert_eq!(show(&c, &a).priority, 2);
    eprintln!("QueueTrace {}", serde_json::to_string(&trace).unwrap());
    assert_eq!(
        trace,
        [
            "start",
            "not_in_focus",
            "stale_generation",
            "start",
            "already_granted",
            "start"
        ]
    );
}
#[test]
fn upload_is_atomic_and_request_binding_is_idempotent() {
    let c = Controller::new();
    let ids: Vec<String> = ["a", "b", "d[ ,x]"].map(str::to_string).into();
    let mut original = header("repo", Some("k"), 0);
    original.groups = vec![
        vec![ids[1].clone(), ids[0].clone()],
        vec![ids[1].clone(), ids[2].clone()],
    ];
    let mut abandoned = UnixStream::connect(&c.socket).unwrap();
    protocol::write(&mut abandoned, &Request::BatchBegin(original.clone())).unwrap();
    protocol::write(
        &mut abandoned,
        &Request::BatchChunk {
            requested: ids.clone(),
            resolved: ids.clone(),
        },
    )
    .unwrap();
    abandoned.shutdown(std::net::Shutdown::Write).unwrap();
    assert!(
        protocol::read::<Reply>(&mut BufReader::new(abandoned))
            .unwrap()
            .is_none()
    );
    assert_eq!(focus(&c).batch_id, None);
    let mut failed = UnixStream::connect(&c.socket).unwrap();
    protocol::write(&mut failed, &Request::BatchBegin(original.clone())).unwrap();
    protocol::write(
        &mut failed,
        &Request::BatchChunk {
            requested: ids.clone(),
            resolved: vec![ids[0].clone()],
        },
    )
    .unwrap();
    protocol::write(
        &mut failed,
        &Request::CollectionError {
            collection_id: "col".into(),
            snapshot: "initial".to_string().try_into().unwrap(),
            origin: "plugin".into(),
            diagnosis: "fixture unavailable".into(),
        },
    )
    .unwrap();
    assert!(
        matches!(protocol::read(&mut BufReader::new(failed)).unwrap(),Some(Reply::CollectionFailed{code:2,collection_id,origin,..}) if collection_id=="col" && origin=="plugin")
    );
    assert_eq!(focus(&c).batch_id, None);
    assert!(matches!(
        transmit(&c.socket, original.clone(), &[], &[], "s"),
        Reply::Error { code: 2, .. }
    ));
    assert!(matches!(
        transmit(&c.socket, original.clone(), &ids, &ids[..2], "s"),
        Reply::Error { code: 2, .. }
    ));
    let mut empty = original.clone();
    empty.groups = vec![vec![]];
    assert!(matches!(
        transmit(&c.socket, empty, &ids, &ids, "s"),
        Reply::Error { code: 2, .. }
    ));
    let (a, b) = std::thread::scope(|s| {
        let run = || accepted(transmit(&c.socket, original.clone(), &ids, &ids, "s"));
        let t = s.spawn(run);
        let other = run();
        (t.join().unwrap(), other)
    });
    assert_eq!(a, b);
    let mut equivalent = original.clone();
    equivalent.groups = vec![vec![ids[2].clone(), ids[1].clone(), ids[0].clone()]];
    assert_eq!(
        accepted(transmit(&c.socket, equivalent, &ids, &ids, "new")),
        a
    );
    for change in 0..4 {
        let mut h = original.clone();
        match change {
            0 => h.single_session = true,
            1 => h.priority = 1,
            2 => h.groups = vec![vec![ids[1].clone(), ids[0].clone()]],
            _ => h.environment = "new-env".into(),
        }
        assert!(matches!(
            transmit(&c.socket, h, &ids, &ids, "s"),
            Reply::Error { code: 2, .. }
        ));
    }
    let mut lost = UnixStream::connect(&c.socket).unwrap();
    let lost_header = header("repo", Some("lost-ack"), 0);
    protocol::write(&mut lost, &Request::BatchBegin(lost_header.clone())).unwrap();
    protocol::write(
        &mut lost,
        &Request::BatchChunk {
            requested: ids.clone(),
            resolved: ids.clone(),
        },
    )
    .unwrap();
    protocol::write(
        &mut lost,
        &Request::BatchEnd {
            resolved_snapshot: "first".to_string().try_into().unwrap(),
        },
    )
    .unwrap();
    let mut prefix = [0u8; 1];
    std::io::Read::read_exact(&mut lost, &mut prefix).unwrap();
    drop(lost);
    let restored = accepted(transmit(&c.socket, lost_header, &ids, &ids, "branch-moved"));
    assert_eq!(show(&c, &restored).resolved_snapshot.as_str(), "first");
    let db = rusqlite::Connection::open(c.dir.path().join("shardpacer.sqlite3")).unwrap();
    assert_eq!(
        db.query_row("SELECT count(*) FROM batches", [], |row| row
            .get::<_, usize>(0))
            .unwrap(),
        2
    );
    assert_eq!(show(&c, &a).selection, ids);
}
#[test]
fn single_session_and_explicit_groups_cannot_be_started_as_individuals() {
    for single in [true, false] {
        let c = Controller::new();
        let ids = ["a".to_owned(), "b".into()];
        let mut h = header("repo", None, 0);
        h.single_session = single;
        if !single {
            h.groups = vec![ids.to_vec()];
        }
        let id = accepted(transmit(&c.socket, h, &ids, &ids, "snapshot-1"));
        let start = grant_for(&c, &id, "a", "solo", focus(&c).generation);
        assert_eq!(action(&c, &start), "group_start_required");
    }
}
#[test]
fn status_and_start_report_the_same_current_admission_reason() {
    let c = Controller::new();
    let ids = ["a".to_owned(), "b".into()];
    let a = accepted(transmit(
        &c.socket,
        header("repo", None, 0),
        &ids,
        &ids,
        "first",
    ));
    let b = accepted(transmit(
        &c.socket,
        header("repo", None, -1),
        &ids,
        &ids,
        "second",
    ));
    let before = focus(&c);
    for (id, generation, reason) in [
        (&b, before.generation, Some("not_in_focus")),
        (&a, before.generation + 1, Some("stale_generation")),
        (&a, before.generation, None),
    ] {
        let Reply::Eligibility(status) = c.call(Request::Eligibility {
            batch_id: id.clone(),
            generation,
        }) else {
            panic!("no status")
        };
        assert_eq!(status.wait_reason.as_deref(), reason);
        assert_eq!(status.generation, before.generation);
        assert_eq!(
            action(&c, &grant_for(&c, id, "a", "try", generation)),
            reason.unwrap_or("start")
        );
    }
}

#[test]
fn discovery_arriving_before_reservation_uses_the_same_priority_as_the_queue() {
    let c = Controller::new();
    let ids = ["one".to_owned()];
    let batch = accepted(transmit(
        &c.socket,
        header("repo", None, 4),
        &ids,
        &ids,
        "snapshot",
    ));
    let generation = focus(&c).generation;
    let grant = grant_for(&c, &batch, "one", "delayed", generation);
    // Pause at the boundary between selection and durable reservation. The
    // normal CLI/SSH test exercises the corresponding queue-side competition.
    let db = rusqlite::Connection::open(c.dir.path().join("shardpacer.sqlite3")).unwrap();
    db.execute("INSERT INTO collection_queue VALUES(77,5)", [])
        .unwrap();
    let eligibility = || {
        let Reply::Eligibility(e) = c.call(Request::Eligibility {
            batch_id: batch.clone(),
            generation,
        }) else {
            panic!()
        };
        e.wait_reason
    };
    assert_eq!(eligibility().as_deref(), Some("higher_priority_collection"));
    assert_eq!(action(&c, &grant), "higher_priority_collection");
    assert_eq!(
        db.query_row("SELECT count(*) FROM reservations", [], |r| r
            .get::<_, usize>(0))
            .unwrap(),
        0
    );
    db.execute(
        "UPDATE collection_queue SET priority=4 WHERE sequence=77",
        [],
    )
    .unwrap();
    assert!(eligibility().is_none());
    db.execute(
        "UPDATE collection_queue SET priority=NULL WHERE sequence=77",
        [],
    )
    .unwrap();
    assert!(eligibility().is_none());
    assert_eq!(action(&c, &grant), "start");
}
