"""AK-01 and AK-113. Exercise three physical runners with the installed package."""

import argparse
import json
import re
import shlex
import statistics
import subprocess
from pathlib import Path

from paarlauf import fingerprint, run_trial, verify
from produktlauf import cluster, require, save, sha, source, wait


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


def prepare_hosts(folder, binary, python, hosts):
    folder.mkdir(mode=0o700)
    setup = {host: checked_host(host, binary, python) for host in hosts}
    require(
        len(hosts) == len({h["node"] for h in setup.values()}) == 3, "three independent runner hosts required"
    )
    save(folder / "setup.json", setup)


def learning_runs(folder, binary, python, hosts):
    """Keep the original receipts and require exactly one attempt per submission."""
    prepare_hosts(folder, binary, python, hosts)
    repo = folder / "repo"
    repo.mkdir()
    (repo / "test_identity.py").write_text("def test_value():\n    assert sum(range(4)) == 6\n")
    attempts = []
    with cluster(folder / "learning", binary, hosts) as (cli, db, _, _):

        def all_free():
            rows = json.loads(cli("--json", "runner", "list"))["hosts"]
            return len(rows) == 3 and all(
                row["status"] == "ready" and row["free_slots"] == 1 and not row["occupied"] for row in rows
            )

        for i in range(3):
            cli("runner", "check", f"lane-{i}")
        for index in range(4):
            wait(all_free, seconds=30)
            batch = cli("batch", "submit", "--all", "--repo", repo, "--snapshot", "WORKTREE", "--env", python)
            cli("batch", "wait", batch)
            wait(all_free, seconds=30)
            rows = db.execute(
                """SELECT a.test_id,a.batch_id,a.attempt_id,c.host,json_extract(a.start,'$.purpose'),
                          json_extract(t.runtime,'$.quality'),w.attempt_id
                   FROM attempts a LEFT JOIN learning_context c ON c.attempt=a.attempt_id
                   LEFT JOIN timings t USING(attempt_id) LEFT JOIN winners w USING(attempt_id)
                   WHERE a.batch_id=?""",
                [batch],
            ).fetchall()
            require(len(rows) == 1, f"extra or absent attempt for {batch}")
            test, submitted, attempt, host, purpose, quality, winner = rows[0]
            require(submitted == batch and attempt == winner and quality == "measured", "wrong receipt")
            require(purpose == ("learning" if index < 3 else "regular"), "wrong learning phase")
            attempts.append(
                {
                    "test": test,
                    "batch": batch,
                    "attempt": attempt,
                    "host": host,
                    "purpose": purpose,
                    "quality": quality,
                }
            )
            save(folder / f"run-{index:03}.json", attempts[-1])
        require(len({r["test"] for r in attempts}) == 1, "test identity changed")
        require(all(len({r[k] for r in attempts}) == 4 for k in ("batch", "attempt")), "reused run")
        require(
            {r["host"] for r in attempts[:3]} == {"lane-0", "lane-1", "lane-2"}, "incomplete host coverage"
        )
        require(db.execute("SELECT COUNT(*) FROM attempts").fetchone()[0] == 4, "unexpected retry")
    save(folder / "summary.json", {"runs": attempts})


def across_hosts(folder, binary, python, hosts, size=1500, width=50, count=3):
    prepare_hosts(folder, binary, python, hosts)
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
    parser.add_argument("--learning", action="store_true", help="Run the four AK-01 submissions")
    args = parser.parse_args()
    run = learning_runs if args.learning else across_hosts
    run(args.folder.resolve(), args.binary.resolve(), args.python.absolute(), args.hosts)
