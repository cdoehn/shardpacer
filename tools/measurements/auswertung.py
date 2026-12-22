"""Recompute the acceptance record from the installed binaries and each original JSON observation."""

import argparse
import json
import statistics
from collections import Counter
from pathlib import Path

from paarlauf import METRICS, fingerprint, limits, schedule, verdict, verify
from produktlauf import require, save, sha

METRIC_NAMES = (*METRICS, "median_start_ns", "p95_start_ns")
LOCAL_P99_TARGET_NS = 600_000_000


def local_reference(rows):
    """Report AK-113 per Linux reference batch, independently of paired comparisons."""
    values = [row["p99_start_ns"] for row in rows if row["build"] == "linux"]
    require(values and all(type(value) is int and value >= 0 for value in values), "invalid local p99 sample")
    misses = sum(value >= LOCAL_P99_TARGET_NS for value in values)
    return {
        "target_ns": LOCAL_P99_TARGET_NS,
        "maximum_ns": max(values),
        "runs": len(values),
        "misses": misses,
        "met": misses == 0,
    }


def read(path):
    return json.loads(path.read_bytes())


def describe(records):
    def series(values):
        median = statistics.median(values)
        return {
            "min": min(values),
            "median": median,
            "max": max(values),
            "median_absolute_deviation": statistics.median(abs(x - median) for x in values),
        }

    return {key: series([r[key] for r in records]) for key in METRIC_NAMES}


def grants(row, width):
    """The equal-size fixture repeats one dispatch timestamp on every group member."""
    m = verify(row)
    starts = m["starts"]
    receipts = row["receipts"]
    require(
        {s["attempt_id"] for s in starts} == {r[1] for r in receipts}
        and len({r[0] for r in receipts}) == len(receipts) == len(starts) == 1500,
        "missing original",
    )
    require(len({r[5] for r in receipts}) == 3 and all(r[7] == "passed" for r in receipts), "incomplete run")
    units = Counter((s["ready"]["nanos"], s["sent"]["nanos"]) for s in starts)
    require(set(units.values()) == {width}, "not one start per explicit group")
    delays = sorted(b - a for a, b in units)
    require(statistics.median(delays) == m["median_start_ns"], "wrong group median")
    for p in (95, 99):
        rank = (len(delays) * p + 99) // 100
        require(delays[rank - 1] == m[f"p{p}_start_ns"], "wrong group percentile")
    return {"grants": len(delays), "batch": m["batch_id"], **{k: m[k] for k in METRIC_NAMES}}


def pairs(folder, variant, builds):
    setup = read(folder / "setup.json")
    require(setup["size"] == 1500 and setup["group_size"] == 50, "unexpected test shape")
    require(setup["sql"] == sha(Path(__file__).with_name("sqlite-paarlauf.sql")), "measurement SQL changed")
    by_name = {"cargo": "cargo", "sqlite": "native"}
    runs = []
    controls = []
    comparisons = []
    identity = None
    order = schedule([variant])
    baseline = None
    for series, index, arms in order:
        if series != "reference" and baseline is None:
            baseline = limits(controls)
            require(baseline == read(folder / "limits.json"), "incorrect reference scatter")
        data = []
        for arm in arms:
            path = folder / f"run-{len(runs):03}.json"
            row = read(path)
            require(
                (row["arm"], row["order"], row["pair"], row["variant"]) == (arm, len(runs), index, series),
                "wrong comparison order",
            )
            build = by_name.get(variant, "linux") if arm == "ref" else "linux"
            require(all(row[k] == builds[build][k] for k in ("binary", "plugin")), "wrong build")
            require(
                row["machine"] == setup["host"] and row["runner_hosts"] == ["loopback"] * 3, "host changed"
            )
            monitor = row["monitor"]
            mode = arm if arm in ("slow", "monitor") else "closed"
            require(monitor["mode"] == mode, "wrong monitor")
            if mode == "slow":
                require(monitor["still_connected"] and monitor["first_bytes"] > 0, "slow reader lost")
            if mode == "monitor":
                require(len(monitor["terminal_reads"]) > 1, "monitor silent")
            if identity is None:
                identity = fingerprint(row)
            require(fingerprint(row) == identity, "results, artifacts, snapshots or environments differ")
            observation = grants(row, setup["group_size"])
            runs.append({**observation, "arm": arm, "build": build, "sha256": sha(path)})
            data.append(observation)
        if series == "reference":
            controls.append(data)
        else:
            comparisons.append(data if arms[0] == "ref" else data[::-1])
    summary = read(folder / "summary.json")
    recomputed = verdict(comparisons, baseline)
    require(
        summary
        == {
            "runs": len(runs),
            "tests": len(runs) * 1500,
            "limits": baseline,
            "results": {variant: recomputed},
        },
        "altered pair summary",
    )
    return {
        "host": setup["host"],
        "limits": baseline,
        **recomputed,
        "runs": runs,
        "reference": describe([a for a, _ in comparisons]),
        "candidate": describe([b for _, b in comparisons]),
    }


def evaluate(root, folder):
    builds = {k: read(root / k / "build.json") for k in ("linux", "cargo", "native")}
    for field in ("compiler", "lock"):
        require(len({b[field] for b in builds.values()}) == 1, "different dependencies or toolchain")
    for kind, build in builds.items():
        require(
            sha(root / kind / "bin/shardpacer") == build["binary"]
            and sha(root / kind / "lib/shardpacer/_shardpacer_pytest.so") == build["plugin"],
            "replaced product",
        )
    results = {
        name: pairs(folder / f"vergleich-{name}", name, builds)
        for name in ("monitor", "slow", "cargo", "sqlite")
    }
    ssh = []
    for path in sorted((folder / "ssh").glob("run-*.json")):
        row = read(path)
        require(
            len(set(row["runner_hosts"])) == 3
            and all(row[k] == builds["linux"][k] for k in ("binary", "plugin")),
            "SSH product changed",
        )
        ssh.append({**grants(row, 50), "sha256": sha(path)})
    require(len(ssh) >= 3, "missing SSH measurements")
    rows = [r for group in results.values() for r in group["runs"]]
    require(len({r["batch"] for r in rows + ssh}) == len(rows) + len(ssh), "duplicate run")
    return {
        "builds": builds,
        "pairs": results,
        "network": {"runs": ssh, "summary": describe(ssh)},
        "runs_local": len(rows),
        "tests_local": len(rows) * 1500,
        "grants_local": sum(r["grants"] for r in rows),
        "local_reference_p99": local_reference(rows),
        "paired_targets": all(s["passed"] for s in results.values()),
    }


def require_targets(result, *, release):
    require(result["paired_targets"], "at least one paired target missed")
    if release:
        require(result["local_reference_p99"]["met"], "AK-113 local Linux p99 target missed")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("--builds", type=Path, required=True)
    parser.add_argument("--release", action="store_true", help="Enforce the per-batch AK-113 target too")
    args = parser.parse_args()
    result = evaluate(args.builds, args.folder)
    save(args.folder / "auswertung.json", result)
    for name, value in result["pairs"].items():
        print(name, value["limits"], value["median"], value["accepted"])
    local = result["local_reference_p99"]
    print(
        f"Local Linux p99 < {local['target_ns'] / 1e6:g} ms per batch, "
        f"maximum {local['maximum_ns'] / 1e6:.2f} ms, "
        f"{local['misses']} of {local['runs']} missed, met={local['met']}"
    )
    require_targets(result, release=args.release)
