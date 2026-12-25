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
    // Resolve the very same JAR via the wrapper outside of ShardPacer.
    // Use a clean private Java home for the direct comparison too.
    let clean = f.root.join("reference-maven");
    let relative = "offline/sample/helper/1.0";
    let dest = clean.join(".m2/repository").join(relative);
    fs::create_dir_all(&dest).unwrap();
    for file in ["helper-1.0.jar", "helper-1.0.pom"] {
        fs::copy(packages.join(relative).join(file), dest.join(file)).unwrap();
    }
    let mut gradle = reference::gradle(&repo, &f);
    gradle.env(
        "JAVA_TOOL_OPTIONS",
        format!("-Duser.home={}", clean.display()),
    );
    let direct = reference::native(&repo, gradle, "alpha", &[JAVA.to_owned()], 0);
    assert_eq!(direct[JAVA], None);
    assert!(clean.join(".m2/repository/private-copy").is_file());
}

#[test]
fn maven_repository_missing_artifact_names_the_dependency_and_rejects_submission() {
    let _guard = GRADLE_CACHE.lock().unwrap();
    let f = Fixture::new(1);
    let (repo, packages) = prepare(&f);
    fs::remove_file(packages.join("offline/sample/helper/1.0/helper-1.0.jar")).unwrap();
    let out = command(&f, &repo, "alpha", &["batch", "submit", "--all", "--json"])
        .args(["--adapter", "android-jvm"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    let error: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(error["type"], "collection_failed");
    assert!(
        error["diagnosis"]
            .as_str()
            .unwrap()
            .contains("offline.sample:helper:1.0"),
        "{error}"
    );
    assert_eq!(
        database(&f)
            .query_row("SELECT count(*) FROM batches", [], |row| row
                .get::<_, usize>(0))
            .unwrap(),
        0
    );
}

#[test]
fn maven_repository_parallel_jobs_never_share_writes_or_user_settings() {
    use std::{io::Write, net::TcpListener, process::Stdio};
    let f = Fixture::new(2);
    let (repo, packages) = prepare(&f);
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    server.set_nonblocking(true).unwrap();
    let port = server.local_addr().unwrap().port();
    // Hold the first invocation open until a second one has modified the same path.
    fs::write(repo.join("gradlew"),r#"#!/bin/bash
set -eu
dest="$HOME/.m2/repository/offline/sample/helper/1.0/helper-1.0.pom"
test ! -e "$HOME/.m2/settings.xml"
grep -q '<version>1.0' "$dest"
exec 3<>/dev/tcp/127.0.0.1/PORT
echo ready >&3
read -r -t 25 id <&3
echo "$id" >"$dest"
echo written >&3
read -r -t 25 go <&3
test "$(cat "$dest")" = "$id"
out=/work/junit
/shardpacer runner-android-report :alpha:testDebugUnitTest "$out"
mkdir -p "$out"
echo '<testsuite tests="1" failures="0" errors="0" skipped="1"><testcase classname="probe.JavaTest" name="sameName" time="0"><skipped/></testcase></testsuite>' > "$out/TEST-local.xml"
"#.replace("PORT",&port.to_string())).unwrap();
    let start = || {
        command(&f, &repo, "alpha", &["test", "list"])
            .args(["--adapter", "android-jvm"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    };
    let enter = |label: &str| {
        use std::io::{BufRead, BufReader};
        let child = start();
        let mut conn = crate::collection::next(&server, "ready");
        writeln!(conn, "{label}").unwrap();
        let mut ack = String::new();
        BufReader::new(&conn).read_line(&mut ack).unwrap();
        assert_eq!(ack.trim(), "written");
        (child, conn)
    };
    let a = enter("first");
    let b = enter("second");
    for (child, mut conn) in [a, b] {
        writeln!(conn, "go").unwrap();
        assert_eq!(checked(child.wait_with_output().unwrap()).trim(), JAVA);
    }
    assert!(
        fs::read_to_string(packages.join("offline/sample/helper/1.0/helper-1.0.pom"))
            .unwrap()
            .contains("<version>1.0")
    );
}
