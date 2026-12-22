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
        let finish = &results[file].1;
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
