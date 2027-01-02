//! Fault injection at the file/protocol boundary. The other fixtures use the
//! unmodified package, actual JSON reporter and package-manager installations.
use super::*;
use crate::collection::await_value;
use std::os::unix::fs::PermissionsExt;

fn fault_tool(f: &Fixture, dir: &Path) {
    let fake = f.root.join("tool");
    put(
        &fake,
        "node_modules/vitest/package.json",
        r#"{"name":"vitest","version":"4.0.18","bin":"vitest.mjs"}"#,
    );
    put(&fake, "node_modules/vitest/vitest.mjs", "// fault fixture");
    put(dir, "package.json", r#"{"type":"module","private":true}"#);
    put(
        &fake,
        "node",
        r#"#!/bin/bash
set -eu
mode=$(cat /work/fault 2>/dev/null || :)
if [[ $1 = --version ]]; then
    if [[ $mode == version ]] && grep -q '"Run"' /run/node-request.json; then echo v99.1.0; else echo v22.22.1; fi
    exit 0
fi
for opt in "$@"; do
    case "$opt" in
      --json=*|--outputFile=*) target=${opt#*=} ;;
    esac
done
if [[ $2 = list ]]; then
    case "$mode" in
      escaped) echo '[{"file":"/work/../bad.js"}]' ;;
      outside) echo '[{"file":"/work2/web/b/same.test.js"}]' ;;
      generated) touch /work/generated.js; echo '[{"file":"/work/generated.js"}]' ;;
      duplicate) echo '[{"file":"/work/web/b/same.test.js"},{"file":"/work/web/b/same.test.js"}]' ;;
      *) echo '[{"file":"/work/web/b/same.test.js"}]' ;;
    esac >"$target"
    exit 0
fi
echo ENTERED
case "$mode" in
    signal) kill -TERM $$ ;;
    empty) : >"$target" ;;
    broken) echo '{' >"$target" ;;
    missing) exit 0 ;;
    *) exit 37 ;;
esac
"#,
    );
    fs::set_permissions(fake.join("node"), fs::Permissions::from_mode(0o700)).unwrap();
    put(
        &f.root,
        "runner/environments/web/node.json",
        &json!({"version":1,"node":fake.join("node"),"modules":fake.join("node_modules")})
            .to_string(),
    );
}

#[test]
fn rejects_tool_change_incomplete_json_and_signal_without_learning() {
    let f = Fixture::new(1);
    let dir = project(&f);
    fault_tool(&f, &dir);
    for mode in ["version", "signal", "missing", "empty", "broken"] {
        put(&dir, "fault", mode);
        let id = invoke(&f, &dir, &["batch", "submit"], &["--all"]);
        let result = finish(&f, &id, 3);
        assert_eq!(result.outcome, Outcome::InfrastructureError);
        assert!(matches!(result.runtime, Runtime::Incomplete { .. }));
        let stdout = fs::read_to_string(
            f.root
                .join("controller/objects")
                .join(&result.artifacts["stdout"].sha256),
        )
        .unwrap();
        assert_eq!(stdout.contains("ENTERED"), mode != "version");
    }
    await_value(&f, "SELECT count(*) FROM learning_latest", 0);
}

#[test]
fn lists_only_unambiguous_normal_paths_already_in_the_snapshot() {
    let f = Fixture::new(1);
    let dir = project(&f);
    fault_tool(&f, &dir);
    for mode in ["escaped", "outside", "generated", "duplicate"] {
        put(&dir, "fault", mode);
        managers::rejected(&f, &dir, &["--all"]);
    }
    put(&dir, "fault", "link");
    fs::remove_file(dir.join(THIRD)).unwrap();
    std::os::unix::fs::symlink(dir.join(FIRST), dir.join(THIRD)).unwrap();
    managers::rejected(&f, &dir, &["--all"]);
    await_value(&f, "SELECT count(*) FROM batches", 0);
}
