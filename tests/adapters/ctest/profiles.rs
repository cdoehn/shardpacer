use super::*;
use shardpacer::protocol::{Reply, Request};
use std::os::unix::fs::PermissionsExt;

const SOURCE: &str = r#"cmake_minimum_required(VERSION 3.21)
project(example LANGUAGES NONE)
enable_testing()
add_test(NAME real COMMAND /usr/bin/true)
"#;

fn update(path: &Path, fields: Value) {
    let mut profile: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    profile
        .as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    fs::write(path, profile.to_string()).unwrap();
}

fn alternate(f: &Fixture, name: &str) -> PathBuf {
    let mut reg = f.registration.clone();
    reg.host = name.to_owned().try_into().unwrap();
    let dir = f.root.join(name);
    reg.state = Some(dir.clone());
    let file = dir.join("environments/native/ctest.json");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::copy(f.root.join("runner/environments/native/ctest.json"), &file).unwrap();
    let reply = f.call(&Request::RunnerAdd(reg));
    assert!(
        matches!(&reply,Reply::Runner(s) if s.status=="ready"),
        "{reply:?}"
    );
    file
}
fn script(dir: &Path, name: &str, body: &str) {
    let file = dir.join(name);
    fs::write(&file, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
}
fn reject(f: &Fixture, repo: &Path) -> String {
    let reply = command(f, repo, "native", &["--json", "batch", "submit"])
        .args(["--adapter", "ctest", "--all"])
        .output()
        .unwrap();
    let obj: Value = serde_json::from_slice(&reply.stdout).unwrap();
    assert_eq!(reply.status.code(), Some(2), "{obj}");
    assert_eq!(obj["type"], "collection_failed");
    obj["diagnosis"].as_str().unwrap().to_owned()
}

#[test]
fn rejects_broken_assembler_before_discovery_and_uses_matching_runner() {
    let f = Fixture::new(1);
    let repo = project(&f, SOURCE);
    let first = f.root.join("runner/environments/native/ctest.json");
    update(&first, json!({"languages":["C"]}));
    let second = alternate(&f, "aaa-broken");
    let prefix = f.root.join("compiler");
    let bin = prefix.join("bin");
    fs::create_dir_all(&bin).unwrap();
    script(&bin, "cc", r#"exec /usr/bin/cc -B/tools/gcc/bin/ "$@""#);
    script(&bin, "as", "echo broken-assembler >&2; exit 1");
    update(&second, json!({"compiler_prefix":prefix}));
    let batch = invoke(&f, &repo, &["batch", "submit"], &["--all"]);
    let results = reports(&f, &batch, 0);
    assert_eq!(results.len(), 1);
    assert_eq!(results["real"].0.host_id.as_str(), "fixture");
    update(&first, json!({"compiler_prefix":prefix}));
    let failure = reject(&f, &repo);
    for expected in ["fixture:", "aaa-broken:", "broken-assembler"] {
        assert!(failure.contains(expected), "{failure}");
    }
    assert_eq!(
        database(&f)
            .query_row("SELECT count(*) FROM attempts", [], |r| r
                .get::<_, usize>(0))
            .unwrap(),
        1
    );
}

#[test]
fn checks_gcov_only_when_requested() {
    let f = Fixture::new(1);
    let repo = project(&f, SOURCE);
    let profile = f.root.join("runner/environments/native/ctest.json");
    let prefix = f.root.join("compiler");
    let bin = prefix.join("bin");
    fs::create_dir_all(&bin).unwrap();
    script(&bin, "cc", "exit 1");
    script(&bin, "gcov", "echo unavailable >&2; exit 1");
    update(&profile, json!({"compiler_prefix":prefix,"gcov":true}));
    let failure = reject(&f, &repo);
    assert!(
        failure.contains("gcov") && failure.contains("unavailable"),
        "{failure}"
    );
    update(&profile, json!({"gcov":false}));
    let batch = invoke(&f, &repo, &["batch", "submit"], &["--all"]);
    assert_eq!(reports(&f, &batch, 0).len(), 1);
}
