use super::*;

#[test]
fn bound_session_collects_one_file_and_retains_each_members_typed_parameters() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("selection");
    fs::create_dir(&repo).unwrap();
    fs::write(
        repo.join("test_many.py"),
        r#"import json, os, pytest

@pytest.mark.parametrize("data", [
    pytest.param({"i":[i, (True, b"abc")]}, id=f"p-{i:03d}") for i in range(128)
])
def test_member(data, request):
    assert request.config.args == ["test_many.py"]
    with open(os.environ["SHARDPACER_FILTER_FILE"]) as stream:
        selected = json.load(stream)
    assert selected[data["i"][0]] == request.node.nodeid
    assert data["i"][1] == (True, b"abc")
"#,
    )
    .unwrap();
    let batch = complete(
        &f,
        &repo,
        &crate::common::pytest_python(),
        &["--single-session"],
    );
    let seen = rows(&f, &batch);
    assert_eq!(seen.len(), 128);
    for (i, (id, _, params, _)) in seen.iter().enumerate() {
        assert_eq!(*id, format!("test_many.py::test_member[p-{i:03}]"));
        let p = &params["data"];
        assert_eq!(p["kind"], "dict");
        let pair = &p["value"][0];
        assert_eq!(pair[0], serde_json::json!({"kind":"str","value":"i"}));
        assert_eq!(pair[1]["kind"], "list");
        assert_eq!(pair[1]["value"][0]["value"], i.to_string());
        assert_eq!(pair[1]["value"][1]["kind"], "tuple");
    }
}

fn direct_selection(
    size: usize,
    count: usize,
    filter: bool,
    change: &str,
) -> (std::process::Output, Vec<Value>, Vec<String>) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    link_hook(root);
    fs::write(
        root.join("test_many.py"),
        r#"import pytest
@pytest.mark.parametrize("i", [pytest.param(i, id=f"row {i} [::] #@") for i in range(SIZE)])
def test_member(i):
    assert i < LIMIT
"#
        .replace("SIZE", &size.to_string())
        .replace("LIMIT", &count.to_string()),
    )
    .unwrap();
    fs::write(
        root.join("conftest.py"),
        r#"import pytest, os
@pytest.hookimpl(trylast=True)
def pytest_collection_modifyitems(config, items):
    kind = os.environ.get("TEST_CHANGE")
    if kind == "deselect":
        removed = items.pop()
        config.hook.pytest_deselected(items=[removed])
    if kind == "duplicate":
        items.append(items[0])

@pytest.hookimpl(trylast=True)
def pytest_collection_finish(session):
    if os.environ.get("TEST_CHANGE") == "late_deselect":
        removed = session.items.pop()
        session.config.hook.pytest_deselected(items=[removed])
"#,
    )
    .unwrap();
    let mut ids = Vec::new();
    let mut map = std::collections::BTreeMap::new();
    let mut expected = serde_json::Map::new();
    for i in (0..count).rev() {
        let id = format!("test_many.py::test_member[row {i} [::] #@]");
        let path = format!("/run/shardpacer/member-{}", ids.len());
        expected.insert(id.clone(),serde_json::json!({"logical_path":"test_many.py::test_member","artifact_dir":path,
            "parameters":{"i":{"kind":"int","value":i.to_string()},"@pytest:indices":{"kind":"pytest_indices","value":{"i":i}}}}));
        map.insert(id.clone(), path);
        ids.push(id);
    }
    match change {
        "missing" => ids[0].push_str("-missing"),
        "twice" => ids[0] = ids[1].clone(),
        "foreign" => ids[0] = format!("test_many.py::test_member[row {count} [::] #@]"),
        _ => {}
    }
    fs::write(root.join("events"), "").unwrap();
    fs::write(root.join("paths"), serde_json::to_vec(&map).unwrap()).unwrap();
    fs::write(
        root.join("expected"),
        serde_json::to_vec(&expected).unwrap(),
    )
    .unwrap();
    let mut cmd = Command::new(crate::common::pytest_python());
    cmd.current_dir(root)
        .env("SHARDPACER_EVENT_FILE", root.join("events"))
        .env("SHARDPACER_ARTIFACT_MAP_FILE", root.join("paths"))
        .env("SHARDPACER_EXPECT_TESTS", root.join("expected"))
        .env("SHARDPACER_PROFILE", "1")
        .env("TEST_CHANGE", change)
        .env("PYTEST_DISABLE_PLUGIN_AUTOLOAD", "1")
        .args(["-B", "-m", "pytest", "-p", "_shardpacer_pytest", "-q", "--"]);
    if filter {
        fs::write(root.join("order"), serde_json::to_vec(&ids).unwrap()).unwrap();
        cmd.env("SHARDPACER_FILTER_FILE", root.join("order"))
            .arg("test_many.py");
    } else {
        cmd.args(&ids);
    }
    let out = cmd.output().unwrap();
    let events = fs::read_to_string(root.join("events"))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    (out, events, ids)
}

#[test]
fn rejects_missing_repeated_foreign_or_plugin_removed_members_before_any_start() {
    for (filter, change) in [
        (true, ""),
        (true, "twice"),
        (true, "missing"),
        (true, "foreign"),
        (true, "deselect"),
        (true, "duplicate"),
        (true, "late_deselect"),
        (false, "late_deselect"),
    ] {
        let (out, events, ids) = direct_selection(12, 8, filter, change);
        let started: Vec<_> = events
            .iter()
            .filter(|e| e["type"] == "started")
            .map(|e| e["nodeid"].as_str().unwrap())
            .collect();
        if change.is_empty() {
            assert!(out.status.success(), "{out:?}");
            assert_eq!(started, ids);
        } else {
            assert!(
                !out.status.success() && started.is_empty(),
                "{change} {started:?} {out:?}"
            );
        }
    }
}

#[test]
fn nested_and_ambiguous_values_run_but_only_exact_builtin_proofs_can_learn() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("structured");
    fs::create_dir(&repo).unwrap();
    fs::write(
        repo.join("test_values.py"),
        r#"import pytest
import sys
sys.set_int_max_str_digits(4300)
cycle = {}
cycle['value'] = [cycle,cycle]
deep = shared = {"k":42}
for _ in range(18):
    deep = [deep]
class Derived(dict):
    pass
cases = {
    "stable": {("a",1):[None, shared, shared, 1.25, b"a"]},
    "text": {"key":"A"},
    "bytes": {"key":b"A"},
    "bool": {True:"ok"},
    "int": {1:"ok"},
    "order": {"x":1, "y":2},
    "reversed": {"y":2, "x":1},
    "changed": {"x":2, "y":2},
    "opaque-derived": Derived(x=1),
    "opaque-deep": deep,
    "opaque-cycle": cycle,
    "opaque-object": {"k":[object()]},
    "opaque-key": {object():1},
    "opaque-nan": {"k":float("nan")},
    "opaque-int": {"k":10**5000},
    "opaque-size": {"k":[0] * 65536},
}
@pytest.mark.parametrize("data", [pytest.param(v, id=k) for k,v in cases.items()])
def test_value(data):
    assert data is not None
"#,
    )
    .unwrap();
    let run = || {
        let id = complete(
            &f,
            &repo,
            &crate::common::pytest_python(),
            &["--single-session"],
        );
        rows(&f, &id)
    };
    let first = run();
    let second = run();
    assert_eq!(first.len(), 16);
    assert_eq!(first.len(), second.len());
    let mut encodings = std::collections::BTreeSet::new();
    for (a, b) in first.iter().zip(&second) {
        assert_eq!(a.0, b.0);
        let proof = &a.2["data"];
        if a.0.contains("opaque-") {
            assert_eq!(proof["kind"], "opaque");
            assert_ne!(a.1, b.1);
        } else {
            assert_eq!(proof["kind"], "dict");
            assert_eq!(a.1, b.1);
            assert_eq!(proof, &b.2["data"]);
            assert!(encodings.insert(proof.to_string()), "{}", a.0);
        }
    }
    assert_eq!(encodings.len(), 8);
    let db = database(&f);
    let observed: (u32, u32, u32) = db
        .query_row(
            "SELECT count(*), min(samples), max(samples) FROM learning_latest",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(observed, (8, 2, 2));

    // Keep the node IDs. Vary only the key type, insertion order or value
    // of three parameters. Other rows must use their newest real attempt.
    let path = repo.join("test_values.py");
    let changed = fs::read_to_string(&path)
        .unwrap()
        .replace(r#""bool": {True:"ok"}"#, r#""bool": {1:"ok"}"#)
        .replace(r#""order": {"x":1, "y":2}"#, r#""order": {"y":2, "x":1}"#)
        .replace(
            r#""changed": {"x":2, "y":2}"#,
            r#""changed": {"x":3, "y":2}"#,
        );
    fs::write(&path, changed).unwrap();
    let latest = complete(
        &f,
        &repo,
        &crate::common::pytest_python(),
        &["--single-session"],
    );
    let mut keys = db
        .prepare("SELECT nodeid FROM runtime_keys WHERE blocked ORDER BY nodeid")
        .unwrap();
    let blocked = keys
        .query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .collect::<rusqlite::Result<Vec<_>>>()
        .unwrap();
    assert_eq!(
        blocked,
        ["bool", "changed", "order"].map(|id| format!("test_values.py::test_value[{id}]"))
    );
    let updated: u32 = db
        .query_row(
            "SELECT count(*) FROM learning_latest l JOIN learning_context c ON c.rowid=l.grant_seq
         JOIN attempts a ON a.attempt_id=c.attempt WHERE a.batch_id=? AND l.samples=3",
            [latest],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(updated, 5);
}

#[test]
fn thousand_reverse_selectors_match_direct_pytest_in_every_phase() {
    let mut measurements = Vec::new();
    for filter in [false, true] {
        let (output, events, ids) = direct_selection(1250, 1000, filter, "");
        assert!(output.status.success(), "{output:?}");
        let time = |phase: &str| {
            events
                .iter()
                .find(|e| e["type"] == "profile_marker" && e["phase"] == phase)
                .unwrap()["nanos"]
                .as_u64()
                .unwrap()
        };
        measurements.push(time("collection_finished") - time("collect"));
        for kind in ["item", "started"] {
            let observed: Vec<_> = events
                .iter()
                .filter(|e| e["type"] == kind)
                .map(|e| e["nodeid"].as_str().unwrap())
                .collect();
            assert_eq!(observed.len(), ids.len());
            assert_eq!(observed, ids);
        }
        let reports: Vec<_> = events.iter().filter(|e| e["type"] == "report").collect();
        assert_eq!(reports.len(), 3000);
        for (members, id) in reports.chunks_exact(3).zip(&ids) {
            for (event, phase) in members.iter().zip(["setup", "call", "teardown"]) {
                assert_eq!(event["nodeid"], *id);
                assert_eq!(event["when"], phase);
                assert_eq!(event["outcome"], "passed");
            }
        }
    }
    eprintln!(
        "pytest collection in ns for 1000 of 1250 members, direct {} filtered {}",
        measurements[0], measurements[1]
    );
}

#[test]
fn immutable_parameters_keep_typed_proofs_across_independent_processes() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("immutable");
    fs::create_dir(&repo).unwrap();
    let path = repo.join("test_values.py");
    fs::write(
        &path,
        r#"import pytest
values = [int, str, ValueError, [dict, {bytes: ((bool,),)}],
          frozenset([b"item", "item", 1, (str, False)]),
          frozenset([frozenset([1]),frozenset([2])]),
          "int", 1, (1, 2)]
@pytest.mark.parametrize('param', [pytest.param(v,id=f'case-{i}') for i,v in enumerate(values)])
def test_params(param): assert param is not None
"#,
    )
    .unwrap();
    let run = || {
        let id = complete(
            &f,
            &repo,
            &crate::common::pytest_python(),
            &["--single-session"],
        );
        rows(&f, &id)
    };
    let first = run();
    let next = run();
    assert_eq!(first.len(), 9);
    assert_eq!(next.len(), 9);
    let mut keys = std::collections::BTreeSet::new();
    for (a, b) in first.iter().zip(&next) {
        assert_eq!(a.0, b.0);
        assert_eq!(a.1, b.1);
        assert_eq!(a.2, b.2);
        let value = &a.2["param"];
        assert_ne!(value["kind"], "opaque");
        assert!(keys.insert(value.to_string()));
    }
    assert_eq!(
        first[0].2["param"],
        serde_json::json!({"kind":"builtin_type","value":"int"})
    );
    assert_eq!(first[2].2["param"]["value"], "ValueError");
    assert_eq!(first[4].2["param"]["kind"], "frozenset");
    let samples = || {
        database(&f)
            .query_row(
                "SELECT count(*),sum(samples) FROM learning_latest",
                [],
                |row| Ok((row.get::<_, usize>(0)?, row.get::<_, usize>(1)?)),
            )
            .unwrap()
    };
    assert_eq!(samples(), (9, 18));
    // Keep node IDs but change two actual values and reverse the insertion
    // order of a third set without changing its members.
    let source = fs::read_to_string(&path)
        .unwrap()
        .replace("[int, str,", "[float, str,")
        .replace("frozenset([2])", "frozenset([3])")
        .replace(
            "b\"item\", \"item\", 1, (str, False)",
            "(str, False), 1, \"item\", b\"item\"",
        );
    fs::write(&path, source).unwrap();
    let changed = run();
    assert_ne!(first[0].2, changed[0].2);
    assert_eq!(first[4].2, changed[4].2);
    assert_ne!(first[5].2, changed[5].2);
    assert_eq!(samples(), (7, 21));
}

#[test]
fn immutable_parameters_do_not_invoke_custom_comparison_or_trust_names() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("ambiguous");
    fs::create_dir(&repo).unwrap();
    fs::write(
        repo.join("test_values.py"),
        r#"import pytest
calls = []
def unsafe(*args):
    calls.append("called")
    raise AssertionError("custom code must not participate in the proof")
class Trap(type):
    __repr__ = __eq__ = __str__ = unsafe
    __hash__ = type.__hash__
class OtherFrozen(frozenset):
    __iter__ = __len__ = __repr__ = __eq__ = unsafe
class OtherInt(int):
    __repr__ = __str__ = unsafe
fake = Trap("int", (), {"__module__": "builtins"})
named = type("ValueError", (), {"__module__": "builtins"})
cycle = [int]
cycle.append(cycle)
deep = int
for n in range(17):
    deep = frozenset([deep])
values = {
    "opaque-lookalike": named,
    "opaque-metaclass": fake,
    "opaque-derived": OtherFrozen([int]),
    "opaque-value": OtherInt(11),
    "opaque-element": frozenset([str, object()]),
    "opaque-nested": frozenset([(fake, int)]),
    "opaque-nan": frozenset([float("nan")]),
    "opaque-recursive": cycle,
    "opaque-too-deep": deep,
    "opaque-size": frozenset(range(65536)),
    "opaque-shared": (frozenset([int]),) * 32768,
    "opaque-mutable": {str, int},
    "type": int,
    "string": "int",
    "bool": frozenset([True]),
    "number": frozenset([1]),
    "text": frozenset(["1"]),
    "nested": frozenset([frozenset([1])]),
    "empty": frozenset(),
    "tuple": (),
}
@pytest.mark.parametrize('param', [pytest.param(v, id=n) for n,v in values.items()])
def test_value(param): assert not calls
"#,
    )
    .unwrap();
    let run = || {
        let id = complete(
            &f,
            &repo,
            &crate::common::pytest_python(),
            &["--single-session"],
        );
        rows(&f, &id)
    };
    let a = run();
    let b = run();
    assert_eq!(a.len(), 20);
    assert_eq!(b.len(), 20);
    let mut keys = std::collections::BTreeSet::new();
    for (first, second) in a.iter().zip(&b) {
        assert_eq!(first.0, second.0);
        let param = &first.2["param"];
        if first.0.contains("opaque-") {
            assert_eq!(param["kind"], "opaque", "{}", first.0);
            assert_ne!(first.1, second.1);
        } else {
            assert_ne!(param["kind"], "opaque");
            assert!(keys.insert(param.to_string()));
            assert_eq!(first.1, second.1);
        }
    }
    assert_eq!(keys.len(), 8);
    assert_eq!(
        database(&f)
            .query_row(
                "SELECT count(*),sum(samples) FROM learning_latest",
                [],
                |row| Ok((row.get::<_, usize>(0)?, row.get::<_, usize>(1)?))
            )
            .unwrap(),
        (8, 16)
    );
}

#[test]
fn immutable_parameters_have_distinct_builtin_tokens_in_each_supported_environment() {
    let f = Fixture::new(1);
    f.add();
    let repo = f.root.join("builtin");
    fs::create_dir(&repo).unwrap();
    let names = [
        "bool",
        "int",
        "float",
        "complex",
        "str",
        "bytes",
        "list",
        "tuple",
        "dict",
        "set",
        "frozenset",
        "range",
        "slice",
        "object",
        "type",
        "EOFError",
        "IndexError",
        "KeyError",
        "KeyboardInterrupt",
        "RuntimeError",
        "TypeError",
        "ValueError",
    ];
    let declarations = names.join(", ");
    fs::write(
        repo.join("test_builtin.py"),
        format!(
            r#"import pytest
@pytest.mark.parametrize('param', [pytest.param(v,id=v.__name__) for v in [{declarations}]])
def test_param(param): assert type(param) is type
"#
        ),
    )
    .unwrap();
    let mut keys = std::collections::BTreeSet::new();
    for (label, version) in [("min", "9.0.0"), ("ref", "9.2.0")] {
        registered_python(&f, label, version);
        let id = complete(&f, &repo, label, &["--single-session"]);
        let items = rows(&f, &id);
        assert_eq!(items.len(), names.len());
        let mut tokens = std::collections::BTreeSet::new();
        for (selector, _, params, _) in items {
            let value = &params["param"];
            assert_eq!(value["kind"], "builtin_type");
            let token = value["value"].as_str().unwrap();
            assert!(names.contains(&token));
            assert!(selector.ends_with(&format!("[{token}]")));
            assert!(tokens.insert(token.to_owned()));
        }
        if keys.is_empty() {
            keys = tokens;
        } else {
            assert_eq!(keys, tokens);
        }
    }
    let counts = database(&f)
        .query_row(
            "SELECT count(DISTINCT environment),count(*),max(samples) FROM learning_latest",
            [],
            |row| {
                Ok((
                    row.get::<_, usize>(0)?,
                    row.get::<_, usize>(1)?,
                    row.get::<_, usize>(2)?,
                ))
            },
        )
        .unwrap();
    assert_eq!(counts, (2, 2 * names.len(), 1));
}
