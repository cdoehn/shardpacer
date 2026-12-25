use super::*;

fn prepare(f: &Fixture) -> (PathBuf, PathBuf) {
    let repo = project(f);
    let home = f.root.join("prepared Maven");
    let packages = home.join("repository");
    let artifact = packages.join("offline/sample/helper/1.0");
    fs::create_dir_all(&artifact).unwrap();
    fs::write(home.join("settings.xml"), "private settings").unwrap();
    fs::write(artifact.join("helper-1.0.pom"),r#"<project><modelVersion>4.0.0</modelVersion><groupId>offline.sample</groupId><artifactId>helper</artifactId><version>1.0</version></project>"#).unwrap();
    let src = home.join("Helper.java");
    fs::write(
        &src,
        "package sample; public class Helper { public static int value() { return 73; } }",
    )
    .unwrap();
    let bin = PathBuf::from(env("SHARDPACER_TEST_JDK")).join("bin");
    checked(
        Command::new(bin.join("javac"))
            .args(["--release", "8", "-d"])
            .arg(&home)
            .arg(src)
            .output()
            .unwrap(),
    );
    checked(
        Command::new(bin.join("jar"))
            .arg("cf")
            .arg(artifact.join("helper-1.0.jar"))
            .arg("-C")
            .arg(&home)
            .arg("sample")
            .output()
            .unwrap(),
    );
    let profile = f.root.join("runner/environments/alpha/android-jvm.json");
    let mut data: Value = serde_json::from_slice(&fs::read(&profile).unwrap()).unwrap();
    data["maven_repository"] = json!(&packages);
    fs::write(profile, data.to_string()).unwrap();
    fs::write(
        repo.join("alpha/build.gradle"),
        r#"
assert gradle.startParameter.offline
repositories { mavenLocal() }
dependencies { testImplementation 'offline.sample:helper:1.0' }
"#,
    )
    .unwrap();
    fs::write(repo.join("alpha/src/test/java/probe/JavaTest.java"),r#"package probe;
import org.junit.Test;
import static org.junit.Assert.*;
import java.nio.file.*;
public class JavaTest {
    @Test public void sameName() throws Exception {
        assertEquals(73, sample.Helper.value());
        Path home = Paths.get(System.getProperty("user.home"),".m2");
        assertFalse(Files.exists(home.resolve("settings.xml")));
        assertTrue(Files.isRegularFile(home.resolve("repository/offline/sample/helper/1.0/helper-1.0.jar")));
        Files.createFile(home.resolve("repository/private-copy"));
    }
}"#).unwrap();
    (repo, packages)
}

#[test]
fn maven_repository_provides_a_local_test_dependency_in_a_private_view() {
    let _guard = GRADLE_CACHE.lock().unwrap();
    let f = Fixture::new(1);
    let (repo, packages) = prepare(&f);
    let batch = invoke(&f, &repo, "alpha", &["batch", "submit"], &["--test", JAVA]);
    let results = reports(&f, &batch, 0);
    let finish = &results[JAVA].1;
    assert_eq!(finish.outcome, Outcome::Passed, "{finish:?}");
    assert_eq!(
        finish.adapter_report.as_ref().unwrap()["build"]["maven_sha256"]
            .as_str()
            .unwrap()
            .len(),
        64
    );
    assert!(!packages.join("private-copy").exists());
    assert!(!repo.join(".m2").exists());
}
