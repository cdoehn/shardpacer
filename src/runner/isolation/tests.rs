use super::*;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::symlink;

fn permissions(path: &Path) -> u32 {
    fs::symlink_metadata(path).unwrap().mode() & 0o7777
}

// Only the test subprocess changes its umask. The parallel test harness and
// the runner process keep their own masks.
#[test]
fn private_attempts_under_different_masks() {
    const AREA: &str = "SP_TEST_PRIVATE_ATTEMPT";
    if let Some(area) = std::env::var_os(AREA) {
        let area = Path::new(&area);
        create(area).unwrap();
        assert_eq!(permissions(area), 0o700);
        for child in fs::read_dir(area).unwrap() {
            assert_eq!(permissions(&child.unwrap().path()), 0o700);
        }
        return;
    }
    let state = PathBuf::from(std::env::var_os("HOME").unwrap());
    let disk = tempfile::tempdir_in(state).unwrap();
    let source = disk.path().join("source");
    fs::create_dir(&source).unwrap();
    let tmp = Path::new("/tmp");
    let before = fs::metadata(tmp).unwrap();
    let mut children = Vec::new();
    for mask in ["0002", "0022", "0777"] {
        let area = disk.path().join(mask);
        let output = Command::new("/bin/sh")
            .args(["-c", r#"umask "$1" && shift && exec "$@""#, "test", mask])
            .arg(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "runner::isolation::tests::private_attempts_under_different_masks",
            ])
            .env(AREA, &area)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        // Check the paths again from outside and keep both namespaces alive
        // while identical filenames hold different values.
        assert_eq!(permissions(&area), 0o700);
        let mut child = command(&area, &source)
            .unwrap()
            .args([
                "--remount-ro",
                "/",
                "--",
                "/bin/sh",
                "-ec",
                r#"
                test ! -e "$2"
                for dir in "$HOME" "$XDG_CACHE_HOME" "$TMPDIR" /var/tmp; do
                    test "$(stat -c %a "$dir")" = 700
                    test ! -e "$dir/status"
                    printf %s "$1" > "$dir/status"
                done
                echo ready
                read -r signal
                for dir in "$HOME" "$XDG_CACHE_HOME" "$TMPDIR" /var/tmp; do
                    test "$(cat "$dir/status")" = "$1"
                done
            "#,
                "probe",
                mask,
            ])
            .arg(disk.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut ready = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut ready)
            .unwrap();
        assert_eq!(ready, "ready\n");
        children.push((area, mask, child));
    }
    for (area, mask, mut child) in children {
        writeln!(child.stdin.take().unwrap(), "finish").unwrap();
        assert!(child.wait().unwrap().success());
        for sub in ["home", "cache", "tmp", "var-tmp"] {
            assert_eq!(
                fs::read_to_string(area.join(sub).join("status")).unwrap(),
                mask
            );
        }
        remove_tree(&area).unwrap();
        assert!(!area.exists());
    }
    let after = fs::metadata(tmp).unwrap();
    assert_eq!(
        (
            before.dev(),
            before.ino(),
            before.mode(),
            before.uid(),
            before.gid()
        ),
        (
            after.dev(),
            after.ino(),
            after.mode(),
            after.uid(),
            after.gid()
        )
    );
}

#[test]
fn rejects_changed_parent_and_substituted_workspace_paths_without_repairing_them() {
    let dir = tempfile::tempdir().unwrap();
    let area = dir.path().join("attempt");
    create(&area).unwrap();
    fs::set_permissions(&area, fs::Permissions::from_mode(0o775)).unwrap();
    assert!(command(&area, dir.path()).is_err());
    assert_eq!(permissions(&area), 0o775);
    assert!(create(&area).is_err());
    fs::set_permissions(&area, fs::Permissions::from_mode(0o700)).unwrap();
    let alias = dir.path().join("alias");
    symlink(&area, &alias).unwrap();
    assert!(command(&alias, dir.path()).is_err());
    let outside = dir.path().join("outside");
    create_private(&outside).unwrap();
    fs::write(outside.join("keep"), b"foreign").unwrap();
    for sub in ["cache", "tmp", "home", "upper", "overlay-work"] {
        let path = area.join(sub);
        fs::remove_dir(&path).unwrap();
        symlink(&outside, &path).unwrap();
        assert!(command(&area, dir.path()).is_err(), "{sub}");
        fs::remove_file(&path).unwrap();
        create_private(&path).unwrap();
    }
    symlink(&outside, area.join("tmp/link")).unwrap();
    remove_tree(&area).unwrap();
    assert_eq!(fs::read(outside.join("keep")).unwrap(), b"foreign");
}

#[test]
fn discovery_removes_locked_overlay_work_after_success_and_error() {
    let dir = tempfile::tempdir_in(std::env::var_os("HOME").unwrap()).unwrap();
    let outside = dir.path().join("preserved");
    fs::write(&outside, b"keep").unwrap();
    for fails in [false, true] {
        let result = with_collection(dir.path(), |area| {
            let work = area.join("overlay-work/work");
            fs::create_dir(&work)?;
            symlink(&outside, work.join("link"))?;
            fs::set_permissions(work, fs::Permissions::from_mode(0o000))?;
            if fails {
                return Err(Error::Invalid("failed collection".into()));
            }
            Ok(17)
        });
        if fails {
            assert!(matches!(result,Err(Error::Invalid(message)) if message=="failed collection"));
        } else {
            assert_eq!(result.unwrap(), 17);
        }
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        assert_eq!(fs::read(&outside).unwrap(), b"keep");
    }
}
