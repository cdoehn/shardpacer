use super::{
    Fixture, binary,
    collection::{checked, command, database},
};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::process::Command;
use std::time::{Duration, Instant};

#[test]
fn two_ssh_slots_share_the_verified_source_and_keep_private_writes() {
    let f = Fixture::new(2);
    f.add();
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    fs::write(repo.join("shared.txt"), b"unchanged").unwrap();
    fs::write(
        repo.join("test_cache.py"),
        r#"import os, time
from pathlib import Path
import pytest
@pytest.mark.parametrize('value', ['eins', 'zwei'])
def test_private(value):
    out = Path(os.environ['SHARDPACER_ARTIFACTS'])
    shared = Path('shared.txt')
    assert shared.read_bytes() == b'unchanged'
    shared.write_text(value)
    (out / 'ready').write_text(value)
    end = time.monotonic() + 30
    while not (out / 'go').exists():
        assert time.monotonic() < end
        time.sleep(0.01)
    assert shared.read_text() == value
"#,
    )
    .unwrap();
    let python =
        std::env::var("SHARDPACER_TEST_PYTEST").unwrap_or_else(|_| "/usr/bin/python3".into());
    let runner = f.root.join("runner");
    let db = database(&f);
    let mut previous = None;
    for _ in 0..2 {
        let batch = checked(
            command(&f, &repo, &python, &["batch", "submit"])
                .arg("--all")
                .output()
                .unwrap(),
        )
        .trim()
        .to_owned();
        if let Some(old) = previous.replace(batch.clone()) {
            assert_ne!(old, batch);
        }
        let end = Instant::now() + Duration::from_secs(20);
        let areas = loop {
            let live = fs::read_dir(&runner)
                .unwrap()
                .filter_map(|ent| {
                    let p = ent.unwrap().path();
                    (p.join("artifacts/ready").is_file() && !p.join("artifacts/go").exists())
                        .then_some(p)
                })
                .collect::<Vec<_>>();
            if live.len() == 2 {
                break live;
            }
            assert!(
                Instant::now() < end,
                "two private workers did not reach the barrier"
            );
            std::thread::sleep(Duration::from_millis(10));
        };
        let mut values = Vec::new();
        for p in &areas {
            assert!(
                !p.join("source").exists(),
                "unexpected per-worker source copy"
            );
            let value = fs::read_to_string(p.join("artifacts/ready")).unwrap();
            assert_eq!(
                fs::read_to_string(p.join("upper/shared.txt")).unwrap(),
                value
            );
            values.push(value);
        }
        values.sort();
        assert_eq!(values, ["eins", "zwei"]);
        let snapshots = fs::read_dir(runner.join("code-cache/snapshots"))
            .unwrap()
            .collect::<std::io::Result<Vec<_>>>()
            .unwrap();
        assert_eq!(snapshots.len(), 1);
        let shared = snapshots[0].path().join("tree/shared.txt");
        assert_eq!(fs::read(&shared).unwrap(), b"unchanged");
        let object = runner
            .join("code-cache/objects")
            .join(shardpacer::domain::digest(b"unchanged"));
        assert_eq!(
            fs::metadata(&shared).unwrap().ino(),
            fs::metadata(object).unwrap().ino()
        );
        for p in areas {
            fs::write(p.join("artifacts/go"), b"").unwrap();
        }
        checked(
            Command::new(binary())
                .arg("--server")
                .arg(&f.socket)
                .args(["batch", "wait", &batch])
                .output()
                .unwrap(),
        );
        let (workers,winners):(usize,usize)=db.query_row("SELECT count(DISTINCT json_extract(a.start,'$.worker_id')),count(*) FROM winners w JOIN attempts a USING(attempt_id) WHERE w.batch_id=?",[&batch],|r|Ok((r.get(0)?,r.get(1)?))).unwrap();
        assert_eq!((workers, winners), (2, 2));
    }
    assert_eq!(fs::read(repo.join("shared.txt")).unwrap(), b"unchanged");
}
