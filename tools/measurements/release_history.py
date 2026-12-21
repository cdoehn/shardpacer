"""AK-156. Compare an installed baseline with the unpacked candidate at equal workload."""

import argparse
import os
import subprocess
import tempfile
from pathlib import Path

from paarlauf import verify
from produktlauf import cluster, require, sample, save, sha, source

BASELINE = "/opt/shardpacer/1.0.7/bin/shardpacer"
BASE_SHA = "5b0650e4b3d5ef6ffff583b9bf9bae52f3f8865ab0c441eb1912e60eb17f25c5"
ADAPTER_SHA = "df149a096f596fe3fbffd234a76a6c241f202bbd19943b9322874b3148f17a15"


def run(output, candidate, interpreter, size=36):
    output.mkdir(mode=0o700)
    repo = source(output, size, 1)
    baseline = Path(BASELINE)
    require(
        sha(baseline) == BASE_SHA
        and sha(baseline.parent.parent / "lib/shardpacer/_shardpacer_pytest.so") == ADAPTER_SHA,
        "Unexpected reference release",
    )
    summary = []
    first = None
    for label, binary in (("1.0.7", baseline), ("1.0.8", candidate)):
        require(
            subprocess.check_output([binary, "--version"], text=True).strip() == f"shardpacer {label}",
            "Wrong version",
        )
        with (
            tempfile.TemporaryDirectory(dir=output) as temp,
            cluster(Path(temp) / "trial", binary) as server,
        ):
            for stage in ("cold", "warm"):
                usage = os.times()
                row = sample(server, binary, repo, interpreter, "closed", size, grouped=False)
                end = os.times()
                metrics = verify(row)
                # Compare inputs and outcomes independently of process and batch identifiers.
                signature = sorted((r[3], r[4], r[7]) for r in row["receipts"])
                require(
                    first is None or first == signature,
                    "Different selection, snapshot or result",
                )
                first = signature
                root = Path(server[3]["SHARDPACER_STATE_DIR"])
                disk = os.statvfs(root)
                summary.append(
                    {
                        "version": label,
                        "history": stage,
                        "count": size,
                        "binary": row["binary"],
                        "adapter": row["plugin"],
                        "batch_ns": metrics["batch_ns"],
                        "p99_ns": metrics["p99_start_ns"],
                        "disk_available_bytes": disk.f_bavail * disk.f_frsize,
                        "state_bytes": sum(
                            x.stat().st_size for x in root.glob("shardpacer.sqlite3*") if x.is_file()
                        ),
                        "load": row["load"],
                        "client_cpu_seconds": (end.children_user - usage.children_user)
                        + (end.children_system - usage.children_system),
                    }
                )
                print(summary[-1], flush=True)
                save(output / f"{label}-{stage}.json", row)
    save(output / "summary.json", summary)


if __name__ == "__main__":
    cmd = argparse.ArgumentParser(description=__doc__)
    cmd.add_argument("output", type=Path)
    cmd.add_argument("candidate", type=Path)
    cmd.add_argument("python", type=Path)
    args = cmd.parse_args()
    run(args.output, args.candidate, args.python)
