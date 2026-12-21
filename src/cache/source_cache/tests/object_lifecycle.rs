use super::*;
use crate::artifacts::parts::PART;
use crate::clean::{Items, Kind, Scope};
use crate::payload::observation::measure;
use crate::runner::{SourceReservation, agent, cache_space};
use std::os::unix::fs::FileExt;

#[test]
fn copies_reuse_one_verification_but_equal_length_corruption_is_detected() {
    let dir = disk_temp();
    let objects = Objects::open(dir.path()).unwrap();
    let path = dir.path().join("input");
    fs::write(&path, b"known").unwrap();
    let (id, import) = measure(|| {
        objects
            .import_input(&mut File::open(&path).unwrap())
            .unwrap()
    });
    assert_eq!(id, digest(b"known"));
    assert_eq!((import.read, import.hashed, import.passes), (5, 5, 1));
    let checkout = dir.path().join("checkout");
    let pack = dir.path().join("pack");
    let (_, copies) = measure(|| {
        let mut dest = File::create(&pack).unwrap();
        dest.write_all(b"prefix:").unwrap();
        assert_eq!(objects.append_to(&id, &mut dest).unwrap(), 5);
        objects.checkout(&id, &checkout, 0o755).unwrap();
    });
    assert_eq!(copies, Default::default());
    assert_eq!(fs::read(&pack).unwrap(), b"prefix:known");
    assert_eq!(fs::read(&checkout).unwrap(), b"known");
    let blob = objects.path(&id).unwrap();
    assert_ne!(
        checkout.metadata().unwrap().ino(),
        blob.metadata().unwrap().ino()
    );
    fs::write(&path, b"wrong").unwrap();
    fs::rename(&path, &blob).unwrap();
    let mut target = tempfile::tempfile().unwrap();
    assert!(matches!(
        objects.append_to(&id, &mut target),
        Err(Error::Conflict(_))
    ));
    assert_eq!(target.metadata().unwrap().len(), 0);
}

#[test]
fn sealed_output_keeps_its_own_link_and_import_does_not_change_existing_aliases() {
    let dir = disk_temp();
    let objects = Objects::open(dir.path()).unwrap();
    let a = dir.path().join("first");
    let b = dir.path().join("second");
    fs::write(&a, b"same").unwrap();
    fs::write(&b, b"same").unwrap();
    let first = objects.seal_output(&a).unwrap();
    let cached = objects.path(&first.sha256).unwrap();
    let (_, counts) = measure(|| objects.require(&first).unwrap());
    assert_eq!(counts, Default::default());
    assert_eq!(
        cached.metadata().unwrap().ino(),
        a.metadata().unwrap().ino()
    );
    assert_eq!(objects.seal_output(&b).unwrap(), first);
    assert_eq!(
        cached.metadata().unwrap().ino(),
        b.metadata().unwrap().ino()
    );
    fs::remove_file(cached).unwrap();
    assert_eq!(fs::read(&a).unwrap(), b"same");
    assert_eq!(fs::read(&b).unwrap(), b"same");
    let outside = dir.path().join("original");
    let result = dir.path().join("linked");
    fs::write(&outside, b"linked").unwrap();
    let mode = outside.metadata().unwrap().mode();
    fs::hard_link(&outside, &result).unwrap();
    let linked = objects.seal_output(&result).unwrap();
    assert_eq!(outside.metadata().unwrap().mode(), mode);
    fs::write(outside, b"edited").unwrap();
    objects.require(&linked).unwrap();
    assert_eq!(linked.sha256, digest(b"linked"));
}

#[test]
fn space_charges_the_checkout_and_reserve_but_only_missing_allocation_for_resume() {
    let root = disk_temp();
    let repo = root.path().join("repo");
    fs::create_dir(&repo).unwrap();
    fs::write(repo.join("data"), b"input").unwrap();
    let mut snapshot =
        crate::snapshot::capture(&root.path().join("packs"), &repo, "WORKTREE").unwrap();
    let member = snapshot.manifest.files.get_mut("data").unwrap();
    let n = (5_u64 << 30) + 17;
    member.length = n;
    let hash = member.digest.clone();
    let objects = Objects::open(root.path()).unwrap();
    let dir = root.path().join("objects/.incoming");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{hash}-{n}.data"));
    let file = File::create(&path).unwrap();
    file.set_len(n).unwrap();
    file.write_all_at(&[3; 4096], 1 << 32).unwrap();
    file.sync_all().unwrap();
    let allocated = file.metadata().unwrap().blocks() * 512;
    assert!((4096..n).contains(&allocated));
    let reserve = 10_000_000_000;
    let demand = |parts| {
        missing_objects(&snapshot, &objects, n, parts, reserve)
            .unwrap()
            .space
    };
    assert_eq!(demand(false), 2 * n + reserve);
    assert_eq!(demand(true), 2 * n + reserve - allocated);
    fs::remove_file(&path).unwrap();
    assert_eq!(demand(true), 2 * n + reserve);
}

#[test]
fn negotiated_reserve_rejects_before_requesting_payload_or_building_a_checkout() {
    let root = disk_temp();
    let repo = root.path().join("repo");
    fs::create_dir(&repo).unwrap();
    fs::write(repo.join("data"), b"input").unwrap();
    let snapshot = crate::snapshot::capture(&root.path().join("packs"), &repo, "WORKTREE").unwrap();
    let input = serde_json::to_vec(&snapshot).unwrap();
    let mut reply = Vec::new();
    let err = receive_wire(
        root.path(),
        &snapshot.id,
        input.len() as u64,
        5,
        SourceWire {
            reservation: None,
            packet_limit: Some(1024),
            parts: true,
            reserve: u64::MAX,
            input: &mut input.as_slice(),
        },
        &mut reply,
    )
    .unwrap_err();
    assert!(
        matches!(err,Error::Conflict(ref msg) if msg=="disk_reserve"),
        "{err}"
    );
    let mut bytes = reply.as_slice();
    assert!(matches!(
        protocol::read(&mut bytes).unwrap(),
        Some(AgentReply::SendManifest)
    ));
    assert!(bytes.is_empty());
    assert!(!tree(root.path(), &snapshot.id).unwrap().exists());
}

fn staged(dir: &Path) -> (String, PathBuf, PathBuf) {
    let dir = dir.join("code-cache/objects/.incoming");
    fs::create_dir_all(&dir).unwrap();
    let hash = digest(b"unfinished");
    let stem = dir.join(format!("{hash}-{}", PART + 17));
    let payload = stem.with_extension("data");
    let journal = stem.with_extension("sha256");
    fs::write(&payload, b"unfinished").unwrap();
    fs::write(&journal, hash.as_bytes()).unwrap();
    (hash, payload, journal)
}

fn clean_candidates(root: &Path, db: &rusqlite::Connection) -> Items {
    let mut items = Items::default();
    let scope = Scope {
        kind: Kind::Cache,
        all: true,
        batch: None,
        test_id: None,
        source: None,
        runner: None,
        before_ms: None,
        before_roundup_ns: 0,
    };
    cache_space::clean_inventory(root, db, &scope, &mut items).unwrap();
    items
}

#[test]
fn unfinished_data_survives_reconnect_and_only_the_frozen_unclaimed_pair_is_cleaned() {
    let root = disk_temp();
    let root = root.path();
    let (hash, file, journal) = staged(root);
    let sibling = journal.with_extension("notes");
    fs::write(&sibling, b"foreign").unwrap();
    let unrelated = file.parent().unwrap().join("unrelated.data");
    fs::write(&unrelated, b"also foreign").unwrap();
    let mut db = agent::database(root).unwrap();
    let initial = clean_candidates(root, &db);
    assert_eq!(initial.objects.len(), 1);
    let reservation = SourceReservation {
        token: "e".repeat(32),
        release: vec![],
    };
    let id = SnapshotId::try_from(digest(b"snapshot")).unwrap();
    cache_space::reserve(&mut db, &id, &reservation).unwrap();
    let claim = cache_space::claim_parts(root, &reservation.token, std::iter::once(&hash)).unwrap();
    drop(db);
    let mut db = agent::database(root).unwrap();
    assert!(clean_candidates(root, &db).objects.is_empty());
    assert_eq!(
        cache_space::clean_frozen(root, &db, &initial)
            .unwrap()
            .protected,
        1
    );
    assert_eq!(
        cache_space::reclaim_with(root, &db, 1, || Ok(0)).unwrap(),
        0
    );
    assert!(file.exists() && journal.exists() && claim.exists());
    cache_space::release(&mut db, &[reservation.token]).unwrap();
    let gate = cache_space::transfer(root).unwrap();
    assert_eq!(
        cache_space::clean_frozen(root, &db, &initial)
            .unwrap()
            .protected,
        1
    );
    drop(gate);
    let replacement = file.with_extension("replacement");
    fs::write(&replacement, b"new").unwrap();
    fs::rename(replacement, &file).unwrap();
    assert_eq!(
        cache_space::clean_frozen(root, &db, &initial)
            .unwrap()
            .protected,
        1
    );
    assert!(file.exists() && journal.exists() && !claim.exists());
    let latest = clean_candidates(root, &db);
    assert_eq!(
        cache_space::clean_frozen(root, &db, &latest)
            .unwrap()
            .removed,
        1
    );
    assert!(!file.exists() && !journal.exists());
    assert!(sibling.exists() && unrelated.exists());
}

#[test]
fn reclaim_skips_demand_and_foreign_aliases_then_rechecks_space_after_one_pair() {
    let root = disk_temp();
    let root = root.path();
    let (hash, file, journal) = staged(root);
    let db = agent::database(root).unwrap();
    let claim = cache_space::demand(root, std::iter::once(&hash)).unwrap();
    let reclaim =
        || cache_space::reclaim_with(root, &db, 1, || Ok(u64::from(!file.exists()))).unwrap();
    assert_eq!(reclaim(), 0);
    drop(claim);
    let alias = root.join("user-copy");
    fs::hard_link(&file, &alias).unwrap();
    assert_eq!(reclaim(), 0);
    fs::remove_file(&alias).unwrap();
    fs::rename(&journal, &alias).unwrap();
    symlink(&alias, &journal).unwrap();
    assert_eq!(reclaim(), 0);
    fs::remove_file(&journal).unwrap();
    assert_eq!(reclaim(), 1);
    assert!(!file.exists() && alias.is_file());
}
