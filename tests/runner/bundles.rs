use crate::{
    Fixture, binary,
    collection::{await_value, checked, command, database},
};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn config(f: &Fixture, args: &[&str]) -> Output {
    Command::new(binary())
        .arg("--server")
        .arg(&f.socket)
        .arg("config")
        .args(args)
        .output()
        .unwrap()
}

fn run(f: &Fixture, repo: &Path, args: &[&str]) -> Vec<usize> {
    let python =
        std::env::var("SHARDPACER_TEST_PYTEST").unwrap_or_else(|_| "/usr/bin/python3".into());
    let id = checked(
        command(f, repo, &python, &["batch", "submit"])
            .arg("--all")
            .args(args)
            .output()
            .unwrap(),
    );
    checked(
        Command::new(binary())
            .arg("--server")
            .arg(&f.socket)
            .args(["batch", "wait", id.trim()])
            .output()
            .unwrap(),
    );
    await_value(f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    let db = database(f);
    let mut query=db.prepare("SELECT count(*) FROM attempts a JOIN winners w USING(attempt_id) JOIN results r USING(attempt_id)
        WHERE a.batch_id=? AND json_extract(r.delivery,'$.outcome')='passed'
        GROUP BY json_extract(a.start,'$.occupancy_id') ORDER BY min(a.rowid)").unwrap();
    query
        .query_map([id.trim()], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

#[test]
fn independent_measured_items_share_one_real_process_until_disabled() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    fs::write(
        repo.join("test_items.py"),
        "import pytest\n@pytest.mark.parametrize('i',range(4))\ndef test_item(i): assert i<4\n",
    )
    .unwrap();
    assert_eq!(run(&f, &repo, &[]), [1, 1, 1, 1]);
    assert_eq!(run(&f, &repo, &[]), [4]);
    checked(config(&f, &["set", "bundle_max_tests", "1"]));
    assert_eq!(run(&f, &repo, &[]), [1, 1, 1, 1]);
    assert_eq!(run(&f, &repo, &["--single-session"]), [4]);
}
