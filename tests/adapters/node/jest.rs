//! Exercise the real local package, including its JSON file reporter.
mod boundaries;
mod hooks;
use super::*;

const TARGET: &str = "web/[a] (1)+/same.test.js";
const OTHER: &str = "web/b/same.test.js";

fn create(f: &Fixture) -> PathBuf {
    let dir = f.root.join("plain Jest project");
    put(
        &dir,
        "package.json",
        r#"{"private":true,"devDependencies":{"jest":"30.2.0"}}"#,
    );
    put(
        &dir,
        "jest.config.cjs",
        r#"module.exports={testMatch:['<rootDir>/web/**/*.test.js'],setupFilesAfterEnv:['<rootDir>/setup.js']}"#,
    );
    put(
        &dir,
        "setup.js",
        "beforeAll(()=>{global.flag=42}); afterAll(()=>console.log('end of file'))",
    );
    put(
        &dir,
        TARGET,
        r#"test("selected",()=>expect(global.flag).toBe(42))
test.skip("skipped",()=>{})
test.todo("later")"#,
    );
    put(
        &dir,
        OTHER,
        "test('other',()=>{throw Error('deselected failure')})",
    );
    put(&dir, "ignored.test.js", "throw Error('outside testMatch')");
    put(
        &f.root,
        "runner/environments/web/node.json",
        &json!({"version":1,"node":node(),"modules":modules()}).to_string(),
    );
    f.add();
    dir
}

fn call(f: &Fixture, dir: &Path, action: &[&str], opts: &[&str]) -> String {
    checked(
        command(f, dir, "web", action)
            .args(["--adapter", "jest"])
            .args(opts)
            .output()
            .unwrap(),
    )
}

fn reference(dir: &Path, file: Option<&str>) -> Value {
    reference_with_code(dir, file, 0)
}

fn reference_with_code(dir: &Path, file: Option<&str>, code: i32) -> Value {
    let out = dir.join(if file.is_some() {
        "result.json"
    } else {
        "list.json"
    });
    let mut cmd = Command::new(node());
    cmd.current_dir(dir)
        .env("CI", "true")
        .arg(dir.join("node_modules/jest/bin/jest.js"))
        .args([
            "--runInBand",
            "--watch=false",
            "--watchAll=false",
            "--maxConcurrency=1",
            "--json",
        ])
        .arg(format!("--outputFile={}", out.display()));
    if let Some(path) = file {
        cmd.arg("--runTestsByPath").arg(dir.join(path));
    } else {
        cmd.arg("--listTests");
    }
    if out.exists() {
        fs::remove_file(&out).unwrap();
    }
    let actual = cmd.output().unwrap();
    assert_eq!(actual.status.code(), Some(code), "{actual:?}");
    serde_json::from_slice(&fs::read(out).unwrap()).unwrap()
}

fn compare(f: &Fixture, dir: &Path, file: &str, expected_files: &[&str]) {
    let native = native_project(f, dir);
    let list = reference(&native, None);
    let mut files: Vec<_> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|name| {
            Path::new(name.as_str().unwrap())
                .strip_prefix(&native)
                .unwrap()
                .to_str()
                .unwrap()
        })
        .collect();
    files.sort();
    assert_eq!(files, expected_files);
    assert_eq!(
        call(f, dir, &["test", "list"], &[])
            .lines()
            .collect::<Vec<_>>(),
        files
    );
    let expected = reference(&native, Some(file));
    let batch = call(f, dir, &["batch", "submit"], &["--test", file]);
    let result = finish(f, &batch, 0);
    assert_eq!(result.outcome, Outcome::Passed);
    assert!(matches!(result.runtime,Runtime::Measured{nanos} if nanos>0));
    let report = result.adapter_report.unwrap();
    assert_eq!(report["file"], file);
    assert_eq!(report["build"]["adapter"], "jest");
    assert_eq!(expected["numTotalTestSuites"], 1);
    let suite = &expected["testResults"][0];
    assert_eq!(report["node"]["status"], suite["status"]);
    let native_cases = suite["assertionResults"].as_array().unwrap();
    let received = report["node"]["cases"].as_array().unwrap();
    assert_eq!(received.len(), native_cases.len());
    for (a, b) in received.iter().zip(native_cases) {
        assert_eq!(a["fullName"], b["fullName"]);
        assert_eq!(a["status"], b["status"]);
    }
}

#[test]
fn selects_exact_jest_file_and_compares_native_cases_over_ssh() {
    let f = Fixture::new(1);
    let dir = create(&f);
    compare(&f, &dir, TARGET, &[TARGET, OTHER]);
    let batch = call(&f, &dir, &["batch", "submit"], &["--test", OTHER]);
    let result = finish(&f, &batch, 1);
    assert_eq!(result.outcome, Outcome::Failed);
    assert!(matches!(result.runtime, Runtime::Incomplete { .. }));
    let report = result.adapter_report.unwrap();
    assert_eq!(report["node"]["failed"], 1);
    assert!(
        report["node"]["cases"][0]["failureMessages"][0]
            .as_str()
            .unwrap()
            .contains("deselected failure")
    );
}
