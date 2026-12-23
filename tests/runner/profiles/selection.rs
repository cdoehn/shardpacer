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
