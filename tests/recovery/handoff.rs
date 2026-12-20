use crate::Fixture;
use crate::fixtures::handoff::{agent, hold_lease, writer};
use serde_json::json;
use shardpacer::domain::{Purpose, digest};

fn interrupted_unit(copy: bool) {
    let f = Fixture::new(1);
    f.add();
    let (mut owner, job) = f.grant(
        "def test_case(): pass\ndef test_other(): pass\n",
        "owner",
        "slot-1",
    );
    if copy {
        owner.purpose = Purpose::Copy;
    }
    let mut grants = vec![owner.clone()];
    if !copy {
        let mut other = owner.clone();
        let name = "test_example.py::test_other".to_string();
        other.selector = Some(name.clone());
        other.identity.logical_path = name;
        other.key.test_id = other.identity.id().unwrap();
        other.key.attempt_id = "other".to_string().try_into().unwrap();
        grants.push(other);
    }
    let admission = json!({"Admit":{"grants":grants,"job":job,"slots":1,"reserve":0,"environment":null,"policy":null}});
    let fence = json!({"type":"fence","grant":owner});
    let lease = hold_lease(&f, "slot-1");
    assert_eq!(agent(&f, json!({"type":"enable"}))["occupied"], 0);
    assert_eq!(writer(&f, admission.clone()), json!({"Ok":null}));
    // A real handoff owns the shared lease until running has committed.
    assert_eq!(agent(&f, fence.clone())["state"], "start_uncertain");
    assert_eq!(agent(&f, json!({"type":"drain"}))["occupied"], 1);
    drop(lease);
    let paths: Vec<_> = grants
        .iter()
        .map(|g| {
            f.root.join("runner").join(format!(
                "attempt-{}",
                digest(g.key.attempt_id.as_str().as_bytes())
            ))
        })
        .collect();
    for path in &paths {
        std::fs::create_dir(path).unwrap();
    }
    // Stop exactly between the durable withdrawal and cleanup. A delayed
    // supervisor cannot cross the running boundary even with its old count.
    assert_eq!(
        writer(&f, json!({"Fence":[owner,false]})),
        json!({"Ok":null})
    );
    let db = rusqlite::Connection::open(f.root.join("runner/runner.sqlite3")).unwrap();
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM jobs WHERE phase='revoking'",
            [],
            |r| r.get::<_, usize>(0)
        )
        .unwrap(),
        grants.len()
    );
    assert!(writer(&f, json!({"Running":["owner",grants.len()]}))["Err"].is_string());
    assert_eq!(agent(&f, json!({"type":"drain"}))["occupied"], 1);
    std::fs::remove_dir(&paths[0]).unwrap();
    assert_eq!(agent(&f, fence.clone())["type"], "revoked");
    assert!(paths.iter().all(|p| !p.exists()));
    assert_eq!(agent(&f, json!({"type":"enable"}))["occupied"], 0);
    assert_eq!(
        db.query_row("SELECT count(*) FROM revoked", [], |r| r.get::<_, usize>(0))
            .unwrap(),
        grants.len()
    );
    for grant in &grants {
        let mut replay = admission.clone();
        replay["Admit"]["grants"] = json!([grant]);
        assert!(
            writer(&f, replay)["Err"]
                .as_str()
                .unwrap()
                .contains("revoked")
        );
    }
    let (replacement, job) = f.grant("def test_case(): pass\n", "replacement", "slot-1");
    assert_eq!(
        writer(
            &f,
            json!({"Admit":{"grants":[replacement],"job":job,"slots":1,"reserve":0,"environment":null,"policy":null}})
        ),
        json!({"Ok":null})
    );
    assert_eq!(agent(&f, fence)["type"], "revoked");
    assert_eq!(agent(&f, json!({"type":"drain"}))["occupied"], 1);
    assert_eq!(
        agent(&f, json!({"type":"fence","grant":replacement}))["type"],
        "revoked"
    );
    assert_eq!(agent(&f, json!({"type":"drain"}))["occupied"], 0);
}

#[test]
fn abandoned_group_withdraws_all_members_before_reentrant_cleanup_and_drain() {
    interrupted_unit(false);
}
#[test]
fn abandoned_end_copy_cannot_start_or_revoke_a_new_occupancy() {
    interrupted_unit(true);
}
