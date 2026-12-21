mod streams;

use crate::{
    Fixture, binary,
    collection::{await_value, checked, command, database},
};
use serde_json::{Value, json};
use shardpacer::domain::{Finish, Outcome, Start, digest};
use std::fs;
use std::process::{Command, Output, Stdio};

fn cli(f: &Fixture, args: &[&str]) -> Output {
    Command::new(binary())
        .arg("--server")
        .arg(&f.socket)
        .args(args)
        .output()
        .unwrap()
}

fn submit(f: &Fixture, job: &Value, request: &str, stdin: bool) -> Output {
    submit_with(f, job, request, stdin, "/usr/bin/bash")
}

fn submit_with(f: &Fixture, job: &Value, request: &str, stdin: bool, env: &str) -> Output {
    let job_path = f.root.join("job.json");
    fs::write(&job_path, serde_json::to_vec(job).unwrap()).unwrap();
    let mut cmd = command(f, &f.root.join("ordinary"), env, &["batch", "submit"]);
    cmd.args(["--adapter", "script", "--request-id", request, "--job-from"]);
    if stdin {
        cmd.arg("-")
            .current_dir(&f.root)
            .stdin(Stdio::from(fs::File::open(job_path).unwrap()));
    } else {
        cmd.arg(job_path);
    }
    cmd.output().unwrap()
}

fn receipt(f: &Fixture, batch: &str, expected: Outcome) -> (Start, Finish) {
    let batch = batch.trim();
    assert!(
        batch.starts_with("b-")
            && batch
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-')
    );
    await_value(
        f,
        &format!("SELECT count(*) FROM batch_terminal WHERE batch_id='{batch}'"),
        1,
    );
    let output = cli(f, &["--json", "batch", "wait", batch]);
    let db = database(f);
    let (a, r): (String, String) = db
        .query_row(
            "SELECT a.start,r.delivery FROM attempts a JOIN results r USING(attempt_id)
        WHERE a.batch_id=? AND r.durable IS NOT NULL",
            [batch],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap_or_else(|e| panic!("{e}: {output:?}"));
    let start: Start = serde_json::from_str(&a).unwrap();
    let finish: Finish = serde_json::from_str(&r).unwrap();
    if finish.outcome != expected {
        let error = finish.artifacts.get("stderr").and_then(|a| {
            fs::read_to_string(f.root.join("controller/objects").join(&a.sha256)).ok()
        });
        panic!("unexpected outcome {finish:?} stderr {error:?} {output:?}");
    }
    assert_eq!(
        output.status.code(),
        Some(if expected == Outcome::InfrastructureError {
            3
        } else {
            i32::from(expected == Outcome::Failed)
        }),
        "{output:?}"
    );
    assert_eq!(start.key, finish.key);
    assert_eq!(start.identity.adapter, "script/v1");
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM attempts WHERE batch_id=?",
            [batch],
            |r| r.get::<_, usize>(0)
        )
        .unwrap(),
        1
    );
    finish.validate_for(&start).unwrap();
    (start, finish)
}

#[test]
fn external_job_over_ssh_confirms_binary_output_and_reuses_content_by_digest() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("ordinary");
    fs::create_dir(&repo).unwrap();
    fs::write(
        repo.join("run.sh"),
        r#"set -eu
[ "$#" = 6 ] && [ "$1" = 'one * argument' ] && [ "$2" = '--switch' ] && [ "$3" = '' ] || exit 91
[ "$PWD" = "$4" ] && [ -z "$(ls -A "$6")" ] || exit 92
if touch /code/changed 2>/dev/null || touch /inputs/changed 2>/dev/null; then exit 93; fi
cp "$5" scratch
mkdir "$6/tree"
cat scratch > "$6/tree/data.bin"
printf done >> "$6/tree/data.bin"
printf 'from script'
printf 'diagnostic' >&2
"#,
    )
    .unwrap();
    let bytes = b"\x00\x01mesh\xff";
    fs::write(f.root.join("source data"), bytes).unwrap();
    let mut job = json!({"version":1,"argv":["bash","{code}/run.sh","one * argument","--switch","","{work}","{inputs}/a/mesh","{results}"],
        "inputs":{"a/mesh":{"file":"source data"}},"required_results":["tree"]});
    let id = checked(submit(&f, &job, "first", false));
    let (start, out) = receipt(&f, &id, Outcome::Passed);
    assert_eq!(out.adapter_report.as_ref().unwrap()["exit_code"], 0);
    assert_eq!(out.artifacts["stdout"].sha256, digest(b"from script"));
    assert_eq!(out.artifacts["stderr"].sha256, digest(b"diagnostic"));
    let expected = b"\x00\x01mesh\xffdone";
    let hash = digest(expected);
    let artifact = &out.artifacts["results/tree/data.bin"];
    assert_eq!(artifact.sha256, hash);
    assert_eq!(artifact.length, expected.len() as u64);
    let inventory: Value = serde_json::from_str(&checked(cli(
        &f,
        &[
            "--json",
            "attempt",
            "artifacts",
            start.key.attempt_id.as_str(),
        ],
    )))
    .unwrap();
    assert_eq!(
        inventory["artifacts"]["results/tree/data.bin"]["sha256"],
        hash
    );
    let dest = f.root.join("received");
    checked(cli(
        &f,
        &["artifact", "get", &hash, "--output", dest.to_str().unwrap()],
    ));
    assert_eq!(fs::read(dest).unwrap(), expected);
    assert_eq!(repo.read_dir().unwrap().count(), 1);
    fs::remove_file(f.root.join("source data")).unwrap();
    job["inputs"]["a/mesh"] = json!({"sha256":digest(bytes)});
    assert_eq!(checked(submit(&f, &job, "first", true)), id);
    let next = checked(submit(&f, &job, "next", true));
    assert_ne!(id, next);
    let (again, _) = receipt(&f, &next, Outcome::Passed);
    assert_ne!(again.key.attempt_id, start.key.attempt_id);
    assert_eq!(again.key.test_id, start.key.test_id);
    job["inputs"]["a/mesh"] = json!({"sha256":hash});
    assert!(!submit(&f, &job, "first", true).status.success());
    let derived = checked(submit(&f, &job, "derived", true));
    let (other, second) = receipt(&f, &derived, Outcome::Passed);
    assert_ne!(other.key.test_id, start.key.test_id);
    assert_eq!(
        second.artifacts["results/tree/data.bin"].sha256,
        digest(b"\x00\x01mesh\xffdonedone")
    );
}

#[test]
fn missing_outputs_and_nonzero_exit_keep_diagnostics_and_present_files() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("ordinary");
    fs::create_dir(&repo).unwrap();
    fs::write(
        repo.join("run.sh"),
        "printf partial > \"$1/kept\"\nprintf 'failure details' >&2\nexit \"$2\"\n",
    )
    .unwrap();
    for code in [0, 7] {
        let job = json!({"version":1,"argv":["bash","{code}/run.sh","{results}",code.to_string()],"inputs":{},"required_results":["kept","missing"]});
        let batch = checked(submit(&f, &job, &format!("partial-{code}"), false));
        let (_, out) = receipt(&f, &batch, Outcome::Failed);
        let report = out.adapter_report.unwrap();
        assert_eq!(report["exit_code"], code);
        assert_eq!(report["missing"], json!(["missing"]));
        assert_eq!(out.artifacts["results/kept"].sha256, digest(b"partial"));
        assert_eq!(out.artifacts["stderr"].sha256, digest(b"failure details"));
    }
}

use crate::failfast::signal;
use crate::learning::attach;
use std::io::Write;
use std::net::TcpListener;

fn script(f: &Fixture, body: &str) {
    let repo = f.root.join("ordinary");
    fs::create_dir_all(&repo).unwrap();
    fs::write(repo.join("run.sh"), body).unwrap();
}

fn profile(peer: &Fixture, mode: &str) {
    let dir = peer.root.join("runner/environments/solver");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("model.lib"), "binary").unwrap();
    let spec = json!({"version":1,"programs":{"solver-shell":"/usr/bin/bash","printf":"/usr/bin/printf"},
        "libraries":{"model.lib":"model.lib"},"environment":{"SOLVER_MODE":mode}});
    fs::write(dir.join("profile.json"), serde_json::to_vec(&spec).unwrap()).unwrap();
}

fn detail(f: &Fixture, batch: &str) -> Value {
    serde_json::from_str(&checked(cli(f, &["--json", "batch", "show", batch.trim()]))).unwrap()
}

#[test]
fn pending_script_survives_restart_then_binds_a_live_runners_programs_libraries_and_configuration()
{
    let f = Fixture::new(1);
    f.add();
    script(
        &f,
        r#"set -eu
[ "$(cat /runtime/lib/model.lib)" = binary ]
[ "$PWD" = "$1" ] && [ -z "$(ls -A "$1" "$2" | grep -vE '^(/work:|/results:|)$')" ] || exit 91
/runtime/bin/printf %s "$SOLVER_MODE" > "$2/result"
"#,
    );
    // The existing runner has a profile of the same name but cannot
    // provide the declared library. It must not receive a process grant.
    profile(&f, "wrong");
    fs::remove_file(f.root.join("runner/environments/solver/model.lib")).unwrap();
    let job = json!({"version":1,"argv":["solver-shell","{code}/run.sh","{work}","{results}"],"inputs":{},"required_results":["result"]});
    let batch = checked(submit_with(&f, &job, "wait", false, "solver"));
    assert_eq!(
        detail(&f, &batch)["completion"]["wait_reason"],
        "script_profile_unavailable"
    );
    f.stop_controller();
    f.start_controller();
    assert_eq!(
        detail(&f, &batch)["completion"]["wait_reason"],
        "script_profile_unavailable"
    );
    assert_eq!(
        checked(submit_with(&f, &job, "wait", true, "solver")),
        batch
    );
    await_value(&f, "SELECT count(*) FROM attempts", 0);
    let peer = Fixture::new(1);
    profile(&peer, "alpha");
    attach(&f, &peer, "live");
    let (a, output) = receipt(&f, &batch, Outcome::Passed);
    assert_eq!(a.host_id.as_str(), "live");
    assert_eq!(output.artifacts["results/result"].sha256, digest(b"alpha"));
    profile(&peer, "beta");
    let batch = checked(submit_with(&f, &job, "fresh", false, "solver"));
    let (b, output) = receipt(&f, &batch, Outcome::Passed);
    assert_ne!(a.key.test_id, b.key.test_id);
    assert_eq!(output.artifacts["results/result"].sha256, digest(b"beta"));

    let dir = peer.root.join("runner/environments/solver");
    let mut ids = std::collections::BTreeSet::from([a.key.test_id, b.key.test_id]);
    // The script strips the final newline. The library bytes still differ.
    fs::write(dir.join("model.lib"), "binary\n").unwrap();
    let check = |request| {
        let batch = checked(submit_with(&f, &job, request, true, "solver"));
        let (start, out) = receipt(&f, &batch, Outcome::Passed);
        assert_eq!(out.artifacts["results/result"].sha256, digest(b"beta"));
        start.key.test_id
    };
    assert!(ids.insert(check("library")));
    let config = dir.join("profile.json");
    let mut manifest: Value = serde_json::from_slice(&fs::read(&config).unwrap()).unwrap();
    manifest["programs"]["aux"] = json!("/usr/bin/bash");
    fs::write(&config, serde_json::to_vec(&manifest).unwrap()).unwrap();
    assert!(ids.insert(check("program")));
    manifest["programs"]["aux"] = json!("/usr/bin/dash");
    fs::write(&config, serde_json::to_vec(&manifest).unwrap()).unwrap();
    assert!(ids.insert(check("new-bytes")));
    assert_eq!(
        database(&f)
            .query_row("SELECT count(*) FROM attempts", [], |r| r
                .get::<_, usize>(0))
            .unwrap(),
        5
    );
}

#[test]
fn invalid_submissions_do_not_create_batches_and_result_links_never_escape() {
    let f = Fixture::new(1);
    f.add();
    script(&f, "ln -s /etc/passwd \"$1/output\"\n");
    let job = json!({"version":1,"argv":["bash","{code}/run.sh","{results}"],"inputs":{},"required_results":["output"]});
    for (field, invalid) in [
        ("version", json!(42)),
        ("inputs", json!({"../x":{"file":"job.json"}})),
        ("inputs", json!({"x":{"file":"missing"}})),
        ("inputs", json!({"x":{"sha256":digest(b"inaccessible")}})),
        ("required_results", json!(["../escape"])),
    ] {
        let mut bad = job.clone();
        bad[field] = invalid;
        let result = submit(&f, &bad, "bad", false);
        assert_eq!(result.status.code(), Some(2), "{result:?}");
    }
    await_value(&f, "SELECT count(*) FROM batches", 0);
    let mut job = job;
    job["repeat_safe"] = json!(true);
    let batch = checked(submit(&f, &job, "safe", false));
    let (start, out) = receipt(&f, &batch, Outcome::InfrastructureError);
    assert!(out.reason.unwrap().contains("unsafe script result"));
    let list = checked(cli(
        &f,
        &[
            "--json",
            "attempt",
            "artifacts",
            start.key.attempt_id.as_str(),
        ],
    ));
    assert!(!list.contains("results/output"));
    job["argv"] = json!(["/work/command-that-does-not-exist"]);
    let batch = checked(submit(&f, &job, "missing-command", true));
    let (_, out) = receipt(&f, &batch, Outcome::InfrastructureError);
    assert_eq!(out.phase.as_deref(), Some("script_invalid"));
    let started: bool = database(&f)
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM execution_starts WHERE attempt=?)",
            [out.key.attempt_id.as_str()],
            |r| r.get(0),
        )
        .unwrap();
    assert!(!started, "a rejected command never entered the process");
    await_value(&f, "SELECT count(*) FROM attempts", 2);
}

#[test]
fn identity_distinguishes_each_binding_and_preserves_equivalent_origins() {
    let f = Fixture::new(1);
    f.add();
    script(
        &f,
        r#"if [ -f /inputs/second ]; then
        [ "$(cat /inputs/first)" = A ] && [ "$(cat /inputs/second)" = A ] || exit 99
        if touch /inputs/first 2>/dev/null || touch /inputs/second 2>/dev/null; then exit 98; fi
    fi
    printf ok
"#,
    );
    fs::write(f.root.join("local"), "A").unwrap();
    fs::write(f.root.join("different"), "A").unwrap();
    let job = json!({"version":1,"argv":["bash","{code}/run.sh","left","right"],"inputs":{"first":{"file":"local"}},"required_results":[]});
    let run = |request: &str, spec: &Value, expected| {
        let batch = checked(submit(&f, spec, request, true));
        receipt(&f, &batch, expected).0.key.test_id
    };
    let id = run("base", &job, Outcome::Passed);
    let mut same = job.clone();
    same["inputs"]["first"]["file"] = json!("different");
    assert_eq!(id, run("same", &same, Outcome::Passed));
    same["inputs"]["second"] = json!({"sha256":digest(b"A")});
    let mixed = checked(submit(&f, &same, "mixed", false));
    assert_eq!(checked(submit(&f, &same, "mixed", true)), mixed);
    let (both, _) = receipt(&f, &mixed, Outcome::Passed);
    assert_ne!(id, both.key.test_id);
    let mut all = std::collections::BTreeSet::from([id, both.key.test_id]);
    for (k, v) in [
        ("argv", json!(["bash", "{code}/run.sh", "right", "left"])),
        ("inputs", json!({"renamed":{"file":"local"}})),
        ("required_results", json!(["missing"])),
    ] {
        let mut variant = job.clone();
        variant[k] = v;
        assert!(all.insert(run(
            k,
            &variant,
            if k == "required_results" {
                Outcome::Failed
            } else {
                Outcome::Passed
            }
        )));
    }
    script(&f, "printf changed\n");
    assert!(all.insert(run("changed", &job, Outcome::Passed)));
}

fn gate() -> TcpListener {
    let gate = TcpListener::bind("127.0.0.1:0").unwrap();
    gate.set_nonblocking(true).unwrap();
    gate
}
fn gated_script(f: &Fixture, gate: &TcpListener) -> Value {
    script(
        f,
        &format!(
            r#"set -eu
[ -z "$(ls -A "$1")" ] && [ -z "$(ls -A "$2")" ] && [ "$1" = "$PWD" ] || exit 91
touch "$1/local"
exec 3<>/dev/tcp/127.0.0.1/{}
printf 'started\n' >&3
read -r -t 45 response <&3
if [ "$response" = interrupt ]; then
  printf stale > "$2/result"
  kill -TERM "$$"
fi
if [ "$response" != skip ]; then printf %s "$response" > "$2/result"; fi
"#,
            gate.local_addr().unwrap().port()
        ),
    );
    json!({"version":1,"argv":["bash","{code}/run.sh","{work}","{results}"],"inputs":{},"required_results":["result"]})
}

#[test]
fn retry_is_explicit_requires_release_and_never_reuses_previous_output() {
    let f = Fixture::new(1);
    f.add();
    let listener = gate();
    let base = gated_script(&f, &listener);
    for (repeat, parallel) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut job = base.clone();
        if repeat {
            job["repeat_safe"] = json!(true);
        }
        if parallel {
            job["parallel_safe"] = json!(true);
        }
        let request = format!("case-{repeat}-{parallel}");
        let batch = checked(submit(&f, &job, &request, false)).trim().to_owned();
        let (label, mut first) = signal(&listener);
        assert_eq!(label, "started");
        if !repeat && !parallel {
            f.stop_controller();
            f.start_controller();
        }
        let stored = detail(&f, &batch);
        let desc: Value = serde_json::from_str(stored["selection"][0].as_str().unwrap()).unwrap();
        assert_eq!(desc["repeat_safe"], repeat);
        assert_eq!(desc["parallel_safe"], parallel);
        for (k, v) in [("repeat_safe", !repeat), ("parallel_safe", !parallel)] {
            let mut denied = job.clone();
            denied[k] = json!(v);
            assert_eq!(submit(&f, &denied, &request, true).status.code(), Some(2));
        }
        let db = database(&f);
        let observed:(bool,bool)=db.query_row("SELECT retry_allowed,EXISTS(SELECT 1 FROM end_copy_members WHERE batch_id=?1) FROM batch_members WHERE batch_id=?1",[&batch],|r|Ok((r.get(0)?,r.get(1)?))).unwrap();
        assert_eq!(observed, (repeat, repeat && parallel));
        first.write_all(b"interrupt\n").unwrap();
        if repeat {
            let (label, mut second) = signal(&listener);
            assert_eq!(label, "started");
            assert_eq!(db.query_row("SELECT count(*) FROM runner_bookings k JOIN attempts a ON a.attempt_id=k.attempt WHERE a.batch_id=? AND k.active=0",[&batch],|r|r.get::<_,usize>(0)).unwrap(),1);
            second.write_all(b"skip\n").unwrap();
        }
        await_value(
            &f,
            &format!("SELECT count(*) FROM batch_terminal WHERE batch_id='{batch}'"),
            1,
        );
        let wait = cli(&f, &["batch", "wait", &batch]);
        assert_eq!(
            wait.status.code(),
            Some(if repeat { 1 } else { 3 }),
            "{wait:?}"
        );
        let rows=db.prepare("SELECT r.delivery FROM attempts a JOIN results r USING(attempt_id) WHERE a.batch_id=? ORDER BY a.rowid").unwrap()
            .query_map([&batch],|r|r.get::<_,String>(0)).unwrap().map(|r|serde_json::from_str::<Finish>(&r.unwrap()).unwrap()).collect::<Vec<_>>();
        assert_eq!(rows.len(), 1 + usize::from(repeat));
        assert_eq!(
            rows[0].reason.as_deref(),
            Some("script terminated by signal 15")
        );
        if repeat {
            assert_eq!(
                rows[1].adapter_report.as_ref().unwrap()["missing"],
                json!(["result"])
            );
            assert!(!rows[1].artifacts.contains_key("results/result"));
        }
        assert!(listener.accept().is_err());
    }
}

#[test]
fn wait_keeps_passed_and_failed_jobs_open_until_the_declared_bytes_are_durable() {
    use shardpacer::{
        domain::Artifact,
        protocol::{self, Reply, Request},
    };
    use std::{io::BufReader, os::unix::net::UnixStream};
    let f = Fixture::new(1);
    f.add();
    checked(cli(
        &f,
        &["config", "set", "transfer_concurrency_limit", "1"],
    ));
    let reserve = |bytes: &[u8]| {
        let mut stream = UnixStream::connect(&f.socket).unwrap();
        protocol::write(
            &mut stream,
            &Request::ArtifactUpload(Artifact {
                sha256: digest(bytes),
                length: bytes.len() as u64,
            }),
        )
        .unwrap();
        stream
    };
    for data in [b"regular".as_slice(), b"diagnosis"] {
        let mut s = reserve(data);
        s.write_all(data).unwrap();
        assert!(matches!(
            protocol::read::<Reply>(&mut BufReader::new(s)).unwrap(),
            Some(Reply::ArtifactStored(_))
        ));
    }
    script(
        &f,
        r#"printf '%s' "$1" > "$2/present"
printf regular
printf diagnosis >&2
exit "$3"
"#,
    );
    for (name, code, missing) in [
        ("ok", 0, false),
        ("incomplete", 0, true),
        ("error", 7, true),
    ] {
        let mut held = reserve(b"block");
        let mut job = json!({"version":1,"argv":["bash","{code}/run.sh",name,"{results}",code.to_string()],"inputs":{},"required_results":["present"]});
        if missing {
            job["required_results"] = json!(["present", "absent"]);
        }
        let batch = checked(submit(&f, &job, name, false)).trim().to_owned();
        let mut wait = Command::new(binary())
            .arg("--server")
            .arg(&f.socket)
            .args(["batch", "wait", &batch])
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        await_value(
            &f,
            &format!(
                "SELECT count(*) FROM pending_deliveries d JOIN attempts a USING(attempt_id) WHERE batch_id='{batch}'"
            ),
            1,
        );
        assert!(wait.try_wait().unwrap().is_none());
        let shown = detail(&f, &batch);
        assert_eq!(shown["completion"]["remaining_tests"], 1);
        assert_eq!(
            database(&f)
                .query_row(
                    "SELECT count(*) FROM batch_terminal WHERE batch_id=?",
                    [&batch],
                    |r| r.get::<_, usize>(0)
                )
                .unwrap(),
            0
        );
        let sealed = f
            .root
            .join("runner/code-cache/objects")
            .join(digest(name.as_bytes()));
        use std::os::unix::fs::MetadataExt;
        let meta = fs::metadata(&sealed).unwrap();
        assert_eq!(
            meta.nlink(),
            2,
            "the pending attempt must retain its own link"
        );
        assert_eq!(meta.mode() & 0o222, 0);
        held.write_all(b"block").unwrap();
        assert!(matches!(
            protocol::read::<Reply>(&mut BufReader::new(held)).unwrap(),
            Some(Reply::ArtifactStored(_))
        ));
        let (_, out) = receipt(
            &f,
            &batch,
            if missing {
                Outcome::Failed
            } else {
                Outcome::Passed
            },
        );
        assert_eq!(wait.wait().unwrap().code(), Some(i32::from(missing)));
        let report = out.adapter_report.as_ref().unwrap();
        assert_eq!(report["exit_code"], code);
        assert_eq!(
            report["missing"],
            if missing {
                json!(["absent"])
            } else {
                json!([])
            }
        );
        assert_eq!(out.artifacts["stdout"].sha256, digest(b"regular"));
        assert_eq!(out.artifacts["stderr"].sha256, digest(b"diagnosis"));
        let hash = &out.artifacts["results/present"].sha256;
        assert_eq!(*hash, digest(name.as_bytes()));
        assert_eq!(
            fs::read(f.root.join("controller/objects").join(hash)).unwrap(),
            name.as_bytes()
        );
        await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    }
}

#[test]
fn only_joint_permission_allows_one_measurably_faster_copy_on_another_host() {
    let f = Fixture::new(1);
    let peer = Fixture::new(2);
    let listener = gate();
    let mut job = gated_script(&f, &listener);
    // Warm both caches and obtain real start-to-receipt observations before
    // fixing their measured durations to make a copy unequivocally useful.
    for (host, request) in [("second", "warm-peer"), ("fixture", "warm-local")] {
        if host == "second" {
            attach(&f, &peer, host);
        } else {
            f.add();
        }
        let id = checked(submit(&f, &job, request, false));
        let (_, mut channel) = signal(&listener);
        channel.write_all(b"warm\n").unwrap();
        let (attempt, _) = receipt(&f, &id, Outcome::Passed);
        assert_eq!(attempt.host_id.as_str(), host);
        await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
        if host == "second" {
            checked(cli(&f, &["runner", "remove", host]));
        }
    }
    let db = database(&f);
    for (repeat, parallel) in [(false, false), (true, false), (false, true), (true, true)] {
        assert_eq!(db.execute("UPDATE learning_latest SET duration_ns=CASE host WHEN 'fixture' THEN 120000000000 ELSE 1000000000 END",[]).unwrap(),2);
        job["repeat_safe"] = json!(repeat);
        job["parallel_safe"] = json!(parallel);
        let batch = checked(submit(
            &f,
            &job,
            &format!("copy-{repeat}-{parallel}"),
            false,
        ))
        .trim()
        .to_owned();
        let (label, mut original) = signal(&listener);
        assert_eq!(label, "started");
        attach(&f, &peer, "second");
        if repeat && parallel {
            let (label, mut copy) = signal(&listener);
            assert_eq!(label, "started");
            assert_eq!(db.query_row("SELECT count(*) FROM end_copy_orders WHERE batch_id=? AND host='second' AND NOT revoked",[&batch],|r|r.get::<_,usize>(0)).unwrap(),1);
            copy.write_all(b"fast\n").unwrap();
            checked(cli(&f, &["batch", "wait", &batch]));
            let _ = original.write_all(b"slow\n");
            let hash:String=db.query_row("SELECT sha256 FROM winners JOIN artifact_refs USING(attempt_id) WHERE batch_id=? AND name='results/result'",[&batch],|r|r.get(0)).unwrap();
            assert_eq!(hash, digest(b"fast"));
        } else {
            assert_eq!(
                db.query_row(
                    "SELECT count(*) FROM end_copy_members WHERE batch_id=?",
                    [&batch],
                    |r| r.get::<_, usize>(0)
                )
                .unwrap(),
                0
            );
            original.write_all(b"only\n").unwrap();
            receipt(&f, &batch, Outcome::Passed);
        }
        await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM attempts WHERE batch_id=?",
                [&batch],
                |r| r.get::<_, usize>(0)
            )
            .unwrap(),
            1 + usize::from(repeat && parallel)
        );
        assert!(listener.accept().is_err());
        checked(cli(&f, &["runner", "remove", "second"]));
    }
}

#[test]
fn batch_retry_veto_overrides_both_positive_descriptor_permissions() {
    let f = Fixture::new(1);
    f.add();
    script(&f, "kill -TERM $$\n");
    let job = json!({"version":1, "argv":["bash","{code}/run.sh"],"inputs":{},
        "required_results":[],"repeat_safe":true,"parallel_safe":true});
    let path = f.root.join("veto.json");
    fs::write(&path, serde_json::to_vec(&job).unwrap()).unwrap();
    let batch = checked(
        command(
            &f,
            &f.root.join("ordinary"),
            "/usr/bin/bash",
            &["batch", "submit"],
        )
        .args([
            "--adapter",
            "script",
            "--no-retry",
            "--request-id",
            "veto",
            "--job-from",
        ])
        .arg(&path)
        .output()
        .unwrap(),
    );
    let (_, outcome) = receipt(&f, &batch, Outcome::InfrastructureError);
    assert_eq!(
        outcome.reason.as_deref(),
        Some("script terminated by signal 15")
    );
    assert!(!submit(&f, &job, "veto", true).status.success());
    let db = database(&f);
    let status: (bool, usize, usize) = db
        .query_row(
            "SELECT retry_allowed, (SELECT count(*) FROM end_copy_members WHERE batch_id=?1),
         (SELECT count(*) FROM attempts WHERE batch_id=?1)
         FROM batch_members WHERE batch_id=?1",
            [batch.trim()],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(status, (false, 0, 1));
}
