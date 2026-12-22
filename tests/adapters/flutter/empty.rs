use super::*;

const EMPTY: &str = "test/empty_test.dart";
const BROWSER: &str = "test/browser_test.dart";

fn files(dir: &Path) {
    fs::write(dir.join(EMPTY), "void main() {}\n").unwrap();
    fs::write(
        dir.join(BROWSER),
        r#"
@TestOn('browser')
library;
import 'package:flutter_test/flutter_test.dart';
void main() {test('only-browser', () {});}
"#,
    )
    .unwrap();
}

#[test]
fn empty_and_browser_files_do_not_block_other_files_or_teach_a_runtime() {
    let f = Fixture::new(2);
    let dir = project(&f);
    files(&dir);
    let id = invoke(
        &f,
        &dir,
        &["batch", "submit"],
        &["--test", EMPTY, "--test", BROWSER, "--test", UNIT],
    );
    let results = reports(&f, &id, 0);
    assert_eq!(results.len(), 3);
    assert_eq!(results[UNIT].1.outcome, Outcome::Passed);
    assert_eq!(
        results[UNIT].1.adapter_report.as_ref().unwrap()["flutter"]["passed"],
        1
    );
    for file in [EMPTY, BROWSER] {
        let (start, finish, _) = &results[file];
        for (field, value) in [
            ("passed", json!(1)),
            ("skipped", json!(1)),
            ("no_vm_tests", json!(false)),
        ] {
            let mut altered = finish.clone();
            altered.adapter_report.as_mut().unwrap()["flutter"][field] = value;
            assert!(altered.validate_for(start).is_err());
        }
        let mut measured = finish.clone();
        measured.runtime = Runtime::Measured { nanos: 100 };
        assert!(measured.validate_for(start).is_err());
        let mut wrong_file = finish.clone();
        wrong_file.adapter_report.as_mut().unwrap()["selector"] = json!(UNIT);
        assert!(wrong_file.validate_for(start).is_err());
        assert_eq!(finish.outcome, Outcome::Skipped);
        let report = finish.adapter_report.as_ref().unwrap();
        assert_eq!(report["exit_code"], 79);
        assert_eq!(report["flutter"]["no_vm_tests"], true);
        assert_eq!(report["flutter"]["passed"], 0);
        assert_eq!(report["flutter"]["skipped"], 0);
        assert!(
            finish
                .reason
                .as_deref()
                .unwrap()
                .contains("No runnable Flutter VM tests")
        );
    }
    let samples: i64 = database(&f)
        .query_row(
            "SELECT coalesce(sum(samples),0) FROM learning_latest",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(samples, 1);
}

fn query(f: &Fixture, command: &str, batch: &str, exit: i32) -> Value {
    let output = Command::new(binary())
        .arg("--server")
        .arg(&f.socket)
        .args(["--json", "batch", command, batch.trim()])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(exit), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn empty_selection_is_explicit_and_survives_terminal_reconstruction() {
    let f = Fixture::new(2);
    let dir = project(&f);
    files(&dir);
    let id = invoke(
        &f,
        &dir,
        &["batch", "submit"],
        &["--test", EMPTY, "--test", BROWSER],
    );
    let first = query(&f, "wait", &id, 2);
    assert_eq!(
        first["diagnosis"],
        "No runnable Flutter VM tests in the selection"
    );
    let tests = query(&f, "tests", &id, 0);
    let rows = tests["tests"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    for row in rows {
        assert_eq!(row["status"], "skipped");
        assert_eq!(row["reason"], "No runnable Flutter VM tests in this file");
    }
    let results = query(&f, "results", &id, 0);
    let rows = results["results"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|row| row["outcome"] == "skipped"));
    f.stop_controller();
    // Simulate an upgrade from a state containing winners but no terminal cache.
    let db = database(&f);
    assert_eq!(
        db.execute("DELETE FROM batch_terminal WHERE batch_id=?", [id.trim()])
            .unwrap(),
        1
    );
    assert_eq!(
        db.query_row("SELECT count(*) FROM learning_latest", [], |row| row
            .get::<_, usize>(0))
            .unwrap(),
        0
    );
    drop(db);
    f.start_controller();
    assert_eq!(query(&f, "wait", &id, 2), first);
    assert_eq!(query(&f, "tests", &id, 0), tests);
    assert_eq!(query(&f, "results", &id, 0), results);
}

#[test]
fn visible_skip_is_different_from_an_empty_file() {
    let f = Fixture::new(1);
    let dir = project(&f);
    fs::write(
        dir.join(UNIT),
        r#"
import 'package:flutter_test/flutter_test.dart';
void main() {test('visible', () {}, skip:true);}
"#,
    )
    .unwrap();
    let id = invoke(&f, &dir, &["batch", "submit"], &["--test", UNIT]);
    let results = reports(&f, &id, 0);
    let finish = &results[UNIT].1;
    assert_eq!(finish.outcome, Outcome::Skipped);
    let report = finish.adapter_report.as_ref().unwrap();
    assert_eq!(report["exit_code"], 0);
    assert_eq!(report["flutter"]["skipped"], 1);
    assert!(report["flutter"].get("no_vm_tests").is_none());
    assert_eq!(query(&f, "wait", &id, 0)["diagnosis"], Value::Null);
    assert_eq!(
        database(&f)
            .query_row("SELECT count(*) FROM learning_latest", [], |row| row
                .get::<_, usize>(0))
            .unwrap(),
        0
    );
}
