//! Present only validated JVM identifiers and fixed descriptions from durable receipts.
//! A test name, a wrapper exception or an assertion value is never a grouping key here.
use crate::adapter::diagnostics;

pub(super) fn example(task: Option<&str>, selector: &str) -> Option<String> {
    let (owner, qualified) = selector.split_once('#')?;
    if Some(owner) != task || !diagnostics::task(owner) {
        return None;
    }
    let name = qualified.split(['[', '(']).next()?;
    let identifier = |part: &str| {
        let mut bytes = part.bytes();
        part.len() <= 96
            && bytes
                .next()
                .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
            && bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'$'))
    };
    if name.len() > 320 || diagnostics::sensitive(name) || !name.split('.').all(identifier) {
        return None;
    }
    let (class, method) = name.rsplit_once('.')?;
    let class = class.rsplit('.').next()?;
    (class.len() + 1 + method.len() <= 160).then(|| format!("{class}.{method}"))
}

// Only unwrap an explicit Java cause. A word in arbitrary test output must not
// become an exception, nor should the output reveal its message or arguments.
pub(super) fn reported(text: &str) -> Option<&'static str> {
    fn classify(line: &str, depth: u8) -> Option<&'static str> {
        let (kind, message) = line.split_once(':').unwrap_or((line, ""));
        let message = message.trim_start();
        match kind {
            "java.lang.RuntimeException"
            | "java.util.concurrent.ExecutionException"
            | "java.util.concurrent.CompletionException"
            | "java.lang.reflect.InvocationTargetException" => {
                if depth < 4
                    && let Some(inner) = classify(message, depth + 1)
                {
                    return Some(inner);
                }
                Some("wrapped exception")
            }
            "java.lang.UnsupportedOperationException" | "UnsupportedOperationException" => {
                Some("UnsupportedOperationException")
            }
            "java.lang.IllegalArgumentException" | "IllegalArgumentException" => {
                Some("IllegalArgumentException")
            }
            "java.lang.IllegalStateException" | "IllegalStateException" => {
                Some("IllegalStateException")
            }
            "java.lang.NullPointerException" | "NullPointerException" => {
                Some("NullPointerException")
            }
            "java.lang.ClassCastException" | "ClassCastException" => Some("ClassCastException"),
            "java.io.IOException" | "IOException" => Some("IOException"),
            "java.lang.NoClassDefFoundError" => Some("NoClassDefFoundError"),
            "java.lang.ClassNotFoundException" => Some("ClassNotFoundException"),
            "org.junit.ComparisonFailure" | "junit.framework.ComparisonFailure" => {
                Some("comparison failure")
            }
            "java.lang.AssertionError"
            | "AssertionError"
            | "org.opentest4j.AssertionFailedError"
            | "junit.framework.AssertionFailedError" => {
                if (message.contains("expected:<") && message.contains("> but was:<"))
                    || (message.contains("expected: <") && message.contains("> but was: <"))
                {
                    Some("comparison failure")
                } else {
                    Some("assertion failure")
                }
            }
            _ => None,
        }
    }
    let mut lines = text.lines();
    let first = classify(lines.next()?.trim(), 0)?;
    if first == "wrapped exception" {
        for line in lines.take(24) {
            if let Some(inner) = line.trim_start().strip_prefix("Caused by: ") {
                return classify(inner, 0).filter(|s| *s != "wrapped exception");
            }
        }
        return None;
    }
    Some(first)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_bound_name_and_never_its_arguments() {
        let task = Some(":app:test");
        assert_eq!(
            example(task, ":app:test#org.example.Outer$Inner.run[0:/private]").as_deref(),
            Some("Outer$Inner.run")
        );
        assert_eq!(
            example(task, ":app:test#pkg.Suite.index(secret)").as_deref(),
            Some("Suite.index")
        );
        for bad in [
            ":other:test#p.C.foo",
            ":app:test#p.C.testToken",
            ":app:test#p.C.\x1b[31mfoo",
            ":app:test#p.C.aa\u{202e}bc",
            ":app:test#p..C.foo",
            ":app:test#p.C.pass=value",
            ":app:test#/tmp/pass.C.foo",
            ":app:test#foo",
            &format!(":app:test#p.C.{}", "a".repeat(170)),
        ] {
            assert_eq!(example(task, bad), None, "{bad:?}");
        }
        assert!(example(None, ":app:test#p.C.method").is_none());
        assert!(example(Some(":secret:test"), ":secret:test#p.C.method").is_none());
    }

    #[test]
    fn accepts_reported_exceptions_without_replaying_messages() {
        for (text, label) in [
            (
                "java.lang.RuntimeException: java.lang.UnsupportedOperationException: /private",
                "UnsupportedOperationException",
            ),
            (
                "java.lang.RuntimeException: failure\n\tat something\nCaused by: java.lang.IllegalStateException: URL",
                "IllegalStateException",
            ),
            (
                "java.lang.AssertionError: expected:<x> but was:<y>",
                "comparison failure",
            ),
            (
                "org.junit.ComparisonFailure: password=123",
                "comparison failure",
            ),
            (
                "java.lang.AssertionError: \x1b[31msecret",
                "assertion failure",
            ),
        ] {
            assert_eq!(reported(text), Some(label));
        }
        for unknown in [
            "",
            "failure",
            "custom.SecretException: /tmp",
            "message with java.lang.NullPointerException",
            "java.lang.RuntimeException: password=123",
            "java.lang.AssertionError/secret",
        ] {
            assert_eq!(reported(unknown), None);
        }
    }
}
