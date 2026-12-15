"""AK-113. Observe the SSH path separately from all loopback comparisons."""

import argparse
import json
import re
import shlex
import statistics
import subprocess
from pathlib import Path

from paarlauf import fingerprint, run_trial, verify
from produktlauf import require, save, sha, source


def checked_host(host, binary, python):
    require(re.fullmatch(r"[a-zA-Z0-9_][a-zA-Z0-9_.@-]*", host), "invalid SSH destination")
    files = [binary, binary.parent.parent / "lib/shardpacer/_shardpacer_pytest.so"]
    result = subprocess.check_output(
        [
            "ssh",
            "-T",
            "-o",
            "StrictHostKeyChecking=yes",
            "-o",
            "BatchMode=yes",
            "--",
            host,
            " && ".join(
                (
                    "hostname",
                    shlex.join(["sha256sum", *(str(path) for path in files)]),
                    shlex.join([str(python), "-m", "pytest", "--version"]),
                )
            ),
        ],
        text=True,
    ).splitlines()
    require(
        len(result) == 4 and [s.split()[0] for s in result[1:3]] == [sha(p) for p in files], "wrong SSH build"
    )
    require(
        result[3] == subprocess.check_output([python, "-m", "pytest", "--version"], text=True).strip(),
        "different pytest",
    )
    return {"node": result[0], "version": result[3], "binary": sha(binary), "adapter": sha(files[1])}


def across_hosts(folder, binary, python, hosts, size=1500, width=50, count=3):
    folder.mkdir(mode=0o700)
    setup = {host: checked_host(host, binary, python) for host in hosts}
    require(len({h["node"] for h in setup.values()}) == 3, "three independent runner hosts required")
    save(folder / "setup.json", setup)
    repo = source(folder, size, width)
    groups = json.loads((folder / "groups.json").read_bytes())
    summary = []
    identity = None
    for i in range(count):
        result = run_trial(folder, binary, repo, python, "closed", size, groups, hosts)
        save(folder / f"run-{i:03}.json", result)
        m = verify(result)
        if identity is None:
            identity = fingerprint(result)
        require(fingerprint(result) == identity, "inconsistent SSH results")
        metrics = {
            k: m[k] for k in ("batch_id", "batch_ns", "median_start_ns", "p95_start_ns", "p99_start_ns")
        }
        print("SSH", metrics, flush=True)
        summary.append(metrics)
    save(
        folder / "summary.json",
        {"runs": summary, "median_ns": statistics.median(r["batch_ns"] for r in summary)},
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--python", type=Path, required=True)
    parser.add_argument("--hosts", nargs=3, required=True)
    args = parser.parse_args()
    across_hosts(args.folder.resolve(), args.binary.resolve(), args.python.absolute(), args.hosts)
