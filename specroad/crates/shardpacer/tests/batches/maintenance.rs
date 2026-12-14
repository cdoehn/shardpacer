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
    assert_eq!(std::fs::read(sentinel).unwrap(), b"untouched");
}

#[test]
fn help_is_offline_and_uses_the_same_content_for_tty_pipe_and_no_color() {
    let binary = env!("CARGO_BIN_EXE_shardpacer");
    let empty = tempfile::tempdir().unwrap();
    for (args, needle) in [
        (vec!["--help"], "clean"),
        (vec!["clean", "-h"], "timings"),
        (vec!["clean", "timings", "--help"], "--apply"),
    ] {
        let o = Command::new(binary)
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
        tty.env("SP_HELP_BINARY", binary)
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
