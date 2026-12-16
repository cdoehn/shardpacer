"""Independent Linux controls for AK-113 and AK-117."""

import argparse
import json
import socket
import struct
import subprocess
import tempfile
import time
from pathlib import Path

from paarlauf import limits, verdict, verify
from produktlauf import cluster, require, sample, save, sha, source, wait


def tolerance_edges():
    reference = {"batch_ns": 100, "p99_start_ns": 50}
    baseline = limits([(reference, {"batch_ns": 101, "p99_start_ns": 52})] * 5)
    exact = verdict([(reference, {"batch_ns": 101, "p99_start_ns": 52})] * 5, baseline)
    missed = verdict([(reference, {"batch_ns": 95, "p99_start_ns": 53})] * 5, baseline)
    require(baseline == {"batch_ns": 1, "p99_start_ns": 2} and exact["passed"], "wrong equality")
    require(
        not missed["passed"] and missed["accepted"] == {"batch_ns": True, "p99_start_ns": False},
        "p99 regression hidden",
    )
    return {"equal": exact, "slower_p99": missed}


def profile_guidance(root):
    """Check both workspace commands and the warnings in the linked build instructions."""
    readme = (root / "README.md").read_text()
    build = readme.partition("### Build from source")[2].split("###", 1)[0]
    guide = "tools/release/README.md"
    specification = "specroad/generated/ShardPacer.md"
    require(
        "cargo build --locked --workspace --release" in build.splitlines()
        and "`cargo build --locked --workspace --profile release-max`" in build
        and "FatLTO and one code generation unit" in build
        and "The optional `release-max` profile is untested." in build
        and "Its runtime benefit is unknown." in build
        and f"]({guide})" in readme
        and f"]({specification})" in readme,
        "missing profile guidance or reference",
    )
    case = next((line for line in (root / guide).read_text().splitlines() if line.startswith("- AK-117 ")), "")
    require("Das optionale Eigenbauprofil bleibt ungetestet." in case, "missing AK-117 warning")
    instructions = (root / specification).read_text().replace("\\", "")
    require(
        any(
            "cargo build --locked --profile release-max" in line
            and "Dieses Profil ist zunächst ungetestet." in line
            and "Ein Laufzeitgewinn am Produkt ist offen." in line
            and "SP-18.05" in line
            for line in instructions.splitlines()
        ),
        "missing release-max status or runtime caveat",
    )
    job = (root / ".github/workflows/release.yml").read_text()
    require("release-max" not in job and '"$WORKER" build' in job, "wrong release job")


def baseline_cpu(binary, emulator):
    target = "qemu64,-sse3,-ssse3,-sse4.1,-sse4.2,-popcnt,-cx16,-lahf-lm"
    emulate = [emulator, "-cpu", target]
    version = subprocess.check_output([*emulate, binary, "--version"], text=True).strip()
    require(version == subprocess.check_output([binary, "--version"], text=True).strip(), "wrong CPU version")
    adapter = binary.parent.parent / "lib/shardpacer/_shardpacer_pytest.so"
    program = "import sys; sys.path.insert(0,sys.argv[1]); import _shardpacer_pytest as p; print(p.__file__)"
    loaded = subprocess.check_output(
        [*emulate, "/usr/bin/python3", "-I", "-c", program, adapter.parent], text=True
    ).strip()
    require(Path(loaded).samefile(adapter), "wrong CPU adapter")
    profile_guidance(Path(__file__).resolve().parents[2])
    return {
        "cpu": target,
        "cli": version,
        "binary": sha(binary),
        "adapter": sha(adapter),
        "emulator": sha(emulator),
    }


def user_build(root, binary, python):
    repo = root / "application"
    repo.mkdir()
    target = repo / "test_owner.py"
    target.write_text("""import json, os, subprocess

def test_cflags():
    flags = ["-DMY_BUILD=742"]
    variables = {name: os.getenv(name) for name in
                 ("CARGO_PROFILE_RELEASE_LTO", "CARGO_PROFILE_RELEASE_CODEGEN_UNITS",
                  "CARGO_ENCODED_RUSTFLAGS", "RUSTFLAGS", "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS")}
    assert not any(variables.values())
    output = subprocess.check_output(["cc","-E","-P",*flags,"-"],input=b"MY_BUILD\\n").strip()
    assert output == b"742"
    os.write(2,b"owner-marker "+json.dumps([flags,variables,output.decode()],sort_keys=True).encode()+b"\\n")
""")
    (repo / "pytest.ini").write_text("[pytest]\naddopts=-s -p no:cacheprovider\n")
    before = sha(target)
    with cluster(root / "controller-test", binary) as (cli, db, _, env):
        batch = cli("batch", "submit", "--all", "--snapshot", "WORKTREE", "--repo", repo, "--env", python)
        cli("batch", "wait", batch)
        (digest,) = db.execute(
            """SELECT f.sha256 FROM artifact_refs f JOIN winners w USING(attempt_id)
                                    WHERE w.batch_id=? AND f.name='stderr'""",
            (batch,),
        ).fetchone()
        payload = Path(env["SHARDPACER_STATE_DIR"]) / "objects" / digest
        require(sha(payload) == digest, "stderr mismatch")
        captured = payload.read_bytes()
    direct = subprocess.run([python, "-B", "-m", "pytest", "-q"], cwd=repo, check=True, capture_output=True)
    require(
        before == sha(target) and b"owner-marker " in direct.stderr and captured == direct.stderr,
        "different user build",
    )
    return {"case": before, "batch": batch, "stderr": digest, "flags": captured.decode()}


def wait_sample(control):
    with socket.socket(socket.AF_UNIX) as peer:
        peer.connect(str(control))
        pid, _, _ = struct.unpack("3i", peer.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, 12))
    threads = Path("/proc") / str(pid) / "task"

    def dispatcher(task):
        try:
            return (task / "comm").read_text().strip() == "sp-dispatch"
        except ProcessLookupError:
            return False
        except FileNotFoundError:
            return False

    (task,) = [d for d in threads.iterdir() if dispatcher(d)]

    def snapshot():
        return {
            "t": time.monotonic_ns(),
            "wchan": (task / "wchan").read_text(),
            "ticks": list(map(int, (task / "stat").read_text().split()[13:15])),
            "switches": int((task / "schedstat").read_text().split()[2]),
        }

    wait(lambda: "futex" in snapshot()["wchan"])
    first = snapshot()
    # Observation window only. There are no scheduled tasks, timed waits or profiling readers.
    time.sleep(0.65)
    last = snapshot()
    require(
        "futex" in first["wchan"] and "futex" in last["wchan"] and first["ticks"] == last["ticks"],
        "dispatcher was not asleep",
    )
    return {"idle": [first, last]}, snapshot


def boundaries(root, binary, python):
    repo = source(root, 12, 2)
    with cluster(root / "server", binary) as server:
        cli, db, control, _ = server
        cli("config", "set", "profiling_enabled", "1")
        observed, snapshot = wait_sample(control)
        row = sample(server, binary, repo, python, "closed", 12)
        observed["after"] = snapshot()
        require(observed["after"]["switches"] > observed["idle"][-1]["switches"], "no wakeup")
        metrics = verify(row)
        batch = metrics["batch_id"]
        wait(
            lambda: (
                db.execute(
                    """SELECT count(*) FROM profile_events WHERE batch=?
                                AND phase='scheduler_slot_returned'""",
                    (batch,),
                ).fetchone()[0]
                == 6
            )
        )
        events = db.execute(
            """SELECT phase,host,worker,started,ended,domain,attempt
                FROM profile_events WHERE batch=? ORDER BY ended""",
            (batch,),
        ).fetchall()
        (admit,) = [e[4] for e in events if e[0] == "scheduler_work_admitted"]
        starts = db.execute(
            """SELECT b.host,b.slot,a.attempt_id,a.ready,a.grant_sent FROM runner_bookings b
            JOIN attempts a ON a.attempt_id=b.attempt WHERE a.batch_id=? ORDER BY json_extract(a.ready,'$.nanos')""",
            (batch,),
        ).fetchall()
    require(len(starts) == 6, "missing independent grants")
    marks = []
    seen = set()
    for host, slot, attempt, ready, sent in starts:
        ready, sent = json.loads(ready), json.loads(sent)
        t0, t1 = ready["nanos"], sent["nanos"]
        domain = ready["domain"]
        require(domain == sent["domain"] == metrics["received"]["domain"], "different clock")
        released = [
            e[4]
            for e in events
            if e[0] in ("scheduler_slot_returned", "scheduler_collection_slot_returned")
            and e[1:3] == (host, slot)
            and e[5] == domain
            and e[4] <= t0
        ]
        if released or (host, slot) in seen:
            require(released and admit < max(released), "missing slot release")
            slot_time = max(released)
            order = "work_first"
        else:
            slot_time = observed["idle"][-1]["t"]
            require(slot_time < admit and not released, "wrong input order")
            order = "slot_first"
        seen.add((host, slot))
        (at_wire,) = [
            e[4] for e in events if e[0] == "scheduler_grant_sent" and e[6] == attempt and e[5] == domain
        ]
        require(
            max(admit, slot_time) == t0 <= t1 <= at_wire,
            f"wrong start interval {admit=} {slot_time=} {t0=} {t1=} {at_wire=}",
        )
        marks.append(
            {
                "first": order,
                "admission": admit,
                "slot_available": slot_time,
                "eligible": t0,
                "sent": t1,
                "wire_observed": at_wire,
                "attempt": attempt,
                "joint_check_ns": t0 - max(slot_time, admit),
                "latency_ns": t1 - t0,
            }
        )
    require({e["first"] for e in marks} == {"work_first", "slot_first"}, "missing order")
    return {**observed, "boundaries": marks, "events": events, "run": row}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--python", type=Path, required=True)
    parser.add_argument("--emulator", type=Path)
    args = parser.parse_args()
    args.folder.mkdir(mode=0o700)
    cli_path = args.binary.resolve()
    interpreter = args.python.absolute()
    save(args.folder / "limits.json", tolerance_edges())
    with tempfile.TemporaryDirectory(dir=args.folder.resolve()) as name:
        if args.emulator:
            save(args.folder / "cpu.json", baseline_cpu(cli_path, args.emulator))
            save(args.folder / "user.json", user_build(Path(name), cli_path, interpreter))
        else:
            save(args.folder / "times.json", boundaries(Path(name), cli_path, interpreter))
    print("Verified", sorted(p.name for p in args.folder.iterdir()))
