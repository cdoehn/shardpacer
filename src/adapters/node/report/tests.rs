use super::*;
#[test]
fn jest_requires_one_complete_uninterrupted_suite_and_consistent_process_status() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("jest.json");
    let data = json!({
            "success":true,"wasInterrupted":false,
            "numTotalTestSuites":1,"numPassedTestSuites":1,"numPendingTestSuites":0,
            "numFailedTestSuites":0,"numRuntimeErrorTestSuites":0,
            "numTotalTests":1,"numPassedTests":1,"numFailedTests":0,"numPendingTests":0,"numTodoTests":0,
            "testResults":[{"name":"/work/a.ts","status":"passed","message":"",
                "assertionResults":[{"fullName":"test","status":"passed"}],"startTime":1,"endTime":5}]});
    let read = |doc: &serde_json::Value, adapter: Kind| {
        fs::write(&path, serde_json::to_vec(doc).unwrap()).unwrap();
        native(&path, adapter)
    };
    let report = read(&data, Kind::Jest).unwrap();
    assert_eq!(
        report.observation("a.ts", 0, Some(7)).unwrap(),
        (Outcome::Passed, Runtime::Measured { nanos: 4_000_000 })
    );
    assert!(report.observation("a.ts", 7, Some(7)).is_err());
    assert!(report.observation("a.ts", 0, None).is_err());
    assert!(read(&data, Kind::Vitest).is_err());
    for (key, bad) in [
        ("wasInterrupted", json!(true)),
        ("numTotalTestSuites", json!(2)),
        ("numPassedTestSuites", json!(0)),
        ("numFailedTestSuites", json!(1)),
        ("numPendingTestSuites", json!(1)),
        ("numRuntimeErrorTestSuites", json!(1)),
    ] {
        let mut changed = data.clone();
        changed[key] = bad;
        assert!(
            read(&changed, Kind::Jest)
                .unwrap()
                .observation("a.ts", 0, Some(7))
                .is_err(),
            "{key}"
        );
        changed.as_object_mut().unwrap().remove(key);
        assert!(read(&changed, Kind::Jest).is_err(), "{key}");
    }
    let mut teardown = data;
    teardown["success"] = json!(false);
    teardown["numPassedTestSuites"] = json!(0);
    teardown["numFailedTestSuites"] = json!(1);
    teardown["numRuntimeErrorTestSuites"] = json!(1);
    teardown["testResults"][0]["status"] = json!("failed");
    let report = read(&teardown, Kind::Jest).unwrap();
    assert_eq!(
        report.observation("a.ts", 7, Some(7)).unwrap().0,
        Outcome::Failed
    );
    assert!(report.observation("a.ts", 1, Some(7)).is_err());
    assert!(report.observation("a.ts", 0, Some(7)).is_err());
}

#[test]
fn native_failure_traces_keep_plain_text_and_withhold_sensitive_details() {
    assert_eq!(
        message("Error: setup failed\n  at /work/setup.js"),
        "Error: setup failed\n  at /work/setup.js"
    );
    assert_eq!(
        message("Unexpected output\n  token: secret-value"),
        "[details withheld]"
    );
    assert_eq!(
        message("Unexpected output\n  \x1b[32m"),
        "[details withheld]"
    );
}

#[test]
fn only_a_complete_matching_file_supplies_one_duration() {
    let mut data = json!({"success":true,"numTotalTests":1,"numPassedTests":1,"numFailedTests":0,"numPendingTests":0,"numTodoTests":0,
            "testResults":[{"name":"/work/a.ts","status":"passed","message":"","assertionResults":[{"fullName":"test","status":"passed","duration":999,"failureMessages":[]}],"startTime":1,"endTime":3.5}]});
    let read = |data: &serde_json::Value| parse(Output::deserialize(data).unwrap(), Kind::Vitest);
    let report = read(&data).unwrap();
    assert_eq!(
        report.observation("a.ts", 0, None).unwrap(),
        (Outcome::Passed, Runtime::Measured { nanos: 2_500_000 })
    );
    assert!(report.observation("b.ts", 0, None).is_err());
    assert!(report.observation("a.ts", 1, None).is_err());
    data["testResults"][0]["endTime"] = json!(null);
    assert!(matches!(
        read(&data).unwrap().observation("a.ts", 0, None).unwrap().1,
        Runtime::Incomplete { .. }
    ));
    for (pointer, value) in [
        ("/numPassedTests", json!(0)),
        ("/testResults/0/assertionResults/0/status", json!("unknown")),
        (
            "/testResults/0/assertionResults/0/failureMessages",
            json!(["hook failed"]),
        ),
        ("/testResults/0/message", json!("hook failed")),
        ("/success", json!(false)),
    ] {
        let mut corrupt = data.clone();
        *corrupt
            .pointer_mut(pointer)
            .unwrap_or_else(|| panic!("{pointer}")) = value;
        assert!(
            read(&corrupt)
                .unwrap()
                .observation("a.ts", 0, None)
                .is_err(),
            "{pointer}"
        );
    }
    let copy = data["testResults"][0].clone();
    data["testResults"].as_array_mut().unwrap().push(copy);
    assert!(read(&data).is_err());
    data["testResults"] = json!([]);
    assert!(read(&data).is_err());
}

#[test]
fn duplicate_status_keys_and_partial_jest_headers_cannot_pass_as_vitest() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("report.json");
    let data = json!({"success":true,"numTotalTests":1,"numPassedTests":1,"numFailedTests":0,"numPendingTests":0,"numTodoTests":0,
        "testResults":[{"name":"/work/a.ts","status":"passed","message":"","assertionResults":[{"fullName":"test","status":"passed"}]}]});
    fs::write(&path, serde_json::to_vec(&data).unwrap()).unwrap();
    assert!(native(&path, Kind::Vitest).is_ok());
    assert!(native(&path, Kind::Jest).is_err());
    let duplicate = data.to_string().replacen('{', r#"{"success":false,"#, 1);
    fs::write(&path, duplicate).unwrap();
    assert!(native(&path, Kind::Vitest).is_err());
    for (field, v) in [
        ("wasInterrupted", json!(false)),
        ("numRuntimeErrorTestSuites", json!(0)),
        ("wasInterrupted", json!(null)),
        ("numRuntimeErrorTestSuites", json!(null)),
    ] {
        let mut partial = data.clone();
        partial[field] = v;
        fs::write(&path, serde_json::to_vec(&partial).unwrap()).unwrap();
        for kind in [Kind::Jest, Kind::Vitest] {
            assert!(native(&path, kind).is_err());
        }
    }
}
