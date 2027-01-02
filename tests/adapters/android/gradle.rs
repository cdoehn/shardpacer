//! Exercise the real Java plugin, without an Android project, SDK or variant.
use super::*;

fn java_project(f: &Fixture) -> PathBuf {
    let dir = f.root.join("plain java");
    fs::create_dir_all(dir.join("gradle/wrapper")).unwrap();
    let wrapper = PathBuf::from(env("SHARDPACER_TEST_GRADLE_WRAPPER"));
    for file in [
        "gradlew",
        "gradle/wrapper/gradle-wrapper.jar",
        "gradle/wrapper/gradle-wrapper.properties",
    ] {
        fs::copy(wrapper.join(file), dir.join(file)).unwrap();
    }
    fs::write(dir.join("settings.gradle"), "rootProject.name = 'plain'").unwrap();
    fs::write(
        dir.join("build.gradle"),
        r#"
plugins { id 'java' }
repositories { mavenCentral() }
dependencies { testImplementation 'junit:junit:4.13.2' }
assert !System.getenv('ANDROID_HOME') && !System.getenv('ANDROID_SDK_ROOT')
"#,
    )
    .unwrap();
    fs::write(
        dir.join("gradle.properties"),
        "org.gradle.jvmargs=-Xmx512m -XX:ActiveProcessorCount=2\n",
    )
    .unwrap();
    let src = dir.join("src/test/java/example");
    fs::create_dir_all(&src).unwrap();
    fs::write(
        src.join("SimpleTest.java"),
        r#"
package example;
import org.junit.*;
public class SimpleTest {
    @Test public void normal() { Assert.assertEquals(4, 2+2); }
    @Ignore @Test public void skipped() { Assert.fail(); }
    @Test public void broken() { Assert.assertEquals(4, 3); }
}
"#,
    )
    .unwrap();
    let profile = f.root.join("runner/environments/plain");
    fs::create_dir_all(&profile).unwrap();
    fs::write(
        profile.join("gradle-jvm.json"),
        json!({
            "version":1,"jdk":env("SHARDPACER_TEST_JDK"),
            "gradle_user_home":env("SHARDPACER_TEST_GRADLE_HOME")
        })
        .to_string(),
    )
    .unwrap();
    f.add();
    dir
}

#[test]
fn plain_gradle_jvm_matches_java_without_android() {
    let _guard = GRADLE_CACHE.lock().unwrap();
    let f = Fixture::new(1);
    let dir = java_project(&f);
    let invoke = |action: &[&str], args: &[&str]| {
        checked(
            command(&f, &dir, "plain", action)
                .args(["--adapter", "gradle-jvm"])
                .args(args)
                .output()
                .unwrap(),
        )
    };
    let list = invoke(&["test", "list"], &[]);
    assert_eq!(list.lines().count(), 3);
    let id = invoke(&["batch", "submit"], &["--all", "--single-session"]);
    let batch = |verb: &str| {
        Command::new(binary())
            .arg("--server")
            .arg(&f.socket)
            .args(["--json", "batch", verb, id.trim()])
            .output()
            .unwrap()
    };
    let wait = batch("wait");
    assert_eq!(wait.status.code(), Some(1), "{wait:?}");
    let result: Value = serde_json::from_str(&checked(batch("results"))).unwrap();
    let mut actual = BTreeMap::new();
    for row in result["results"].as_array().unwrap() {
        let name = row["selector"].as_str().unwrap();
        assert!(list.lines().any(|id| id == name));
        assert!(
            actual
                .insert(name.to_owned(), row["outcome"].as_str().unwrap())
                .is_none()
        );
    }
    assert!(!dir.join("build").exists());
    // Read a fresh direct build only after both ShardPacer snapshots have finished.
    let direct = Command::new(dir.join("gradlew"))
        .current_dir(&dir)
        .env("JAVA_HOME", env("SHARDPACER_TEST_JDK"))
        .env("GRADLE_USER_HOME", env("SHARDPACER_TEST_GRADLE_HOME"))
        .env_remove("ANDROID_HOME")
        .env_remove("ANDROID_SDK_ROOT")
        .args([
            "--offline",
            "--no-daemon",
            "--max-workers=1",
            "--no-build-cache",
            ":test",
            "--rerun",
        ])
        .output()
        .unwrap();
    assert_eq!(direct.status.code(), Some(1), "{direct:?}");
    let text = fs::read_to_string(dir.join("build/test-results/test/TEST-example.SimpleTest.xml"))
        .unwrap();
    let doc = roxmltree::Document::parse(&text).unwrap();
    let mut expected = BTreeMap::new();
    for case in doc.descendants().filter(|n| n.has_tag_name("testcase")) {
        let state = if case.children().any(|n| n.has_tag_name("skipped")) {
            "skipped"
        } else if case.children().any(|n| n.has_tag_name("failure")) {
            "failed"
        } else {
            "passed"
        };
        expected.insert(
            format!(
                ":test#example.SimpleTest.{}",
                case.attribute("name").unwrap()
            ),
            state,
        );
    }
    assert_eq!(expected.len(), 3);
    assert_eq!(actual, expected);
}
