"""AK-116, AK-118 and AK-119. Actual archives, private local test tags, controlled HTTP responses.

Run with SpecRoad's interpreter, passing the Linux package directory and the Cargo control.
No network API, product tag creation, product receipts or approval of human reviews.
"""

import json
import subprocess
import sys
import tempfile
from copy import deepcopy
from datetime import UTC, datetime
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import abnahme as check
import freigabe
import github_release as github
import paket as pkg
import uebergabe
from paket import require
from test_release import Remote


class LocalTag(Remote):
    """The test remote can only resolve tags in a fresh, disposable bare repository."""

    def __init__(self, path, commit):
        super().__init__()
        self.commit = commit
        self.path = path
        subprocess.run(["git", "init", "--quiet", "--bare", path], check=True)
        objects = pkg.output("git", "rev-parse", "--path-format=absolute", "--git-path", "objects")
        (path / "objects/info/alternates").write_text(objects + "\n")
        subprocess.run(["git", "--git-dir", path, "tag", pkg.TAG, commit], check=True)
        self.release["tag_name"] = pkg.TAG
        self.check_target()

    def check_target(self):
        actual = subprocess.check_output(
            [
                "git",
                "--git-dir",
                self.path,
                "rev-parse",
                "refs/tags/" + pkg.TAG + "^{commit}",
            ],
            text=True,
        ).strip()
        require(actual == self.commit, "Test tag moved")

    def approve_fixture(self, data, gate):
        try:
            uebergabe.finish(self, self.release, data, gate)
        except ConnectionError:
            require(self.published == 1, "Publication not attempted")
        result = uebergabe.finish(self, self.release, data, gate)
        require(self.published == 1 and not self.release["draft"], "Duplicate publish")
        received = self.fetch(self.find())
        pkg.verify(received, self.commit)
        print(json.dumps({"isolated": True, "assets": result["sha256"], "commit": self.commit}))
        return received


def blocked(remote, error, action, reason):
    try:
        action()
    except error as exc:
        require(reason in str(exc), f"Wrong rejection {exc}")
        require(remote.published == 0 and remote.release["draft"], "Draft was published")
        print("Rejected in isolated draft", str(exc))
    else:
        raise AssertionError(f"Expected rejection for {reason}")


def receipt_controls(root, remote, files, manifest, records, steps, cases, cfg, other):
    """Test data only. Exercise the real 689-edge mapping and the candidate byte check."""
    runs = root / "laeufe"
    runs.mkdir()
    now = datetime.now(UTC).isoformat(timespec="seconds").replace("+00:00", "Z")
    for case, assignment in cases.items():
        body = f"Isolated positive control {case}\n".encode()
        (runs / (case + ".log")).write_bytes(body)
        (runs / (case + ".json")).write_bytes(
            pkg.encode(
                {
                    "case": case,
                    "test": assignment["test"],
                    "candidate": manifest,
                    "exit_code": 0,
                    "result": "passed",
                    "run_id": "isolated:" + case,
                    "produced_at": now,
                    "sha256": pkg.digest(body),
                }
            )
        )
    rows = deepcopy(steps)
    for row in rows:
        row["implemented"] = row["display_id"] in check.STEPS

    def controlled_gate():
        current = check.assignment(records, rows, finished=True)
        require(current == cases, "Plan changed")
        passed = check.receipts(root, manifest, current)
        evaluation = freigabe.evaluation(root, manifest, current, passed, cfg, now)
        require(
            len(passed) == 173 and sum(len(v["subjects"]) for v in current.values()) == 689,
            "Unexpected coverage",
        )
        return evaluation.sha256

    def deny(reason):
        blocked(
            remote,
            ValueError,
            lambda: uebergabe.finish(remote, remote.release, files, controlled_gate),
            reason,
        )

    sample = runs / "AK-116.json"
    old = check.read(sample)
    changed = {path: pkg.digest((other / path).read_bytes()) for path in (pkg.BINARY, pkg.PLUGIN)}
    require(
        all(manifest["inputs"][p] != value for p, value in changed.items()),
        "Same build",
    )
    alternative = dict(manifest, inputs={**manifest["inputs"], **changed})
    sample.write_bytes(pkg.encode(dict(old, candidate=alternative)))
    deny("Wrong test or candidate AK-116")
    sample.unlink()
    deny("Missing")
    sample.write_bytes(pkg.encode(dict(old, result="failed", exit_code=1)))
    deny("Failed run AK-116")
    sample.write_bytes(pkg.encode(old))
    last = next(s for s in rows if s["display_id"] == check.FINAL_STEP)
    last["implemented"] = False
    deny("Unfinished Release step")
    last["implemented"] = True
    program = root / "kandidat" / pkg.BINARY
    original = program.read_bytes()
    program.write_bytes((other / pkg.BINARY).read_bytes())
    deny("Candidate inputs")
    program.write_bytes(original)
    print("Isolated Linux positive control, 243 requirements, 6 capabilities, 173 cases, 689 bindings")
    return remote.approve_fixture(files, controlled_gate)


def fixture(root, sources):
    root.mkdir()
    for name, data in sources.items():
        (root / Path(name).name).write_bytes(data)
    subprocess.run(["make", "-s"], cwd=root, check=True)
    require(
        subprocess.check_output([root / "helper"]) == b"3.1-local\n",
        "Missing local change",
    )
    return (root / "helper").read_bytes()


def with_sources(root, info, products, docs):
    remote = LocalTag(root / "test-source.git", info["build"]["commit"])
    license_path = "helper/LICENSE"
    docs[license_path] = b"Example only. Redistribute the modified source and build instructions."
    sources = {
        "helper/main.c": b'#include <stdio.h>\nint main(void){puts("3.1-local");}\n',
        "helper/Makefile": b"all:\n\tcc -o helper main.c\n",
    }
    binary = fixture(root / "build", sources)
    parts = [
        *info["components"],
        {
            "name": "helper",
            "kind": "separate",
            "license": "LicenseRef-Example",
            "version": "3.1-local",
            "documents": [license_path],
            "sources": sorted(sources),
        },
    ]

    def distribution(files):
        return pkg.distribution({**products, "bin/helper": binary}, info["build"], parts, docs, files)

    blocked(
        remote,
        ValueError,
        lambda: distribution({"helper/main.c": sources["helper/main.c"]}),
        "Missing source",
    )
    blocked(
        remote,
        ValueError,
        lambda: distribution({**sources, "user-repo/test.py": b"test"}),
        "Unmapped sources",
    )
    files = distribution(sources)
    remote.starter = False
    blocked(
        remote,
        ConnectionError,
        lambda: github.upload(remote, files),
        "interrupted upload",
    )
    require(len(remote.contents) == 1 and remote.starter, "Missing partial upload")
    github.upload(remote, files)
    github.upload(remote, files)
    require(remote.starter is None, "Partial upload survived")
    recipient = remote.approve_fixture(files, lambda: pkg.digest(files[pkg.CHECKSUMS]))
    downloaded = pkg.read_archive(recipient[pkg.SOURCES])
    require(downloaded == sources, "Wrong source scope")
    bundle = pkg.read_archive(recipient[pkg.PACKAGE])
    require(
        fixture(root / "rebuild", downloaded) == bundle["bin/helper"] == binary,
        "Different executable",
    )
    require(
        bundle[pkg.LICENSE_DIR + license_path] == docs[license_path],
        "Missing example license",
    )
    print("AK-119 source and build file verified by recompiling the downloaded helper")


def run(directory, other):
    files = {
        name: (directory / name).read_bytes()
        for name in (pkg.PACKAGE, pkg.NOTICES, pkg.INVENTORY, pkg.CHECKSUMS)
    }
    commit = json.loads(files[pkg.INVENTORY])["build"]["commit"]
    info = pkg.verify(files, commit)
    records, steps = check.load()
    cfg = check.configuration(records)
    cases = check.assignment(records, steps, finished=False)
    products = {k: (directory / k).read_bytes() for k in (pkg.BINARY, pkg.PLUGIN)}
    require(pkg.hashes(products) == info["binaries"], "Different performance candidate")
    parts, docs = pkg.licenses()
    require(
        {"direct", "transitive"} <= {part["kind"] for part in parts},
        "Missing dependencies",
    )
    require(any(k.endswith("/NOTICE") for k in docs), "Missing NOTICE")
    require(
        not {"criterion", "proptest"} & {part["name"] for part in parts},
        "Dev dependency",
    )
    with tempfile.TemporaryDirectory() as name:
        root = Path(name)
        remote = LocalTag(root / "test-linux.git", commit)
        github.upload(remote, files)
        manifest = check.prepare(root, remote.fetch(remote.release), commit, cases, cfg)
        received = receipt_controls(root, remote, files, manifest, records, steps, cases, cfg, other)
        require(pkg.SOURCES not in received, "Spurious source asset")
        bundle = pkg.read_archive(received[pkg.PACKAGE])
        annex = pkg.read_archive(received[pkg.NOTICES])
        for name, data in docs.items():
            require(annex[name] == data == bundle[pkg.LICENSE_DIR + name], name)
        require(
            all(bundle[name] == data for name, data in products.items()),
            "Different binary",
        )
        print(
            "AK-118 verified Linux binary digests",
            pkg.hashes(products),
            "documents",
            len(docs),
        )
        with_sources(root, info, products, docs)


if __name__ == "__main__":
    run(Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve())
