"""AK-155. Record a local paired diagnostic with and without two real terminal readers."""

import argparse
import contextlib
import itertools
import json
import os
import pty
import select
import socket
import statistics
import tempfile
import termios
import threading
import time
from pathlib import Path

from paarlauf import fingerprint, verify, warmup
from produktlauf import cluster, process, require, sample, save, source, wait


@contextlib.contextmanager
def terminal(stack, binary, env, size, tab):
    master, slave = pty.openpty()
    stack.callback(os.close, master)
    stack.callback(os.close, slave)
    termios.tcsetwinsize(slave, size)
    child = stack.enter_context(
        process(
            [binary, "monitor"],
            env=dict(env, TERM="xterm-256color", LC_ALL="de_DE.UTF-8"),
            stdin=slave,
            stdout=slave,
            stderr=slave,
        )
    )
    stats = {"tab": tab, "size": size, "reads": 0, "bytes": 0}
    stop = threading.Event()

    def drain():
        while not stop.is_set():
            if select.select([master], [], [], 0.1)[0]:
                data = os.read(master, 65536)
                stats["bytes"] += len(data)
                stats["reads"] += 1

    thread = threading.Thread(target=drain)
    thread.start()
    try:
        wait(lambda: stats["bytes"] > 0)
        os.write(master, tab.encode())
        yield stats, master
        require(child.poll() is None and stats["reads"] > 1, "unresponsive monitor")
    finally:
        stop.set()
        thread.join()
        os.write(master, b"q")
        require(child.wait(timeout=5) == 0, "monitor failed")


@contextlib.contextmanager
def watch(server, binary, enable):
    if not enable:
        yield {}
        return
    _, _, control, env = server
    with contextlib.ExitStack() as stack:
        terminals = [
            stack.enter_context(terminal(stack, binary, env, s, t))
            for s, t in [((24, 80), "r"), ((40, 140), "t")]
        ]
        screens, keys = zip(*terminals)
        stream = stack.enter_context(socket.socket(socket.AF_UNIX))
        stream.settimeout(5)
        stream.connect(str(control) + ".status")
        reader = stack.enter_context(stream.makefile("rb"))
        frames = []
        stop = threading.Event()
        errors = []

        def record():
            try:
                while not stop.is_set():
                    line = reader.readline()
                    stamp = time.monotonic_ns()
                    frame = json.loads(line)
                    frames.append(
                        {
                            "at": stamp,
                            "version": frame["version"],
                            "wall": frame["observed_unix_ms"],
                            "busy": sum(h["occupied"] for h in frame["hosts"]),
                            "active": sum(
                                len(h["active_tests"]) for h in frame["hosts"]
                            ),
                            "acks": sum(
                                h["last_ack_unix_ms"] is not None
                                for h in frame["hosts"]
                            ),
                            "controllers": sum(h["controller"] for h in frame["hosts"]),
                        }
                    )
                    if frames[-1]["busy"] and not any(x["busy"] for x in frames[:-1]):
                        os.write(keys[1], b"b\x1b[Ht")
                    stream.sendall(b"\x03")
            except (OSError, ValueError, KeyError, TypeError) as exc:
                errors.append(repr(exc))

        thread = threading.Thread(target=record)
        thread.start()
        try:
            yield {"terminals": screens, "frames": frames}
        finally:
            stop.set()
            thread.join(6)
        require(
            not errors and not thread.is_alive() and len(frames) >= 3,
            f"invalid tick stream {errors}",
        )
        require(
            all(a["version"] < b["version"] for a, b in itertools.pairwise(frames)),
            "non-monotone frame",
        )
        require(any(f["busy"] for f in frames), "expected occupied slots")
        require(
            all(0 <= f["active"] <= f["busy"] <= 3 for f in frames),
            "more live tests than slots",
        )
        require(any(f["active"] > 0 for f in frames), "missing active attempts")
        require(max(f["acks"] for f in frames) == 3, "missing runner ACKs")


def run(dest, binary, python, pairs, size, width):
    dest.mkdir(mode=0o700)
    repo = source(dest, size, width)
    groups = json.loads((dest / "groups.json").read_bytes())
    first = None
    summary = []
    for i in range(pairs):
        for opened in (False, True) if i % 2 == 0 else (True, False):
            with tempfile.TemporaryDirectory(dir=dest, prefix="sp-compare-") as tmp:
                with cluster(Path(tmp) / "trial", binary) as server:
                    warmup(server, repo, python, groups)
                    with watch(server, binary, opened) as observed:
                        row = sample(server, binary, repo, python, "closed", size)
                metrics = verify(row)
                data = fingerprint(row)
                if first is None:
                    first = data
                require(first == data, "input, result or artifact mismatch")
                mode = "open" if opened else "closed"
                row["live"] = observed
                save(dest / f"pair-{i}-{mode}.json", row)
                brief = {
                    "pair": i,
                    "mode": mode,
                    "batch_ns": metrics["batch_ns"],
                    "p99_ns": metrics["p99_start_ns"],
                }
                if opened:
                    frames = observed["frames"]
                    # The cached first image may arrive mid-cycle.
                    gaps = [
                        (b["at"] - a["at"]) / 1e6
                        for a, b in itertools.pairwise(frames[1:])
                    ]
                    brief.update(
                        frames=len(frames),
                        median_ms=statistics.median(gaps),
                        maximum_ms=max(gaps),
                        active=max(f["active"] for f in frames),
                        acks=max(f["acks"] for f in frames),
                    )
                print(json.dumps(brief), flush=True)
                summary.append(brief)
                save(dest / "summary.json", summary)


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("dest", type=Path)
    p.add_argument("binary", type=Path)
    p.add_argument("python", type=Path)
    p.add_argument("--pairs", type=int, default=3)
    p.add_argument("--size", type=int, default=300)
    p.add_argument("--width", type=int, default=10)
    run(**vars(p.parse_args()))
