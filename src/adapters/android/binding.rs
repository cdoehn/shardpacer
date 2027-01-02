//! Compute the binding inside the read-only toolchain namespace before running Gradle.
use super::*;
use components::Field;
use sha2::{Digest, Sha256};
use std::io;

fn fingerprint(root: &Path, files: &[&str]) -> Result<String> {
    let mut hash = Sha256::new();
    for name in files {
        let mut file = File::open(root.join(name)).map_err(|e| invalid(format!("{name}: {e}")))?;
        if !file.metadata()?.is_file() {
            return Err(invalid(format!("not a file: {name}")));
        }
        if files.len() > 1 {
            hash.update(file.metadata()?.len().to_be_bytes());
        }
        io::copy(&mut file, &mut hash)?;
    }
    Ok(format!("{:x}", hash.finalize()))
}

fn component(root: &Path, file: &str) -> Result<std::path::PathBuf> {
    let path = root.join(file);
    if !path.is_file() || path.canonicalize()? != path {
        return Err(invalid(format!(
            "missing or linked SDK file {}",
            path.display()
        )));
    }
    Ok(path)
}

fn property(root: &Path, key: &str) -> Result<String> {
    let data = fs::read_to_string(component(root, "source.properties")?)?;
    let mut values = data.lines().filter_map(|line| {
        let (name, value) = line.split_once('=')?;
        (name.trim() == key).then(|| value.trim())
    });
    match (values.next(), values.next()) {
        (Some(value), None) => Ok(value.to_owned()),
        _ => Err(invalid(format!(
            "missing or duplicate {key} in {}",
            root.display()
        ))),
    }
}

fn check_revision(path: &Path, revision: &str, field: Field) -> Result<()> {
    let actual = property(path, "Pkg.Revision")?;
    if actual != revision {
        return Err(field.mismatch(revision, &actual));
    }
    Ok(())
}

fn ndk(sdk: &Path, revision: &str) -> Result<sdk::Ndk> {
    let path = sdk.join("ndk").join(revision);
    check_revision(&path, revision, Field::Ndk)?;
    let files = [
        "source.properties",
        "ndk-build",
        "build/ndk-build",
        "build/cmake/android.toolchain.cmake",
    ];
    for name in files {
        component(&path, name)?;
    }
    Ok(sdk::Ndk {
        revision: revision.to_owned(),
        sha256: fingerprint(&path, &files)?,
    })
}

fn android(context: &selection::Context, sdk: &Path) -> Result<BuildTools> {
    let platform = sdk.join(format!("platforms/android-{}", context.platform));
    let tools = sdk.join("build-tools").join(&context.build_tools);
    component(&platform, "android.jar")?;
    if platform.join("source.properties").try_exists()? {
        let api = property(&platform, "AndroidVersion.ApiLevel")?;
        // The SDK manager can describe android-37 as API 37.0.
        if api != context.platform.to_string()
            && !matches!(context.platform, sdk::Platform::Api(n) if api == format!("{n}.0"))
        {
            return Err(Field::Platform.mismatch(&context.platform.to_string(), &api));
        }
    }
    check_revision(&tools, &context.build_tools, Field::BuildTools)?;
    Ok(BuildTools::Android {
        platform: context.platform.clone(),
        ndk: context
            .ndk
            .as_deref()
            .map(|revision| ndk(sdk, revision))
            .transpose()?,
        android_jar_sha256: fingerprint(&platform, &["android.jar"])?,
        build_tools: context.build_tools.clone(),
        build_tools_sha256: fingerprint(
            &tools,
            &["source.properties", "aapt2", "core-lambda-stubs.jar"],
        )?,
    })
}

pub(super) fn verify(request: &Request, work: &Path, jdk: &Path, sdk: &Path) -> Result<Build> {
    let context = &request.profile;
    let mut tasks = context.tasks()?.into_iter();
    let build = Build {
        task: tasks.next().ok_or_else(|| invalid("missing Gradle task"))?,
        additional_tasks: tasks.collect(),
        maven_sha256: maven::bind(
            request.maven.then_some(Path::new(maven::LOCAL)),
            request.run.as_ref().map(|(_, b)| b),
        )?,
        // Profile checks have no project. The real invocation always hashes
        // the pinned wrapper before it is allowed to execute.
        wrapper_sha256: if crate::runner::tools::probing() {
            request
                .run
                .as_ref()
                .map(|(_, b)| b.wrapper_sha256.clone())
                .unwrap_or_default()
        } else {
            fingerprint(
                work,
                &[
                    "gradlew",
                    "gradle/wrapper/gradle-wrapper.jar",
                    "gradle/wrapper/gradle-wrapper.properties",
                ],
            )?
        },
        jdk_sha256: fingerprint(jdk, &["release", "bin/java", "bin/javac"])?,
        tools: match context {
            selection::Project::Android(profile) => android(profile, sdk)?,
            selection::Project::Jvm { .. } => BuildTools::Jvm {
                gradle_jvm: JavaProfile::V1,
            },
        },
    };
    if request
        .run
        .as_ref()
        .is_some_and(|(_, expected)| &build != expected)
    {
        return Err(invalid(
            "wrapper, JDK, SDK, NDK or task changed since collection",
        ));
    }
    Ok(build)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_changed_bindings_before_invoking_gradle() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().canonicalize().unwrap();
        let write = |name: &str, data: &str| {
            let file = base.join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, data).unwrap();
        };
        for file in [
            "gradlew",
            "gradle/wrapper/gradle-wrapper.jar",
            "gradle/wrapper/gradle-wrapper.properties",
            "release",
            "bin/java",
            "bin/javac",
            "build-tools/35.0.0/aapt2",
            "build-tools/35.0.0/core-lambda-stubs.jar",
            "platforms/android-37.1/android.jar",
            "platforms/android-37/android.jar",
            "ndk/29.0.1/ndk-build",
            "ndk/29.0.1/build/ndk-build",
            "ndk/29.0.1/build/cmake/android.toolchain.cmake",
        ] {
            write(file, "original");
        }
        write(
            "build-tools/35.0.0/source.properties",
            "Pkg.Revision = 35.0.0",
        );
        write(
            "platforms/android-37/source.properties",
            "AndroidVersion.ApiLevel=37.0",
        );
        write(
            "platforms/android-37.1/source.properties",
            "AndroidVersion.ApiLevel=37.1",
        );
        write("ndk/29.0.1/source.properties", "Pkg.Revision=29.0.1");
        let mut req = Request {
            gradle_selection: None,
            profile: selection::Project::Android(selection::Context {
                modules: vec![selection::Target {
                    module: ":app".into(),
                    variant: "debug".into(),
                }],
                platform: sdk::Platform::Minor("37.1".into()),
                ndk: Some("29.0.1".into()),
                build_tools: "35.0.0".into(),
            }),
            offline: true,
            maven: false,
            run: None,
        };
        fn android_profile(req: &mut Request) -> &mut selection::Context {
            match &mut req.profile {
                selection::Project::Android(p) => p,
                _ => panic!("expected Android fixture"),
            }
        }
        let check = |r: &Request| verify(r, &base, &base, &base);
        let build = check(&req).unwrap();
        assert!(
            serde_json::to_value(&build)
                .unwrap()
                .get("additional_tasks")
                .is_none()
        );
        assert!(
            serde_json::to_value(&build)
                .unwrap()
                .get("maven_sha256")
                .is_none()
        );
        let mut plain = Request {
            gradle_selection: None,
            profile: selection::Project::Jvm {
                tasks: vec![":test".into()],
            },
            offline: true,
            maven: false,
            run: None,
        };
        let plain_check = |r: &Request| verify(r, &base, &base, &base.join("no-sdk"));
        let jvm = plain_check(&plain).unwrap();
        assert_eq!(jvm.kind(), Kind::GradleJvm);
        let mut mixed = serde_json::to_value(&build).unwrap();
        mixed["gradle_jvm"] = serde_json::json!("v1");
        assert!(serde_json::from_value::<Build>(mixed).is_err());
        plain.run = Some((vec![":test#p.C.method".to_string()], build.clone()));
        assert!(plain_check(&plain).is_err());
        plain.run = Some((vec![":test#p.C.method".to_string()], jvm.clone()));
        for file in [
            "gradlew",
            "gradle/wrapper/gradle-wrapper.jar",
            "gradle/wrapper/gradle-wrapper.properties",
            "release",
            "bin/java",
            "bin/javac",
        ] {
            write(file, "changed");
            assert!(plain_check(&plain).is_err(), "{file}");
            write(file, "original");
            assert_eq!(plain_check(&plain).unwrap(), jvm);
        }
        plain.profile = selection::Project::Jvm {
            tasks: vec![":other:test".into()],
        };
        assert!(plain_check(&plain).is_err());
        let packages = base.join("repository");
        let archive = "repository/sample/helper/1/helper-1.jar";
        write(archive, "first");
        let mut with_maven = build.clone();
        with_maven.maven_sha256 = maven::bind(Some(&packages), None).unwrap();
        assert_eq!(
            maven::bind(Some(&packages), Some(&with_maven)).unwrap(),
            with_maven.maven_sha256
        );
        assert!(maven::bind(None, Some(&with_maven)).is_err());
        assert!(maven::bind(Some(&packages), Some(&build)).is_err());
        write(archive, "other");
        assert!(maven::bind(Some(&packages), Some(&with_maven)).is_err());
        android_profile(&mut req).modules.push(selection::Target {
            module: ":shop:lib".into(),
            variant: "release".into(),
        });
        let both = check(&req).unwrap();
        let other = ":shop:lib:testReleaseUnitTest#probe.Test.method";
        let selected = both.for_selector(other).unwrap();
        assert_eq!(selected.task, ":shop:lib:testReleaseUnitTest");
        assert!(selected.additional_tasks.is_empty());
        assert!(build.for_selector(other).is_err());
        assert!(
            both.for_selector(":app:testReleaseUnitTest#probe.Test.method")
                .is_err()
        );
        req.run = Some((vec![other.into()], both.clone()));
        android_profile(&mut req).modules.reverse();
        assert_eq!(check(&req).unwrap(), both);
        android_profile(&mut req).modules.remove(0);
        assert!(check(&req).is_err());
        req.run = Some((
            vec![":app:testDebugUnitTest#probe.Test.method".into()],
            build,
        ));
        assert!(check(&req).is_ok());
        android_profile(&mut req).platform = sdk::Platform::Api(37);
        assert!(check(&req).is_err());
        android_profile(&mut req).platform = sdk::Platform::Minor("37.1".into());
        android_profile(&mut req).ndk = None;
        assert!(check(&req).is_err());
        req.run = None;
        android_profile(&mut req).platform = sdk::Platform::Api(37);
        let legacy = check(&req).unwrap();
        let data = serde_json::to_value(&legacy).unwrap();
        assert_eq!(data["platform"], 37);
        assert!(data.get("ndk").is_none());
        assert_eq!(serde_json::from_value::<Build>(data).unwrap(), legacy);
        android_profile(&mut req).ndk = Some("29.0.1".into());
        android_profile(&mut req).platform = sdk::Platform::Minor("37.1".into());
        req.run = Some((
            vec![":app:testDebugUnitTest#probe.Test.method".into()],
            check(&req).unwrap(),
        ));
        for file in [
            "platforms/android-37.1/android.jar",
            "ndk/29.0.1/ndk-build",
            "ndk/29.0.1/build/cmake/android.toolchain.cmake",
        ] {
            write(file, "replaced");
            assert!(check(&req).is_err(), "{file}");
            write(file, "original");
            assert!(check(&req).is_ok());
        }
    }
}
