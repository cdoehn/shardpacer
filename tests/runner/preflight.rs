use crate::{Fixture, Reply, Request, binary};
use std::process::Command;

#[test]
fn preflight_distinguishes_optional_namespaces_without_changing_slots() {
    let f = Fixture::new(1);
    f.add();
    let run = |json: bool| {
        let mut cmd = Command::new(binary());
        cmd.arg("--server")
            .arg(&f.socket)
            .args(["runner", "check", "fixture", "--isolation"]);
        if json {
            cmd.arg("--json");
        }
        let out = cmd.output().unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let text = run(false);
    assert!(text.contains("Standard isolation · available"), "{text}");
    assert!(
        text.contains("Nested user namespace · unavailable (optional)"),
        "{text}"
    );
    let json: serde_json::Value = serde_json::from_str(&run(true)).unwrap();
    assert_eq!(json["host"], "fixture");
    assert_eq!(json["report"]["isolation"], "available");
    assert_eq!(json["report"]["nested_user_namespace"], "unavailable");
    let Reply::Runner(host) = f.call(&Request::RunnerShow {
        host: f.registration.host.clone(),
    }) else {
        panic!()
    };
    assert_eq!(host.status, "ready");
    assert_eq!((host.occupied, host.free_slots), (0, 1));
}
