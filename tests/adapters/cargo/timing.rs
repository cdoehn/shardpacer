use super::*;

fn cargo_batch_timing(f: &Fixture, id: &str) -> Value {
    let v: Value = serde_json::from_str(&crate::planning::cli(
        f,
        &["--json", "batch", "show", id.trim()],
    ))
    .unwrap();
    v["timing"].clone()
}

#[test]
fn cargo_native_calls_keep_workspace_compilation_out_of_measured_test_time() {
    let f = Fixture::new(1);
    f.add();
    projects(
        &f,
        &[
            ("Cargo.toml", MANIFEST),
            (
                "src/lib.rs",
                r#"
#[test] fn alpha(){assert_eq!(3+4,7);}
#[test] fn beta(){assert!(std::path::Path::new("Cargo.toml").exists());}
#[test] #[ignore] fn ignored(){panic!("not selected");}
"#,
            ),
        ],
    );
    let listed = checked(
        command(
            &f,
            &f.root.join("repo"),
            env!("CARGO"),
            &["--json", "test", "list"],
        )
        .args(["--adapter", "cargo"])
        .output()
        .unwrap(),
    );
    let json: Value = serde_json::from_str(&listed).unwrap();
    assert_eq!(json["selectors"].as_array().unwrap().len(), 2);
    let list_calls = &json["timing"]["native"]["calls"];
    assert_eq!(list_calls["build"]["measured"], 1);
    assert_eq!(list_calls["discovery"]["measured"], 2);
    assert_eq!(list_calls["execution"]["measured"], 0);
    assert!(list_calls["execution"]["total_ns"].is_null());
    let id = checked(
        command(
            &f,
            &f.root.join("repo"),
            env!("CARGO"),
            &["batch", "submit"],
        )
        .args(["--adapter", "cargo", "--all"])
        .output()
        .unwrap(),
    );
    wait_for_receipt(&f, id.trim(), 0);
    let timing = cargo_batch_timing(&f, &id);
    let discovery = &timing["discovery"]["native"];
    assert_eq!(discovery["runner"], "fixture", "{timing}");
    assert_eq!(discovery["calls"]["build"]["measured"], 1);
    assert_eq!(discovery["calls"]["discovery"]["measured"], 2);
    let runner = &timing["native_runners"]["fixture"];
    assert_eq!(runner["confirmed"], 2);
    assert_eq!(runner["missing_reports"], 0);
    assert_eq!(runner["calls"]["configure"]["measured"], 0);
    // One workspace build, full list and ignored list per invocation.
    for (phase, count) in [("build", 3), ("discovery", 6), ("execution", 2)] {
        let total = &runner["calls"][phase];
        assert_eq!(total["measured"], count, "{timing}");
        assert_eq!(total["unknown"], 0);
        assert!(total["total_ns"].as_u64().unwrap() > 0);
    }
    assert!(runner["last_result_ns"].as_u64().unwrap() > 0);
    assert_eq!(runner["calls"]["execution"], timing["execution"]);
    let matched:u64=database(&f).query_row(
       "SELECT count(*) FROM learning_latest s JOIN learning_context c ON c.rowid=s.grant_seq
        JOIN results r ON r.attempt_id=c.attempt JOIN timing_values t USING(attempt_id)
        WHERE s.duration_ns=t.value AND t.value=json_extract(r.delivery,'$.adapter_report.nanos')
          AND t.value=json_extract(r.delivery,'$.adapter_report.invocation_timing.native.calls.execution.total_ns')",
       [],|r|r.get(0)).unwrap();
    assert_eq!(matched, 2, "{timing}");
    eprintln!("CARGO calls={runner}");
}

#[test]
fn parallel_cargo_builds_keep_private_inputs_that_a_reused_executable_would_lose() {
    use std::{io::Write, net::TcpListener, process::Stdio};
    let barrier = TcpListener::bind("127.0.0.1:0").unwrap();
    barrier.set_nonblocking(true).unwrap();
    let f = Fixture::new(1);
    let other = Fixture::new(1);
    f.add();
    crate::learning::attach(&f, &other, "second");

    // The test consumes an input produced by build.rs outside the target tree.
    // The workspace, compiler, profile and exact selector alone cannot prove
    // that a previously built executable still has all its inputs.
    let source = r#"
#[cfg(test)]
fn consume(){
 use std::io::{Read,Write};
 let mut s=std::net::TcpStream::connect("ADDRESS").unwrap();
 s.set_read_timeout(Some(std::time::Duration::from_secs(45))).unwrap();
 s.write_all(b"X").unwrap();
 s.read_exact(&mut [0]).unwrap();
 std::fs::remove_file(std::env::temp_dir().join("prepared-input")).expect("missing build input");
}
#[test] fn alpha(){consume();}
#[test] fn beta(){consume();}
"#
    .replace("ADDRESS", &barrier.local_addr().unwrap().to_string());
    projects(
        &f,
        &[
            ("Cargo.toml", MANIFEST),
            (
                "build.rs",
                r#"fn main(){std::fs::write(std::env::temp_dir().join("prepared-input"),"ready").unwrap();}"#,
            ),
            ("src/lib.rs", &source),
        ],
    );
    let id = checked(
        command(
            &f,
            &f.root.join("repo"),
            env!("CARGO"),
            &["batch", "submit"],
        )
        .args(["--adapter", "cargo", "--all"])
        .output()
        .unwrap(),
    );
    // Both harnesses reach the same boundary before either consumes its file.
    let mut first = crate::planning::step(&barrier, b'X');
    let mut second = crate::planning::step(&barrier, b'X');
    for caller in [&mut first, &mut second] {
        caller.write_all(b"G").unwrap();
    }
    wait_for_receipt(&f, id.trim(), 0);
    let measured = cargo_batch_timing(&f, &id);
    let discovery = measured["discovery"]["native"]["runner"].as_str().unwrap();
    assert!(matches!(discovery, "fixture" | "second"));
    for name in ["fixture", "second"] {
        let r = &measured["native_runners"][name];
        assert_eq!(r["confirmed"], 1, "{measured}");
        assert_eq!(
            r["calls"]["build"]["measured"],
            1 + u64::from(name == discovery)
        );
        assert_eq!(r["calls"]["execution"]["measured"], 1);
        assert!(r["last_result_ns"].as_u64().unwrap() > 0);
        assert_eq!(r["missing_reports"], 0);
    }
    assert_eq!(measured["learning"]["new_pairs"], 2);
    f.stop_controller();
    f.start_controller();
    assert_eq!(cargo_batch_timing(&f, &id), measured);
    eprintln!("CARGO_PARALLEL calls={}", measured["native_runners"]);

    let reference = f.root.join("reference");
    let private = f.root.join("reference-tmp");
    fs::create_dir(&private).unwrap();
    let output = checked(
        Command::new(env!("CARGO"))
            .current_dir(&reference)
            .env("TMPDIR", &private)
            .env("CARGO_TARGET_DIR", f.root.join("reference-target"))
            .env_remove("RUSTFLAGS")
            .env_remove("CARGO_ENCODED_RUSTFLAGS")
            .args([
                "test",
                "--workspace",
                "--no-run",
                "--offline",
                "--profile",
                "test",
                "--message-format=json",
            ])
            .output()
            .unwrap(),
    );
    let binaries = output
        .lines()
        .filter_map(|line| {
            let message = serde_json::from_str::<Value>(line).ok()?;
            message["executable"].as_str().map(str::to_owned)
        })
        .collect::<Vec<_>>();
    assert_eq!(binaries.len(), 1);
    let run = |case: &str| {
        let process = Command::new(&binaries[0])
            .current_dir(&reference)
            .env("TMPDIR", &private)
            .args(["--exact", case])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        crate::planning::step(&barrier, b'X')
            .write_all(b"G")
            .unwrap();
        let output = process.wait_with_output().unwrap();
        let report = String::from_utf8(output.stdout).unwrap();
        assert!(
            report.contains("running 1 test") && report.contains(&format!("test {case} ... ")),
            "{report}"
        );
        (output.status.code(), report)
    };
    assert_eq!(run("alpha").0, Some(0));
    let (exit, report) = run("beta");
    assert_eq!(exit, Some(101), "{report}");
    assert!(report.contains("missing build input"), "{report}");
}
