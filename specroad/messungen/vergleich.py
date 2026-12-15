"""Build the two isolated controls. Never change any sources in the running worktree."""

import os
import re
import shutil
import subprocess
from pathlib import Path

from produktlauf import require, save, sha


def native_build(src):
    source = src / "specroad/crates/shardpacer/src"
    store = source / "store.rs"
    before, tail = store.read_text().split("    fn commit_delivery(")
    original, after = tail.split("\n}", 1)
    writer = "for job in jobs {"
    require(before.count(writer) == 1, "writer changed")
    before = before.replace(writer, "let _scope = native::Scope;\n                " + writer)
    query = "SELECT binding FROM results WHERE attempt_id=?"
    binding = f'''tx
                .prepare_cached("{query}")?
                .query_row([a], |r| r.get(0))
                .optional()?'''
    require(original.count(binding) == 1, "binding changed")
    native = original.replace(binding, f'native::binding(&tx, "{query}", a)')

    def replace(match):
        conn, sql, args = match.groups()
        prefix = "&" if conn == "tx" else ""
        return f"native::execute({prefix}{conn}, {sql}, {args or 'params![a]'})"

    pattern = (
        r'(db|tx)\s*\.prepare_cached\(\s*("[^"]+"),?\s*\)\?\s*'
        r"\.execute\((?:(params!\[[^\]]+\])|\[a\])\)\?"
    )
    native, count = re.subn(pattern, replace, native)
    require(count == 8 and ".prepare_cached" not in native, "delivery SQL changed")
    require(original.count("tx.commit()?") == native.count("tx.commit()?") == 1, "boundary changed")
    store.write_text("mod native;\n" + before + "    fn commit_delivery(" + native + "\n}" + after)
    (source / "store").mkdir(exist_ok=True)
    shutil.copyfile(Path(__file__).with_name("sqlite_native.rs"), source / "store/native.rs")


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
    for part in (".cargo", "specroad/crates"):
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
    else:
        require(kind == "native", "invalid control")
        native_build(src)
    target = destination / "target"
    started = time.monotonic()
    subprocess.run(
        ["cargo", "build", "--release", "--locked"],
        cwd=src,
        check=True,
        env={**os.environ, "CARGO_TARGET_DIR": str(target)},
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

    sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "auslieferung"))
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
            "specroad/crates",
            "specroad/auslieferung",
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
    parser.add_argument("kind", choices=("linux", "cargo", "native"))
    parser.add_argument("destination", type=Path)
    args = parser.parse_args()
    if args.kind == "linux":
        linux_package(args.destination.resolve())
    else:
        build_control(args.destination.resolve(), args.kind)
