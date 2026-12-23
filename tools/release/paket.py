"""Build the two Linux deliverables and their versioned redistribution inventory."""

from __future__ import annotations

import gzip
import hashlib
import io
import json
import os
import re
import shlex
import subprocess
import tarfile
import tempfile
import tomllib
from pathlib import Path, PurePosixPath

ROOT = Path(__file__).resolve().parents[2]
TARGET = "x86_64-unknown-linux-gnu"
VERSION = "1.2.0"
TAG = "v" + VERSION
PREFIX = f"shardpacer-{VERSION}-{TARGET}"
PACKAGE = PREFIX + ".tar.gz"
NOTICES = PREFIX + "-licenses.tar.gz"
SOURCES = PREFIX + "-sources.tar.gz"
INVENTORY = PREFIX + "-inventory.json"
CHECKSUMS = "SHA256SUMS"
BINARY = "bin/shardpacer"
PLUGIN = "lib/shardpacer/_shardpacer_pytest.so"
LICENSE_DIR = "share/doc/shardpacer/"
OWN = {"shardpacer", "shardpacer-pytest-hook", "shardpacer-cache-format"}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


def encode(obj):
    return (json.dumps(obj, ensure_ascii=False, sort_keys=True, indent=2) + "\n").encode()


def hashes(files):
    return {path: digest(data) for path, data in sorted(files.items())}


def safe(path):
    p = PurePosixPath(path)
    require(
        p.parts
        and not p.is_absolute()
        and ".." not in p.parts
        and str(p) == path
        and not any(c in path for c in "\x00\r\n\\"),
        f"Invalid package path {path!r}",
    )
    return path


def archive(files):
    out = io.BytesIO()
    with (
        gzip.GzipFile(fileobj=out, mode="wb", mtime=0) as compressed,
        tarfile.open(fileobj=compressed, mode="w") as tar,
    ):
        for path, data in sorted(files.items()):
            item = tarfile.TarInfo(safe(path))
            item.size = len(data)
            item.mode = 0o755 if path.startswith("bin/") else 0o644
            tar.addfile(item, io.BytesIO(data))
    return out.getvalue()


def read_archive(raw):
    files = {}
    with tarfile.open(fileobj=io.BytesIO(raw), mode="r:gz") as tar:
        for item in tar:
            name = safe(item.name)
            require(item.isfile() and name not in files, f"Unexpected tar member {name}")
            require(
                item.mode == (0o755 if name.startswith("bin/") else 0o644),
                f"Unexpected permissions on {name}",
            )
            files[name] = tar.extractfile(item).read()
    return files


def output(*args):
    return subprocess.check_output(args, cwd=ROOT, text=True).strip()


def check_profiles(source):
    workspace = tomllib.loads(source)
    require(workspace["workspace"]["package"]["version"] == VERSION, "Workspace version")
    standard = {"opt-level": 3, "lto": "thin", "codegen-units": 16, "incremental": False}
    require(workspace["profile"]["release"] == standard, "Unexpected release profile")
    require(
        workspace["profile"]["release-max"] == {"inherits": "release", "lto": "fat", "codegen-units": 1},
        "Unexpected release-max profile",
    )
    return standard


def effective(log):
    """Check final invocations, including per-target overrides, without publishing build paths."""
    found = {}
    targets = {("shardpacer", "bin"): BINARY, ("shardpacer_pytest", "cdylib"): PLUGIN}
    for line in log.splitlines():
        if "Running " not in line or "--crate-name " not in line or "--crate-type " not in line:
            continue
        command = shlex.split(line.split(chr(96), 1)[1].rstrip(chr(96)))
        args = command[command.index("--crate-name") :]
        key = (args[1], args[args.index("--crate-type") + 1])
        if key not in targets:
            continue
        opts = {}
        for i, flag in enumerate(args):
            if flag in ("-C", "--codegen"):
                setting = args[i + 1]
            elif flag.startswith("-C"):
                setting = flag[2:]
            elif flag.startswith("--codegen="):
                setting = flag.split("=", 1)[1]
            else:
                continue
            name, _, value = setting.partition("=")
            opts[name] = value
        require(
            not set(opts).intersection({"target-cpu", "target-feature", "incremental", "linker-plugin-lto"}),
            f"Nonportable build {key}",
        )
        required = {"opt-level": "3", "lto": "thin", "codegen-units": "16"}
        require(all(opts.get(k) == v for k, v in required.items()), f"Compiler profile {key}")
        require(targets[key] not in found, f"Duplicate build {key}")
        found[targets[key]] = {**required, "incremental": False, "cpu": "x86-64"}
    require(set(found) == set(targets.values()), "Missing final rustc invocation")
    return found


def select_license(package):
    expression = package["license"]
    if expression in {
        "MIT",
        "MIT OR Apache-2.0",
        "Apache-2.0 OR MIT",
        "MIT/Apache-2.0",
        "Apache-2.0/MIT",
        "Unlicense OR MIT",
        "Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT",
    }:
        return "MIT", ("LICENSE-MIT", "LICENSE", "LICENSE.txt")
    if expression == "Zlib":
        return "Zlib", ("LICENSE",)
    if expression == "Apache-2.0 OR BSL-1.0":
        return "Apache-2.0", ("LICENSE-APACHE",)
    raise ValueError(f"No reviewed license selection for {package['name']} {expression}")


def runtime_graph():
    # Normal target dependencies only. Proc macros, build, dev and foreign targets are excluded.
    tree = (
        "cargo",
        "tree",
        "--locked",
        "--workspace",
        "--target",
        TARGET,
        "--no-dedupe",
        "-e",
        "normal,no-proc-macro",
        "--prefix",
        "none",
        "--format",
        "{p}|{f}",
    )

    def entries(*extra):
        for line in output(*tree, *extra).splitlines():
            if line:
                package, features = line.rsplit("|", 1)
                name, version = package.split()[:2]
                yield (name, version.removeprefix("v")), sorted(filter(None, features.split(",")))

    direct = {key for key, _ in entries("--depth", "1")}
    metadata = json.loads(
        output("cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", TARGET)
    )
    crates = {(p["name"], p["version"]): p for p in metadata["packages"]}
    graph = {}
    for key, features in entries():
        require(key not in graph or features == graph[key], f"Conflicting feature selection {key}")
        graph[key] = features
    require(all((name, VERSION) in graph for name in OWN), "Workspace member missing")
    for key, features in sorted(graph.items()):
        yield (
            crates[key],
            features,
            ("workspace" if key[0] in OWN else "direct" if key in direct else "transitive"),
        )


def sqlite_version(source):
    """Use the embedded library's version rather than the crate's version."""
    match = re.search(rb'^#define SQLITE_VERSION[ \t]+"([0-9]+(?:\.[0-9]+){2,3})"', source, re.MULTILINE)
    require(match, "Missing SQLite version")
    version = match[1].decode()
    require(tuple(map(int, version.split("."))) >= (3, 51, 3), "SQLite 3.51.3 or later required")
    return version


def licenses():
    docs, components = {}, []
    locked = tomllib.loads((ROOT / "Cargo.lock").read_text())["package"]
    checksums = {(p["name"], p["version"]): p["checksum"] for p in locked if "checksum" in p}
    for p, features, kind in runtime_graph():
        name, version = p["name"], p["version"]
        key = f"{name}-{version}"
        if kind == "workspace":
            require(p["source"] is None and version == VERSION, key)
            components.append(
                {
                    "name": name,
                    "version": version,
                    "kind": kind,
                    "features": features,
                    "license": "LicenseRef-ShardPacer",
                    "documents": [],
                    "sources": [],
                }
            )
            continue
        root = Path(p["manifest_path"]).parent
        choice, candidates = select_license(p)
        main = next((f for f in candidates if (root / f).is_file()), None)
        require(main, f"Missing license for {key}")
        crate = root.parents[2] / "cache" / root.parent.name / (key + ".crate")
        require(digest(crate.read_bytes()) == checksums[name, version], f"Lock mismatch {key}")
        with tarfile.open(crate) as original:
            extra = sorted(
                m.name.split("/", 1)[1]
                for m in original
                if m.isfile() and Path(m.name).name.upper().startswith(("NOTICE", "COPYRIGHT"))
            )
            documents = []
            for filename in [main, *extra]:
                data = original.extractfile(key + "/" + filename).read()
                require(data.strip() and data == (root / filename).read_bytes(), filename)
                path = f"{key}/{filename}"
                docs[path] = data
                documents.append(path)
            if name == "libsqlite3-sys":
                require("bundled" in features, "Bundled SQLite expected")
                src = original.extractfile(key + "/sqlite3/sqlite3.c").read()
                require(src == (root / "sqlite3/sqlite3.c").read_bytes(), "SQLite source changed")
                sql_version = sqlite_version(src)
                start = src.index(b"** The author disclaims copyright")
                notice = f"sqlite-{sql_version}/NOTICE"
                docs[notice] = src[start : src.index(b"********", start)]
                components.append(
                    {
                        "name": "SQLite",
                        "version": sql_version,
                        "kind": "embedded",
                        "license": "LicenseRef-SQLite-Public-Domain",
                        "features": ["bundled"],
                        "documents": [notice],
                        "sources": [],
                    }
                )
        components.append(
            {
                "name": name,
                "version": version,
                "kind": kind,
                "license": choice,
                "expression": p["license"],
                "checksum": checksums[name, version],
                "features": features,
                "documents": documents,
                "sources": [],
            }
        )
    require(
        any(c["name"] == "SQLite" and c["kind"] == "embedded" for c in components),
        "Bundled SQLite missing",
    )
    rust = Path(output("rustc", "--print", "sysroot")) / "share/doc/rust"
    docs["rust/COPYRIGHT-library.html"] = (rust / "COPYRIGHT-library.html").read_bytes()
    for filename in ("MIT.txt", "Apache-2.0.txt", "LLVM-exception.txt", "Unicode-3.0.txt"):
        docs["rust/licenses/" + filename] = (rust / "licenses" / filename).read_bytes()
    components.append(
        {
            "name": "Rust standard library",
            "version": output("rustc", "-V"),
            "kind": "embedded",
            "license": "MIT",
            "features": [TARGET],
            "documents": sorted(p for p in docs if p.startswith("rust/")),
            "sources": [],
        }
    )
    return components, docs


def checksums(files):
    return "".join(f"{h}  {p}\n" for p, h in hashes(files).items() if p != CHECKSUMS).encode()


def distribution(products, build, components, docs, sources):
    """Use a closed inventory for both annexes. Source paths are explicitly selected."""
    require({BINARY, PLUGIN}.issubset(products), "Missing product")
    names = [(x["name"], x["version"]) for x in components]
    require(names and len(set(names)) == len(names), "Missing or ambiguous components")
    for item in components:
        require(
            item["license"] and (item["documents"] or item["kind"] == "workspace"),
            f"Incomplete component {item['name']}",
        )
        require(all(docs.get(s, b"").strip() for s in item["documents"]), "Missing notice")
        require(all(sources.get(s, b"").strip() for s in item["sources"]), "Missing source")
    require(set(docs) == {s for item in components for s in item["documents"]}, "Unmapped notices")
    require(set(sources) == {s for item in components for s in item["sources"]}, "Unmapped sources")
    index = encode(
        {
            "build": build,
            "components": components,
            "binaries": hashes(products),
            "licenses": hashes(docs),
            "sources": hashes(sources),
        }
    )
    notices = {**docs, INVENTORY: index}
    bundle = {**products, **{LICENSE_DIR + k: v for k, v in notices.items()}}
    files = {PACKAGE: archive(bundle), NOTICES: archive(notices), INVENTORY: index}
    if sources:
        files[SOURCES] = archive(sources)
    files[CHECKSUMS] = checksums(files)
    return files


def verify(files, commit):
    info = json.loads(files[INVENTORY])
    require(info["build"]["commit"] == commit and info["build"]["tag"] == TAG, "Wrong release")
    require(info["build"]["target"] == TARGET and info["build"]["profile"] == "release", "Target")
    expected = {PACKAGE, NOTICES, INVENTORY, CHECKSUMS}
    if info["sources"]:
        expected.add(SOURCES)
    require(set(files) == expected, "Unexpected release assets")
    require({BINARY, PLUGIN} <= info["binaries"].keys(), "Missing binaries")
    package = read_archive(files[PACKAGE])
    actual = distribution(
        {k: package[k] for k in info["binaries"]},
        info["build"],
        info["components"],
        {k: package[LICENSE_DIR + k] for k in info["licenses"]},
        read_archive(files[SOURCES]) if info["sources"] else {},
    )
    # Different zlib releases may compress the same tar stream differently.
    require(files[INVENTORY] == actual[INVENTORY], "Inventory digests differ")
    for name in expected - {CHECKSUMS, INVENTORY}:
        require(read_archive(files[name]) == read_archive(actual[name]), f"Archive mismatch {name}")
    require(files[CHECKSUMS] == checksums(files), "Checksums differ")
    return info


def build(commit):
    standard = check_profiles((ROOT / "Cargo.toml").read_text())
    require("host: " + TARGET in output("rustc", "-vV"), "Unsupported build host")
    for name in ("RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER"):
        require(not os.environ.get(name), f"Unexpected override {name}")
    with tempfile.TemporaryDirectory() as temp:
        env = dict(os.environ, CARGO_TARGET_DIR=temp, CARGO_TERM_COLOR="never")
        run = subprocess.run(
            ["cargo", "build", "--locked", "--release", "-vv"],
            cwd=ROOT,
            env=env,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.PIPE,
            text=True,
            check=False,
        )
        if run.returncode:
            raise RuntimeError("Locked Linux build failed. Inspect in a private build environment.")
        flags = effective(run.stderr)
        directory = Path(temp) / "release"
        products = {
            BINARY: (directory / "shardpacer").read_bytes(),
            PLUGIN: (directory / "libshardpacer_pytest.so").read_bytes(),
        }
    receipt = {
        "commit": commit,
        "tag": TAG,
        "target": TARGET,
        "profile": "release",
        "compiler": output("rustc", "-V"),
        "settings": standard,
        "flags": flags,
        "lock": digest((ROOT / "Cargo.lock").read_bytes()),
    }
    components, docs = licenses()
    files = distribution(products, receipt, components, docs, {})
    verify(files, commit)
    return files
