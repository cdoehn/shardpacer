use super::*;
use crate::collection::await_value;
use std::collections::BTreeMap;
use std::time::SystemTime;

// Comparing the lower tree also catches tool-specific bookkeeping writes.
fn state(dir: &Path) -> BTreeMap<PathBuf, (u64, SystemTime)> {
    fn gather(out: &mut BTreeMap<PathBuf, (u64, SystemTime)>, dir: &Path) {
        for child in fs::read_dir(dir).unwrap() {
            let p = child.unwrap().path();
            let st = p.symlink_metadata().unwrap();
            out.insert(p.clone(), (st.len(), st.modified().unwrap()));
            if st.is_dir() {
                gather(out, &p);
            }
        }
    }
    let mut result = BTreeMap::new();
    gather(&mut result, dir);
    result
}

fn locked(name: &str, lock: &str) {
    let f = Fixture::new(1);
    let source = var("SHARDPACER_TEST_NODE_CACHE").join(name);
    let cache = source.join("cache");
    let before = state(&cache);
    let dir = f.root.join("JS");
    fs::create_dir(&dir).unwrap();
    for file in ["package.json", lock] {
        fs::copy(source.join(file), dir.join(file)).unwrap();
    }
    let mut profile =
        json!({"version":1,"node":node(),"cache":cache,"npm":var("SHARDPACER_TEST_NPM")});
    if name != "npm" {
        profile[name] = json!(modules().join(name));
    }
    put(
        &f.root,
        "runner/environments/web/node.json",
        &profile.to_string(),
    );
    put(
        &dir,
        "case.test.js",
        r#"import {expect, test} from 'vitest'
test("local install",()=>expect(process.env.CI).toBe("true"))"#,
    );
    let pristine = state(&dir);
    f.add();
    let batch = invoke(&f, &dir, &["batch", "submit"], &["--all"]);
    let result = finish(&f, &batch, 0);
    let r = result.adapter_report.unwrap();
    assert_eq!(r["build"]["manager"]["name"], name);
    assert_eq!(r["build"]["prepared"], false);
    assert_eq!(r["node"]["passed"], 1);
    assert_eq!(pristine, state(&dir));
    assert!(before == state(&cache), "the shared {name} cache changed");
}

#[test]
fn npm_ci_with_a_private_offline_cache() {
    locked("npm", "package-lock.json");
}
#[test]
fn pnpm_install_with_a_private_offline_store() {
    locked("pnpm", "pnpm-lock.yaml");
}
#[test]
fn yarn_install_with_a_private_offline_cache() {
    locked("yarn", "yarn.lock");
}

pub(super) fn rejected(f: &Fixture, dir: &Path, opts: &[&str]) -> String {
    let output = command(f, dir, "web", &["batch", "submit"])
        .args(["--adapter", "vitest"])
        .args(opts)
        .output()
        .unwrap();
    assert!(!output.status.success(), "{output:?}");
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn ambiguous_locks_and_incompatible_versions_block_admission() {
    let f = Fixture::new(1);
    let dir = project(&f);
    put(&dir, "package-lock.json", "{}");
    put(&dir, "yarn.lock", "");
    let why = rejected(&f, &dir, &["--all"]);
    assert!(why.contains("ambiguous lockfiles"), "{why}");
    fs::remove_file(dir.join("yarn.lock")).unwrap();
    put(
        &f.root,
        "runner/environments/web/node.json",
        &json!({"version":1,"node":node(),"modules":modules(),"npm":var("SHARDPACER_TEST_NPM")})
            .to_string(),
    );
    for (manager, message) in [
        ("pnpm@10.0.0", "has no matching lockfile"),
        ("npm@0.0.1", "version differs from packageManager"),
        ("bun@1.2.0", "unsupported packageManager"),
    ] {
        put(
            &dir,
            "package.json",
            &json!({"packageManager":manager}).to_string(),
        );
        let why = rejected(&f, &dir, &["--all"]);
        assert!(why.contains(message), "{why}");
    }
    fs::remove_file(dir.join("package-lock.json")).unwrap();
    for incompatible in [
        r#"{"engines":{"node":"<1.0.0"}}"#,
        r#"{"devDependencies":{"vitest":"0.0.1"}}"#,
    ] {
        put(&dir, "package.json", incompatible);
        let why = rejected(&f, &dir, &["--all"]);
        assert!(why.contains("does not match"), "{why}");
    }
    put(&dir, "package.json", r#"{"type":"module","private":true}"#);
    for opts in [
        ["--single-session", "--all"],
        ["--test", "../file.test.ts"],
        ["--test", "same.test.ts"],
    ] {
        rejected(&f, &dir, &opts);
    }
    let empty = f.root.join("empty");
    fs::create_dir(&empty).unwrap();
    put(
        &f.root,
        "runner/environments/web/node.json",
        &json!({"version":1,"node":node(),"modules":empty}).to_string(),
    );
    let why = rejected(&f, &dir, &["--all"]);
    assert!(why.contains("vitest/package.json"), "{why}");
    await_value(&f, "SELECT count(*) FROM batches", 0);
}

#[test]
fn prepared_test_tool_must_stay_inside_its_installed_modules() {
    let f = Fixture::new(1);
    let dir = project(&f);
    // The profile probe runs before the checkout is available. Target a
    // real file outside the module tree that is present even in that probe.
    let fake = f.root.join("outside");
    put(
        &fake,
        "vitest/package.json",
        r#"{"name":"vitest","version":"4.0.18","bin":"../../../tools/bin/node"}"#,
    );
    put(
        &f.root,
        "runner/environments/web/node.json",
        &json!({"version":1,"node":node(),"modules":fake}).to_string(),
    );
    let why = rejected(&f, &dir, &["--all"]);
    assert!(why.contains("outside node_modules"), "{why}");
    await_value(&f, "SELECT count(*) FROM batches", 0);
}
