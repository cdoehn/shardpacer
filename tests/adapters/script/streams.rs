//! Exercise the real submission, SSH, runner cache, ACK and download paths.
//! Set SHARDPACER_TEST_STREAM_MIB=5120 for the 5 GiB variant on a large disk.
mod resume;
use super::{Fixture, Outcome, checked, cli, detail, receipt, script, submit};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::unix::fs::MetadataExt;
use std::path::Path;

const PROGRAM: &str = r#"set -eu
LC_ALL=C tr '\000-\177\200-\377' '\200-\377\000-\177' < "$1" > "$2"
"#;

fn hash(path: &Path) -> String {
    let mut sha = Sha256::new();
    io::copy(&mut File::open(path).unwrap(), &mut sha).unwrap();
    format!("{:x}", sha.finalize())
}

fn input_file(path: &Path, default_mib: u64) -> (String, String, u64) {
    let mib = std::env::var("SHARDPACER_TEST_STREAM_MIB").map_or(default_mib, |v| {
        v.parse::<u64>().expect("positive MiB count")
    });
    assert!((1..=5120).contains(&mib));
    let length = mib.max(default_mib) * 1024 * 1024 + 17;
    let mut file = File::create(path).unwrap();
    let mut source = File::open("/dev/urandom").unwrap().take(length);
    let mut original = Sha256::new();
    let mut changed = Sha256::new();
    let mut buffer = vec![0; 65536];
    loop {
        let n = source.read(&mut buffer).unwrap();
        if n == 0 {
            break;
        }
        let bytes = &mut buffer[..n];
        file.write_all(bytes).unwrap();
        original.update(&*bytes);
        for byte in bytes.iter_mut() {
            *byte ^= 128;
        }
        changed.update(bytes);
    }
    file.sync_all().unwrap();
    let meta = file.metadata().unwrap();
    assert_eq!(meta.len(), length);
    assert!(meta.blocks() * 512 >= length);
    (
        format!("{:x}", original.finalize()),
        format!("{:x}", changed.finalize()),
        length,
    )
}

#[test]
fn streamed_script_output_is_a_cached_input_for_a_new_attempt() {
    let f = Fixture::new(1);
    f.add();
    script(&f, PROGRAM);
    let (source, changed, length) = input_file(&f.root.join("source"), 1);
    let setting = "transfer_buffer_budget";
    assert_eq!(
        cli(&f, &["config", "set", setting, "131071"]).status.code(),
        Some(2)
    );
    checked(cli(&f, &["config", "set", setting, "131072"]));
    let mut attempts = std::collections::BTreeSet::new();
    for (name, input, expected) in [
        ("cold", json!({"file":"source"}), &changed),
        ("warm", json!({"sha256":source}), &changed),
        ("return", json!({"sha256":changed}), &source),
    ] {
        let job = json!({"version":1,"argv":["bash","{code}/run.sh","{inputs}/data","{results}/result"],
            "inputs":{"data":input},"required_results":["result"]});
        let batch = checked(submit(&f, &job, name, false));
        checked(cli(&f, &["batch", "wait", batch.trim()]));
        let (start, out) = receipt(&f, &batch, Outcome::Passed);
        assert!(attempts.insert(start.key.attempt_id));
        let stored = &out.artifacts["results/result"];
        assert_eq!(&stored.sha256, expected);
        assert_eq!(stored.length, length);
        let cached = f.root.join("runner/code-cache/objects").join(expected);
        assert_eq!(hash(&cached), *expected);
        let view = detail(&f, &batch);
        let usage = &view["completion"]["server_transfer_buffers"];
        assert_eq!(usage["peak_bytes"], 131072);
        assert_eq!(usage["reserved_bytes"], 0);
        // Only the initial invocation needs program and input bytes. On
        // reversal, both parties already hold the entire content.
        assert_eq!(usage["sent_bytes"], length + PROGRAM.len() as u64);
        assert_eq!(usage["received_bytes"], length);
        if name == "cold" {
            let path = f.root.join("download");
            checked(cli(
                &f,
                &[
                    "artifact",
                    "get",
                    expected,
                    "--output",
                    path.to_str().unwrap(),
                ],
            ));
            assert_eq!(hash(&path), *expected);
            fs::remove_file(path).unwrap();
        }
        eprintln!("{name} measured {length} bytes each way, {usage}");
    }
}
