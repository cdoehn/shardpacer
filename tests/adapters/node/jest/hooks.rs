use super::*;
use crate::collection::await_value;

#[test]
fn native_skip_todo_and_suite_failures_use_the_configured_exit_code() {
    let f = Fixture::new(1);
    let dir = create(&f);
    put(
        &dir,
        "jest.config.cjs",
        "module.exports={testFailureExitCode:7,testMatch:['<rootDir>/web/**/*.test.js']}",
    );
    let native = native_project(&f, &dir);
    for (body, outcome) in [
        ("test.skip('later',()=>{})", Outcome::Skipped),
        ("test.todo('later')", Outcome::Skipped),
        (
            "test.skip('skip',()=>{});test.todo('later')",
            Outcome::Skipped,
        ),
        ("throw Error('load failed')", Outcome::Failed),
        (
            "beforeAll(()=>{throw Error('setup failed')});test('ok',()=>{})",
            Outcome::Failed,
        ),
        (
            "afterAll(()=>{throw Error('cleanup failed')});test('passed',()=>{})",
            Outcome::Failed,
        ),
    ] {
        for root in [&dir, &native] {
            put(root, OTHER, body);
        }
        let failed = outcome == Outcome::Failed;
        let expected = reference_with_code(&native, Some(OTHER), if failed { 7 } else { 0 });
        let id = call(&f, &dir, &["batch", "submit"], &["--test", OTHER]);
        let result = finish(&f, &id, i32::from(failed));
        assert_eq!(result.outcome, outcome, "{body}");
        assert!(matches!(result.runtime, Runtime::Incomplete { .. }));
        let report = result.adapter_report.unwrap();
        let actual = &report["node"];
        assert_eq!(report["exit_code"], if failed { 7 } else { 0 });
        assert_eq!(actual["status"], expected["testResults"][0]["status"]);
        assert_eq!(actual["passed"], expected["numPassedTests"]);
        assert_eq!(actual["failed"], expected["numFailedTests"]);
        assert_eq!(actual["todo"], expected["numTodoTests"]);
        assert_eq!(actual["skipped"], expected["numPendingTests"]);
        assert_eq!(
            actual["jest"]["numRuntimeErrorTestSuites"],
            expected["numRuntimeErrorTestSuites"]
        );
        if body.starts_with("afterAll") {
            assert_eq!(actual["passed"], 1);
            assert_eq!(actual["failed"], 0);
            assert!(
                actual["message"]
                    .as_str()
                    .unwrap()
                    .contains("cleanup failed")
            );
        }
    }
    await_value(&f, "SELECT count(*) FROM learning_latest", 0);
}

#[test]
fn killed_jest_and_missing_global_teardown_report_never_confirm_success() {
    let f = Fixture::new(1);
    let dir = create(&f);
    for (body, hook) in [
        ("test('stop',()=>process.kill(process.pid,'SIGKILL'))", ""),
        (
            "test('ok',()=>{})",
            ",globalTeardown:'<rootDir>/teardown.cjs'",
        ),
    ] {
        let config = format!("module.exports={{testMatch:['<rootDir>/web/**/*.test.js']{hook}}}");
        put(&dir, "jest.config.cjs", &config);
        put(
            &dir,
            "teardown.cjs",
            "module.exports=async()=>{throw Error('global teardown')}",
        );
        put(&dir, OTHER, body);
        let id = call(&f, &dir, &["batch", "submit"], &["--test", OTHER]);
        let result = finish(&f, &id, 3);
        assert_eq!(result.outcome, Outcome::InfrastructureError);
        assert!(matches!(result.runtime, Runtime::Incomplete { .. }));
    }
    await_value(&f, "SELECT count(*) FROM learning_latest", 0);
}
