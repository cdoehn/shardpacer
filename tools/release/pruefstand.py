"""Repeat the Linux acceptance checks against an unpacked, immutable Linux build."""

import os
import re
import subprocess
from collections import Counter
from datetime import UTC, datetime
from pathlib import Path
from uuid import uuid4

import abnahme as check
import paket as pkg
from paket import require

PROGRAMS = {
    "lib": ["--lib"],
    "cli": ["--bin", "shardpacer"],
    "controller": ["--test", "controller"],
    "runners": ["--test", "runners"],
}
SPECIAL = {
    "learning",
    "sqlite",
    "clock",
    "monitor",
    "slow",
    "ssh",
    "protocol",
    "profile",
    "cpu",
    "license",
    "script_transfer",
    "script_resume",
}
SPECIAL.update({"manifest", "artifacts", "english", "live", "history"})
MATRIX = {"AK-20", "AK-46", "AK-47", "AK-83", "AK-98", "AK-189", "AK-203"} | {f"AK-{i}" for i in range(208, 218)}
MEASUREMENTS = pkg.ROOT / "tools/measurements"


def registration(cases):
    plan = check.read(Path(__file__).with_name("fallplan.json"))
    require(plan.keys() == cases.keys() == check.CASES, "Incomplete acceptance register")
    for case, groups in plan.items():
        require(groups.keys() <= set(PROGRAMS) | {"extra"}, f"Unknown test suite for {case}")
        require(
            groups.keys() & {"controller", "runners", "extra"},
            f"No installed product check for {case}",
        )
        for names in groups.values():
            require(
                names and len(set(names)) == len(names),
                f"Empty or duplicate checks for {case}",
            )
            require(
                all(re.fullmatch(r"[a-z0-9_]+(?:::[a-z0-9_]+)*", n) for n in names),
                "Bad test name",
            )
    require(names_in(plan, "extra") == SPECIAL, "Incomplete product controls")
    for case, control in (("AK-103", "script_transfer"), ("AK-104", "script_resume")):
        require(plan[case].get("extra") == [control], f"Missing large transfer for {case}")
    # AK-156 also requires runner coverage for every case added after v1.1.
    adapters = {f"AK-{i}" for i in range(100, 108)} | (check.CASES - check.BASE_CASES - check.PATCH_CASES)
    require(all(plan[case].get("runners") for case in adapters), "Missing adapter checks")
    return plan


def names_in(plan, group):
    return {name for checks in plan.values() for name in checks.get(group, ())}


def verify_inputs(folder, manifest):
    for name, digest in manifest["inputs"].items():
        target = folder / "kandidat" / pkg.safe(name)
        require(
            not target.is_symlink() and pkg.digest(target.read_bytes()) == digest,
            f"Changed input {name}",
        )


def verify_cargo(body, expected):
    # Cargo exits successfully even when every supplied selector matched zero tests.
    output = body.decode("utf8")
    passed = re.findall(r"^test (\S+) \.\.\. ok$", output, re.MULTILINE)
    summaries = re.findall(
        r"^test result: ok\. (\d+) passed; 0 failed; 0 ignored; 0 measured;",
        output,
        re.MULTILINE,
    )
    require(
        bool(expected) and summaries == [str(len(expected))],
        "Missing or incomplete Rust test summary",
    )
    require(Counter(passed) == Counter(expected), "Rust test names differ from registration")


def invoke(path, args, env):
    print(pkg.TAG, path.stem, flush=True)
    with path.open("xb") as log:
        proc = subprocess.run(
            args,
            cwd=pkg.ROOT,
            stdout=log,
            stderr=subprocess.STDOUT,
            env=env,
            check=False,
        )
    require(proc.returncode == 0, f"Failed {path.name} ({proc.returncode})")
    return path.read_bytes()


def environment(folder):
    env = {k: v for k, v in os.environ.items() if not k.startswith("SHARDPACER_")}
    for setting in (
        "SHARDPACER_RELEASE_BASELINE", "SHARDPACER_TEST_CTEST", "SHARDPACER_TEST_NINJA",
        "SHARDPACER_TEST_COMPILER_PREFIX", "SHARDPACER_TEST_FLUTTER", "SHARDPACER_TEST_PUB_CACHE",
        "SHARDPACER_TEST_JDK", "SHARDPACER_TEST_ANDROID_SDK", "SHARDPACER_TEST_GRADLE_HOME",
        "SHARDPACER_TEST_GRADLE_WRAPPER",
    ):
        if setting in os.environ:
            env[setting] = os.environ[setting]
    if "SHARDPACER_RELEASE_BWRAP_DIR" in os.environ:
        env["SHARDPACER_RELEASE_BWRAP_DIR"] = os.environ["SHARDPACER_RELEASE_BWRAP_DIR"]
    env.update(CARGO_TERM_COLOR="never", PYTHONDONTWRITEBYTECODE="1")
    env["SHARDPACER_GROWTH_ATTEMPTS"] = "100000"
    env["SHARDPACER_LOCK_TEST_SECONDS"] = "5,15,60"
    env["SHARDPACER_TEST_BINARY"] = str(folder / "kandidat" / pkg.BINARY)
    for profile, version in (("MIN", "9.0.0"), ("REF", "9.2.0")):
        name = "SHARDPACER_TEST_PYTEST_" + profile
        path = Path(os.environ[name]).absolute()
        actual = subprocess.check_output([path, "-m", "pytest", "--version"], env=env, text=True)
        require(actual.strip() == "pytest " + version, f"Wrong Pytest {profile}")
        env[name] = str(path)
    env["SHARDPACER_TEST_PYTEST"] = env["SHARDPACER_TEST_PYTEST_REF"]
    return env


def run_tests(log, group, names, env):
    args = [
        "cargo",
        "test",
        "--locked",
        "-p",
        "shardpacer",
        *PROGRAMS[group],
        "--",
        "--test-threads=2",
        "--exact",
        *sorted(names),
    ]
    body = invoke(log, args, env)
    verify_cargo(body, names)


def rust(folder, run, manifest, plan, env):
    verify_inputs(folder, manifest)
    for group in PROGRAMS:
        run_tests(run / (group + ".log"), group, names_in(plan, group), env)
    subset = {k: plan[k] for k in MATRIX}
    low = dict(env, SHARDPACER_TEST_PYTEST=env["SHARDPACER_TEST_PYTEST_MIN"])
    run_tests(run / "minimum.log", "runners", names_in(subset, "runners"), low)
    verify_inputs(folder, manifest)


def protocol(run, controls, env):
    import protokoll

    names = names_in(
        {"AK-115": check.read(Path(__file__).with_name("fallplan.json"))["AK-115"]},
        "runners",
    )
    require(len(names) == 1, "Expected a single AK-115 batch")
    trace = controls / "trace" / "trace.jsonl"
    require(not trace.exists(), "Old trace")
    traced = dict(env, SHARDPACER_MEASURE_BINARY=str(controls / "trace" / pkg.BINARY))
    run_tests(run / "instrumentiert.log", "runners", names, traced)
    observation = protokoll.frames(trace)
    pairs = run / "protocol-pairs.json"
    timed = dict(
        env,
        SHARDPACER_BENCH_REFERENCE=str(controls / "stream" / pkg.BINARY),
        SHARDPACER_BENCH_REPORT=str(pairs),
    )
    run_tests(run / "protokoll.log", "runners", names, timed)
    metrics = protokoll.verify(check.read(pairs), check.read(pairs.with_suffix(".limits.json")))
    (run / "protocol.json").write_bytes(pkg.encode({"trace": observation, "pairs": metrics}))
    require(all(v["passed"] for v in metrics.values()), "Protocol tolerance exceeded")


def suite_logs(run, plan):
    groups = {name: names_in(plan, name) for name in PROGRAMS}
    groups["minimum"] = names_in({k: plan[k] for k in MATRIX}, "runners")
    logs = {}
    for key, names in groups.items():
        path = run / f"{key}.log"
        body = path.read_bytes()
        verify_cargo(body, names)
        logs[key] = {n: f"test {n} ... ok" for n in names}
    return logs


def record(folder, run, manifest, cases, plan, supplements):
    """Only materialize receipts after the case, input, and raw-log checks."""
    verify_inputs(folder, manifest)
    require(plan == registration(cases), "Test plan changed during run")
    logs = suite_logs(run, plan)
    require(
        supplements.keys() == SPECIAL and supplements == reports(run),
        "Missing mandatory product check",
    )
    require(run.parent == folder and run.name.startswith("v1-"), "Unexpected run folder")
    files = {key: [run / (key + ".log")] for key in logs} | supplements
    for paths in files.values():
        require(
            paths and all(p.resolve() == p and p.is_file() and p.stat().st_size for p in paths),
            "Missing log",
        )
    inventory = {
        key: {path.relative_to(run).as_posix(): pkg.digest(path.read_bytes()) for path in paths}
        for key, paths in files.items()
    }
    target = run / "laeufe"
    target.mkdir(mode=0o700)
    produced = datetime.now(UTC).strftime("%Y-%m-%dT%H:%M:%SZ")
    for case, assignment in cases.items():
        entry = plan[case]
        suites = {k: v for k, v in entry.items() if k != "extra"}
        if case in MATRIX:
            suites["minimum"] = suites["runners"]
        run_id = f"{run.name}:{case}"
        report = {
            "run_id": run_id,
            "case": case,
            "step": assignment["step"],
            "test": assignment["test"],
            "candidate": manifest,
            "selection": entry,
            "checks": {key: [logs[key][n] for n in names] for key, names in suites.items()},
            "logs": {k: inventory[k] for k in [*suites, *entry.get("extra", [])]},
        }
        body = pkg.encode(report)
        (target / (case + ".log")).write_bytes(body)
        (target / (case + ".json")).write_bytes(
            pkg.encode(
                {
                    "case": case,
                    "test": assignment["test"],
                    "candidate": manifest,
                    "result": "passed",
                    "exit_code": 0,
                    "run_id": run_id,
                    "produced_at": produced,
                    "sha256": pkg.digest(body),
                }
            )
        )
    verify_inputs(folder, manifest)
    target.rename(folder / "laeufe")
    return validate(folder, manifest, cases)


def validate(folder, manifest, cases):
    """Recheck the original logs on resume. Isolated control receipts never qualify."""
    plan = registration(cases)
    verify_inputs(folder, manifest)
    receipts = check.receipts(folder, manifest, cases)
    run_ids = {row["run_id"].split(":")[0] for row in receipts.values()}
    require(len(run_ids) == 1, "Multiple product runs")
    token = next(iter(run_ids))
    require(re.fullmatch("v1-[0-9a-f]{32}", token), "Not a product run")
    run = folder / token
    require(not run.is_symlink(), "Unexpected run directory")
    logs = suite_logs(run, plan)
    expected = {key: {p.relative_to(run).as_posix() for p in paths} for key, paths in reports(run).items()}
    expected.update({key: {key + ".log"} for key in logs})
    checked = {}
    for case, item in cases.items():
        receipt = receipts[case]
        proof = check.read(folder / "laeufe" / (case + ".log"))
        require(
            proof["selection"] == plan[case]
            and proof["step"] == item["step"]
            and proof["test"] == item["test"]
            and proof["case"] == case
            and proof["candidate"] == manifest
            and proof["run_id"] == receipt["run_id"] == f"{token}:{case}",
            f"Unbound product report {case}",
        )
        groups = {k: v for k, v in plan[case].items() if k != "extra"}
        if case in MATRIX:
            groups["minimum"] = groups["runners"]
        require(
            proof["checks"] == {k: [logs[k][n] for n in names] for k, names in groups.items()},
            f"Wrong tests for {case}",
        )
        require(
            proof["logs"].keys() == groups.keys() | set(plan[case].get("extra", ())),
            "Incomplete proof",
        )
        for group, files in proof["logs"].items():
            require(files and set(files) == expected[group], f"Missing {group} log")
            for name, digest in files.items():
                path = run / pkg.safe(name)
                if name not in checked:
                    require(
                        path.resolve() == path and path.is_file() and path.stat().st_size,
                        f"Not a regular run log {name}",
                    )
                    checked[name] = pkg.digest(path.read_bytes())
                require(checked[name] == digest, f"Changed raw log {name}")
    return receipts


def controls(run, folder, env, live):
    import shutil
    import sys

    package = run / "linux"
    original = folder / "kandidat"
    shutil.copytree(original / "release", package)
    for name in (pkg.BINARY, pkg.PLUGIN):
        dest = package / name
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(original / name, dest)
    info = check.read(package / pkg.INVENTORY)
    build = {
        "binary": info["binaries"][pkg.BINARY],
        "plugin": info["binaries"][pkg.PLUGIN],
        "compiler": info["build"]["compiler"],
        "lock": info["build"]["lock"],
        "stage": "linux",
    }
    (package / "build.json").write_bytes(pkg.encode(build))
    for variant in ("native", "cargo", "trace", "stream"):
        live()
        invoke(
            run / f"build-{variant}.log",
            [
                sys.executable,
                "-B",
                MEASUREMENTS / "vergleich.py",
                variant,
                run / variant,
            ],
            env,
        )
        control = check.read(run / variant / "build.json")
        require(
            all(control[key] == build[key] for key in ("compiler", "lock")),
            "Changed toolchain",
        )
        require(control["binary"] != build["binary"], "Identical comparison program")


def extended(run, program, env, live):
    """Run the two deliberately ignored, resource-intensive cases in isolation."""
    import sys

    def explicit(label, group, name, extra):
        live()
        result = invoke(
            run / (label + ".log"),
            [
                "cargo",
                "test",
                "--locked",
                "-p",
                "shardpacer",
                *PROGRAMS[group],
                "--",
                "--exact",
                "--ignored",
                "--show-output",
                name,
            ],
            {**env, **extra},
        )
        verify_cargo(result, {name})
        return result

    for side in ("controller", "runner"):
        for count in ("1", "100", "1000"):
            log = explicit(
                f"manifest-{side}-{count}",
                "lib",
                "storage::compact::measure::snapshot_measurement",
                {"SP_MEASURE_SIDE": side, "SP_MEASURE_COUNT": count},
            )
            require(
                f"AK-137 side={side} files=4096 members={count} copies={count} manifests=1 prefixes=1".encode()
                in log
                and b"VmHWM:" in log,
                "Missing manifest measurements",
            )
    explicit(
        "large-artifacts",
        "runners",
        "runner::profiles::thousand_private_artifact_paths_for_long_parameters",
        {},
    )
    live()
    invoke(
        run / "english.log",
        [sys.executable, "-B", pkg.ROOT / "tools/validation/check_readme.py", program],
        dict(env, LC_ALL="de_DE.UTF-8"),
    )
    for label, script, args in (
        ("live", "monitor_live.py", ["--pairs", "3", "--size", "300", "--width", "10"]),
        ("history", "release_history.py", []),
    ):
        live()
        invoke(
            run / (label + ".log"),
            [
                sys.executable,
                "-B",
                "-u",
                MEASUREMENTS / script,
                run / label,
                program,
                env["SHARDPACER_TEST_PYTEST_REF"],
                *args,
            ],
            env,
        )


def specials(run, env, live):
    import sys

    import comparisons
    import standorte

    hosts = standorte.endpoints(os.environ["SHARDPACER_RELEASE_HOSTS"])
    python = Path(os.environ["SHARDPACER_RELEASE_PYTHON"])
    require(python.is_absolute(), "Use a common absolute path for the SSH interpreter")
    emulator = Path(os.environ["SHARDPACER_QEMU"])
    program = run / "linux" / pkg.BINARY
    local_python = env["SHARDPACER_TEST_PYTEST_REF"]

    def measure(label, script, *args):
        live()
        return invoke(
            run / (label + ".log"),
            [sys.executable, "-B", "-u", MEASUREMENTS / script, *args],
            env,
        )

    measure(
        "clock",
        "kontrollen.py",
        run / "clock",
        "--binary",
        program,
        "--python",
        local_python,
    )
    measure(
        "cpu",
        "kontrollen.py",
        run / "cpu",
        "--binary",
        program,
        "--python",
        local_python,
        "--emulator",
        emulator,
    )
    invoke(
        run / "testtags.log",
        [
            sys.executable,
            "-B",
            pkg.ROOT / "tools/release/tests/releaseprobe.py",
            run / "linux",
            run / "cargo",
        ],
        env,
    )
    extended(run, program, env, live)
    live()
    protocol(run, run, env)
    live()
    with standorte.stage(run, hosts):
        for label in ("lernen", "ssh"):
            mode = ["--learning"] if label == "lernen" else []
            measure(
                label,
                "transport.py",
                run / label,
                "--binary",
                program,
                "--python",
                python,
                "--hosts",
                *hosts,
                *mode,
            )
    sites = comparisons.destinations(hosts)
    if sites:
        comparisons.distributed(run, sites, python, live)
    else:
        for variant, control in comparisons.VARIANTS.items():
            measure(
                variant,
                "paarlauf.py",
                run / ("vergleich-" + variant),
                "--variant",
                variant,
                "--reference",
                run / control / pkg.BINARY,
                "--candidate",
                program,
                "--python",
                local_python,
            )
    measure("vergleich", "auswertung.py", run, "--builds", run, "--release")
    # Keep disk-heavy measurements sequential, away from the paired timing runs.
    transfer_hosts = sites or hosts
    require(len(transfer_hosts) >= 2, "Two transfer hosts required")
    for case, host in (("script_transfer", transfer_hosts[0]), ("script_resume", transfer_hosts[1])):
        measure(case, "release_transfer.py", run, program, case, host)
        check_transfer(run, program, case, host)
    return reports(run)


def check_transfer(run, program, case, host):
    """Reject small pilot runs, mixed binaries or incomplete round trips."""
    summary = check.read(run / (case + ".json"))
    rows = summary["metrics"]
    length = 5 * 1024**3 + 17
    part = 16 * 1024**2
    resume = case == "script_resume"
    modes = ["resume"] if resume else ["cold", "warm", "input-only", "return"]
    require(
        summary["host"] == host
        and summary["length"] == length
        and summary["cut"] == (258 * part if resume else 0)
        and [row["mode"] for row in rows] == modes
        and len({row["attempt"] for row in rows}) == len(modes)
        and len({row["batch"] for row in rows}) == len(modes),
        "Incomplete transfer sequence",
    )
    for file in (pkg.BINARY, pkg.PLUGIN):
        require(
            pkg.digest((program.parent.parent / file).read_bytes()) == summary["files"][file],
            "Unexpected transfer executable",
        )
    for index, row in enumerate(rows):
        expected = length + (part if resume else 0)
        sent = row["bytes_sent"]
        received = row["bytes_received"]
        require(
            row["controller_cpu_us"] > 0
            and row["runner_cpu_us"] > 0
            and row["server_seconds"] > 0
            and row["peak_bytes"] == 131072
            and re.fullmatch("[0-9a-f]{64}", row["final_sha256"]),
            "Missing resource or integrity measurement",
        )
        if index == 0:
            require(
                expected <= sent < expected + 4096 and received == expected + len("a diagnostic"),
                "Unexpected transferred byte count",
            )
        else:
            require(sent == 0 and received == (length if index == 2 else 0), "Unexpected cache traffic")
            require(
                (row["final_sha256"] == rows[0]["final_sha256"]) == (index == 1),
                "Incorrect cache result",
            )


def reports(run):
    def series(name, count, *metadata):
        # A count alone accepts a missing sample replaced by an unrelated run.
        folder = run / name
        samples = {f"run-{i:03}.json" for i in range(count)}
        required = samples | {"setup.json", "summary.json", *metadata}
        actual = {p.name for p in folder.glob("*.json")}
        require(actual == required, f"Missing comparison samples or unexpected files in {name}")
        return [folder / filename for filename in sorted(required)]

    def paired(name):
        paths = series("vergleich-" + name, 60, "groups.json", "prime.json", "limits.json", "progress.json")
        return [run / "auswertung.json", *paths]

    return {
        "manifest": [
            run / f"manifest-{side}-{count}.log"
            for side in ("controller", "runner")
            for count in (1, 100, 1000)
        ],
        "artifacts": [run / "large-artifacts.log"],
        "english": [run / "english.log"],
        "history": [
            run / "history.log",
            run / "history/summary.json",
            *[run / f"history/{v}-{stage}.json" for v in ("1.4.0", pkg.VERSION) for stage in ("cold", "warm")],
        ],
        "live": [
            run / "live.log",
            run / "live/summary.json",
            *[run / f"live/pair-{n}-{mode}.json" for n in range(3) for mode in ("open", "closed")],
        ],
        "learning": series("lernen", 4),
        "sqlite": [run / "native/build.json", *paired("sqlite")],
        "clock": [run / "clock/times.json", run / "clock/limits.json"],
        "monitor": paired("monitor"),
        "slow": paired("slow"),
        "ssh": series("ssh", 3, "groups.json", "prime.json"),
        "profile": [
            run / "linux/build.json",
            run / "cargo/build.json",
            *paired("cargo"),
        ],
        "cpu": [run / "cpu/user.json", run / "cpu/cpu.json"],
        "protocol": [
            run / p
            for p in (
                "trace/build.json",
                "stream/build.json",
                "trace/trace.jsonl",
                "protocol.json",
                "protocol-pairs.json",
                "protocol-pairs.limits.json",
                "protokoll.log",
                "instrumentiert.log",
            )
        ],
        "license": [run / "testtags.log"],
        "script_transfer": [run / "script_transfer.log", run / "script_transfer.json"],
        "script_resume": [run / "script_resume.log", run / "script_resume.json", run / "resume-parts.log"],
    }


def product(folder, manifest, cases, live):
    """An incomplete run is retained for diagnosis but never merged with another candidate."""
    if (folder / "laeufe").exists():
        return validate(folder, manifest, cases)
    run = folder / ("v1-" + uuid4().hex)
    run.mkdir(mode=0o700)
    env = environment(folder)
    env["CARGO_TARGET_DIR"] = str(run / "test-target")
    plan = registration(cases)
    (run / "stand.json").write_bytes(pkg.encode({"candidate": manifest, "selection": plan}))
    live()
    rust(folder, run, manifest, plan, env)
    controls(run, folder, env, live)
    supplemental = specials(run, env, live)
    live()
    return record(folder, run, manifest, cases, plan, supplemental)
