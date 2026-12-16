"""Paired comparisons with a fixed, warmed three-runner Linux setup."""

import argparse
import json
import os
import platform
import statistics
import subprocess
import tempfile
import time
from pathlib import Path

from produktlauf import cluster, require, sample, save, sha, source, wait

METRICS = ("batch_ns", "p99_start_ns")
PAIRS = 5  # Minimum for individual statistical checks.
RELEASE_PAIRS = 15  # Fixed before collecting any release samples.


def schedule(candidates, pairs=RELEASE_PAIRS):
    for i in range(pairs):
        yield "reference", i, ("ref", "ref")
    for i in range(pairs):
        for j, candidate in enumerate(candidates):
            order = ("ref", candidate)
            yield candidate, i, order if (i + j) % 2 == 0 else order[::-1]


def limits(controls):
    require(len(controls) >= PAIRS, "five reference pairs required")
    return {k: statistics.median(abs(a[k] - b[k]) for a, b in controls) for k in METRICS}


def verdict(pairs, tolerance):
    require(len(pairs) >= PAIRS, "five comparison pairs required")
    differences = {k: [candidate[k] - ref[k] for ref, candidate in pairs] for k in METRICS}
    median = {k: statistics.median(deltas) for k, deltas in differences.items()}
    passed = {k: median[k] <= tolerance[k] for k in METRICS}
    return {"differences": differences, "median": median, "accepted": passed, "passed": all(passed.values())}


def verify(row):
    m = row["measurement"]
    times = []
    for item in m["starts"]:
        require(not item["reason"] and item["ready"]["domain"] == item["sent"]["domain"], "incomplete start")
        delay = item["sent"]["nanos"] - item["ready"]["nanos"]
        require(delay == item["latency_ns"] and delay >= 0, "wrong latency")
        times.append(delay)
    times.sort()
    require(
        len(times) == m["valid_starts"] and statistics.median(times) == m["median_start_ns"], "bad median"
    )
    for q in (95, 99):
        require(times[(len(times) * q + 99) // 100 - 1] == m[f"p{q}_start_ns"], "wrong rank")
    end = max(json.loads(r[-1])["nanos"] for r in row["receipts"])
    require(
        m["batch_exit_code"] in (0, 1)
        and not m["batch_reason"]
        and m["last_required_commit"]["domain"] == m["received"]["domain"]
        and end == m["last_required_commit"]["nanos"] == m["received"]["nanos"] + m["batch_ns"],
        "wrong last durable receipt",
    )
    return m


def fingerprint(row):
    return [row["artifacts"], [(i[0], i[3], i[4], i[6], i[7]) for i in row["receipts"]]]


def warmup(server, repo, python, groups):
    cli, db, *_ = server
    small = repo.parent / "prime.json"
    save(small, groups[:3])
    selected = [value for group in groups[:3] for node in group for value in ("--test", node)]
    batch = cli(
        "batch",
        "submit",
        "--repo",
        repo,
        "--snapshot",
        "WORKTREE",
        "--env",
        python,
        "--groups-from",
        small,
        *selected,
    )
    cli("batch", "wait", batch)
    wait(lambda: not db.execute("SELECT COUNT(*) FROM runner_bookings WHERE active").fetchone()[0])
    count, lanes = db.execute(
        """SELECT count(*),count(DISTINCT json_extract(a.start,'$.host_id'))
        FROM attempts a JOIN winners w USING(attempt_id) WHERE a.batch_id=?""",
        (batch,),
    ).fetchone()
    require(lanes == 3 and count == sum(map(len, groups[:3])), "incomplete warm-up")
    return batch


def run_trial(folder, binary, repo, python, mode, size, groups, hosts):
    # Recreate state for every observation. No growing history, previous monitor or shared cache.
    with tempfile.TemporaryDirectory(dir=folder, prefix="trial-") as temp:
        state = Path(temp) / "runtime"
        with cluster(state, binary, hosts) as server:
            warm = warmup(server, repo, python, groups)
            row = sample(server, binary, repo, python, mode, size)
            row.update(
                warmup=warm,
                cache="fresh, same snapshot and three groups warmed",
                runner_hosts=hosts or ["loopback"] * 3,
            )
        return row


def paired(folder, programs, python, candidates, size=1500, width=50, pairs=RELEASE_PAIRS):
    folder.mkdir(mode=0o700)
    repo = source(folder, size, width)
    groups = json.loads((folder / "groups.json").read_bytes())
    identity = None
    controls = []
    comparisons = {name: [] for name in candidates}
    records = []
    baseline = None
    metadata = {
        "programs": {name: sha(path) for name, path in programs.items()},
        "adapter": {
            name: sha(path.parent.parent / "lib/shardpacer/_shardpacer_pytest.so")
            for name, path in programs.items()
        },
        "pytest": subprocess.check_output([python, "-m", "pytest", "--version"], text=True).strip(),
        "cpu": next(s for s in Path("/proc/cpuinfo").read_text().splitlines() if s.startswith("model name")),
        "kernel": platform.release(),
        "host": platform.node(),
        "size": size,
        "group_size": width,
        "affinity": sorted(os.sched_getaffinity(0)),
        "sql": sha(Path(__file__).with_name("sqlite-paarlauf.sql")),
        "order": list(schedule(candidates, pairs)),
    }
    save(folder / "setup.json", metadata)
    for variant, index, order in metadata["order"]:
        data = []
        if variant != "reference" and baseline is None:
            baseline = limits(controls)
            save(folder / "limits.json", baseline)
        for arm in order:
            name = f"run-{len(records):03}"
            binary = programs.get(arm, programs["ref"])
            mode = arm if arm in ("slow", "monitor") else "closed"
            print(time.ctime(), name, variant, arm, flush=True)
            row = run_trial(folder, binary, repo, python, mode, size, groups, ())
            row.update(variant=variant, arm=arm, pair=index, order=len(records))
            save(folder / (name + ".json"), row)
            measured = verify(row)
            require(
                row["binary"] == metadata["programs"].get(arm, metadata["programs"]["ref"])
                and row["plugin"] == metadata["adapter"].get(arm, metadata["adapter"]["ref"]),
                "candidate changed",
            )
            if identity is None:
                identity = fingerprint(row)
            require(fingerprint(row) == identity, "non-equivalent results")
            record = {
                "run": name,
                "arm": arm,
                "batch": measured["batch_id"],
                **{k: measured[k] for k in (*METRICS, "median_start_ns", "p95_start_ns")},
            }
            records.append(record)
            print(record, flush=True)
            data.append(measured)
            save(folder / "progress.json", records)
        if variant == "reference":
            controls.append(data)
        else:
            comparisons[variant].append(data if order[0] == "ref" else data[::-1])
    summary = {
        "limits": baseline,
        "results": {v: verdict(values, baseline) for v, values in comparisons.items()},
        "runs": len(records),
        "tests": len(records) * size,
    }
    save(folder / "summary.json", summary)
    print(summary, flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("--python", type=Path, required=True)
    parser.add_argument("--reference", type=Path, required=True)
    parser.add_argument("--candidate", type=Path)
    parser.add_argument("--width", type=int, default=50)
    parser.add_argument("--size", type=int, default=1500)
    parser.add_argument("--variant", choices=("monitor", "slow", "cargo", "sqlite"), required=True)
    args = parser.parse_args()
    binaries = {"ref": args.reference.absolute()}
    if args.variant in ("cargo", "sqlite"):
        binaries[args.variant] = args.candidate.absolute()
    choices = [args.variant]
    paired(args.folder.resolve(), binaries, args.python.absolute(), choices, args.size, args.width)
