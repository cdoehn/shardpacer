use super::*;
use std::time::{Duration, Instant};

fn output(c: &Controller, args: &[&str]) -> Value {
    serde_json::from_slice(&c.cli(args)).unwrap()
}
fn complete(c: &Controller, id: &str) -> Value {
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        let out = c.cmd(&["clean", "status", id]);
        if out.status.success() {
            let status: Value = serde_json::from_slice(&out.stdout).unwrap();
            assert_ne!(status["state"], "failed", "{status}");
            if status["state"] == "completed" {
                return status;
            }
        }
        assert!(Instant::now() < deadline, "cleanup did not complete");
        std::thread::sleep(Duration::from_millis(10));
    }
}
#[test]
fn cancel_and_last_receipt_keep_the_first_persisted_exit_on_both_clients() {
    for cancel_first in [true, false] {
        let c = Controller::new();
        let g = register(&c, 1);
        let id = g.key.batch_id.as_str();
        assert!(matches!(
            c.call(Request::RequestStart(g.clone())),
            Reply::Start(_)
        ));
        let blob = b"late\0bytes";
        let obj = Artifact {
            sha256: digest(blob),
            length: blob.len() as u64,
        };
        assert!(matches!(c.upload(&obj, blob), Reply::ArtifactStored(_)));
        if cancel_first {
            assert_eq!(c.cmd(&["batch", "cancel", id]).status.code(), Some(4));
        }
        let finish = result(&g, obj);
        assert!(matches!(c.call(Request::Result(finish)), Reply::Ack(_)));
        let code = if cancel_first { 4 } else { 0 };
        assert_eq!(c.cmd(&["batch", "cancel", id]).status.code(), Some(code));
        c.cli(&["server", "stop"]);
        c.cli(&["server", "start"]);
        assert_eq!(c.cmd(&["batch", "wait", id]).status.code(), Some(code));
        assert_eq!(
            output(&c, &["attempt", "logs", g.key.attempt_id.as_str()])["logs"]["stdout"]["length"],
            blob.len()
        );
    }
}

#[test]
fn reset_refuses_active_batches_then_retains_only_its_receipt_and_fences_old_deliveries() {
    let c = Controller::new();
    let g = register(&c, 1);
    let id = g.key.batch_id.as_str();
    assert_eq!(
        c.cmd(&["clean", "reset", "--all", "--apply"]).status.code(),
        Some(2)
    );
    assert!(matches!(
        c.call(Request::RequestStart(g.clone())),
        Reply::Start(_)
    ));
    let blob = b"old generation";
    let obj = Artifact {
        sha256: digest(blob),
        length: blob.len() as u64,
    };
    assert!(matches!(c.upload(&obj, blob), Reply::ArtifactStored(_)));
    let delivery = result(&g, obj.clone());
    assert!(matches!(
        c.call(Request::Result(delivery.clone())),
        Reply::Ack(_)
    ));
    assert_eq!(c.cmd(&["batch", "wait", id]).status.code(), Some(0));
    let sentinel = c.dir.path().join("personal.txt");
    std::fs::write(&sentinel, b"untouched").unwrap();
    let pending = c.dir.path().join("objects/.incoming");
    std::fs::create_dir_all(&pending).unwrap();
    let key = format!("{}-{}", digest(b"unfinished"), (5_u64 << 30) + 17);
    let partial = pending.join(&key).with_extension("data");
    let hashes = pending.join(&key).with_extension("sha256");
    let note = pending.join(&key).with_extension("notes");
    for path in [&partial, &hashes, &note] {
        std::fs::write(path, b"left over").unwrap();
    }
    let args = [
        "clean",
        "reset",
        "--all",
        "--apply",
        "--request-id",
        "new-generation",
    ];
    let job = output(&c, &args)["id"].as_str().unwrap().to_owned();
    complete(&c, &job);
    let deadline = Instant::now() + Duration::from_secs(5);
    while !c
        .cmd(&["config", "get", "prefetch_enabled"])
        .status
        .success()
    {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(output(&c, &args)["id"], job);
    assert_eq!(
        output(&c, &["batch", "list"])["batches"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    assert!(matches!(
        c.call(Request::Result(delivery)),
        Reply::Error { .. }
    ));
    assert!(matches!(
        c.call(Request::RequestStart(g)),
        Reply::Error { .. }
    ));
    assert!(matches!(c.upload(&obj, blob), Reply::Error { .. }));
    assert!(!partial.exists() && !hashes.exists());
    assert_eq!(std::fs::read(note).unwrap(), b"left over");
    assert_eq!(std::fs::read(sentinel).unwrap(), b"untouched");
}

#[test]
fn help_is_offline_and_uses_the_same_content_for_tty_pipe_and_no_color() {
    let binary = test_binary();
    let empty = tempfile::tempdir().unwrap();
    for (args, needle) in [
        (vec!["--help"], "clean"),
        (vec!["clean", "-h"], "timings"),
        (vec!["clean", "timings", "--help"], "--apply"),
    ] {
        let o = Command::new(&binary)
            .env("SHARDPACER_STATE_DIR", empty.path())
            .args(args)
            .output()
            .unwrap();
        assert!(o.status.success());
        let help = String::from_utf8(o.stdout).unwrap();
        assert!(
            help.contains(needle)
                && help.contains("Examples")
                && help.contains("Usage")
                && help.contains("Prerequisites, effects and results")
                && help.contains("4  Confirmed")
        );
        assert!(!help.contains('\x1b'));
    }
    for (line, no_colour, expected) in [
        ("exec \"$SP_HELP_BINARY\" clean timings --help", false, true),
        (
            "exec \"$SP_HELP_BINARY\" clean timings --help --no-color",
            false,
            false,
        ),
        ("exec \"$SP_HELP_BINARY\" clean timings --help", true, false),
    ] {
        let mut tty = Command::new("script");
        tty.env("SP_HELP_BINARY", &binary)
            .env("SHARDPACER_STATE_DIR", empty.path())
            .env("TERM", "xterm-256color")
            .env_remove("CI")
            .env_remove("NO_COLOR")
            .env_remove("CLICOLOR")
            .env_remove("CLICOLOR_FORCE");
        if no_colour {
            tty.env("NO_COLOR", "");
        }
        let o = tty.args(["-qec", line, "/dev/null"]).output().unwrap();
        assert!(o.status.success());
        let help = String::from_utf8(o.stdout).unwrap();
        assert_eq!(help.contains("\x1b["), expected);
        if expected {
            for rgb in [
                "255;204;136",
                "195;203;255",
                "165;229;224",
                "168;132;155",
                "208;177;194",
            ] {
                assert!(help.contains(rgb));
            }
        }
        assert!(help.contains("shardpacer clean timings --all"));
    }
    assert!(empty.path().read_dir().unwrap().next().is_none());
}

#[test]
fn selective_cleanup_preserves_shared_bytes_and_replay_cannot_restore_cleaned_rows() {
    let c = Controller::new();
    let data = b"shared binary\0";
    let obj = Artifact {
        sha256: digest(data),
        length: data.len() as u64,
    };
    let mut grants = Vec::new();
    for index in 0..2 {
        let mut grant = register(&c, 1);
        grant.key.attempt_id = format!("attempt-clean-{index}").try_into().unwrap();
        assert!(matches!(
            c.call(Request::RequestStart(grant.clone())),
            Reply::Start(_)
        ));
        assert!(matches!(c.upload(&obj, data), Reply::ArtifactStored(_)));
        let delivery = result(&grant, obj.clone());
        assert!(matches!(c.call(Request::Result(delivery)), Reply::Ack(_)));
        grants.push(grant);
    }
    let a = &grants[0];
    let b = &grants[1];
    let filters = [
        "clean",
        "tests",
        "--batch",
        a.key.batch_id.as_str(),
        "--test-id",
        a.key.test_id.as_str(),
        "--apply",
    ];
    let job = output(&c, &filters);
    complete(&c, job["id"].as_str().unwrap());
    assert_eq!(
        output(&c, &["attempt", "logs", a.key.attempt_id.as_str()])["type"],
        "cleaned_details"
    );
    let received = output(&c, &["attempt", "artifacts", b.key.attempt_id.as_str()]);
    assert_eq!(received["artifacts"]["stdout"]["sha256"], obj.sha256);
    let path = c.dir.path().join("download");
    c.cli(&[
        "artifact",
        "get",
        &obj.sha256,
        "--output",
        path.to_str().unwrap(),
    ]);
    assert_eq!(std::fs::read(&path).unwrap(), data);
    let times = output(
        &c,
        &[
            "clean",
            "timings",
            "--batch",
            a.key.batch_id.as_str(),
            "--apply",
        ],
    );
    complete(&c, times["id"].as_str().unwrap());
    assert!(matches!(
        c.call(Request::Result(result(a, obj.clone()))),
        Reply::Ack(_)
    ));
    let db = rusqlite::Connection::open(c.dir.path().join("shardpacer.sqlite3")).unwrap();
    assert_eq!(
        db.query_row("SELECT count(*) FROM timings", [], |r| r.get::<_, usize>(0))
            .unwrap(),
        1
    );
    let done = output(
        &c,
        &[
            "clean",
            "tests",
            "--batch",
            b.key.batch_id.as_str(),
            "--apply",
        ],
    );
    complete(&c, done["id"].as_str().unwrap());
    assert!(matches!(
        c.call(Request::Result(result(b, obj.clone()))),
        Reply::Ack(_)
    ));
    let bad = c.cmd(&[
        "artifact",
        "get",
        &obj.sha256,
        "--output",
        path.to_str().unwrap(),
    ]);
    assert_eq!(bad.status.code(), Some(2));
    assert_eq!(std::fs::read(&path).unwrap(), data);
    assert!(matches!(
        c.call(Request::Result(Finish {
            outcome: Outcome::Failed,
            ..result(b, obj)
        })),
        Reply::Error { .. }
    ));
}
#[test]
fn clean_rejects_empty_conflicting_and_non_utc_scopes_before_admission() {
    let c = Controller::new();
    for args in [
        vec!["clean", "timings"],
        vec!["clean", "tests", "--all", "--batch", "b"],
        vec!["clean", "cache", "--batch", "b"],
        vec!["clean", "cache", "--test-id", "t"],
        vec!["clean", "tests", "--before", "2026-03-99T12:30:00Z"],
        vec!["clean", "timings", "--before", "2026-03-22T12:30:00+02:00"],
        vec!["clean", "reset"],
        vec!["clean", "reset", "--all", "--runner", "r"],
        vec!["clean", "tests", "--all", "--request-id", "p"],
    ] {
        assert_eq!(c.cmd(&args).status.code(), Some(2), "{args:?}");
    }
    assert_eq!(
        output(
            &c,
            &[
                "clean",
                "timings",
                "--before",
                "2026-03-22T12:30:00.000001Z"
            ]
        )["state"],
        "preview"
    );
    let db = rusqlite::Connection::open(c.dir.path().join("shardpacer.sqlite3")).unwrap();
    assert_eq!(
        db.query_row("SELECT count(*) FROM clean_jobs", [], |r| r
            .get::<_, usize>(0))
            .unwrap(),
        0
    );
}

#[test]
fn documented_public_commands_offer_offline_help_and_examples() {
    use std::collections::{BTreeMap, BTreeSet};

    let table = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("specroad/spec/content-blocks/SP-BLOCK-52406RCRZ4E7SJZHEMN8MRGQYJ.json");
    let block: Value = serde_json::from_slice(&std::fs::read(table).unwrap()).unwrap();
    assert_eq!(block["block_kind"], "table");
    let payload = &block["payload"];
    let command = payload["columns"]
        .as_array()
        .unwrap()
        .iter()
        .position(|column| column["heading"] == "Befehle nach shardpacer")
        .expect("SpecRoad command column");
    let mut documented: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
    for row in payload["rows"].as_array().unwrap() {
        for usage in row[command].as_str().unwrap().split(',') {
            let path: Vec<_> = usage
                .split_whitespace()
                .take_while(|word| word.as_bytes().first().is_some_and(u8::is_ascii_lowercase))
                .collect();
            assert!(!path.is_empty(), "Missing command in {usage}");
            let flags = usage
                .split_whitespace()
                .map(|w| w.trim_matches(['[', ']']))
                .filter(|w| w.starts_with("--"));
            documented.entry(path.join(" ")).or_default().extend(flags);
        }
    }

    let empty = tempfile::tempdir().unwrap();
    let mut pending = vec![String::new()];
    let mut actual = BTreeSet::new();
    while let Some(path) = pending.pop() {
        let invoke = |locale: &str, flag: &str| {
            Command::new(test_binary())
                .env("SHARDPACER_STATE_DIR", empty.path())
                .env("CI", "1")
                .env("LC_ALL", locale)
                .args(path.split_whitespace())
                .arg(flag)
                .output()
                .unwrap()
        };
        let output = invoke("de_DE.UTF-8", "--help");
        let english = invoke("C", "-h");
        assert_eq!(output.stdout, english.stdout, "{path}");
        assert_eq!(output.status.code(), english.status.code());
        let invalid = invoke("de_DE.UTF-8", "--invalid-option");
        assert_eq!(invalid.status.code(), Some(2), "{path}");
        assert!(invalid.stdout.is_empty());
        assert_eq!(
            invalid.stderr,
            invoke("C", "--invalid-option").stderr,
            "{path}"
        );
        let error = String::from_utf8(invalid.stderr).unwrap();
        assert!(
            error.contains("unexpected argument") && error.contains("--invalid-option"),
            "{path} {error}"
        );
        assert!(
            output.status.success() && output.stderr.is_empty(),
            "{path}"
        );
        let page = String::from_utf8(output.stdout).unwrap();
        assert!(
            page.contains("Usage")
                && page.contains("Examples")
                && page.contains("Prerequisites, effects and results")
                && !page.contains('\x1b'),
            "{path}"
        );
        let children: Vec<_> = page
            .lines()
            .filter_map(|line| {
                line.strip_prefix("├─ ")
                    .or_else(|| line.strip_prefix("└─ "))
                    .and_then(|line| line.split_whitespace().next())
            })
            .collect();
        if children.is_empty() {
            let flags = documented
                .get(&path)
                .unwrap_or_else(|| panic!("undocumented command: {path}"));
            for flag in flags {
                assert!(page.contains(flag), "{path} {flag}");
            }
            assert!(
                page.lines()
                    .last()
                    .unwrap()
                    .starts_with(&format!("shardpacer {path}")),
                "{path}"
            );
            actual.insert(path);
        } else {
            for child in children {
                pending.push(format!("{path} {child}").trim_start().to_owned());
            }
        }
    }
    assert_eq!(actual, documented.into_keys().collect());
    assert!(empty.path().read_dir().unwrap().next().is_none());
}

#[test]
fn selective_cleanup_during_partial_upload_keeps_other_commits_and_live_delivery() {
    let c = Controller::new();
    let mut previous = Vec::new();
    for suffix in ["keep", "retire"] {
        let mut grant = register(&c, 1);
        grant.key.attempt_id = suffix.to_string().try_into().unwrap();
        let data = suffix.as_bytes();
        let meta = Artifact {
            sha256: digest(data),
            length: data.len() as u64,
        };
        assert!(matches!(
            c.call(Request::RequestStart(grant.clone())),
            Reply::Start(_)
        ));
        assert!(matches!(c.upload(&meta, data), Reply::ArtifactStored(_)));
        assert!(matches!(
            c.call(Request::Result(result(&grant, meta.clone()))),
            Reply::Ack(_)
        ));
        previous.push((grant, meta));
    }
    let live = register(&c, 1);
    let bytes = vec![42; 1024 * 1024];
    let meta = Artifact {
        sha256: digest(&bytes),
        length: bytes.len() as u64,
    };
    let delivery = result(&live, meta.clone());
    assert!(matches!(
        c.call(Request::RequestStart(live.clone())),
        Reply::Start(_)
    ));
    assert!(matches!(
        c.call(Request::Result(delivery.clone())),
        Reply::Error { .. }
    ));
    let mut socket = UnixStream::connect(&c.socket).unwrap();
    protocol::write(&mut socket, &Request::ArtifactUpload(meta.clone())).unwrap();
    socket.write_all(&bytes[..bytes.len() / 2]).unwrap();
    let job = output(
        &c,
        &[
            "clean",
            "tests",
            "--batch",
            previous[1].0.key.batch_id.as_str(),
            "--apply",
        ],
    );
    complete(&c, job["id"].as_str().unwrap());
    assert_eq!(
        output(&c, &["attempt", "logs", "retire"])["type"],
        "cleaned_details"
    );
    let objects = c.dir.path().join("objects");
    assert_eq!(
        std::fs::read(objects.join(&previous[0].1.sha256)).unwrap(),
        b"keep"
    );
    assert!(!objects.join(&meta.sha256).exists());
    socket.write_all(&bytes[bytes.len() / 2..]).unwrap();
    assert!(matches!(
        protocol::read(&mut BufReader::new(socket)).unwrap(),
        Some(Reply::ArtifactStored(_))
    ));
    assert!(matches!(c.call(Request::Result(delivery)), Reply::Ack(_)));
    c.cli(&["server", "stop"]);
    c.cli(&["server", "start"]);
    assert_eq!(std::fs::read(objects.join(&meta.sha256)).unwrap(), bytes);
    assert_eq!(
        std::fs::read(objects.join(&previous[0].1.sha256)).unwrap(),
        b"keep"
    );
}

#[test]
fn diagnostic_help_explains_the_result_fields_and_empty_selection() {
    for (path, terms) in [
        ("batch attempts", ["diagnosis", "attempt logs"]),
        ("batch results", ["reason", "batch attempts"]),
        ("batch show", ["diagnosis", "batch-wide"]),
        ("batch show", ["marked_attempts", "new_pairs"]),
        (
            "batch show",
            ["timing.single_sessions", "execution.total_ns"],
        ),
        ("batch show", ["elapsed_ns", "wait_ns"]),
        ("batch show", ["timing.native_runners", "missing_reports"]),
        ("batch show", ["last_result_ns", "configure"]),
        ("batch show", ["Cargo", "--no-run"]),
        ("test list", ["timing.native", "build costs"]),
        ("timing list", ["measured_series_sample", "sample_reason"]),
        ("batch wait", ["diagnosis", "batch-wide"]),
        ("test list", ["empty CTest", "configure_preset"]),
    ] {
        let output = Command::new(test_binary())
            .env("NO_COLOR", "1")
            .args(path.split_whitespace())
            .arg("--help")
            .output()
            .unwrap();
        assert!(output.status.success());
        let help = String::from_utf8(output.stdout).unwrap();
        for token in terms {
            assert!(help.contains(token), "{token} missing on {path}");
        }
    }
}
