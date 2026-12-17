"""Build the two isolated controls. Never change any sources in the running worktree."""

import os
import re
import shutil
import subprocess
from pathlib import Path

from produktlauf import require, save, sha


def native_build(src):
    """AK-110. Change only the SQL adapter in the disposable writer and delivery module."""
    source = src / "src"
    store = source / "storage/mod.rs"
    delivery = source / "storage/delivery.rs"
    writer = store.read_text()
    original = delivery.read_text()
    anchor = "let mut deferred = None;"
    require(writer.count(anchor) == 1 and writer.count("mod delivery;") == 1, "writer changed")
    writer = writer.replace("mod delivery;", "mod delivery;\nmod native;")
    writer = writer.replace(anchor, "let _scope = native::Scope;\n                " + anchor)

    # insert() receives a borrowed connection for both transactions and savepoints.
    query = "SELECT binding FROM results WHERE attempt_id=?"
    binding = f'''tx
            .prepare_cached("{query}")?
            .query_row([a], |r| r.get(0))
            .optional()?'''
    require(original.count(binding) == 1, "binding changed")
    native = original.replace(binding, f'native::binding(tx, "{query}", a)')
    native = native.replace(
        "use rusqlite::{Connection, OptionalExtension, params};",
        "use rusqlite::Connection;\nuse super::native::params;",
    )

    def replace(match):
        sql, args = match.groups()
        return f"native::execute(tx, {sql}, {args or 'params![a]'})"

    pattern = (
        r'\btx\s*\.prepare_cached\(\s*("[^"]+"),?\s*\)\?\s*'
        r"\.execute\((?:(params!\[[^\]]+\])|\[a\])\)\?"
    )
    native, count = re.subn(pattern, replace, native)
    require(count == 7, "delivery SQL changed")

    # Retain the single timestamp transaction and the per-member eligibility check.
    stamp = "UPDATE results SET durable=? WHERE attempt_id=?"
    native, prepared = re.subn(
        r'let mut update\s*=\s*stamps\.prepare_cached\("' + re.escape(stamp) + r'"\)\?;',
        f'let update = "{stamp}";',
        native,
    )
    native, executed = re.subn(
        r"\bupdate\.execute\((params!\[[^\]]+\])\)\?",
        r"native::execute(&stamps, update, \1)",
        native,
    )
    require(prepared == executed == 1 and ".prepare_cached" not in native, "stamp SQL changed")
    for marker in ("tx.savepoint()?", "tx.commit()?", "stamps.commit()?"):
        require(original.count(marker) == native.count(marker) == 1, "transaction boundary changed")
    store.write_text(writer)
    delivery.write_text(native.replace("use super::{", "use super::native;\nuse super::{", 1))
    shutil.copyfile(Path(__file__).with_name("sqlite_native.rs"), source / "storage/native.rs")


def protocol_control(src, kind):
    """AK-115. Keep the traced executable separate from the timed variants."""
    root = src / "src"
    protocol = root / "protocol/mod.rs"
    send = r"""    let mut line = serde_json::to_vec(&Frame { version: 1, body })?;
    line.push(b'\n');
    writer.write_all(&line)?;"""
    require(protocol.read_text().count(send) == 1, "unexpected JSON Lines writer")
    if kind == "stream":
        replacement = r"""    serde_json::to_writer(&mut *writer, &Frame { version: 1, body })?;
    writer.write_all(b"\n")?;"""
    else:
        require(kind == "trace", "invalid control")
        # Record identifiers and frame sizes only, never payloads or raw arguments.
        trace = r"""
    {
        let value: serde_json::Value = serde_json::from_slice(&line)?;
        let key = ["key", "result", "ack", "template", "grant"]
            .iter().find_map(|k| value.get(*k)).unwrap_or(&value);
        let mut row = serde_json::to_vec(&serde_json::json!({
            "event": "frame", "kind": value.get("type"), "length": line.len(),
            "batch": key.get("batch_id"), "test": key.get("test_id"), "attempt": key.get("attempt_id")
        }))?;
        row.push(10);
        // The isolated child has a read-only host view. Observe the same
        // exchange outside the sandbox without changing its I/O result.
        if let Ok(mut log) = std::fs::OpenOptions::new().create(true).append(true)
            .open(env!("SP_MEASUREMENT_TRACE")) {
            let _ = log.write_all(&row);
        }
    }"""
        replacement = send.replace("    line.push", trace + "\n    line.push")
        help_source = root / "cli/help.rs"
        start = "pub(super) fn parse(args: Vec<std::ffi::OsString>) -> Cli {"
        require(help_source.read_text().count(start) == 1, "unexpected CLI entry")
        parser = r"""
    {
        use std::io::Write as _;
        let words: Vec<_> = args.iter().skip(1).filter_map(|s| s.to_str())
            .filter(|s| matches!(*s, "batch" | "submit" | "runner-agent" | "runner-exec" |
                                "runner-supervise" | "runner-probe")).collect();
        let mut row = serde_json::to_vec(&serde_json::json!({"event":"clap","words":words})).unwrap();
        row.push(10);
        std::fs::OpenOptions::new().create(true).append(true)
            .open(env!("SP_MEASUREMENT_TRACE")).unwrap().write_all(&row).unwrap();
    }"""
        help_source.write_text(help_source.read_text().replace(start, start + parser))
    protocol.write_text(protocol.read_text().replace(send, replacement))


def build_control(destination, kind):
    """Compile the selected control from the current, locked worktree."""
    import time
    import tomllib

    root = Path(__file__).resolve().parents[2]
    for key in ("RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER"):
        require(not os.environ.get(key), f"unexpected override {key}")
    destination.mkdir(mode=0o700)
    src = destination / "src"
    src.mkdir()
    for part in (".cargo", "src", "crates", "benches"):
        shutil.copytree(root / part, src / part)
    for name in ("Cargo.toml", "Cargo.lock", "rust-toolchain.toml"):
        shutil.copy2(root / name, src / name)
    manifest = src / "Cargo.toml"
    if kind == "cargo":
        original = tomllib.loads(manifest.read_text())
        del original["profile"]["release"]
        del original["profile"]["release-max"]
        if not original["profile"]:
            del original["profile"]
        cargo = manifest.read_text().split("[profile.release]")[0]
        require(tomllib.loads(cargo) == original, "other Cargo settings would change")
        manifest.write_text(cargo)
    elif kind == "native":
        native_build(src)
    else:
        protocol_control(src, kind)
    target = destination / "target"
    started = time.monotonic()
    subprocess.run(
        ["cargo", "build", "--release", "--locked"],
        cwd=src,
        check=True,
        env={
            **os.environ,
            "CARGO_TARGET_DIR": str(target),
            "SP_MEASUREMENT_TRACE": str(destination / "trace.jsonl"),
        },
    )
    record = {
        "seconds": time.monotonic() - started,
        "lock": sha(src / "Cargo.lock"),
        "stage": kind,
        "compiler": subprocess.check_output(["rustc", "-V"], cwd=src, text=True).strip(),
    }
    for key, relpath, name in (
        ("binary", "bin/shardpacer", "shardpacer"),
        ("plugin", "lib/shardpacer/_shardpacer_pytest.so", "libshardpacer_pytest.so"),
    ):
        dest = destination / relpath
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(target / "release" / name, dest)
        record[key] = sha(dest)
    require(sha(root / "Cargo.lock") == record["lock"], "different dependencies")
    save(destination / "build.json", record)


def linux_package(destination):
    """Use the same builder, manifest and checksums as the Linux draft worker."""
    import sys
    import time

    sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "release"))
    import paket

    require(
        not paket.output(
            "git",
            "status",
            "--porcelain",
            "--",
            "Cargo.lock",
            "Cargo.toml",
            ".cargo",
            "rust-toolchain.toml",
            "src", "crates", "benches",
            "tools/release", "tools/measurements",
        ),
        "use an isolated clean checkout of the candidate",
    )
    commit = paket.output("git", "rev-parse", "HEAD")
    destination.mkdir(mode=0o700)
    started = time.monotonic()
    files = paket.build(commit)
    metadata = paket.verify(files, commit)
    for name, payload in files.items():
        (destination / name).write_bytes(payload)
    package = paket.read_archive(files[paket.PACKAGE])
    for name, expected in metadata["binaries"].items():
        target = destination / name
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(package[name])
        target.chmod(0o755)
        require(sha(target) == expected, "package differs from performance binary")
    save(
        destination / "build.json",
        {
            "seconds": time.monotonic() - started,
            "stage": "linux",
            "compiler": metadata["build"]["compiler"],
            "lock": metadata["build"]["lock"],
            "binary": metadata["binaries"][paket.BINARY],
            "plugin": metadata["binaries"][paket.PLUGIN],
        },
    )


if __name__ == "__main__":
    import argparse

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("kind", choices=("linux", "cargo", "native", "stream", "trace"))
    parser.add_argument("destination", type=Path)
    args = parser.parse_args()
    if args.kind == "linux":
        linux_package(args.destination.resolve())
    else:
        build_control(args.destination.resolve(), args.kind)
