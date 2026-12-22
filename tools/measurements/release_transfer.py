"""AK-103 and AK-104. Measure an actual release over SSH in disposable directories."""

import argparse
import hashlib
import json
import os
import re
import shlex
import sqlite3
import subprocess
import tempfile
import time
from contextlib import ExitStack, closing
from pathlib import Path
from uuid import uuid4

from produktlauf import bubblewrap_directory

PART = 16 * 1024**2
FULL = 5 * 1024**3 + 17
SSH = [
    "ssh",
    "-T",
    "-o",
    "BatchMode=yes",
    "-o",
    "StrictHostKeyChecking=yes",
    "-o",
    "ConnectTimeout=12",
]
# The first input is random. The two permutations have independent reference digests.
SOLVER = r"""#!/usr/bin/bash
set -eu
[ "$PWD" = /work ]
if touch /inputs/z 2>/dev/null || touch /code/z 2>/dev/null; then exit 4; fi
mkdir "$3/out"
if test "$1" = other; then
 LC_ALL=C tr '\000-\077\100-\177\200-\277\300-\377' '\100-\177\000-\077\300-\377\200-\277' < "$2" > "$3/out/model.bin"
else
 LC_ALL=C tr '\000-\177\200-\377' '\200-\377\000-\177' < "$2" > "$3/out/model.bin"
fi
printf 'a diagnostic' >&2
"""
# Check the independent part journal before introducing a one-byte error.
DAMAGE = """
import hashlib,os,sys
from pathlib import Path
base=Path(sys.argv[1])
digest=sys.argv[2]
length,at,part=map(int,sys.argv[3:])
assert at + part < length and not (base / digest).exists()
token=base/'.incoming'/f'{digest}-{length}'
file=token.with_suffix('.data')
assert file.stat().st_size==at+part
with file.open('r+b') as data,token.with_suffix('.sha256').open('rb') as journal:
 data.seek(at)
 chunk=data.read(part)
 journal.seek(at//part*64)
 assert journal.read(64).decode()==hashlib.sha256(chunk).hexdigest()
 data.seek(at+6)
 data.write(bytes([chunk[6]^64]))
 data.flush()
 os.fsync(data.fileno())
assert file.stat().st_size==at+part
print('confirmed private part damaged at',at+6, digest)
"""
BACKLOG = """
from pathlib import Path
import sqlite3,sys
runner=Path(sys.argv[1])
db=sqlite3.connect('file:'+str(runner/'runner.sqlite3')+'?mode=ro',uri=True)
if sys.argv[2]=='pending':
 assert db.execute('select count(*) from jobs where result is not null and ack is null').fetchone()==(1,)
 result,=runner.glob('attempt-*/results/out/model.bin')
 for f in (runner/'code-cache/objects'/sys.argv[3],result):
  assert f.stat().st_size==int(sys.argv[4])
else:
 assert db.execute('select attempt,phase,ack is not null from jobs').fetchall()==[(sys.argv[3],'released',1)]
"""
LAUNCH = r"""set -eu
cd "$1"
test "$PWD" = "$(pwd -P)"
mkdir -pm 700 runner/environments
ln -s /usr/bin/bash runner/environments/solver-linux
cat > sp <<'END'
#!/bin/bash
BWRAP_SETUP
exec systemd-run --user --scope --quiet --slice=CPUSLICE COMMAND "$@"
END
chmod 700 sp
"""
CLEAN = r"""set -eu
[[ "$1" = "$HOME"/.local/state/sp-transfer-???????? && -O "$1" && ! -L "$1" ]]
test "$1" = "$(realpath "$1")"
rm -rf -- "$1"
"""


def call(*args, body=None, cwd=None, env=None):
    process = subprocess.run(
        list(map(str, args)),
        cwd=cwd,
        input=body,
        timeout=1200,
        check=False,
        env=env,
        capture_output=True,
    )
    if process.returncode:
        raise RuntimeError(
            (args[:6], process.returncode, process.stdout[-800:], process.stderr[-800:])
        )
    return process.stdout


def cpu_meter(stack, run, scope):
    # Hold the accounting group open across reconnects and reap it on every exit.
    unit = scope + ".slice"
    run(
        "systemd-run",
        "--user",
        "--quiet",
        "--collect",
        "--unit=" + scope + "hold",
        "--slice=" + unit,
        "--property=RuntimeMaxSec=3h",
        "/usr/bin/sleep",
        "infinity",
    )
    stack.callback(run, "systemctl", "--user", "stop", unit)
    group = (
        run("systemctl", "--user", "show", "--property=ControlGroup", "--value", unit)
        .decode()
        .strip()
    )
    assert group.startswith("/user.slice/") and group.endswith("/" + unit)

    def usage():
        stats = run("cat", "/sys/fs/cgroup" + group + "/cpu.stat")
        return int(dict(line.split() for line in stats.splitlines())[b"usage_usec"])

    return usage


def prepare(local, length):
    repo = local / "solver"
    repo.mkdir()
    call("git", "init", "-q", cwd=repo)
    exe = repo / "solve.sh"
    exe.write_text(SOLVER)
    exe.chmod(0o700)
    call("git", "add", "solve.sh", cwd=repo)
    call(
        "git",
        "-c",
        "user.name=ShardPacer",
        "-c",
        "user.email=check@localhost",
        "commit",
        "-qm",
        "sample",
        cwd=repo,
    )
    exe.write_text("exit 99\n")
    hashes = [hashlib.sha256() for _ in range(3)]
    swap = [bytes(i ^ n for i in range(256)) for n in (128, 64)]
    path = local / "data"
    with path.open("wb") as stream:
        for offset in range(0, length, 1024**2):
            data = os.urandom(min(1024**2, length - offset))
            stream.write(data)
            hashes[0].update(data)
            for digest, table in zip(hashes[1:], swap, strict=True):
                digest.update(data.translate(table))
    assert path.stat().st_size == length and path.stat().st_blocks * 512 >= length
    return [h.hexdigest() for h in hashes]


def check_parts(lines, length, cut):
    parts = [(pos, min(PART, length - pos)) for pos in range(0, length, PART)]
    index = cut // PART
    expected = parts[:index] + [parts[index - 1]] + parts[index:]
    for direction in ("input", "output"):
        requests = [
            (int(a), int(b))
            for _, name, a, b in (line.split() for line in lines if " cut " not in line)
            if name == direction
        ]
        assert requests == expected, (direction, len(requests), len(expected))
    assert sorted(s.split()[2] for s in lines if " cut " in s) == [
        "ack",
        "input",
        "output",
    ]


def wait_run(cmd, env, sp, batch, db, remote, path, local, digests, length, cut):
    started = time.monotonic()
    with subprocess.Popen(
        [*cmd, "batch", "wait", batch],
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    ) as client:
        try:
            for name in ("input", "output") if cut else ():
                while (
                    remote(
                        "test -e " + path + "/cut-" + name + " && echo 1 || echo 0"
                    ).strip()
                    != b"1"
                ):
                    if client.poll() is not None or time.monotonic() - started > 1200:
                        raise RuntimeError("Missing transfer interruption: " + name)
                    time.sleep(1)
                assert db.execute("select count(*) from results").fetchone() == (0,)
                damage = ["/usr/bin/python3", "-I", "-"]
                if name == "input":
                    print(
                        remote(
                            *damage,
                            path + "/runner/code-cache/objects",
                            digests[0],
                            length,
                            cut - PART,
                            PART,
                            body=DAMAGE.encode(),
                        ).decode()
                    )
                else:
                    print(
                        call(
                            *damage,
                            local / "state/objects",
                            digests[1],
                            length,
                            cut - PART,
                            PART,
                            body=DAMAGE.encode(),
                        ).decode()
                    )
                    state = json.loads(
                        sp(
                            "--json",
                            "clean",
                            "cache",
                            "--runner",
                            "remote",
                            "--apply",
                            "--request-id",
                            "during-transfer",
                        )
                    )
                    until = time.monotonic() + 80
                    while state["state"] == "pending":
                        assert time.monotonic() < until
                        time.sleep(0.1)
                        state = json.loads(sp("--json", "clean", "status", state["id"]))
                    assert state["state"] == "completed" and any(
                        site["protected"] > 0 for site in state["sites"]
                    )
                    remote(
                        *damage,
                        path + "/runner",
                        "pending",
                        digests[0],
                        length,
                        body=BACKLOG.encode(),
                    )
                assert client.poll() is None
                remote("touch", path + "/resume-" + name)
            out, err = client.communicate(timeout=1200)
            if client.returncode:
                raise RuntimeError((client.returncode, out[-800:], err[-800:]))
            return out
        finally:
            if client.poll() is None:
                client.kill()


def find(obj, key):
    if isinstance(obj, dict):
        if key in obj:
            return obj[key]
        for entry in obj.values():
            value = find(entry, key)
            if value is not None:
                return value
    return None


def exercise(run, case, host, program, length):
    """Run isolated processes only. The package check always passes FULL."""
    if not __debug__:
        raise RuntimeError("Run acceptance checks with assertions enabled")
    assert re.fullmatch(r"[a-zA-Z0-9_][a-zA-Z0-9_.-]*", host)
    assert case in {"script_resume", "script_transfer"} and length in {
        FULL,
        49 * 1024**2 + 17,
    }
    cut = (258 if length == FULL else 2) * PART if case == "script_resume" else 0
    scope = "spmeasure" + uuid4().hex
    runner_user = call(*SSH, host, "id -un").decode().strip()
    assert re.fullmatch("[a-z_][a-z0-9_-]*", runner_user)

    def remote(*args, body=None):
        command = args[0] if len(args) == 1 else shlex.join(list(map(str, args)))
        return call(*SSH, host, command, body=body)

    with ExitStack() as stack:
        local = Path(stack.enter_context(tempfile.TemporaryDirectory(dir=run)))
        sock = (
            Path(stack.enter_context(tempfile.TemporaryDirectory(prefix="sp-control-")))
            / "ctrl"
        )
        path = (
            remote('umask 077; mktemp -d "$HOME/.local/state/sp-transfer-XXXXXXXX"')
            .decode()
            .strip()
        )
        assert re.fullmatch(
            r"/home/[a-z_][a-z0-9_-]*/\.local/state/sp-transfer-[a-zA-Z0-9]{8}", path
        )
        stack.callback(remote, "/bin/bash", "-s", "--", path, body=CLEAN.encode())
        print(case, host, length, "bytes", path, flush=True)
        for free in (
            os.statvfs(local).f_bavail * os.statvfs(local).f_frsize,
            int(remote("df -B1 --output=avail " + path + "|tail -1")),
        ):
            if free < 10_000_000_000 + 7 * length:
                raise RuntimeError(
                    f"Too little disk space for the transfer check: {free} bytes free"
                )
        ctrl_cpu = cpu_meter(stack, call, scope)
        runner_cpu = cpu_meter(stack, remote, scope)
        remote("mkdir", "-p", path + "/bin", path + "/lib/shardpacer")
        plugin = program.parent.parent / "lib/shardpacer/_shardpacer_pytest.so"
        hashes = {}
        for file in (program, plugin, Path(__file__).with_name("transfer_peer.py")):
            name = (
                file.relative_to(program.parent.parent).as_posix()
                if file in (program, plugin)
                else file.name
            )
            call(
                "rsync",
                "-aq",
                "-e",
                shlex.join(SSH),
                file,
                host + ":" + path + "/" + name,
            )
            digest = hashlib.sha256(file.read_bytes()).hexdigest()
            assert remote("sha256sum", path + "/" + name).split()[0].decode() == digest
            hashes[name] = digest
        directory = bubblewrap_directory(os.environ)
        setup = ""
        if directory:
            setup = f"if test -x {directory}/bwrap; then export PATH={directory}:$PATH; fi"
        command = '"$(dirname "$0")/bin/shardpacer"'
        if cut:
            remote('printf "%s" ' + str(cut) + " > " + path + "/cut_at")
            command = '/usr/bin/python3 -I "$(dirname "$0")/transfer_peer.py"'
        remote(
            "/bin/bash",
            "-s",
            "--",
            path,
            body=LAUNCH.replace("CPUSLICE", scope + ".slice")
            .replace("COMMAND", command)
            .replace("BWRAP_SETUP", setup)
            .encode(),
        )
        cmd = [program, "--server", sock]
        env = dict(os.environ, SHARDPACER_STATE_DIR=str(local / "state"))

        def sp(*args, **kw):
            return call(*cmd, *args, env=env, **kw)

        call(
            "systemd-run",
            "--user",
            "--scope",
            "--quiet",
            "--slice=" + scope + ".slice",
            *cmd,
            "server",
            "start",
            env=env,
        )
        stack.callback(sp, "server", "stop")
        if cut:
            stack.callback(
                remote, "touch", path + "/resume-input", path + "/resume-output"
            )
        sp(
            "runner",
            "add",
            "remote",
            "--ssh",
            runner_user + "@" + host,
            "--slots",
            "1",
            "--binary",
            path + "/sp",
            "--state-dir",
            path + "/runner",
        )
        sp("runner", "check", "remote")
        sp("config", "set", "transfer_buffer_budget", "131072")
        original, changed, other = prepare(local, length)
        print("input", original, "output", changed, flush=True)
        db = stack.enter_context(
            closing(
                sqlite3.connect(
                    "file:" + str(local / "state/shardpacer.sqlite3") + "?mode=ro",
                    uri=True,
                )
            )
        )
        attempts = set()
        prior = {"sent_bytes": 0, "received_bytes": 0}
        metrics = []
        modes = ("resume",) if cut else ("cold", "warm", "input-only", "return")
        for index, mode in enumerate(modes):
            source = (
                {"file": "data"}
                if index == 0
                else {"sha256": changed if index == 3 else original}
            )
            expected = (changed, changed, other, original)[index]
            job = {
                "version": 1,
                "argv": [
                    "{code}/solve.sh",
                    "other" if index == 2 else "fixed string",
                    "{inputs}/data",
                    "{results}",
                ],
                "inputs": {"data": source},
                "required_results": ["out/model.bin"],
            }
            ctrl0, peer0 = ctrl_cpu(), runner_cpu()
            start = time.monotonic()
            batch = (
                sp(
                    "batch",
                    "submit",
                    "--repo",
                    local / "solver",
                    "--snapshot",
                    "HEAD",
                    "--env",
                    "solver-linux",
                    "--adapter",
                    "script",
                    "--job-from",
                    "-",
                    "--request-id",
                    f"case{index}",
                    body=json.dumps(job).encode(),
                    cwd=local,
                )
                .decode()
                .strip()
            )
            print(mode, batch, "admitted", flush=True)
            out = wait_run(
                cmd,
                env,
                sp,
                batch,
                db,
                remote,
                path,
                local,
                (original, changed),
                length,
                cut,
            )
            elapsed = time.monotonic() - start
            dc, dr = ctrl_cpu() - ctrl0, runner_cpu() - peer0
            assert dc > 0 and dr > 0
            (test,) = json.loads(sp("--json", "batch", "tests", batch))["tests"]
            attempt = test["attempt_id"]
            assert attempt not in attempts
            attempts.add(attempt)
            detail = json.loads(sp("--json", "attempt", "show", attempt))
            report = find(detail, "adapter_report")
            assert report["exit_code"] == 0 and report["missing"] == []
            assert find(detail, "ack") and find(detail, "result_durable")
            info = json.loads(sp("--json", "attempt", "artifacts", attempt))[
                "artifacts"
            ]["results/out/model.bin"]
            assert info["sha256"] == expected and info["length"] == length
            meter = json.loads(sp("--json", "batch", "show", batch))["completion"][
                "server_transfer_buffers"
            ]
            assert (
                meter["peak_bytes"] == meter["budget_bytes"] == 131072
                and meter["active"] == 0
            )
            assert (
                int(
                    remote(
                        "stat",
                        "-c",
                        "%s",
                        path + "/runner/code-cache/objects/" + expected,
                    )
                )
                == length
            )
            sent = meter["sent_bytes"] - prior["sent_bytes"]
            received = meter["received_bytes"] - prior["received_bytes"]
            prior = meter
            if cut:
                until = time.monotonic() + 60
                while db.execute(
                    "SELECT COUNT(*) FROM runner_bookings WHERE active=1"
                ).fetchone()[0]:
                    assert time.monotonic() < until
                    time.sleep(0.15)
                observed = remote("cat", path + "/wire.log").decode()
                (run / "resume-parts.log").write_text(observed)
                check_parts(observed.splitlines(), length, cut)
                assert db.execute("SELECT attempt_id FROM results").fetchall() == [
                    (attempt,)
                ]
                assert db.execute("SELECT count(*) FROM attempts").fetchone() == (1,)
                remote(
                    "/usr/bin/python3",
                    "-I",
                    "-",
                    path + "/runner",
                    "released",
                    attempt,
                    body=BACKLOG.encode(),
                )
                assert sp("batch", "wait", batch) == out
            if index == 0:
                payload = length + (PART if cut else 0)
                assert payload <= sent < payload + 4096 and received == payload + len(
                    "a diagnostic"
                ), meter
            else:
                assert sent == 0 and received == (length if index == 2 else 0), meter
            first, last = db.execute(
                "select b.received, r.durable from batches b join attempts a using(batch_id) join results r using(attempt_id) where a.attempt_id=?",
                (attempt,),
            ).fetchone()
            first, last = json.loads(first), json.loads(last)
            assert first["domain"] == last["domain"]
            server_seconds = (last["nanos"] - first["nanos"]) / 1e9
            assert 0 < server_seconds <= elapsed + 0.1
            dest = local / "retrieved"
            sp("artifact", "get", info["sha256"], "--output", dest)
            assert dest.stat().st_size == length
            with dest.open("rb") as f:
                assert hashlib.file_digest(f, "sha256").hexdigest() == expected
            dest.unlink()
            result = {
                "mode": mode,
                "batch": batch,
                "server_seconds": server_seconds,
                "attempt": attempt,
                "final_sha256": expected,
                "elapsed_s": elapsed,
                "controller_cpu_us": dc,
                "runner_cpu_us": dr,
                "wire_MiB_s": (sent + received) / elapsed / 2**20,
                "bytes_sent": sent,
                "bytes_received": received,
                "peak_bytes": meter["peak_bytes"],
            }
            print("PASS", json.dumps(result), flush=True)
            metrics.append(result)
    (run / (case + ".json")).write_text(
        json.dumps(
            {
                "host": host,
                "files": hashes,
                "length": length,
                "cut": cut,
                "metrics": metrics,
            },
            indent=2,
        )
        + "\n"
    )


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("folder", type=Path)
    cli.add_argument("program", type=Path)
    cli.add_argument("case", choices=("script_transfer", "script_resume"))
    cli.add_argument("host")
    args = cli.parse_args()
    exercise(args.folder, args.case, args.host, args.program, FULL)
