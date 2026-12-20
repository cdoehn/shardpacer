use crate::{
    Fixture,
    collection::await_value,
    learning::{attach, run_batch},
    planning::{cli, python},
};
use shardpacer::{monitor::Reader, runner::transport::RunnerView};
use std::{
    fs,
    time::{Duration, Instant},
};

fn sample(reader: &mut Reader, id: &str, accept: impl Fn(&RunnerView) -> bool) -> RunnerView {
    let end = Instant::now() + Duration::from_secs(12);
    loop {
        let status = reader.receive().unwrap();
        if let Some(h) = status
            .hosts
            .iter()
            .find(|h| h.host.as_str() == id && h.resources.is_some() && accept(h))
        {
            return h.clone();
        }
        assert!(Instant::now() < end, "{:?}", status.hosts);
    }
}
#[test]
fn monitor_accounts_for_cold_warm_and_changed_source_on_the_owning_ssh_host() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    let test = b"import helper\ndef test_value(): assert helper.answer == 42\n";
    let old = b"answer = 42\n";
    let changed = b"answer = 6 * 7\n";
    fs::write(repo.join("test_example.py"), test).unwrap();
    fs::write(repo.join("helper.py"), old).unwrap();
    // A connected reader that stops after the first frame must not keep
    // starting SSH probes. Inspect the cached frame with a second client.
    let mut passive = Reader::connect(&f.socket).unwrap();
    passive
        .set_read_timeout(Some(Duration::from_secs(8)))
        .unwrap();
    passive.receive().unwrap();
    std::thread::sleep(shardpacer::monitor::INTERVAL * 4);
    let mut observer = Reader::connect(&f.socket).unwrap();
    observer
        .set_read_timeout(Some(Duration::from_secs(8)))
        .unwrap();
    let view = observer.receive().unwrap();
    let host = view
        .hosts
        .iter()
        .find(|h| h.host.as_str() == "fixture")
        .unwrap();
    assert!(
        host.resources.is_none() && host.observation_error.is_none(),
        "passive monitor triggered SSH probes: {host:?}"
    );

    let mut version = view.version;
    for _ in 0..4 {
        let next = observer.overview().unwrap();
        assert!(next.version > version);
        version = next.version;
        let h = next
            .hosts
            .iter()
            .find(|h| h.host.as_str() == "fixture")
            .unwrap();
        assert!(
            h.resources.is_none() && h.observation_error.is_none(),
            "overview triggered SSH probes: {h:?}"
        );
    }
    let initial = sample(&mut observer, "fixture", |_| true);
    assert_eq!(initial.min_free_disk_bytes, 10_000_000_000);
    assert_ne!(initial.packet_limit_bytes, initial.min_free_disk_bytes);
    assert!(initial.controller);
    assert!(initial.last_ack_unix_ms.is_none());
    assert!(
        initial
            .resources
            .as_ref()
            .unwrap()
            .resources
            .cpu_threads
            .is_some_and(|n| n > 0)
    );
    let primary = |reader: &mut Reader| {
        await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
        let db = rusqlite::Connection::open(f.root.join("runner/runner.sqlite3")).unwrap();
        let ledger:(u64,u64,u64,u64)=db.query_row("SELECT transferred,reused,hits,misses FROM source_cache_bytes JOIN source_cache_counts USING(id)",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).unwrap();
        let h = sample(reader, "fixture", |v| {
            let r = &v.resources.as_ref().unwrap().resources;
            let c = &r.code_cache;
            v.last_ack_unix_ms.is_some()
                && v.active_tests.is_empty()
                && (c.transferred_bytes, c.saved_ssh_bytes, c.hits, c.misses) == ledger
                && r.workspace_bytes == 0
                && r.unacknowledged_results == 0
        });
        let r = h.resources.unwrap().resources;
        assert!(r.available_ram_bytes.is_some_and(|n| n > 0) && r.free_disk_bytes > 0);
        assert_eq!(r.unacknowledged_required_bytes, 0);
        assert!(
            r.database
                .location
                .as_deref()
                .is_some_and(|p| p.ends_with("/runner.sqlite3"))
        );
        r
    };
    run_batch(&f, &repo, &python());
    let cold = primary(&mut observer);
    let all = (old.len() + test.len()) as u64;
    assert_eq!(cold.code_cache.transferred_bytes, all);
    assert_eq!(cold.code_cache.bytes, 2 * all);
    assert_eq!(cold.code_cache.misses, 2);
    run_batch(&f, &repo, &python());
    let warm = primary(&mut observer);
    assert_eq!(
        warm.code_cache.transferred_bytes,
        cold.code_cache.transferred_bytes
    );
    assert!(warm.code_cache.saved_ssh_bytes >= cold.code_cache.saved_ssh_bytes + all);
    assert!(
        warm.code_cache.hits >= cold.code_cache.hits + 2 && warm.bytecode.hits > cold.bytecode.hits
    );
    fs::write(repo.join("helper.py"), changed).unwrap();
    let batch = run_batch(&f, &repo, &python());
    let updated = primary(&mut observer);
    assert_eq!(
        updated.code_cache.transferred_bytes - warm.code_cache.transferred_bytes,
        changed.len() as u64
    );
    assert_eq!(updated.code_cache.misses - warm.code_cache.misses, 1);
    assert!(
        updated.code_cache.saved_ssh_bytes >= warm.code_cache.saved_ssh_bytes + test.len() as u64
    );
    let query = shardpacer::monitor::PageRequest {
        batch: batch.try_into().unwrap(),
        offset: 0,
        limit: 1,
    };
    let coverage = |reader: &mut Reader| {
        reader
            .page(Some(&query))
            .unwrap()
            .detail
            .unwrap()
            .tests
            .remove(0)
    };
    let known = coverage(&mut observer);
    assert!(known.coverage_known && known.measured_hosts == ["fixture"]);
    cli(
        &f,
        &[
            "runner",
            "set-performance",
            "fixture",
            "--worker",
            "worker-1",
            "--profile",
            "new-class",
        ],
    );
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        observer.receive().unwrap();
        let next = coverage(&mut observer);
        if next.coverage_known && next.measured_hosts.is_empty() {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "obsolete class counted toward coverage: {next:?}"
        );
    }
    drop(observer);
    drop(passive);
    f.stop_controller();
    f.start_controller();
    let mut observer = Reader::connect(&f.socket).unwrap();
    observer
        .set_read_timeout(Some(Duration::from_secs(8)))
        .unwrap();
    let restored = sample(&mut observer, "fixture", |h| h.controller);
    assert!(restored.last_ack_unix_ms.is_none() && restored.active_tests.is_empty());
    assert_eq!(
        restored.resources.unwrap().resources.code_cache.bytes,
        updated.code_cache.bytes
    );
    let second = Fixture::new(1);
    attach(&f, &second, "second");
    let other = sample(&mut observer, "second", |_| true)
        .resources
        .unwrap()
        .resources;
    assert_eq!(other.code_cache.transferred_bytes, 0);
    assert_eq!(other.code_cache.bytes, 0);
    eprintln!(
        "Kalt {} B, warm +0 B, geänderter Helfer +{} B, zweiter Runner 0 B",
        all,
        changed.len()
    );
}
