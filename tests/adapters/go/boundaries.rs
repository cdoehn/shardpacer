use super::*;
use crate::{collection::await_value, planning::cli};

fn submission_error(f: &Fixture, dir: &Path, options: &[&str]) -> String {
    let output = command(f, dir, "toolkit", &["batch", "submit"])
        .args(["--adapter", "go"])
        .args(options)
        .output()
        .unwrap();
    assert!(!output.status.success(), "{output:?}");
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn samples(f: &Fixture) -> u64 {
    database(f)
        .query_row(
            "SELECT coalesce(sum(samples),0) FROM learning_latest",
            [],
            |row| row.get(0),
        )
        .unwrap()
}

fn direct(f: &Fixture, dir: &Path, target: &str) -> std::process::Output {
    Command::new(go())
        .current_dir(dir)
        .env("GOCACHE", f.root.join("go-build"))
        .env("GOENV", "off")
        .env("GOTOOLCHAIN", "local")
        .env("GOPROXY", "off")
        .args(["test", "-json", "-count=1", "-p=1", target])
        .output()
        .unwrap()
}

#[test]
fn build_failure_test_failure_and_missing_dependencies_have_distinct_outcomes() {
    let f = Fixture::new(1);
    let dir = project(&f);
    let test = dir.join("beta/same/external_test.go");
    let submit = || invoke(&f, &dir, &["batch", "submit"], &["--test", SECOND]);
    fs::write(&test,"package same_test\nimport \"testing\"\nfunc TestBad(t *testing.T){ t.Fatal(\"EXPECTED-FAILURE\") }\n").unwrap();
    for options in [
        ["--single-session", "--all"],
        ["--test", "./..."],
        ["--test", "TestBad"],
    ] {
        submission_error(&f, &dir, &options);
    }
    await_value(&f, "SELECT count(*) FROM batches", 0);
    let fail = direct(&f, &dir, "./beta/same");
    assert_eq!(fail.status.code(), Some(1));
    let batch = submit();
    let results = reports(&f, &batch, 1);
    let (finish, stdout) = &results[SECOND];
    assert_eq!(finish.outcome, Outcome::Failed);
    assert_eq!(
        cases(stdout),
        cases(std::str::from_utf8(&fail.stdout).unwrap())
    );
    assert_eq!(finish.adapter_report.as_ref().unwrap()["go"]["failed"], 1);
    f.stop_controller();
    f.start_controller();
    assert_eq!(reports(&f, &batch, 1), results);
    let preview: Value = serde_json::from_str(&cli(
        &f,
        &[
            "--json",
            "batch",
            "rerun-failed",
            batch.trim(),
            "--repo",
            dir.to_str().unwrap(),
        ],
    ))
    .unwrap();
    assert_eq!(
        preview["preview"]["selection"],
        json!([SECOND]),
        "{preview}"
    );
    assert!(preview["preview"]["blocked"].is_null(), "{preview}");
    let rerun = || {
        let reply: Value = serde_json::from_str(&cli(
            &f,
            &[
                "--json",
                "batch",
                "rerun-failed",
                batch.trim(),
                "--repo",
                dir.to_str().unwrap(),
                "--submit",
                "--request-id",
                "retry-go",
            ],
        ))
        .unwrap();
        reply["batch_id"].as_str().unwrap().to_owned()
    };
    let next = rerun();
    assert_ne!(next, batch.trim());
    assert_eq!(rerun(), next);
    let repeated = reports(&f, &next, 1);
    assert_eq!(repeated.len(), 1);
    assert_eq!(repeated[SECOND].0.outcome, Outcome::Failed);

    assert_eq!(samples(&f), 0);
    fs::write(
        &test,
        "package same_test\nimport \"testing\"\nfunc TestBad(t *testing.T){ doesNotCompile() }\n",
    )
    .unwrap();
    let build = direct(&f, &dir, "./beta/same");
    assert_eq!(build.status.code(), Some(1));
    let batch = submit();
    let broken = reports(&f, &batch, 3);
    let (finish, stdout) = &broken[SECOND];
    assert_eq!(finish.outcome, Outcome::InfrastructureError);
    assert!(matches!(finish.runtime, Runtime::Incomplete { .. }));
    assert!(
        stdout.contains("build failed") || stdout.contains("build-fail"),
        "{stdout}"
    );
    let reason = cli(&f, &["batch", "diagnose", batch.trim()]);
    assert!(
        reason.contains("Go package compilation or setup failed"),
        "{reason}"
    );
    assert_eq!(samples(&f), 0);

    let cache = f.root.join("offline-modules");
    fs::create_dir(&cache).unwrap();
    fs::write(
        f.root.join("runner/environments/toolkit/go.json"),
        json!({"version":1,"go":go(),"module_cache":cache}).to_string(),
    )
    .unwrap();
    fs::write(
        dir.join("go.mod"),
        "module example.invalid/pacer\n\ngo 1.22\n\nrequire example.invalid/helper v1.0.0\n",
    )
    .unwrap();
    fs::write(
        &test,
        "package same_test\nimport _ \"example.invalid/helper\"\n",
    )
    .unwrap();
    let missing = submission_error(&f, &dir, &["--all"]);
    assert!(
        missing.contains("example.invalid/helper") || missing.contains("go.sum"),
        "{missing}"
    );
    fs::write(dir.join("go.mod"), "invalid-module-directive\n").unwrap();
    let malformed = submission_error(&f, &dir, &["--all"]);
    assert!(malformed.contains("go.mod"), "{malformed}");
    await_value(&f, "SELECT count(*) FROM batches", 3);
    assert_eq!(samples(&f), 0);
}

#[test]
fn offline_vendor_runs_twice_without_writing_shared_caches_or_replaying_results() {
    let f = Fixture::new(1);
    let dir = project(&f);
    fs::write(
        dir.join("go.mod"),
        "module example.invalid/pacer\n\ngo 1.22\n\nrequire example.invalid/helper v1.0.0\n",
    )
    .unwrap();
    let vendor = dir.join("vendor/example.invalid/helper");
    fs::create_dir_all(&vendor).unwrap();
    fs::write(
        dir.join("vendor/modules.txt"),
        "# example.invalid/helper v1.0.0\n## explicit; go 1.22\nexample.invalid/helper\n",
    )
    .unwrap();
    let library = vendor.join("lib.go");
    let original = "package helper\nconst Value=42\n";
    fs::write(&library, original).unwrap();
    fs::write(dir.join("beta/same/external_test.go"),r#"package same_test
import ("testing";"fmt";"time";"os";"example.invalid/helper")
func TestVendor(t *testing.T) {
    if helper.Value != 42 { t.Fatal("wrong helper") }
    for _, path := range []string{"GOCACHE","GOMODCACHE"} {
        if err:=os.WriteFile(os.Getenv(path)+"/marker",[]byte("private"),0600); err!=nil { t.Fatal(err) }
    }
    fmt.Printf("FRESH-%d\n",time.Now().UnixNano())
}
"#).unwrap();
    let cache = f.root.join("offline-modules");
    fs::create_dir(&cache).unwrap();
    let build = f.root.join("go-build");
    fs::write(
        f.root.join("runner/environments/toolkit/go.json"),
        json!({"version":1,"go":go(),"module_cache":cache,"build_cache":build}).to_string(),
    )
    .unwrap();
    // Warm the lower build cache. Even the direct run must use a private module cache.
    let warm = f.root.join("direct-modules");
    fs::create_dir(&warm).unwrap();
    let native = checked(
        Command::new(go())
            .current_dir(&dir)
            .env("GOCACHE", &build)
            .env("GOMODCACHE", &warm)
            .env("GOENV", "off")
            .env("GOTOOLCHAIN", "local")
            .env("GOPROXY", "off")
            .args(["test", "-json", "-count=1", "-p=1", "./beta/same"])
            .output()
            .unwrap(),
    );
    for path in [&build, &cache] {
        fs::write(path.join("marker"), "original").unwrap();
    }
    let mut previous = String::new();
    for count in 1..=2 {
        let batch = invoke(&f, &dir, &["batch", "submit"], &["--test", SECOND]);
        let result = reports(&f, &batch, 0);
        let (finish, log) = &result[SECOND];
        assert_eq!(cases(log), cases(&native));
        let stamp = log
            .split_once("FRESH-")
            .unwrap()
            .1
            .split_once('\\')
            .unwrap()
            .0;
        assert_ne!(stamp, previous);
        previous = stamp.into();
        let Runtime::Measured { nanos } = finish.runtime else {
            panic!("{finish:?}")
        };
        let latest: u64 = database(&f)
            .query_row("SELECT duration_ns FROM learning_latest", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(nanos, latest);
        assert_eq!(samples(&f), count);
        for path in [&build, &cache] {
            assert_eq!(fs::read_to_string(path.join("marker")).unwrap(), "original");
        }
        assert_eq!(fs::read_to_string(&library).unwrap(), original);
    }
}
