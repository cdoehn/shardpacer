"""Unabhängige Referenzbeobachtungen für die zehnte ShardPacer-Fachreviewrunde.

Die Modi ssh ZIEL, pytest PAKETVERZEICHNIS und lokal geben jeweils JSON auf stdout
aus. ZIEL ist ein bereits zugelassener SSH-Rechner. Für pytest werden Pytest 9.2.0
und seine Abhängigkeiten erwartet. Alle Schreibproben verwenden private temporäre
Verzeichnisse. Die Messbeispiele mit kontrollierten Uhren sind keine Produktläufe.
"""

import contextlib
import hashlib
import itertools
import json
import math
import os
import shutil
import socket
import sqlite3
import statistics
import subprocess
import sys
import tempfile
import threading
from pathlib import Path


def sha(data):
    return hashlib.sha256(data).hexdigest()


def command(argv, data=None, *, check=False, **kw):
    return subprocess.run(
        argv, input=data, capture_output=True, timeout=30, check=check, **kw
    )


def ssh_probe(target, tmp):
    channel = tmp / "mux"
    flags = [
        "ssh",
        "-o",
        "BatchMode=yes",
        "-o",
        "StrictHostKeyChecking=yes",
        "-o",
        "PreferredAuthentications=publickey",
        "-o",
        "PasswordAuthentication=no",
        "-o",
        "KbdInteractiveAuthentication=no",
        "-o",
        "ConnectTimeout=6",
    ]
    mux = [*flags, "-S", str(channel)]
    groups = []
    masters = []
    for number in range(2):
        command([*mux, "-M", "-N", "-f", target], check=True)
        try:
            masters.append(
                command([*mux, "-O", "check", target], check=True).stderr.strip()
            )
            observations = []
            for prefix in (b"block", b"result"):
                payload = prefix + bytes(range(256)) * (number + 1)
                response = command(
                    [
                        *mux,
                        "-v",
                        "-o",
                        "ControlMaster=no",
                        "-o",
                        "ProxyCommand=false",
                        target,
                        "sha256sum",
                    ],
                    payload,
                    check=True,
                )
                observed_hash = response.stdout.decode().split()[0]
                assert "mux_client_request_session" in response.stderr.decode()
                assert observed_hash == sha(payload)
                observations.append(observed_hash)
            groups.append(observations)
        finally:
            command([*mux, "-O", "exit", target], check=True)
        assert not channel.exists()
    # Eine private Liste stellt für das bekannte Ziel absichtlich einen anderen
    # erwarteten Schlüssel ein. System- und Benutzerdateien bleiben unberührt.
    key = tmp / "disposable"
    command(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-f", str(key)], check=True)
    desired = (tmp / "disposable.pub").read_text().split()[:2]
    hosts = tmp / "known_hosts"
    hosts.write_text("review-key " + " ".join(desired) + "\n")
    restricted = [
        *flags,
        "-S",
        "none",
        "-o",
        "HostKeyAlias=review-key",
        "-o",
        "HostKeyAlgorithms=ssh-ed25519",
        "-o",
        "GlobalKnownHostsFile=/dev/null",
        "-o",
        "UserKnownHostsFile=" + str(hosts),
        "-o",
        "UpdateHostKeys=no",
    ]
    denied = command([*restricted, target, "cat"], b"kontrollierte Nutzbytes")
    assert denied.returncode == 255 and not denied.stdout
    assert b"Host key verification failed" in denied.stderr
    return {
        "zweimal_zwei_kanalhashes": groups,
        "verschiedene_master": masters[0] != masters[1],
        "falscher_hostschluessel_exit": denied.returncode,
        "antwortbytes_bei_abweisung": len(denied.stdout),
    }


FIXTURES = """import json, os
from pathlib import Path
import pytest

def event(*values):
    with Path(os.environ["SP_TRACE"]).open("a") as out:
        print(json.dumps(values), file=out)

@pytest.fixture(scope="session", autouse=True)
def session_resource():
    event("session", "setup")
    yield
    event("session", "teardown")

@pytest.fixture(scope="module", autouse=True)
def module_resource():
    event("module", "setup")
    yield
    event("module", "teardown")
    if os.environ.get("SP_FAIL") == "1":
        pytest.fail("kontrollierter gemeinsamer Abbau")

def pytest_runtest_logreport(report):
    event(report.nodeid, report.when, report.outcome)
"""
TESTS = """def test_a():
    assert 2 + 3 == 5

def test_b():
    assert sum([2, 3]) == 5
"""


def pytest_probe(packages, tmp):
    (tmp / "conftest.py").write_text(FIXTURES)
    (tmp / "test_group.py").write_text(TESTS)
    env = {
        k: v for k, v in os.environ.items() if not k.startswith(("PYTEST", "PYTHON"))
    }
    env.update(
        PYTHONPATH=str(Path(packages).resolve()),
        PYTHONDONTWRITEBYTECODE="1",
        PYTEST_DISABLE_PLUGIN_AUTOLOAD="1",
    )
    version = command(
        [sys.executable, "-m", "pytest", "--version"], env=env, cwd=tmp, check=True
    )
    assert version.stdout.strip() == b"pytest 9.2.0"
    runs = []
    selections = [
        (["test_group.py"], False),
        (["test_group.py"], True),
        (["test_group.py::test_a"], False),
        (["test_group.py::test_b"], False),
    ]
    for index, (selection, fails) in enumerate(selections):
        trace = tmp / (str(index) + ".jsonl")
        run_env = {**env, "SP_TRACE": str(trace), "SP_FAIL": str(int(fails))}
        result = command(
            [
                sys.executable,
                "-m",
                "pytest",
                "-q",
                "-p",
                "no:cacheprovider",
                *selection,
            ],
            cwd=tmp,
            env=run_env,
        )
        assert result.returncode == int(fails), result.stdout
        events = [json.loads(s) for s in trace.read_text().splitlines()]
        runs.append({"auswahl": selection, "exit": result.returncode, "spur": events})
    return {
        "version": version.stdout.decode().strip(),
        "laeufe": runs,
        "testdatei_sha256": sha(TESTS.encode()),
        "fixturedatei_sha256": sha(FIXTURES.encode()),
    }


def paths_probe(tmp):
    scopes = ("work", "tmp", "home", "cache", "artifacts", "config")
    protected = tmp / "fremdbestand"
    protected.write_text("vorher")
    for run in ("versuch-a", "versuch-b"):
        for name in scopes:
            (tmp / run / name).mkdir(parents=True)
        child = "import sys;from pathlib import Path;[(Path(x)/'kind').write_text(sys.argv[1]) for x in sys.argv[2:]]"
        command(
            [
                sys.executable,
                "-I",
                "-c",
                child,
                run,
                *(str(tmp / run / s) for s in scopes),
            ],
            check=True,
        )
    a, b = tmp / "versuch-a", tmp / "versuch-b"
    ok = all(
        (root / s / "kind").read_text() == root.name for root in (a, b) for s in scopes
    )
    # Ausschließlich Zielauflösung. Nur der positive Fall schreibt Nutzbytes.
    work = a / "work"
    (work / "unterordner").mkdir()
    (work / "verweis").symlink_to(tmp, target_is_directory=True)

    def allowed(base, member):
        base = base.resolve()
        dest = (base / member).resolve()
        return base.is_relative_to(work) and dest.is_relative_to(work)

    selections = [
        (work, "unterordner/datei"),
        (work, "../fremd"),
        (tmp, "fremdbestand"),
        (work, str(protected)),
        (work, "verweis/fremdbestand"),
    ]
    admitted = [allowed(base, member) for base, member in selections]
    assert admitted == [True, False, False, False, False]
    (work / "unterordner/datei").write_bytes(b"geprueft")
    blob = sha((work / "unterordner/datei").read_bytes())
    shutil.rmtree(a)
    return {
        "schreibpfade_pro_versuch": len(scopes),
        "kind_getrennt": ok,
        "ziel_im_bereich": admitted,
        "positiver_inhalt": blob,
        "fremdbestand": protected.read_text(),
        "zweiter_versuch_vollstaendig": all((b / s / "kind").is_file() for s in scopes),
    }


def planning():
    def plans(costs):
        solutions = []
        for hosts in itertools.product((0, 1), repeat=len(costs)):
            loads = [
                sum(costs[i][h] for i, h in enumerate(hosts) if h == j) for j in (0, 1)
            ]
            solutions.append((max(loads), list(hosts)))
        return sorted(solutions)

    simple = plans([(8, 9), (7, 100), (7, 100)])
    swap = plans([(2, 4), (3, 6), (4, 5)])

    def feasible_cost(cache, eligible, focus, learn_host):
        return [
            8 + (0 if i == cache else 4)
            if eligible[i] and focus and (learn_host is None or learn_host == i)
            else None
            for i in (0, 1)
        ]

    # Für den reinen Kosteneffekt sind beide Hosts gleich schnell und zulässig.
    cache = [
        feasible_cost(c, e, f, l)
        for c, e, f, l in [
            (0, (1, 1), True, None),
            (1, (1, 1), True, None),
            (0, (0, 1), True, None),
            (0, (1, 1), True, 1),
            (0, (1, 1), False, None),
        ]
    ]
    return {
        "kleine_zuordnungen": len(simple),
        "optimum_und_belegung": simple[0],
        "eindeutig": simple[1][0] > simple[0][0],
        "alles_auf_host_eins": next(t for t, h in simple if h == [0, 0, 0]),
        "zweites_optimum": swap[0],
        "cache_kosten_zulaessig": cache,
    }


def commits(tmp):
    db = tmp / "server.sqlite"
    with contextlib.closing(sqlite3.connect(db)) as init:
        init.execute("CREATE TABLE versuche (id TEXT PRIMARY KEY, wert BLOB NOT NULL)")
        init.commit()
    held = threading.Event()
    release = threading.Event()
    order = []
    payload = b"pflicht\x00\xff"

    def writer():
        with contextlib.closing(sqlite3.connect(db)) as con:
            con.execute("PRAGMA synchronous=FULL")
            con.execute("INSERT INTO versuche VALUES (?, ?)", ("v1", payload))
            order.append("transaktion_offen")
            held.set()
            assert release.wait(10)
            con.commit()
            order.append("dauerhafter_commit")

    thread = threading.Thread(target=writer)
    thread.start()
    try:
        assert held.wait(10)
        with contextlib.closing(sqlite3.connect(db)) as independent:
            visible = independent.execute("SELECT COUNT(*) FROM versuche").fetchone()[0]
            order.append("unabhaengige_freigabe_im_referenzaufbau")
    finally:
        release.set()
        thread.join(10)
    assert not thread.is_alive() and visible == 0
    returned = []
    with contextlib.closing(sqlite3.connect(db)) as resumed:
        for content in (payload, b"anders"):
            stored = resumed.execute(
                "SELECT wert FROM versuche WHERE id = ?", ("v1",)
            ).fetchone()[0]
            returned.append("ACK" if content == stored else "Konflikt")
        order.append("wiederzustellung")
        rows = resumed.execute("SELECT id, wert FROM versuche").fetchall()
    # Ein anderer Fall hält eine Lieferung vor ihrer Transaktion auf. Die
    # bereits vollständige Lieferung kann deshalb ein eigenes ACK erhalten.
    arrivals = [("wartend", None), ("fertig", b"B"), ("wartend", b"A")]
    acknowledgements = []
    with contextlib.closing(sqlite3.connect(db)) as deliveries:
        deliveries.execute("PRAGMA synchronous=FULL")
        for attempt, data in arrivals:
            if data is not None:
                deliveries.execute(
                    "INSERT INTO versuche VALUES (?, ?)", (attempt, data)
                )
                deliveries.commit()
            with contextlib.closing(sqlite3.connect(db)) as reader:
                present = reader.execute(
                    "SELECT id FROM versuche WHERE id != ? ORDER BY id", ("v1",)
                ).fetchall()
            acknowledgements.append([row[0] for row in present])
    return {
        "folge": order,
        "lesbar_vor_commit": visible,
        "nach_wiederzustellung": returned,
        "gespeichert": [[key, data.hex()] for key, data in rows],
        "einzeln_dauerhaft_nach_lieferung": acknowledgements,
    }


def monitor_probe():
    def draw(s):
        return tuple(str(v) for v in (s["fokus"], s["sichtbar"], s["anzahl"]))

    initial = {"fokus": "A", "sichtbar": "A", "anzahl": 0}
    scrolled = {**initial, "sichtbar": "B"}
    current = {**scrolled, "fokus": "B", "anzahl": 1}

    def delta(a, b):
        return [i for i, (u, v) in enumerate(zip(draw(a), draw(b))) if u != v]

    with contextlib.ExitStack() as stack:
        send, receive = socket.socketpair()
        stack.callback(send.close)
        stack.callback(receive.close)
        send.setblocking(False)
        send.setsockopt(socket.SOL_SOCKET, socket.SO_SNDBUF, 4096)
        try:
            while True:
                send.send(b"x" * 4096)
        except BlockingIOError:
            pass
        fast_send, fast_receive = socket.socketpair()
        stack.callback(fast_send.close)
        stack.callback(fast_receive.close)
        fast_send.sendall(json.dumps(current).encode() + b"\n")
        transmitted = json.loads(fast_receive.recv(4096))
    return {
        "geblockter_leser": True,
        "zweiter_leser": transmitted,
        "scroll_vor_naechstem_bild": delta(initial, scrolled),
        "folgebild": delta(scrolled, current),
        "wiederholung": delta(current, current),
    }


def timings():
    budgets = {
        "batch_ms": [100, 104, 101, 103, 102],
        "p99_us": [100, 99, 103, 102, 101],
    }
    repeat = {
        "batch_ms": [102, 105, 104, 101, 103],
        "p99_us": [101, 100, 102, 104, 102],
    }
    tolerance = {
        k: statistics.median(abs(a - b) for a, b in zip(v, repeat[k]))
        for k, v in budgets.items()
    }
    paired = {"batch_ms": [2, 1, 2, -1, 0], "p99_us": [1, 1, 0, 2, 1]}
    median = {k: statistics.median(v) for k, v in paired.items()}
    bad = {**median, "p99_us": tolerance["p99_us"] + 1}

    def percentile(data, p):
        return sorted(data)[math.ceil(p * len(data)) - 1]

    return {
        "toleranzen": tolerance,
        "mediandifferenzen": median,
        "beide_innerhalb": all(median[k] <= tolerance[k] for k in median),
        "eine_ueberschreitung": all(bad[k] <= tolerance[k] for k in bad),
        "spaeteres_ereignis_bis_freigabe": [
            17 - max(a, b) for a, b in ((5, 13), (13, 5))
        ],
        "quantile_us": [percentile(range(1, 101), q) for q in (0.50, 0.95, 0.99)],
        "batch_ms_mit_spaetem_ack": 65 - 10,
        "prozessende_ms": 40 - 10,
    }


def main():
    with tempfile.TemporaryDirectory(prefix="sp-r10-") as name:
        tmp = Path(name)
        mode, *args = sys.argv[1:]
        if mode == "ssh" and len(args) == 1:
            result = ssh_probe(args[0], tmp)
        elif mode == "pytest" and len(args) == 1:
            result = pytest_probe(args[0], tmp)
        elif mode == "lokal" and not args:
            result = {
                "pfade": paths_probe(tmp),
                "planung": planning(),
                "sqlite": commits(tmp),
                "monitor": monitor_probe(),
                "messung": timings(),
            }
        else:
            raise SystemExit(__doc__)
    print(
        json.dumps(
            {
                "host": socket.gethostname(),
                "modus": mode,
                "beobachtungen": result,
                "programm_sha256": sha(Path(__file__).read_bytes()),
            },
            ensure_ascii=False,
            sort_keys=True,
        )
    )


if __name__ == "__main__":
    main()
