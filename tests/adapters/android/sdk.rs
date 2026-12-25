//! Exercise the real SSH runner and mount namespace with a tiny wrapper probe.
//! It checks the exposed SDK in both phases, before writing the JUnit file.
use super::*;
use sha2::{Digest, Sha256};

const NDK: &str = "29.0.14206865";
const OTHER: &str = "28.2.13676358";

fn write(path: &Path, rel: &str, content: &str) {
    let file = path.join(rel);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, content).unwrap();
}

fn sdk(root: &Path) -> PathBuf {
    let sdk = root.join("local sdk");
    for api in ["37", "37.1"] {
        let platform = sdk.join(format!("platforms/android-{api}"));
        write(&platform, "android.jar", api);
        write(
            &platform,
            "source.properties",
            &format!("AndroidVersion.ApiLevel={api}\n"),
        );
    }
    for rev in [NDK, OTHER] {
        let dir = sdk.join("ndk").join(rev);
        write(
            &dir,
            "source.properties",
            &format!("Pkg.Revision = {rev}\n"),
        );
        write(&dir, "ndk-build", "ndk launcher");
        write(&dir, "build/ndk-build", "ndk driver");
        write(&dir, "build/cmake/android.toolchain.cmake", "toolchain");
    }
    let tools = sdk.join("build-tools/35.0.0");
    write(&tools, "source.properties", "Pkg.Revision=35.0.0\n");
    write(&tools, "aapt2", "tool");
    write(&tools, "core-lambda-stubs.jar", "stubs");
    sdk
}

fn register(f: &Fixture, sdk: &Path, platform: &Value, ndk: Option<&str>) {
    let mut profile = json!({
        "version":1,"module":":alpha","variant":"debug","platform":platform,
        "build_tools":"35.0.0","jdk":env("SHARDPACER_TEST_JDK"),"android_sdk":sdk
    });
    if let Some(rev) = ndk {
        profile["ndk"] = json!(rev);
    }
    write(
        &f.root,
        "runner/environments/alpha/android-jvm.json",
        &profile.to_string(),
    );
}

#[test]
fn selects_exact_platform_and_only_the_requested_read_only_ndk() {
    let f = Fixture::new(1);
    let dir = project(&f);
    let sdk = sdk(&f.root);
    for (platform, ndk, api) in [(json!(37), None, "37"), (json!("37.1"), Some(NDK), "37.1")] {
        register(&f, &sdk, &platform, ndk);
        let probe = include_str!("../../fixtures/android/probe.sh")
            .replace("@API@", api)
            .replace("@NDK@", ndk.unwrap_or(""));
        fs::write(dir.join("gradlew"), probe).unwrap();
        let id = invoke(&f, &dir, "alpha", &["batch", "submit"], &["--test", JAVA]);
        let result = reports_for(&f, &id, 0, platform);
        let finish = &result[JAVA].1;
        assert_eq!(finish.outcome, Outcome::Passed);
        let build = &finish.adapter_report.as_ref().unwrap()["build"];
        assert_eq!(
            build["android_jar_sha256"],
            format!("{:x}", Sha256::digest(api))
        );
        if let Some(rev) = ndk {
            assert_eq!(build["ndk"]["revision"], rev);
            assert_eq!(build["ndk"]["sha256"].as_str().unwrap().len(), 64);
        } else {
            assert!(build.get("ndk").is_none());
        }
    }
}

#[test]
fn does_not_replace_a_missing_linked_or_mislabelled_component() {
    let f = Fixture::new(1);
    let dir = project(&f);
    let sdk = sdk(&f.root);
    fs::write(
        dir.join("gradlew"),
        "#!/bin/sh\necho 'unexpected Gradle call' >&2\nexit 32\n",
    )
    .unwrap();
    let reject = |api: &str, rev: &str, diagnostic: &str| {
        register(&f, &sdk, &json!(api), Some(rev));
        let out = command(&f, &dir, "alpha", &["batch", "submit"])
            .args(["--adapter", "android-jvm", "--all", "--json"])
            .output()
            .unwrap();
        assert!(!out.status.success());
        let error: Value =
            serde_json::from_slice(&out.stdout).unwrap_or_else(|_| panic!("{out:?}"));
        assert_eq!(error["type"], "collection_failed");
        assert_eq!(error["origin"], "android");
        let text = error["diagnosis"]
            .as_str()
            .unwrap_or_else(|| panic!("{error}"));
        assert!(
            text.contains(diagnostic) && !text.contains("unexpected Gradle call"),
            "{error}"
        );
    };
    reject(
        "37.2",
        NDK,
        "missing SDK component platforms/android-37.2 · profile platform=37.2",
    );
    reject(
        "37.1",
        "29.1.1",
        "missing SDK component ndk/29.1.1 · profile ndk=29.1.1",
    );
    let tools = sdk.join("build-tools/35.0.0");
    fs::rename(&tools, sdk.join("other-tools")).unwrap();
    reject(
        "37.1",
        NDK,
        "missing SDK component build-tools/35.0.0 · profile build_tools=35.0.0",
    );
    fs::rename(sdk.join("other-tools"), &tools).unwrap();
    write(&tools, "source.properties", "Pkg.Revision=34.0.1");
    reject(
        "37.1",
        NDK,
        "build tools revision · profile build_tools=35.0.0 · installed 34.0.1",
    );
    write(&tools, "source.properties", "Pkg.Revision=35.0.0");
    reject("37.1", "../../outside", "revision");
    let platform = sdk.join("platforms/android-37.1");
    write(&platform, "source.properties", "AndroidVersion.ApiLevel=37");
    reject(
        "37.1",
        NDK,
        "platform version · profile platform=37.1 · installed 37",
    );
    write(
        &platform,
        "source.properties",
        "AndroidVersion.ApiLevel=37.1",
    );
    let ndk = sdk.join("ndk").join(NDK);
    write(&ndk, "source.properties", &format!("Pkg.Revision={OTHER}"));
    reject(
        "37.1",
        NDK,
        &format!("NDK revision · profile ndk={NDK} · installed {OTHER}"),
    );
    write(
        &ndk,
        "source.properties",
        &format!("Pkg.Revision={NDK}\nPkg.Revision={OTHER}"),
    );
    reject("37.1", NDK, "duplicate Pkg.Revision");
    write(&ndk, "source.properties", &format!("Pkg.Revision={NDK}"));
    fs::remove_file(ndk.join("ndk-build")).unwrap();
    std::os::unix::fs::symlink("/usr/bin/true", ndk.join("ndk-build")).unwrap();
    reject("37.1", NDK, "linked SDK file");
    let outside = f.root.join("outside");
    fs::rename(&ndk, &outside).unwrap();
    std::os::unix::fs::symlink(outside, ndk).unwrap();
    reject("37.1", NDK, "component link");
    let count: i64 = database(&f)
        .query_row("SELECT count(*) FROM batches", [], |row| row.get(0))
        .unwrap();
    assert_eq!(count, 0);
}
