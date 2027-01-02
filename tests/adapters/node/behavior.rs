use super::*;
use crate::collection::await_value;
use std::io::{Read, Write};

fn samples(f: &Fixture) -> usize {
    database(f)
        .query_row(
            "SELECT coalesce(sum(samples),0) FROM learning_latest",
            [],
            |row| row.get(0),
        )
        .unwrap()
}

#[test]
fn skipped_assertions_and_hook_failures_keep_the_native_file_outcome() {
    let f = Fixture::new(1);
    let dir = project(&f);
    let reference = native_project(&f, &dir);
    for (body, expected) in [
        (
            "import {test} from 'vitest'; test.skip('off',()=>{});test.todo('later')",
            Outcome::Skipped,
        ),
        (
            "import {test,afterAll} from 'vitest'; test('one',()=>{});afterAll(()=>{throw Error('operation failed')})",
            Outcome::Failed,
        ),
        (
            "import {test} from 'vitest';test('bad',()=>{throw Error('failure')})",
            Outcome::Failed,
        ),
        ("throw Error('suite failed to load')", Outcome::Failed),
    ] {
        let code = i32::from(expected == Outcome::Failed);
        for root in [&dir, &reference] {
            put(root, THIRD, body);
        }
        let out = native_vitest(&reference)
            .args([
                "run",
                THIRD,
                "--reporter=json",
                "--outputFile=single.json",
                "--maxWorkers=1",
            ])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(code), "{out:?}");
        let raw: Value =
            serde_json::from_slice(&fs::read(reference.join("single.json")).unwrap()).unwrap();
        let id = invoke(&f, &dir, &["batch", "submit"], &["--test", THIRD]);
        let result = finish(&f, &id, code);
        assert_eq!(result.outcome, expected);
        let got = &result.adapter_report.as_ref().unwrap()["node"];
        assert_eq!(got["status"], raw["testResults"][0]["status"]);
        assert_eq!(got["success"], raw["success"]);
        assert_eq!(got["passed"], raw["numPassedTests"]);
        assert_eq!(got["failed"], raw["numFailedTests"]);
        assert_eq!(got["skipped"], raw["numPendingTests"]);
        assert_eq!(got["todo"], raw["numTodoTests"]);
        assert!(matches!(result.runtime, Runtime::Incomplete { .. }));
    }
    assert_eq!(samples(&f), 0);
}

#[test]
fn concurrent_files_get_private_modules_and_one_sample_per_grant() {
    let f = Fixture::new(2);
    let dir = project(&f);
    let path = modules().join("shardpacer-local-test");
    assert!(!path.exists());
    let body = r#"import {test,expect} from 'vitest'
import {writeFileSync} from 'node:fs'
test('private',async()=>{
    writeFileSync('node_modules/shardpacer-local-test','private',{flag:'wx'})
    expect(process.env.NODE_PATH).toBeUndefined()
    await new Promise(resolve=>setImmediate(resolve))
})
test('additional',()=>{})"#;
    put(&dir, FIRST, body);
    put(&dir, THIRD, body);
    let id = invoke(
        &f,
        &dir,
        &["batch", "submit"],
        &["--test", FIRST, "--test", THIRD],
    );
    let wait = |f: &Fixture| {
        checked(
            Command::new(binary())
                .arg("--server")
                .arg(&f.socket)
                .args(["batch", "wait", id.trim()])
                .output()
                .unwrap(),
        )
    };
    wait(&f);
    assert_eq!(samples(&f), 2);
    f.stop_controller();
    f.start_controller();
    wait(&f);
    assert_eq!(samples(&f), 2);
    assert!(!dir.join("node_modules").exists());
    assert!(!path.exists());
}

#[test]
fn cancel_during_file_execution_preserves_the_terminal_decision() {
    let barrier = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    barrier.set_nonblocking(true).unwrap();
    let f = Fixture::new(1);
    let dir = project(&f);
    let body = r#"import {test} from 'vitest'
import {connect} from 'node:net'
test('wait',()=>new Promise(resolve=>{
    const stream=connect(PORT,'127.0.0.1',()=>stream.write('V'))
    stream.once('data',()=>{stream.end();resolve()})
}),45000)"#
        .replace("PORT", &barrier.local_addr().unwrap().port().to_string());
    put(&dir, THIRD, &body);
    let id = invoke(&f, &dir, &["batch", "submit"], &["--test", THIRD]);
    let mut stream = crate::planning::step(&barrier, b'V');
    for action in ["cancel", "wait"] {
        let out = Command::new(binary())
            .arg("--server")
            .arg(&f.socket)
            .args(["batch", action, id.trim()])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(4), "{out:?}");
    }
    stream.write_all(b"finish\n").unwrap();
    assert_eq!(stream.read(&mut [0]).unwrap(), 0);
    await_value(&f, "SELECT count(*) FROM runner_bookings WHERE active", 0);
    await_value(
        &f,
        "SELECT count(*) FROM results WHERE durable IS NOT NULL",
        1,
    );
    await_value(
        &f,
        "SELECT count(*) FROM batch_terminal WHERE exit_code=4",
        1,
    );
}
