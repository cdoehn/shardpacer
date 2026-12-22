mod empty;
mod reference;

use crate::{
    Fixture, binary,
    collection::{checked, command, database},
};
use serde_json::{Value, json};
use shardpacer::domain::{Finish, Outcome, Runtime, Start};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const UNIT: &str = "test/unit_test.dart";
const WIDGET: &str = "test/nested/widget_test.dart";

fn project(f: &Fixture) -> PathBuf {
    let dir = f.root.join("plain flutter");
    fs::create_dir_all(dir.join("test/nested")).unwrap();
    fs::create_dir(dir.join("integration_test")).unwrap();
    fs::write(
        dir.join("pubspec.yaml"),
        include_str!("../fixtures/flutter/pubspec.yaml"),
    )
    .unwrap();
    fs::write(
        dir.join(UNIT),
        r#"
import 'package:flutter_test/flutter_test.dart';
void main(){
  test('basic',(){ print('UNIT-ONLY'); expect(2+2,4); });
  test('ignored', (){},skip: true);
}
"#,
    )
    .unwrap();
    fs::write(
        dir.join(WIDGET),
        r#"
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
void main(){
  testWidgets('basic',(WidgetTester t) async {
    await t.pumpWidget(const Text('yes',textDirection:TextDirection.ltr));
    expect(find.text('yes'), findsOneWidget);
  });
  test('second',() {expect('two','two');});
}
"#,
    )
    .unwrap();
    for path in [
        "test/other_test.dart",
        "test/._ignore_test.dart",
        "test/helper.dart",
        "integration_test/device_test.dart",
    ] {
        fs::write(dir.join(path), "void main() {throw 'UNSELECTED';}").unwrap();
    }
    let profile = f.root.join("runner/environments/mobile");
    fs::create_dir_all(&profile).unwrap();
    fs::write(profile.join("flutter.json"),json!({
        "version":1,"flutter":std::env::var("SHARDPACER_TEST_FLUTTER").unwrap_or_else(|_|"/opt/flutter/bin/flutter".into()),
        "pub_cache":std::env::var("SHARDPACER_TEST_PUB_CACHE").ok(),
    }).to_string()).unwrap();
    f.add();
    dir
}

fn invoke(f: &Fixture, dir: &Path, action: &[&str], options: &[&str]) -> String {
    checked(
        command(f, dir, "mobile", action)
            .args(["--adapter", "flutter"])
            .args(options)
            .output()
            .unwrap(),
    )
}

fn reports(f: &Fixture, batch: &str, exit: i32) -> BTreeMap<String, (Start, Finish, String)> {
    let batch = batch.trim();
    let status = Command::new(binary())
        .arg("--server")
        .arg(&f.socket)
        .args(["--json", "batch", "wait", batch])
        .output()
        .unwrap();
    let db = database(f);
    let mut query = db
        .prepare(
            "SELECT a.start,r.delivery FROM attempts a JOIN results r USING(attempt_id)
        WHERE a.batch_id=? AND r.durable IS NOT NULL AND a.grant_sent IS NOT NULL",
        )
        .unwrap();
    let mut reports = BTreeMap::new();
    for row in query
        .query_map([batch], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .unwrap()
    {
        let (start, delivery) = row.unwrap();
        let start: Start = serde_json::from_str(&start).unwrap();
        let finish: Finish = serde_json::from_str(&delivery).unwrap();
        let file = start.selector.clone().unwrap();
        assert_eq!(start.identity.adapter, "flutter/v1");
        assert_eq!(file, start.identity.logical_path);
        finish.validate_for(&start).unwrap();
        let content = |name: &str| {
            finish.artifacts.get(name).and_then(|a| {
                fs::read_to_string(f.root.join("controller/objects").join(&a.sha256)).ok()
            })
        };
        assert!(
            finish.outcome.is_test_result(),
            "{file} {finish:?}, diagnostics {:?}",
            content("stderr")
        );
        let stdout = content("stdout").unwrap();
        let report = finish.adapter_report.as_ref().unwrap();
        assert_eq!(report["selector"], file);
        assert!(report["build"]["flutter"]["engineRevision"].is_string());
        assert_eq!(report["build"]["lock_sha256"].as_str().unwrap().len(), 64);
        assert_eq!(report["flutter"]["events"], "stdout");
        if finish.outcome == Outcome::Skipped {
            assert!(matches!(
                finish.runtime,
                Runtime::Incomplete {
                    lower_bound_nanos: 0
                }
            ));
        } else {
            assert!(matches!(finish.runtime,Runtime::Measured{nanos} if nanos>0));
        }
        assert!(reports.insert(file, (start, finish, stdout)).is_none());
    }
    assert_eq!(status.status.code(), Some(exit), "{status:?} {reports:?}");
    assert_eq!(
        serde_json::from_slice::<Value>(&status.stdout).unwrap()["batch_id"],
        batch
    );
    reports
}

#[test]
fn lists_and_runs_only_selected_unit_and_widget_files_over_ssh() {
    let f = Fixture::new(2);
    let dir = project(&f);
    let files = invoke(&f, &dir, &["test", "list"], &[]);
    assert_eq!(
        files.lines().collect::<Vec<_>>(),
        [WIDGET, "test/other_test.dart", UNIT]
    );
    let batch = invoke(
        &f,
        &dir,
        &["batch", "submit"],
        &["--test", UNIT, "--test", WIDGET],
    );
    let result = reports(&f, &batch, 0);
    assert_eq!(result.len(), 2);
    let (a, t, unit) = &result[UNIT];
    let (b, u, widget) = &result[WIDGET];
    assert_ne!(a.key.test_id, b.key.test_id);
    assert_eq!(a.snapshot_id, b.snapshot_id);
    assert_eq!((t.outcome, u.outcome), (Outcome::Passed, Outcome::Passed));
    let tu = t.adapter_report.as_ref().unwrap();
    let wu = u.adapter_report.as_ref().unwrap();
    assert_eq!(tu["build"], wu["build"]);
    assert_eq!(tu["flutter"]["passed"], 1);
    assert_eq!(tu["flutter"]["skipped"], 1);
    assert_eq!(wu["flutter"]["passed"], 2);
    assert!(unit.contains("UNIT-ONLY"));
    assert!(widget.contains("second") && !widget.contains("UNIT-ONLY"));
    for messages in [unit, widget] {
        assert!(messages.contains("basic") && !messages.contains("UNSELECTED"));
    }
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 3);
    assert!(!dir.join("pubspec.lock").exists());
    assert!(!dir.join(".dart_tool").exists());
}
