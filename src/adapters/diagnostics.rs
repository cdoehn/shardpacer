//! Summaries cross the CLI boundary. Only reproduce known structured facts,
//! never the original command, environment or free-form tool output.
pub(crate) fn summary(phase: Option<&str>, reason: Option<&str>) -> String {
    let phase = phase
        .filter(|p| {
            matches!(
                *p,
                "execution"
                    | "runner_execution"
                    | "runner_recovery"
                    | "preparation"
                    | "build"
                    | "transfer"
                    | "collection"
            )
        })
        .unwrap_or("infrastructure");
    let reason = reason.unwrap_or_default();
    for tool in [
        "pytest",
        "Android JVM",
        "Cargo",
        "CTest",
        "Flutter",
        "script",
    ] {
        if let Some(code) = reason
            .strip_prefix(&format!("{tool} execution exit status: "))
            .and_then(|s| s.parse::<u8>().ok())
        {
            return format!("{phase} · {tool} exited with status {code}");
        }
    }
    if reason.contains("No space left on device") || reason.contains("ENOSPC") {
        return format!("{phase} · no space left on device");
    }
    format!("{phase} · infrastructure error")
}
