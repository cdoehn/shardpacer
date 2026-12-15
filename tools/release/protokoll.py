"""Recompute AK-115 from the traced start path and the separate timed, uninstrumented builds."""

import json
from statistics import median

import paket as pkg
from paket import require


def frames(path):
    events = [json.loads(line) for line in path.read_bytes().splitlines()]
    calls = [e["words"] for e in events if e["event"] == "clap"]
    require(calls.count(["batch", "submit"]) == 1, "Expected exactly one batch parser call")
    require(not any(w.startswith("runner-") for words in calls for w in words), "Public parser on runner")
    rows = [r for r in events if r["event"] == "frame"]
    sets = [
        {(r["batch"], r["test"], r["attempt"]) for r in rows if r["kind"] == k and r["attempt"]}
        for k in ("block_session", "attempt", "confirm")
    ]
    require(len(sets[0]) == 24 and sets[0] == sets[1] == sets[2], "Mismatch of start, outcome and ACK")
    require(all(all(k) for k in sets[0]), "Incomplete attempt key")
    largest = max(f["length"] for f in rows)
    require(largest < 1024**2 and any(f["kind"] == "bytes" for f in rows), "Missing data channel")
    return {"max_frame_bytes": largest, "attempts": len(sets[0]), "submit_parses": 1}


PAIRS = 12


def verify(pairs, limits):
    require(len(pairs) == 2 * PAIRS, "Incomplete protocol pairs")
    batches = set()
    identities = None
    samples = []
    for index, pair in enumerate(pairs):
        series = pair["runs"]
        order = ["reference", "reference"]
        phase, number = divmod(index, PAIRS)
        require(
            pair["phase"] == ("comparison" if phase else "reference") and pair["pair"] == number,
            "Wrong phase",
        )
        if phase:
            order[number % 2] = "candidate"
        require([v["build"] for v in series] == order, "Wrong protocol order")
        for item in series:
            m = item["measurement"]
            times = m["grant_ns"]
            tests = {row[0] for row in m["receipts"]}
            require(len(tests) == len(m["receipts"]) == len(times) == 24, "Missing receipt")
            require(times == sorted(times) and times[0] >= 0, "Invalid times")
            require(
                [m[k] for k in ("p50_ns", "p95_ns", "p99_ns")] == [median(times), times[22], times[23]],
                "Wrong quantiles",
            )
            require(m["batch_ns"] == m["last_required_ack_ns"] - m["received"]["nanos"] > 0, "Batch clock")
            if identities is None:
                identities = tests
            require(identities == tests and m["batch"] not in batches, "Changed tests or repeated batch")
            batches.add(m["batch"])
            require(m["artifact"] == pkg.digest(b"B" * 1024**2), "Changed binary payload")
        samples.append([v["measurement"] for v in series])
    result = {}
    for key in ("batch_ns", "p99_ns"):
        limit = median(abs(a[key] - b[key]) for a, b in samples[:PAIRS])
        require(limits[key] == limit, "Reference limits changed")
        deltas = [
            a[key] - b[key] if i % 2 == 0 else b[key] - a[key] for i, (a, b) in enumerate(samples[PAIRS:])
        ]
        result[key] = {
            "limit": limit,
            "median": median(deltas),
            "deltas": deltas,
            "passed": median(deltas) <= limit,
        }
    return result
