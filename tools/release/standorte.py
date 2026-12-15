"""Install the measured pair only in a unique, temporary directory on each approved runner."""

import contextlib
import re
import shlex
import subprocess
from pathlib import Path

import paket as pkg
from paket import require

SSH = ["ssh", "-T", "-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=yes", "-o", "ConnectTimeout=12"]


def remote(host, *args):
    subprocess.run([*SSH, "--", host, shlex.join(str(a) for a in args)], check=True, timeout=60)


def endpoints(value):
    hosts = value.split()
    require(len(hosts) == len(set(hosts)) == 3, "Expected three different SSH destinations")
    require(all(re.fullmatch(r"[a-zA-Z0-9_][a-zA-Z0-9_.@-]*", h) for h in hosts), "Invalid SSH destination")
    return hosts


@contextlib.contextmanager
def stage(run, hosts):
    """Only copy the two binaries. The same Pytest environment must already be present."""
    require(run.is_absolute() and run.is_relative_to(Path.home()), "Private release directory required")
    require(re.fullmatch("v1-[0-9a-f]{32}", run.name), "Not a disposable measurement directory")
    # Refuse reuse, including a target pointing back at this host.
    create = """from pathlib import Path
import os,sys
os.umask(0o077)
p=Path(sys.argv[1])
if not p.is_relative_to(Path.home()) or p.resolve()!=p: raise SystemExit('unexpected release path')
p.mkdir(parents=True,exist_ok=False)
"""
    cleanup = """from pathlib import Path
import os,sys,shutil
p=Path(sys.argv[1])
if p.resolve()!=p or not p.is_relative_to(Path.home()) or p.stat().st_uid!=os.getuid():
    raise SystemExit('changed measurement directory')
if any(d.name not in {'linux','lernen','ssh'} for d in p.iterdir()):
    raise SystemExit('unknown content in measurement directory')
for file in Path('/proc').glob('[0-9]*/cmdline'):
    try: args=file.read_bytes().split(bytes([0]))
    except OSError: continue
    if str(p).encode() in args[0] and b'shardpacer' in args[0]:
        raise SystemExit('measurement still running')
shutil.rmtree(p)
"""
    with contextlib.ExitStack() as stack:
        for host in hosts:
            remote(host, "python3", "-B", "-c", create, run)
            stack.callback(remote, host, "python3", "-B", "-c", cleanup, run)
            subprocess.run(
                [
                    "rsync",
                    "-aR",
                    "--protect-args",
                    "-e",
                    shlex.join(SSH),
                    "linux/" + pkg.BINARY,
                    "linux/" + pkg.PLUGIN,
                    f"{host}:{run}/",
                ],
                cwd=run,
                check=True,
                timeout=120,
            )
        yield
