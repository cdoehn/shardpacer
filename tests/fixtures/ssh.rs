use std::path::Path;
use std::process::Command;

pub(crate) fn generate_key(file: &Path) {
    assert!(
        Command::new("ssh-keygen")
            .args(["-q", "-t", "ed25519", "-N", "", "-f"])
            .arg(file)
            .status()
            .unwrap()
            .success()
    );
}
