"""Run independent pairs on dedicated release hosts, keeping both arms on one machine."""

import json
import os
import shlex
import shutil
import subprocess
import tempfile
from concurrent.futures import FIRST_COMPLETED, ThreadPoolExecutor, wait
from pathlib import Path
from uuid import uuid4

import paket as pkg
import standorte
from paket import require

VARIANTS = {"monitor": "linux", "slow": "linux", "sqlite": "native", "cargo": "cargo"}
TOOLS = ("paarlauf.py", "produktlauf.py", "sqlite-paarlauf.sql")


def destinations(allowed):
    hosts = os.environ.get("SHARDPACER_COMPARISON_HOSTS", "").split()
    if not hosts:
        return []
    require(
        len(hosts) == len(set(hosts)) == 2 and set(hosts) <= set(allowed),
        "Use two different release hosts for comparisons",
    )
    return hosts


def run_series(run, python, host, variant, live):
    """No changes to system software. Stage only measured files in a private, unique directory."""
    ssh = [*standorte.SSH, "-o", "ServerAliveInterval=20"]
    stage = ".shardpacer-pairs-" + uuid4().hex
    sync = ["rsync", "-a", "--protect-args", "-e", shlex.join(ssh)]

    def remote(*args, **kwargs):
        return subprocess.run([*ssh, "--", host, shlex.join(map(str, args))], check=True, **kwargs)

    live()
    with tempfile.TemporaryDirectory(dir=run) as staging:
        upload = Path(staging)
        for file in TOOLS:
            shutil.copyfile(pkg.ROOT / "tools/measurements" / file, upload / file)
        for kind in {"linux", VARIANTS[variant]}:
            for file in (pkg.BINARY, pkg.PLUGIN):
                path = upload / kind / file
                path.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(run / kind / file, path)
        hashes = "".join(
            f"{pkg.digest(p.read_bytes())}  {p.relative_to(upload)}\n"
            for p in sorted(upload.rglob("*"))
            if p.is_file()
        )
        remote("mkdir", "-m", "700", "--", stage, timeout=30)
        subprocess.run([*sync, f"{upload}/", f"{host}:{stage}/"], check=True, timeout=180)
    command = 'set -eu; cd "$1"; sha256sum --quiet -c -; hostname'
    machine = (
        remote("sh", "-c", command, "_", stage, input=hashes.encode(), capture_output=True, timeout=60)
        .stdout.decode()
        .strip()
    )
    require(bool(machine), "Unknown comparison host")
    live()
    print(pkg.TAG, variant, host, flush=True)
    folder = "vergleich-" + variant
    params = [
        "python3",
        "-B",
        "-u",
        "paarlauf.py",
        folder,
        "--variant",
        variant,
        "--reference",
        VARIANTS[variant] + "/" + pkg.BINARY,
        "--candidate",
        "linux/" + pkg.BINARY,
        "--python",
        python,
    ]
    launcher = os.environ.get("SHARDPACER_RELEASE_BWRAP_DIR")
    if launcher:
        params = ["env", f"SHARDPACER_RELEASE_BWRAP_DIR={launcher}", *params]
    with (run / (variant + ".log")).open("xb") as log:
        log.write(hashes.encode())
        log.flush()
        remote(
            "sh",
            "-c",
            'set -eu; umask 077; cd "$1"; shift; exec "$@"',
            "_",
            stage,
            *params,
            stdout=log,
            stderr=subprocess.STDOUT,
            timeout=10800,
        )
    live()
    subprocess.run(
        [*sync, "--no-links", f"{host}:{stage}/{folder}/", f"{run / folder}/"], check=True, timeout=300
    )
    require(
        json.loads((run / folder / "setup.json").read_bytes())["host"] == machine,
        "Comparison machine changed",
    )
    # Keep incomplete series for diagnosis. Remove only this random, private staging directory.
    remote("rm", "-r", "--", stage, timeout=60)


def distributed(run, hosts, python, live):
    """Keep a whole reference and comparison series together. Refill only idle sites."""
    variants = iter(("monitor", "sqlite", "slow", "cargo"))
    with ThreadPoolExecutor(max_workers=2) as pool:

        def start(host, variant):
            return pool.submit(run_series, run, python, host, variant, live)

        active = {start(host, next(variants)): host for host in hosts}
        while active:
            done, _ = wait(active, return_when=FIRST_COMPLETED)
            for job in done:
                job.result()
            for job in done:
                host = active.pop(job)
                variant = next(variants, None)
                if variant is not None:
                    active[start(host, variant)] = host
