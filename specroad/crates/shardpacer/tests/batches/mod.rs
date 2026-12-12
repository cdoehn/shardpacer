use super::*;
use shardpacer::batch::{Batch, Focus, Submission};
use std::io::BufWriter;
use std::path::Path;
fn header(source: &str, request: Option<&str>, priority: i64) -> Submission {
    Submission {
        source: source.into(),
        snapshot: "refs/heads/main".into(),
        environment: "linux".into(),
        priority,
        request_id: request.map(str::to_owned),
        groups: vec![],
        single_session: false,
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
