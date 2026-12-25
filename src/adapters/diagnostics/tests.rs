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
