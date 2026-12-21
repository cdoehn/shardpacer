//! A real SSH agent disconnects twice and loses the release reply. This
//! exercises scheduling before a grant, delivery after exit and ACK replay.
use super::{Fixture, Outcome, PROGRAM, checked, cli, detail, input_file, receipt, script, submit};
use crate::{binary, collection::database};
use serde_json::{Value, json};
use std::fs;
use std::net::TcpListener;
use std::os::unix::fs::{FileExt, PermissionsExt};
use std::path::Path;
use std::time::{Duration, Instant};

const PART: u64 = 16 << 20;

fn wait(condition: impl Fn() -> bool, end: Instant) {
    while !condition() {
        assert!(Instant::now() < end, "transfer deadline elapsed");
        std::thread::sleep(Duration::from_millis(25));
    }
}

fn damage(objects: &Path, hash: &str, length: u64, cut: u64) {
    assert!(!objects.join(hash).exists());
    let base = objects.join(".incoming").join(format!("{hash}-{length}"));
    let data = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(base.with_extension("data"))
        .unwrap();
    assert_eq!(data.metadata().unwrap().len(), cut);
    assert_eq!(
        fs::metadata(base.with_extension("sha256")).unwrap().len(),
        cut / PART * 64
    );
    let offset = cut - PART + 7;
    let mut b = [0];
    data.read_exact_at(&mut b, offset).unwrap();
    data.write_all_at(&[b[0] ^ 0xff], offset).unwrap();
    data.sync_all().unwrap();
}

fn clean(f: &Fixture, request: &str) {
    let mut job: Value = serde_json::from_str(&checked(cli(
        f,
        &[
            "--json",
            "clean",
            "cache",
            "--runner",
            "fixture",
            "--apply",
            "--request-id",
            request,
        ],
    )))
    .unwrap();
    let end = Instant::now() + Duration::from_secs(30);
    while job["state"] == "pending" {
        assert!(Instant::now() < end, "{job}");
        std::thread::sleep(Duration::from_millis(50));
        job = serde_json::from_str(&checked(cli(
            f,
            &["--json", "clean", "status", job["id"].as_str().unwrap()],
        )))
        .unwrap();
    }
    assert_eq!(job["state"], "completed", "{job}");
}

fn install_relay(f: &mut Fixture, cut: u64) {
    fs::write(f.root.join("stop-offset"), cut.to_string()).unwrap();
    fs::write(f.root.join("program"), binary()).unwrap();
    let proxy = f.root.join("interrupt");
    fs::write(
        &proxy,
        include_bytes!("../../../fixtures/interrupt_parts.py"),
    )
    .unwrap();
    fs::set_permissions(&proxy, fs::Permissions::from_mode(0o700)).unwrap();
    f.registration.binary = proxy.to_str().unwrap().to_string();
    f.add();
}

#[test]
fn lost_offer_manifest_and_small_source_receipts_reuse_the_original_submission() {
    let mut f = Fixture::new(1);
    fs::write(f.root.join("intercept-source"), []).unwrap();
    install_relay(&mut f, u64::MAX);
    script(
        &f,
        "set -eu
printf done > \"$1\"",
    );
    let job = json!({"version":1,"argv":["bash","{code}/run.sh","{results}/result"],
        "inputs":{},"required_results":["result"]});
    let batch = checked(submit(&f, &job, "retry-source", false));
    let (_, finish) = receipt(&f, &batch, Outcome::Passed);
    assert_eq!(
        finish.artifacts["results/result"].sha256,
        shardpacer::domain::digest(b"done")
    );
    for phase in ["send_manifest", "missing_packets", "source"] {
        assert!(f.root.join(format!("cut-{phase}")).is_file(), "{phase}");
    }
    let db = database(&f);
    assert_eq!(
        db.query_row("SELECT count(*) FROM attempts", [], |row| row
            .get::<_, usize>(0))
            .unwrap(),
        1
    );
}

#[test]
fn reconnect_repairs_only_bad_and_missing_ranges_and_replays_one_receipt() {
    let mut f = Fixture::new(1);
    let starts = TcpListener::bind("127.0.0.1:0").unwrap();
    let (source, changed, length) = input_file(&f.root.join("source"), 33);
    let cut = if length > 258 * PART {
        258 * PART
    } else {
        2 * PART
    };
    install_relay(&mut f, cut);
    script(
        &f,
        &format!(
            "echo entered >/dev/tcp/127.0.0.1/{} || exit 4\n{PROGRAM}",
            starts.local_addr().unwrap().port()
        ),
    );
    let job = json!({"version":1,"argv":["bash","{code}/run.sh","{inputs}/data","{results}/result"],
        "inputs":{"data":{"file":"source"}},"required_results":["result"]});
    let batch = checked(submit(&f, &job, "recover", false));
    let end = Instant::now() + Duration::from_secs(if length > 1 << 30 { 2400 } else { 180 });
    let db = database(&f);
    let count = |sql| db.query_row(sql, [], |r| r.get::<_, usize>(0)).unwrap();
    let cache = f.root.join("runner/code-cache/objects");
    let store = f.root.join("controller/objects");
    for (name, objects, digest) in [("input", &cache, &source), ("output", &store, &changed)] {
        wait(|| f.root.join(format!("cut-{name}")).exists(), end);
        assert_eq!(count("SELECT count(*) FROM results"), 0);
        assert_eq!(
            count("SELECT count(*) FROM attempts"),
            usize::from(name == "output")
        );
        damage(objects, digest, length, cut);
        clean(&f, name);
        if name == "output" {
            assert!(cache.join(&source).is_file());
            assert!(cache.join(&changed).is_file());
        }
        fs::write(f.root.join(format!("resume-{name}")), []).unwrap();
    }
    wait(
        || {
            f.root.join("cut-ack").exists()
                && count("SELECT count(*) FROM runner_bookings WHERE active=1") == 0
        },
        end,
    );
    let (_, finish) = receipt(&f, &batch, Outcome::Passed);
    assert_eq!(finish.artifacts["results/result"].sha256, changed);
    assert_eq!(super::hash(&store.join(&changed)), changed);
    assert_eq!(count("SELECT count(*) FROM attempts"), 1);
    assert_eq!(count("SELECT count(*) FROM results"), 1);
    assert_eq!(count("SELECT count(*) FROM batch_terminal"), 1);
    starts.set_nonblocking(true).unwrap();
    starts.accept().expect("script never entered");
    assert_eq!(
        starts.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    let mut expected = String::new();
    for offset in (0..length).step_by(PART as usize) {
        let range = format!("{offset} {}\n", PART.min(length - offset));
        expected.push_str(&range);
        if offset == cut - PART {
            expected.push_str(&range);
        }
    }
    for dir in ["input", "output"] {
        assert_eq!(
            fs::read_to_string(f.root.join(format!("{dir}.ranges"))).unwrap(),
            expected
        );
    }
    let status = detail(&f, &batch);
    let usage = &status["completion"]["server_transfer_buffers"];
    assert_eq!(usage["received_bytes"], length + PART);
    assert_eq!(usage["reserved_bytes"], 0);
}
