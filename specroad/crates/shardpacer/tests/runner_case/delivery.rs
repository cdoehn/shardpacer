use super::{
    Fixture, binary,
    collection::{await_value, checked, command, database},
};
use serde_json::Value;
use std::fs;
use std::process::Command;

fn cli(f: &Fixture, args: &[&str]) -> std::process::Output {
    Command::new(binary())
        .arg("--server")
        .arg(&f.socket)
        .args(args)
        .output()
        .unwrap()
}
#[test]
fn second_client_recovers_durable_binary_artifact_and_detects_same_length_corruption() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("application");
    fs::create_dir(&repo).unwrap();
    fs::write(repo.join("pytest.ini"), "[pytest]\naddopts=-s -q\n").unwrap();
    fs::write(repo.join("test_binary.py"),"import sys\ndef test_binary():\n    sys.stderr.buffer.write(bytes(range(256))*257)\n    sys.stderr.flush()\n").unwrap();
    let batch = checked(
        command(&f, &repo, "/usr/bin/python3", &["batch", "submit"])
            .arg("--all")
            .output()
            .unwrap(),
    )
    .trim()
    .to_owned();
    checked(cli(&f, &["batch", "wait", &batch]));
    let tests: Value =
        serde_json::from_slice(&cli(&f, &["--json", "batch", "tests", &batch]).stdout).unwrap();
    let attempt = tests["tests"][0]["attempt_id"].as_str().unwrap();
    let expected = (0..257).flat_map(|_| 0..=255u8).collect::<Vec<_>>();
    let hash = shardpacer::domain::digest(&expected);
    for restart in [false, true] {
        if restart {
            f.stop_controller();
            f.start_controller();
        }
        let reply: Value = serde_json::from_str(&checked(cli(
            &f,
            &["--json", "attempt", "artifacts", attempt],
        )))
        .unwrap();
        assert_eq!(reply["key"]["batch_id"], batch);
        assert_eq!(reply["key"]["attempt_id"], attempt);
        assert_eq!(reply["artifacts"]["stderr"]["sha256"], hash);
        let target = f.root.join(format!("received-{restart}"));
        checked(cli(
            &f,
            &[
                "artifact",
                "get",
                &hash,
                "--output",
                target.to_str().unwrap(),
            ],
        ));
        assert_eq!(fs::read(target).unwrap(), expected);
    }
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active=0", 1);
    let central = f.root.join("controller/objects").join(&hash);
    fs::write(&central, vec![42u8; expected.len()]).unwrap();
    let target = f.root.join("rejected");
    assert!(
        !cli(
            &f,
            &[
                "artifact",
                "get",
                &hash,
                "--output",
                target.to_str().unwrap()
            ]
        )
        .status
        .success()
    );
    assert!(!target.exists());
    assert_eq!(
        database(&f)
            .query_row("SELECT count(*) FROM results", [], |row| row
                .get::<_, usize>(0))
            .unwrap(),
        1
    );
}
