//! Compare complete Flutter files against the same SDK, independently of
//! ShardPacer's parser. Observe starts even when the checkout is discarded.
use super::*;
use std::io::Read;
use std::net::TcpListener;
use std::time::Duration;

const OTHER: &str = "test/other_test.dart";
const MIXED: &str = r#"
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  late List<int> shared;
  setUpAll(() {
    shared = <int>[42];
    print('GROUP-OPEN');
  });
  tearDownAll(() => print('GROUP-CLOSE:${shared.join(',')}'));
  testWidgets('basic', (WidgetTester t) async {
    expect(shared.single, 42);
    shared.add(20);
    await t.pumpWidget(const Text('visible', textDirection: TextDirection.ltr));
    expect(find.text('visible'), findsOneWidget);
  });
  testWidgets('broken', (WidgetTester t) async {
    expect(shared, [42, 20]);
    shared.add(7);
    await t.pumpWidget(const Text('visible', textDirection: TextDirection.ltr));
    expect(find.text('absent'), findsOneWidget, reason: 'WIDGET-NOT-FOUND-106');
  });
}
"#;

fn observed_project(f: &Fixture, listener: &TcpListener) -> PathBuf {
    let dir = project(f);
    fs::write(dir.join(WIDGET), MIXED).unwrap();
    let other = r#"
import 'dart:io';
import 'package:flutter_test/flutter_test.dart';
Future<void> main() async {
  final channel = await Socket.connect(InternetAddress.loopbackIPv4, PORT);
  channel.write('OTHER-STARTED');
  await channel.close();
  test('other', () => expect(6 * 7, 42));
}
"#;
    let port = listener.local_addr().unwrap().port();
    fs::write(dir.join(OTHER), other.replace("PORT", &port.to_string())).unwrap();
    dir
}

fn assert_no_start(listener: &TcpListener) {
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}

// Use a separate copy for pub get and compilation. Neither the direct run nor
// its generated files should change the snapshot submitted to ShardPacer.
fn direct(f: &Fixture, dir: &Path) -> PathBuf {
    let native = f.root.join("direct");
    fs::create_dir_all(native.join("test/nested")).unwrap();
    for file in ["pubspec.yaml", UNIT, WIDGET, OTHER] {
        fs::copy(dir.join(file), native.join(file)).unwrap();
    }
    let mut get = flutter(&native);
    get.args(["pub", "get"]);
    if std::env::var_os("SHARDPACER_TEST_PUB_CACHE").is_some() {
        get.arg("--offline");
    }
    let output = get.output().unwrap();
    assert!(output.status.success(), "{output:?}");
    native
}

fn flutter(dir: &Path) -> Command {
    let mut cmd = Command::new(
        std::env::var_os("SHARDPACER_TEST_FLUTTER")
            .unwrap_or_else(|| "/opt/flutter/bin/flutter".into()),
    );
    cmd.current_dir(dir)
        .env("CI", "true")
        .env("FLUTTER_SUPPRESS_ANALYTICS", "true")
        .env("DART_SUPPRESS_ANALYTICS", "true")
        .arg("--no-version-check");
    if let Some(cache) = std::env::var_os("SHARDPACER_TEST_PUB_CACHE") {
        cmd.env("PUB_CACHE", cache);
    }
    cmd
}

#[derive(Debug, PartialEq)]
struct Observation {
    cases: Vec<(String, String, bool)>,
    messages: Vec<String>,
    success: bool,
}

fn observe(stream: &str, file: &str) -> Observation {
    let mut cases = vec![];
    let mut messages = vec![];
    let mut names = BTreeMap::new();
    let mut suites = vec![];
    let mut success = None;
    for line in stream.lines().filter(|s| !s.trim().is_empty()) {
        let event: Value = serde_json::from_str(line).unwrap();
        match event["type"].as_str() {
            Some("suite") => suites.push(PathBuf::from(event["suite"]["path"].as_str().unwrap())),
            Some("testStart") => {
                let test = &event["test"];
                names.insert(
                    test["id"].as_u64().unwrap(),
                    test["name"].as_str().unwrap().to_owned(),
                );
            }
            Some("testDone") if event["hidden"] == false => cases.push((
                names[&event["testID"].as_u64().unwrap()].clone(),
                event["result"].as_str().unwrap().to_owned(),
                event["skipped"].as_bool().unwrap(),
            )),
            Some("print") => {
                // Absolute paths in the trace and the VM's timing differ.
                let message = event["message"].as_str().unwrap();
                messages.push(message.split("\n\n").next().unwrap().to_owned());
            }
            Some("error") => messages.push(event["error"].as_str().unwrap().to_owned()),
            Some("done") => success = event["success"].as_bool(),
            _ => {}
        }
    }
    assert_eq!(suites.len(), 1);
    assert!(suites[0].ends_with(file));
    Observation {
        cases,
        messages,
        success: success.unwrap(),
    }
}

#[test]
fn matches_direct_flutter_including_group_lifetime_failure_and_unselected_file() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let f = Fixture::new(1);
    let dir = observed_project(&f, &listener);
    let native = direct(&f, &dir);
    let lock = shardpacer::domain::digest(&fs::read(native.join("pubspec.lock")).unwrap());
    assert_eq!(
        invoke(&f, &dir, &["test", "list"], &[])
            .lines()
            .collect::<Vec<_>>(),
        [WIDGET, OTHER, UNIT]
    );
    assert_no_start(&listener);
    let batch = invoke(
        &f,
        &dir,
        &["batch", "submit"],
        &["--test", UNIT, "--test", WIDGET],
    );
    let results = reports(&f, &batch, 1);
    assert_eq!(results.len(), 2);
    assert_ne!(results[UNIT].0.key.test_id, results[WIDGET].0.key.test_id);
    assert_no_start(&listener);

    for file in [UNIT, WIDGET] {
        let (_, finish, stream) = &results[file];
        let report = finish.adapter_report.as_ref().unwrap();
        let output = flutter(&native)
            .args(["test", "--machine", "--no-pub", file])
            .output()
            .unwrap();
        let expected = observe(&String::from_utf8(output.stdout).unwrap(), file);
        let widget = file == WIDGET;
        assert_eq!(output.status.code(), Some(i32::from(widget)));
        assert_eq!(report["exit_code"], output.status.code().unwrap());
        assert_eq!(report["build"]["lock_sha256"], lock);
        assert_eq!(expected.success, !widget);
        assert_eq!(
            finish.outcome,
            if widget {
                Outcome::Failed
            } else {
                Outcome::Passed
            }
        );
        assert_eq!(observe(stream, file), expected);
        let (second, result) = if widget {
            ("broken", "error")
        } else {
            ("ignored", "success")
        };
        assert_eq!(
            expected.cases,
            [
                ("basic".into(), "success".into(), false),
                (second.into(), result.into(), !widget),
            ]
        );
        assert_eq!(
            report["flutter"],
            json!({
                "passed":1,"failed":u8::from(widget),"skipped":u8::from(!widget),"events":"stdout"
            })
        );
        if widget {
            let markers: Vec<_> = expected
                .messages
                .iter()
                .map(String::as_str)
                .filter(|s| s.starts_with("GROUP-"))
                .collect();
            assert_eq!(markers, ["GROUP-OPEN", "GROUP-CLOSE:42,20,7"]);
            assert!(
                expected
                    .messages
                    .iter()
                    .any(|m| m.contains("WIDGET-NOT-FOUND-106"))
            );
        }
    }
    assert_no_start(&listener);

    // Positive control through the same sandbox and marker channel.
    let control = invoke(&f, &dir, &["batch", "submit"], &["--test", OTHER]);
    let selected = reports(&f, &control, 0);
    assert_eq!(selected.len(), 1);
    assert_eq!(selected[OTHER].1.outcome, Outcome::Passed);
    let (mut link, _) = listener.accept().unwrap();
    link.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut marker = String::new();
    link.read_to_string(&mut marker).unwrap();
    assert_eq!(marker, "OTHER-STARTED");
    assert_no_start(&listener);
    assert!(!dir.join("pubspec.lock").exists());
    assert!(!dir.join(".dart_tool").exists());
}
