"""AK-104 test fixture. Stop only the process started in this disposable runner.

The runner requests input parts and the controller requests output parts.
Keep an independent list of these requests and interrupt the first exchange
at each selected boundary. The controller checks the trace after recovery.
"""

import os
import re
import subprocess
import sys
import threading
import time
from pathlib import Path

root = Path(__file__).parent
cut_at = int((root / "cut_at").read_text())
child = subprocess.Popen(
    [root / "bin/shardpacer", *sys.argv[1:]],
    stdin=subprocess.PIPE,
    stdout=subprocess.PIPE,
    bufsize=0,
)


def log(text):
    with (root / "wire.log").open("a") as f:
        f.write(str(os.getpid()) + " " + text + "\n")


def cut(direction):
    try:
        (root / ("cut-" + direction)).touch(exist_ok=False)
    except FileExistsError:
        return
    log("cut " + direction)
    child.kill()
    child.wait()
    os._exit(73)


def gate(direction):
    until = time.monotonic() + 240
    while (root / ("cut-" + direction)).exists() and not (
        root / ("resume-" + direction)
    ).exists():
        if time.monotonic() > until:
            raise RuntimeError("test gate expired")
        time.sleep(0.05)


def pump(src, dst, direction):
    tail = b""
    while True:
        buf = os.read(src, 65536)
        if not buf:
            return
        event = tail + buf
        if b'"type":"read_part"' in event:
            for m in re.finditer(
                rb'\{"version":1,"type":"read_part","offset":(\d+),"length":(\d+)\}\n',
                event,
            ):
                if m.end() <= len(tail):
                    continue
                where, size = map(int, m.groups())
                if where == cut_at:
                    cut(direction)
                log(f"{direction} {where} {size}")
        if direction == "output":
            if b'"type":"source"' in event:
                gate("input")
            if b'"type":"fetch"' in event:
                gate("output")
        if direction == "input" and b'"type":"released"' in event:
            cut("ack")
        tail = event[-160:]
        view = memoryview(buf)
        while view:
            view = view[os.write(dst, view) :]


def up():
    try:
        pump(0, child.stdin.fileno(), "output")
    except BrokenPipeError:
        pass
    finally:
        child.stdin.close()


threading.Thread(target=up, daemon=True).start()
try:
    pump(child.stdout.fileno(), 1, "input")
except BrokenPipeError:
    child.terminate()
sys.exit(child.wait())
