use super::*;
use crate::collection::await_value;
use shardpacer::protocol::{Reply, Request};

const TYPESCRIPT: &str = "lib/[a] (1)+/same.test.ts";

#[test]
fn compares_two_separate_project_roots_and_the_configured_typescript_transform() {
    let f = Fixture::new(1);
    let dir = create(&f);
    put(
        &dir,
        "jest.config.cjs",
        r#"module.exports={projects:[
        {displayName:'lib',rootDir:'./lib',testMatch:['<rootDir>/**/*.test.ts'],
         transform:{'\\.ts$':'<rootDir>/compile.cjs'},testPathIgnorePatterns:['/ignored/']},
        {displayName:'web',rootDir:'./web',testMatch:['<rootDir>/**/*.test.js']}
    ]}"#,
    );
    put(
        &dir,
        "lib/compile.cjs",
        r#"const ts=require('typescript')
module.exports={process(source){return {code:ts.transpileModule(source,{compilerOptions:{module:ts.ModuleKind.CommonJS}}).outputText}}}"#,
    );
    put(
        &dir,
        TYPESCRIPT,
        "test('transformed',()=>{const n:number=3;expect(n).toBe(3)})",
    );
    put(&dir, "lib/ignored/same.test.ts", "throw Error('ignored')");
    compare(&f, &dir, TYPESCRIPT, &[TYPESCRIPT, TARGET, OTHER]);
}

#[test]
fn rejects_overlapping_jest_project_paths_before_admission() {
    let f = Fixture::new(1);
    let dir = create(&f);
    for (names, reason) in [
        ("['one','two']", "ambiguous Jest file in multiple projects"),
        ("['one','one']", "duplicate Jest project displayName"),
        (
            "['one',undefined]",
            "multiple Jest projects need distinct displayName",
        ),
    ] {
        let config = r#"module.exports={projects:NAMES.map(displayName=>({
             displayName,rootDir:'.',testMatch:['<rootDir>/web/**/*.test.js']
        }))}"#
            .replace("NAMES", names);
        put(&dir, "jest.config.cjs", &config);
        let output = command(&f, &dir, "web", &["batch", "submit"])
            .args(["--adapter", "jest", "--all"])
            .output()
            .unwrap();
        assert!(!output.status.success());
        let err = String::from_utf8_lossy(&output.stderr);
        assert!(err.contains(reason), "{err}");
    }
    await_value(&f, "SELECT count(*) FROM batches", 0);
}

#[test]
fn both_adapters_use_their_own_files_and_replaying_a_jest_result_teaches_only_once() {
    let f = Fixture::new(1);
    let dir = project(&f);
    put(
        &dir,
        "jest.config.cjs",
        "module.exports={testMatch:['<rootDir>/api/**/*.test.cjs']}",
    );
    let test = "api/shared.test.cjs";
    put(&dir, test, "test('first',()=>{});test('second',()=>{})");
    let list = invoke(&f, &dir, &["test", "list"], &[]);
    assert_eq!(list.lines().collect::<Vec<_>>(), [FIRST, THIRD, SECOND]);
    assert_eq!(call(&f, &dir, &["test", "list"], &[]).trim(), test);
    let native = invoke(&f, &dir, &["batch", "submit"], &["--test", THIRD]);
    let vitest = finish(&f, &native, 0);
    assert_eq!(vitest.adapter_report.unwrap()["build"]["adapter"], "vitest");
    let batch = call(&f, &dir, &["batch", "submit"], &["--test", test]);
    let result = finish(&f, &batch, 0);
    assert_eq!(result.adapter_report.as_ref().unwrap()["node"]["passed"], 2);
    let stored = || {
        database(&f)
            .query_row(
                "SELECT durable,binding FROM results WHERE attempt_id=?",
                [result.key.attempt_id.as_str()],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )
            .unwrap()
    };
    let original = stored();
    for restart in [false, true] {
        if restart {
            f.stop_controller();
            f.start_controller();
        }
        let Reply::Ack(ack) = f.call(&Request::Result(result.clone())) else {
            panic!("missing acknowledgement")
        };
        assert_eq!(ack.key, result.key);
        assert_eq!(ack.binding_sha256, original.1);
        assert_eq!(stored(), original);
        await_value(&f, "SELECT count(*) FROM results", 2);
        await_value(&f, "SELECT sum(samples) FROM learning_latest", 2);
    }
}
