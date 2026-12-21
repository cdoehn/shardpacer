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
    let job_path = f.root.join("job.json");
    fs::write(&job_path, serde_json::to_vec(job).unwrap()).unwrap();
    let mut cmd = command(
        f,
        &f.root.join("ordinary"),
        "/usr/bin/bash",
        &["batch", "submit"],
    );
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
        Some(i32::from(expected == Outcome::Failed)),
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
