use super::*;

fn parse(text: &str) -> String {
    let mut hint = BuildHint::default();
    hint.scan(text.as_bytes());
    hint.render("discovery".into())
}

#[test]
fn build_diagnoses_require_a_real_status_during_resolution() {
    for wrong in [
        "Could not resolve org.sample:lib:1.0.\nHTTP 404: file missing",
        "Could not download package\nconnection timeout after 429 ms",
        "Test.test_HTTP_429\nstatus code 429",
        "Could not resolve test429\nExample.kt:429:5: warning: unused",
        "Could not resolve foo\nHTTP 4291",
        "Could not resolve foo\nhttps://example.org/a?response=HTTP 429",
        "Could not resolve foo\nnot an HTTP 429 error",
        "Could not resolve foo\nHTTP 404\nTest HTTP 429",
    ] {
        assert!(!parse(wrong).contains("prepared local cache"), "{wrong}");
    }
    for ok in [
        "Could not GET https://example.invalid/?password=abc. Received status code 429 from server: Too Many Requests",
        "Could not resolve org.sample:lib:1.0.\nHTTP/1.1 429 Too Many Requests",
        "error: failed to download from https://example.invalid/\n  failed to get successful HTTP response from server, got 429",
    ] {
        let text = parse(ok);
        assert!(
            text.contains("HTTP 429")
                && text.contains("prepared local cache")
                && !text.contains("example.invalid"),
            "{text}"
        );
    }
}

#[test]
fn build_diagnoses_bound_and_clean_multilingual_compiler_messages() {
    for (line, needle) in [
        (
            "\x1b[31me: file:///work/Äpfel.kt:123:2 Unresolved reference: test\x1b[0m",
            "Äpfel.kt:123",
        ),
        (
            "w: Warning\ne: /work/Old.kt: (23, 9): Type mismatch",
            "Old.kt:23",
        ),
        (
            "src/Example.java:29: error: cannot find symbol",
            "Example.java:29",
        ),
        ("main.c:29:4: fatal error: missing.h", "main.c:29"),
        (
            "error[E0382]: use of moved value\n   --> src/lib.rs:5:1",
            "lib.rs:5",
        ),
        ("lib/main.dart:3:7: Error: Type not found", "main.dart:3"),
    ] {
        let text = parse(&format!(
            "{}\n{line}\nfailed.c:12:8: error: ignored",
            "w".repeat(9000)
        ));
        assert!(
            text.contains(needle) && !text.contains("ignored") && !text.contains('\x1b'),
            "{text}"
        );
    }
    for message in [
        "see https://u:p@site/?secret=hidden",
        "PASSWORD=hidden",
        "Authorization: Bearer hidden",
        "api_key=hidden",
        "apiKey=hidden",
        "passphrase: hidden",
    ] {
        let text = parse(&format!("lib/a.dart:3:9: Error: {message}"));
        assert!(
            !text.contains("hidden") && text.contains("a.dart:3"),
            "{text}"
        );
    }
    let long = parse(&format!(
        "e: /work/Long.kt:2:1 Error in {}",
        "ä".repeat(200_000)
    ));
    assert!(long.contains("Long.kt:2") && long.len() < 460);
}

#[test]
fn build_diagnoses_only_copy_known_task_and_coordinate_syntax() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("stdout"),b"> Execution failed for task ':app:compileDebugKotlin'.\n> Could not resolve org.sample:lib:1.0.\n> GET https://user:pw@example/?token=k").unwrap();
    let hint = BuildHint::default().read_logs(root.path(), ":app:testDebugUnitTest");
    assert_eq!(
        hint.render("build".into()),
        "build · task :app:compileDebugKotlin · dependency org.sample:lib:1.0"
    );
    assert_eq!(
        summary(Some("secret"), Some("password=abc"), None),
        "infrastructure · infrastructure error"
    );
}

#[test]
fn build_diagnoses_use_bounded_streams_for_discovery_and_stored_results() {
    use std::os::unix::process::ExitStatusExt;
    let root = tempfile::tempdir().unwrap();
    let failure = "\nCould not resolve org.sample:first:2.\nHTTP 404\nCould not resolve org.sample:second:2.\nHTTP 429\n";
    let mut stderr = vec![b'x'; MAX_LINE * 32];
    stderr.extend_from_slice(failure.as_bytes());
    stderr.extend(std::iter::repeat_n(b'y', MAX_LINE * 32));
    stderr.extend_from_slice(b"\nMore.c:29:4: error: later failure");
    std::fs::write(root.path().join("stderr"), &stderr).unwrap();
    let output = std::process::Output {
        stderr,
        stdout: vec![],
        status: std::process::ExitStatus::from_raw(256),
    };
    let text = BuildHint::default().discovery(&output, "discovery".into());
    assert!(
        text.contains("HTTP 429")
            && text.contains("org.sample:second:2")
            && !text.contains("first"),
        "{text}"
    );
    let report = failed_build(root.path(), false, None).unwrap();
    assert_eq!(
        text,
        summary(
            Some("execution"),
            Some("Cargo execution exit status: 1"),
            Some(&report["build_failure"].to_string())
        )
        .replace("execution · Cargo exited with status 1", "discovery")
    );
    assert!(failed_build(root.path(), true, None).is_none());
    let output = std::process::Output {
        stderr: b"https://user:pw@host/?secret=hidden\nunknown build failure\n".to_vec(),
        stdout: vec![b'y'; MAX_LINE * 2],
        ..output
    };
    let text = BuildHint::default().discovery(&output, "failed".into());
    assert!(
        text.contains("unknown build failure") && !text.contains("hidden") && text.len() < 5000
    );
    assert_eq!(
        failed_test(Some("setup_error"), None, None, None),
        "pytest setup failed"
    );
    assert_eq!(
        failed_test(None, Some(":app:test"), None, None),
        "Test failed · task :app:test"
    );
}

#[test]
fn build_diagnoses_limit_optional_tools_to_selected_cargo_failures() {
    for (message, tool) in [
        ("error: no such command: `fmt`", "cargo-fmt"),
        ("sh: 1: rustfmt: not found", "rustfmt"),
        (
            "error: 'rustfmt' is not installed for the toolchain 'stable'",
            "rustfmt",
        ),
        ("/toolchain/bin/cargo-fmt: command not found", "cargo-fmt"),
        ("error: no such command: `other`", ""),
        ("sh: 1: myrustfmt: not found", ""),
        ("error: rustfmt configuration does not exist", ""),
        ("error: cannot find function `rustfmt` in this scope", ""),
    ] {
        let mut hint = BuildHint::cargo();
        hint.scan(message.as_bytes());
        let advice = hint.render("failed".into());
        assert_eq!(
            advice.contains("install the rustfmt component"),
            !tool.is_empty(),
            "{message}"
        );
        assert!(advice.contains(tool));
        assert!(!parse(message).contains("install the rustfmt component"));
    }
}

#[test]
fn build_diagnoses_ignore_untrusted_sdk_metadata_and_ordinary_warnings() {
    let mut hint = BuildHint::android(components::Versions {
        platform: "37.10".into(),
        build_tools: "35.0.0".into(),
        ndk: Some("29.0.14206865".into()),
    });
    hint.scan(
        b"Warning: Observed package id 'platforms;android-37.0' in inconsistent location\n"
            .as_slice(),
    );
    assert_eq!(hint.render("failed".into()), "failed");
    hint.scan(b"Missing SDK packages: ndk;27.0.12077973\n".as_slice());
    let mut stored = hint.report().unwrap()["build_failure"].take();
    let text = summary(None, None, Some(&stored.to_string()));
    assert!(
        text.contains("SDK version mismatch")
            && text.contains("Gradle requires 27.0.12077973")
            && text.contains("profile ndk=29.0.14206865"),
        "{text}"
    );
    stored["sdk_issue"]["requested"] = serde_json::json!("27.0.1\nsecret");
    assert_eq!(
        summary(None, None, Some(&stored.to_string())),
        "infrastructure · infrastructure error"
    );
}

#[test]
fn build_diagnoses_distinguish_git_inputs_and_promoted_warnings() {
    let revision = parse("> No .git directory found!");
    assert!(
        revision.contains("--git-revision") && !revision.contains("--git-commit-object"),
        "{revision}"
    );
    let object = parse("fatal: bad object HEAD");
    assert!(
        object.contains("--git-revision") && object.contains("--git-commit-object"),
        "{object}"
    );
    let text = parse(
        "> Task :tools:compileJava\nOther.java:5: warning: unrelated\n> Task :lib:compileJava FAILED\n/work/Code.java:18: warning: [this-escape] first message\n/work/Code.java:37: warning: follow-up\nerror: warnings found and -Werror specified",
    );
    for term in [
        "-Werror",
        ":lib:compileJava",
        "Code.java:18",
        "[this-escape]",
    ] {
        assert!(text.contains(term), "{text}");
    }
    assert!(!text.contains("unrelated") && !text.contains("follow-up"));
}

#[test]
fn build_diagnoses_git_object_hints_require_pinned_evidence() {
    for size in [40, 64] {
        let id = "3".repeat(size);
        let other = "4".repeat(size);
        let log = format!("> Missing unknown {id}");
        let mut hint = BuildHint::default().with_revision(Some(&id));
        hint.scan(log.as_bytes());
        let report = hint.report().unwrap();
        assert!(!report.to_string().contains(&id));
        let stored = report["build_failure"].to_string();
        let advice = summary(None, None, Some(&stored));
        assert!(
            advice.contains("--git-commit-object")
                && advice.contains("author")
                && advice.contains("history"),
            "{advice}"
        );
        for input in [
            log,
            format!("fatal: bad object {id}"),
            "No .gitignore found!".into(),
            "git failed".into(),
            "No .git directory found! https://user:secret@remote".into(),
            "fatal: bad object HEAD~1".into(),
            "fatal: not a git repository (or any secret)".into(),
        ] {
            let mut unrelated = BuildHint::default().with_revision(Some(&other));
            unrelated.scan(input.as_bytes());
            assert!(
                !unrelated.render("error".into()).contains("--git-"),
                "{input}"
            );
        }
    }
}

#[test]
fn build_diagnoses_avoid_speculative_warning_attribution() {
    for input in [
        "Command line: javac -Werror\nOld.java:8: warning: harmless",
        "Bad.java:3: error: check your flags [-Werror=unused",
        "See documentation: all warnings being treated as errors",
        "Warning: errors found, -Werror not set",
    ] {
        assert!(
            !parse(input).contains("Warning treated as an error"),
            "{input}"
        );
    }
    let marker = "error: warnings found and -Werror specified";
    let text = parse(&format!(
        "> Task :first:compileJava\nOld.java:1: warning: wrong\n> Task :next:compileJava\n{marker}"
    ));
    assert!(
        text.contains(":next:compileJava") && !text.contains("Old.java"),
        "{text}"
    );
    let mut separate = BuildHint::default();
    separate.scan("> Task :other:compileJava\nOther.java:2: warning: unrelated".as_bytes());
    separate.scan(marker.as_bytes());
    assert_eq!(
        separate.render("build".into()),
        "Warning treated as an error (-Werror) · build"
    );
    let text = parse(&format!(
        "w: file:///work/Example.kt:4:2 First warning\n{marker}"
    ));
    assert!(
        text.contains("Example.kt:4") && text.contains("First warning"),
        "{text}"
    );
    let text = parse(
        "src/a.c:6:2: error: unused variable [-Werror=unused-variable]\ncc1: all warnings being treated as errors",
    );
    assert_eq!(text.matches("a.c:6").count(), 1, "{text}");
    assert!(
        text.starts_with("Warning treated as an error (-Werror)"),
        "{text}"
    );
    let text = parse(&format!("Main.java:7: warning: password=hidden\n{marker}"));
    assert!(
        text.contains("Main.java:7") && !text.contains("hidden"),
        "{text}"
    );
}
