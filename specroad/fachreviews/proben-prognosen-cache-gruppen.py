"""Eigenständig ausführbare Gegenproben zu den Sollwerten und Pytest-Voraussetzungen.

Aufruf mit python3 proben-prognosen-cache-gruppen.py modell oder pytest.
Der Modus pytest benötigt ein installiertes pytest. Alle Dateien liegen in
einem temporären Verzeichnis. Die Zahlen sind Referenzwerte für spätere
Produktabnahmen, keine beobachteten Laufzeiten von ShardPacer.
"""
import argparse
from fractions import Fraction
from hashlib import sha256
from itertools import product
import json
import os
from pathlib import Path
import sqlite3
from statistics import mean
import subprocess
import sys
from tempfile import TemporaryDirectory


def forecast():
    # A test contributes exactly one ratio. The number of runs on either host may differ.
    records = [
        ("A", "H1", [1, 3], "current", "ok"), ("A", "H2", [4], "current", "ok"),
        ("B", "H1", [8], "current", "ok"), ("B", "H2", [2, 6], "current", "ok"),
        ("A", "H2", [200], "old-code", "ok"), ("A", "H2", [100], "old-profile", "ok"),
        ("A", "H2", [70], "other-environment", "ok"), ("C", "H1", [5], "current", "ok"),
        ("C", "H2", [100], "current", "aborted"), ("A", "H2", [120], "current", "estimated"),
    ]
    def compare(series):
        valid = {}
        for test, host, samples, profile, origin in series:
            if profile == "current" and origin == "ok":
                valid.setdefault(test, {}).setdefault(host, []).extend(samples)
        ratios = [Fraction(mean(map(Fraction, hosts["H2"])), mean(map(Fraction, hosts["H1"])))
                  for hosts in valid.values() if set(hosts) == {"H1", "H2"} and sum(hosts["H1"]) > 0]
        return ratios, mean(ratios) if ratios else None
    ratios, factor = compare(records)
    costs = {"X": {"H1": 6}, "Y": {"H1": 3, "H2": 14}, "Z": {"H1": 8, "H2": 4}}
    plans = []
    for assignment in product(*(costs[name] for name in costs)):
        ends = {"H1": 0, "H2": 3}
        for test, host in zip(costs, assignment):
            ends[host] += costs[test][host]
        plans.append({"hosts": list(assignment), "ende": list(ends.values()), "letzte_bestaetigung": max(ends.values())})
    def slot_completion(order):
        occupied_until = 2
        ends = {}
        for batch in order:
            occupied_until += {"A": 3, "B": 5}[batch]
            ends[batch] = occupied_until
        return ends
    candidates = [{"testkoerper": 3, "pflicht_ack": 11}, {"testkoerper": 5, "pflicht_ack": 8}]
    return {"quotienten": list(map(str, ratios)), "faktor": str(factor), "vor_untergrenze": int(8 * factor),
            "laufender_versuch": int(max(12, 8 * factor)), "ohne_paar": compare(records[-2:])[1],
            "plaene": plans, "beste_zeit": min(p["letzte_bestaetigung"] for p in plans),
            "prioritaet": [slot_completion(["A", "B"]), slot_completion(["B", "A"])],
            "nachforderung": [6 + 3, max(6, 4)], "abschlussvergleich": candidates}


def disk_probe(folder):
    # Simulated free-space meter with real cached files. Never consume a host's headroom.
    threshold, size = 10_000_000_000, 4096
    objects = ["snapshot", "environment", "reserved", "new-reservation", "evict", "younger"]
    for i, name in enumerate(objects, 1):
        (folder / name).write_bytes(bytes([i]) * size)
    db = folder / "references.sqlite"
    with sqlite3.connect(db) as db1:
        db1.execute("create table refs(name text primary key)")
        db1.executemany("insert into refs values (?)", [(key,) for key in objects[:3]])
    db1.close()
    with sqlite3.connect(db) as cleaner:
        def protected():
            return {r[0] for r in cleaner.execute("select name from refs")}
        candidates = [key for key in objects if key not in protected()]
        free = threshold - size
        readings, removed = [free], []
        with sqlite3.connect(db) as owner:
            owner.execute("insert into refs values (?)", (candidates[0],))
        owner.close()
        for candidate in candidates:
            if free >= threshold:
                break
            cleaner.execute("begin immediate")
            if candidate not in protected():
                path = folder / candidate
                reclaimed = path.stat().st_size
                path.unlink()
                free += reclaimed
                removed.append(candidate)
                readings.append(free)
            cleaner.commit()
        kept = {name: sha256((folder / name).read_bytes()).hexdigest() for name in objects if (folder / name).exists()}
    cleaner.close()
    budget = 10
    deliveries, pending = [], []
    for size_bytes in [6, 6]:
        if sum(pending) + size_bytes > budget:
            deliveries.append(sum(pending))
            pending = []
        pending.append(size_bytes)
    deliveries.append(sum(pending))
    return {"vorauswahl": candidates, "entfernt": removed, "erhalten_sha256": kept, "freiraum": readings,
            "start_zulaessig": [v >= threshold for v in readings], "paketbudget": budget, "lieferungen": deliveries}


CAPTURE = '''import json, os
from pathlib import Path
def pytest_collection_finish(session):
    items = [{"id": item.nodeid, "typ": type(item.callspec.params["value"]).__name__ if hasattr(item, "callspec") else None} for item in session.items]
    Path(os.environ["CAPTURE_PATH"]).write_text(json.dumps(items))
'''


def pytest_probe(folder):
    import pytest
    tools_dir, checkout = folder / "tools", folder / "checkout"
    tools_dir.mkdir()
    checkout.mkdir()
    (tools_dir / "review_capture.py").write_text(CAPTURE)
    (checkout / "pytest.ini").write_text("[pytest]\ntestpaths = tests\nmarkers =\n    ordinary: regular project marker\n")
    cases = checkout / "tests"
    cases.mkdir()
    (cases / "test_bulk.py").write_text('''import pytest
@pytest.mark.parametrize("value", range(45000), ids=lambda i: f"Fall {i:05d},[v]")
def test_bulk(value):
    assert value >= 0
''')
    typed = cases / "test_typed.py"
    typed.write_text('''import pytest
@pytest.mark.parametrize("value", [pytest.param(1,id="gleich"),pytest.param("1",id="gleich")])
def test_type(value):
    assert str(value) == "1"
''')
    (cases / "conftest.py").write_text('''import json, os, sqlite3
from pathlib import Path
import pytest
def event(tag):
    with Path(os.environ["EVENT_PATH"]).open("a") as out:
        print(json.dumps([tag, os.getpid()]),file=out)
@pytest.fixture(scope="module")
def shared(tmp_path_factory, pytestconfig):
    assert pytestconfig.getini("testpaths") == ["tests"]
    assert pytestconfig.pluginmanager.hasplugin("capture")
    event("setup")
    with sqlite3.connect(os.environ["RESOURCE_PATH"]) as db:
        db.execute("create table if not exists observed(value text primary key)")
        yield tmp_path_factory.mktemp("shared")/"marker", db, event
    event("teardown")
''')
    (cases / "test_group.py").write_text('''import pytest
pytestmark = pytest.mark.ordinary
def test_create(shared):
    marker, db, event = shared
    marker.write_text("shared")
    db.execute("insert into observed values ('shared')")
    db.commit()
    event("create")
def test_read(shared):
    marker, db, event = shared
    assert db.execute("select value from observed").fetchall() == [("shared",)]
    event("database-visible")
    assert marker.read_text() == "shared"
    event("read")
''')
    def file_state():
        return {p.relative_to(checkout).as_posix(): sha256(p.read_bytes()).hexdigest() for p in checkout.rglob("*") if p.is_file()}
    invocations = []
    def invoke(args, resource="unused"):
        i = len(invocations)
        capture, events = folder / f"capture-{i}.json", folder / f"events-{i}.jsonl"
        env = dict(os.environ, PYTHONPATH=str(tools_dir), PYTHONDONTWRITEBYTECODE="1",
                   PYTEST_DISABLE_PLUGIN_AUTOLOAD="1", PYTEST_ADDOPTS="", CAPTURE_PATH=str(capture),
                   EVENT_PATH=str(events), RESOURCE_PATH=str(folder / (resource + ".sqlite")))
        cmd = [sys.executable, "-B", "-m", "pytest", "-q", "-p", "no:cacheprovider", "-p", "review_capture",
               "--basetemp", str(folder / f"temp-{i}"), *args]
        with (folder / f"pytest-{i}.log").open("w+") as log:
            result = subprocess.run(cmd, cwd=checkout, env=env, stdout=log, stderr=subprocess.STDOUT)
            if result.returncode not in (0, 1) or not capture.exists():
                log.seek(0)
                raise RuntimeError(log.read()[-3000:])
        invocations.append(result.returncode)
        trace = [json.loads(row) for row in events.read_text().splitlines()] if events.exists() else []
        return json.loads(capture.read_text()), [name for name, pid in trace], len({pid for name, pid in trace})
    start = file_state()
    bulk, _, _ = invoke(["--collect-only", "tests/test_bulk.py"])
    nodeids = [r["id"] for r in bulk]
    orig, _, _ = invoke(["--collect-only", "tests/test_typed.py"])
    # Both large selections contain the two distinctly typed pytest identities.
    population = list(nodeids)
    population[15000:15002] = [row["id"] for row in orig]
    selections = (population[:30000], population[15000:])
    lines_a, lines_b = [("\n".join(items) + "\n").encode() for items in selections]
    selection_file = folder / "batch-a.txt"
    selection_file.write_bytes(lines_a)
    with subprocess.Popen([sys.executable, "-c", "import sys; sys.stdout.buffer.write(sys.stdin.buffer.read())"],
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as pipe:
        echoed, _ = pipe.communicate(lines_b)
        if pipe.returncode:
            raise RuntimeError("pipe")
    assert start == file_state()
    typed.write_text(typed.read_text() + "\n# Other submitted snapshot\n")
    changed = file_state()
    second, _, _ = invoke(["--collect-only", "tests/test_typed.py"])
    module = "tests/test_group.py"
    by_module = invoke([module], "resource-module")
    by_node = invoke([module + "::test_create", module + "::test_read"], "resource-nodes")
    negative = invoke([module + "::test_read"], "resource-module")
    def group_trace(item):
        collection, trace, processes = item
        return {"tests": [r["id"] for r in collection], "ereignisse": trace, "prozesse": processes}
    return {"pytest": pytest.__version__, "exitcodes": invocations, "collection": len(set(nodeids)),
            "auswahl": [len(set(s)) for s in selections], "gemeinsam": len(set(selections[0]) & set(selections[1])),
            "datei_und_pipe": [selection_file.read_bytes().decode().splitlines() == selections[0],
                               echoed.decode().splitlines() == selections[1]],
            "typisierte_in_beiden": all(row["id"] in a and row["id"] in b for row in orig for a, b in [selections]),
            "sonderzeichen": nodeids[0], "parameter": orig, "gleiche_nodeids_nach_codeaenderung": orig == second,
            "geaenderte_dateien": sorted(k for k in start if start[k] != changed[k]),
            "checkout_nach_laeufen_unveraendert": file_state() == changed,
            "gruppen": [group_trace(item) for item in [by_module, by_node, negative]]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("modus", choices=("modell", "pytest"))
    opts = parser.parse_args()
    with TemporaryDirectory() as work:
        folder = Path(work)
        result = {"prognosen": forecast(), "datentraeger": disk_probe(folder)} if opts.modus == "modell" else pytest_probe(folder)
    print(json.dumps(result, indent=2, ensure_ascii=False, sort_keys=True))


if __name__ == "__main__":
    main()
