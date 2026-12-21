#!/usr/bin/python3 -I
"""Cut only the disposable SSH runner used by the transfer regression test."""

import os
from pathlib import Path
import re
import subprocess
import sys
import threading
import time

root = Path(__file__).parent
cut_at = int((root / "stop-offset").read_text())
drop_source_replies = (root / "intercept-source").exists()
agent = subprocess.Popen(
    [(root / "program").read_text(), *sys.argv[1:]],
    stdin=subprocess.PIPE, stdout=subprocess.PIPE, bufsize=0,
)
part = re.compile(rb'\{"version":1,"type":"read_part","offset":(\d+),"length":(\d+)\}\n')


def interrupt(direction):
    try:
        (root / ("cut-" + direction)).touch(exist_ok=False)
    except FileExistsError:
        return
    agent.kill()
    agent.wait()
    os._exit(73)


def wait_for_repair(direction):
    deadline = time.monotonic() + 120
    while (root / ("cut-" + direction)).exists():
        if (root / ("resume-" + direction)).exists():
            break
        if time.monotonic() > deadline:
            raise TimeoutError("test never released " + direction)
        time.sleep(0.02)


def forward(src, dst, direction):
    # The receiver asks for ranges in the opposite direction to the payload.
    # Retain only a small overlap for control records spanning two reads.
    tail = b""
    while data := os.read(src, 65536):
        event = tail + data
        for match in part.finditer(event):
            if match.end() <= len(tail):
                continue
            offset, length = map(int, match.groups())
            if offset == cut_at:
                interrupt(direction)
            with (root / (direction + ".ranges")).open("a") as out:
                print(offset, length, file=out)
        if direction == "input" and drop_source_replies:
            for reply in ("send_manifest", "missing_packets", "source"):
                if ('"type":"' + reply + '"').encode() in event:
                    interrupt(reply)
        if direction == "output":
            if b'"type":"source"' in event:
                wait_for_repair("input")
            if b'"type":"fetch"' in event:
                wait_for_repair("output")
        elif not drop_source_replies and b'"type":"released"' in event:
            interrupt("ack")
        tail = event[-160:]
        pending = memoryview(data)
        while pending:
            pending = pending[os.write(dst, pending):]


def upstream():
    try:
        forward(0, agent.stdin.fileno(), "output")
    except BrokenPipeError:
        pass
    finally:
        agent.stdin.close()


threading.Thread(target=upstream, daemon=True).start()
try:
    forward(agent.stdout.fileno(), 1, "input")
except BrokenPipeError:
    agent.terminate()
sys.exit(agent.wait())
