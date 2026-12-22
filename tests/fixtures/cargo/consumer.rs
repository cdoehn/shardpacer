use std::process::Command;

#[test]
fn uses_example() {
    let exe = std::env::current_exe().unwrap();
    let example = exe
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("examples/ordinary");
    let output = Command::new(example).output().unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout, b"built\n");
    for (tool, args) in [
        ("rustfmt", &["--version"][..]),
        ("cargo", &["fmt", "--version"][..]),
    ] {
        let out = Command::new(tool).args(args).output().unwrap();
        assert!(out.status.success(), "{tool}: {out:?}");
        assert!(String::from_utf8_lossy(&out.stdout).contains("rustfmt"));
    }
}
