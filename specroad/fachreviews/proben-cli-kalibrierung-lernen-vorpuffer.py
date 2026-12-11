"""Ausführbare, vom ShardPacer-Produkt unabhängige Gegenproben zur neunten Fachreviewrunde.

Aufruf mit Python ab 3.11 unter Linux:
python3 proben-cli-kalibrierung-lernen-vorpuffer.py PYTEST_DIR HOSTPROBEN.json AUSGABE.json
Auf den drei Referenzhosts schreibt --hostprobe PYTEST_DIR LAUF jeweils einen JSON-Bericht
auf die Standardausgabe. HOSTPROBEN.json enthält diese Berichte in der Reihenfolge
A (erster Host), B (zweiter), C (dritter), D (erneut erster). PYTEST_DIR enthält Pytest 9.2.0. Die private Beispielanwendung
benutzt lokale Prozesse, SQLite, Unix-Sockets und Pytest. Zeitreihen sind
vorgegebene Orakeldaten. Produktabnahmen laufen später über die echten Endpunkte.
"""

import hashlib
import json
import os
import platform
import socket
import sqlite3
import subprocess
import sys
import tempfile
from fractions import Fraction
from pathlib import Path
from statistics import mean

EXAMPLE = b"\x00Ergebnis\r\n\xff\x17"
NODES = [
    "tests/test_fall.py::test_fall[Gruppe A]",
    "tests/test_fall.py::test_fall[Größe]",
]


def child():
    """Unabhängige Clientprozesse für Ausgabe, Zustandsabruf und eine abreißende Verbindung."""
    command, database, *extra = sys.argv[2:]
    request = json.load(sys.stdin)
    assert not sys.stdin.isatty() and not sys.stdout.isatty()
    if command == "unterbrochen":
        with socket.socket(socket.AF_UNIX) as sock:
            sock.settimeout(8)
            sock.connect(extra[0])
            sock.sendall(b"warte\n")
            if sock.recv(1) == b"":
                print("Verbindung beendet", file=sys.stderr)
                return 3
        raise AssertionError("Die Gegenstelle sollte die Verbindung beenden.")
    with sqlite3.connect(database) as db:
        if command == "submit":
            if not request["auswahl"]:
                print("leere Auswahl", file=sys.stderr)
                return 2
            encoded = json.dumps(
                [request["auswahl"], request["prioritaet"]], ensure_ascii=False
            )
            key = request["quelle"], request["schluessel"]
            cur = db.execute(
                "SELECT id, eingabe FROM batch WHERE quelle=? AND schluessel=?", key
            ).fetchone()
            if cur is None:
                db.execute(
                    "INSERT INTO batch(quelle,schluessel,eingabe,prioritaet) VALUES(?,?,?,?)",
                    (*key, encoded, request["prioritaet"]),
                )
                cur = db.execute("SELECT last_insert_rowid()").fetchone()[0], encoded
            if cur[1] != encoded:
                print("geänderter Auftrag", file=sys.stderr)
                return 2
            db.commit()
            print(
                json.dumps({"batch_id": str(cur[0])}) if request.get("json") else cur[0]
            )
            return 0
        batch = request["batch"]
        if command == "prioritaet":
            db.execute(
                "UPDATE batch SET prioritaet=? WHERE id=?", (request["neu"], batch)
            )
            return 0
        seq = db.execute(
            "SELECT prioritaet,ende,eingabe FROM batch WHERE id=?", (batch,)
        ).fetchone()
        if command == "zeigen":
            print(
                json.dumps(
                    {
                        "batch_id": batch,
                        "batch_priority": seq[0],
                        "ende": seq[1],
                        "auswahl": json.loads(seq[2])[0],
                    },
                    ensure_ascii=False,
                )
            )
            return 0
        if command == "wait":
            assert seq[1] is not None
            return seq[1]
        if command == "artefakt":
            row = db.execute(
                "SELECT inhalt FROM versuch WHERE batch=? AND id=?",
                (batch, request["versuch"]),
            ).fetchone()
            if row:
                sys.stdout.buffer.write(row[0])
                return 0
            return 2
    raise ValueError(command)


def query(tmp, command, obj, result=0):
    proc = subprocess.run(
        [
            sys.executable,
            str(Path(__file__).resolve()),
            "--client",
            command,
            str(tmp / "daten.db"),
        ],
        input=json.dumps(obj).encode(),
        capture_output=True,
        check=False,
        timeout=10,
    )
    assert proc.returncode == result, (command, proc.returncode, proc.stderr)
    return proc.stdout, proc.stderr


def cli_probe(tmp):
    dbpath = tmp / "daten.db"
    with sqlite3.connect(dbpath) as db:
        db.execute("""CREATE TABLE batch(id INTEGER PRIMARY KEY, quelle TEXT, schluessel TEXT, eingabe TEXT,
                   prioritaet INTEGER, ende INTEGER, UNIQUE(quelle,schluessel))""")
        db.execute(
            "CREATE TABLE versuch(batch INTEGER,id TEXT,inhalt BLOB,PRIMARY KEY(batch,id))"
        )
    req = {"quelle": "Q", "schluessel": "rA", "auswahl": NODES, "prioritaet": 2}
    assert query(tmp, "submit", {**req, "auswahl": []}, 2)[1]
    raw, diag = query(tmp, "submit", req)
    assert raw == b"1\n" and not diag
    batch = raw.decode().strip()
    query(tmp, "prioritaet", {"batch": batch, "neu": 8})
    replay, diag = query(tmp, "submit", {**req, "json": True})
    assert not diag and json.loads(replay) == {"batch_id": batch}
    assert query(tmp, "submit", {**req, "prioritaet": 9}, 2)[0] == b""
    other = json.loads(
        query(tmp, "submit", {**req, "schluessel": "rB", "json": True})[0]
    )["batch_id"]
    assert other != batch
    # Der wartende Prozess erreicht die Gegenstelle. Diese schließt vor der Antwort.
    with (
        tempfile.TemporaryDirectory(prefix="sp9-sock-") as sockdir,
        socket.socket(socket.AF_UNIX) as server,
    ):
        endpoint = str(Path(sockdir) / "warte")
        server.bind(endpoint)
        server.listen(1)
        server.settimeout(8)
        args = [
            sys.executable,
            str(Path(__file__).resolve()),
            "--client",
            "unterbrochen",
            str(dbpath),
            endpoint,
        ]
        with subprocess.Popen(
            args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE
        ) as waiter:
            waiter.stdin.write(json.dumps({"batch": batch}).encode())
            waiter.stdin.close()
            try:
                peer, _ = server.accept()
                with peer:
                    assert peer.makefile("rb").readline() == b"warte\n"
                assert waiter.wait(timeout=8) == 3
                assert (
                    not waiter.stdout.read() and b"Verbindung" in waiter.stderr.read()
                )
            finally:
                if waiter.poll() is None:
                    waiter.kill()
    before = json.loads(query(tmp, "zeigen", {"batch": batch})[0])
    after_other = json.loads(query(tmp, "zeigen", {"batch": other})[0])
    assert (
        before["ende"] is None
        and before["batch_priority"] == 8
        and before["auswahl"] == NODES
    )
    assert after_other["batch_priority"] == 2
    waits = {}
    for end, identifier in ((1, batch), (3, other), (0, None), (4, None)):
        if identifier is None:
            identifier = json.loads(
                query(tmp, "submit", {**req, "schluessel": f"r{end}", "json": True})[0]
            )["batch_id"]
        with sqlite3.connect(dbpath) as db:
            db.execute(
                "UPDATE batch SET ende=? WHERE id=? AND ende IS NULL", (end, identifier)
            )
        query(tmp, "wait", {"batch": identifier}, end)
        waits[str(end)] = identifier
    # Ein nachgelieferter Versuch darf den ersten dauerhaften Endzustand nicht verändern.
    with sqlite3.connect(dbpath) as db:
        db.execute("INSERT INTO versuch VALUES(?,?,?)", (batch, "a-lokal", EXAMPLE))
        n = db.execute(
            "UPDATE batch SET ende=0 WHERE id=? AND ende IS NULL", (batch,)
        ).rowcount
    assert n == 0 and query(
        tmp, "artefakt", {"batch": batch, "versuch": "a-lokal"}
    ) == (EXAMPLE, b"")
    assert query(tmp, "artefakt", {"batch": other, "versuch": "a-lokal"}, 2)[0] == b""
    query(tmp, "wait", {"batch": batch}, 1)
    return {
        "text_id": batch,
        "json_wiederholung": json.loads(replay),
        "nach_verbindungsabbruch": before,
        "anderer_batch": after_other,
        "lokaler_verbindungsfehler": 3,
        "dauerhafte_wait_codes": waits,
        "artefakt_nach_testfehler": EXAMPLE.hex(),
        "falscher_batch_liefert_keine_bytes": True,
    }


def calibration_probe():
    def winner(rows, old):
        usable = [
            (ack - start, slots)
            for slots, start, ending, ack, same, complete in rows
            if same and complete and ack >= ending
        ]
        return min(usable)[1] if usable else old

    # Gemeinsame hypothetische Einheit in Mikrosekunden. Gemessen wird bis zum letzten Pflicht-ACK.
    series = [
        (4, 100, 130, 135, True, True),
        (6, 200, 220, 240, True, True),
        (8, 300, 310, 313, False, True),
    ]
    equality = [(6, 0, 20, 30, True, True), (4, 0, 23, 30, True, True)]
    rounded = [(4, 0, 0, 1000020, True, True), (6, 0, 0, 1000010, True, True)]
    none = [(6, 0, 12, 12, True, False), (8, 0, 8, 10, False, True)]
    classes = [winner(rows, 2) for rows in [series, equality, rounded, none]]
    assert classes == [4, 4, 6, 2]
    # Für ein gesenktes Limit ist die nach jedem echten Abgang verfügbare Zahl von Starts bekannt.
    available = [max(0, 1 - busy) for busy in [3, 2, 1, 0]]
    assert available == [0, 0, 0, 1]
    return {
        "kandidaten": series,
        "dauer_bis_letztem_ack": [r[3] - r[1] for r in series],
        "gewinner_mit_ungueltigem_schnellsten": classes[0],
        "gleichstand": classes[1],
        "nur_gerundet_gleich": classes[2],
        "alle_ungueltig_bisheriges_limit": classes[3],
        "slots_nach_senkung_drei_auf_eins": available,
    }


def learning_probe():
    def observation(elapsed, reference, timings):
        factors = []
        for key, (fast, slow) in timings.items():
            if fast and slow and mean(fast) > 0:
                factors.append(
                    (
                        key,
                        Fraction(sum(slow), len(slow)) / Fraction(sum(fast), len(fast)),
                    )
                )
        if not factors:
            return ["incomplete/censored", elapsed, None, []]
        factor = sum(ratio for _, ratio in factors) / len(factors)
        return [
            "estimated",
            float(max(elapsed, reference * factor)),
            float(factor),
            [key for key, ratio in factors],
        ]

    same = {
        "A": ([10, 10], [18, 22]),
        "B": ([100], [100]),
        "nur H1": ([11], []),
        "Nullreferenz": ([0], [20]),
    }
    valid = observation(150, 120, same)
    missing = observation(150, 120, {"A": ([0], [10]), "B": ([], [100])})
    clamped = observation(150, 120, {"C": ([10], [5])})
    assert valid == ["estimated", 180, 1.5, ["A", "B"]] and missing == [
        "incomplete/censored",
        150,
        None,
        [],
    ]
    assert clamped == ["estimated", 150, 0.5, ["C"]]
    decisions = [
        t >= 120 + 30 and (durable or replaceable) and measured
        for t, durable, replaceable, measured in [
            (149, False, True, True),
            (150, False, True, True),
            (150, False, False, True),
            (150, True, False, True),
            (160, False, True, False),
        ]
    ]
    assert decisions == [False, True, False, True, False]

    def series(hosts):
        done = set()
        assignments = []
        for _ in range(hosts):
            available = [h for h in range(hosts) if h not in done]
            choice = available[0]
            assignments.append(choice)
            done.add(choice)
        return assignments

    # Getrennte Konten für ausstehende Einreichungen, Messhistorie und Kopienrecht.
    startable = ["H1", "H2", "H3"]
    pending = {"A": "H1"}
    first_b = next(host for host in startable if host not in pending.values())
    results = {("A", "X"): "H1"}
    measurements = {("X", "H1"): 20}
    assert (
        ("B", "X") not in results
        and first_b == "H2"
        and measurements[("X", "H1")] == 20
    )
    suspended = {("X", "H2-konfig1", "env1")}

    def priority(key, reopened=False):
        return key not in suspended or reopened

    priorities = [
        priority(("X", "H2-konfig1", "env1")),
        priority(("X", "H2-konfig2", "env1")),
        priority(("X", "H2-konfig1", "env2")),
        priority(("X", "H2-konfig1", "env1"), True),
    ]
    assert priorities == [False, True, True, True]
    return {
        "gleichgewichtete_schaetzung": valid,
        "ohne_definierten_quotienten": missing,
        "untergrenze": clamped,
        "abbruch_an_der_schwelle": decisions,
        "zuordnung_modell_drei": series(3),
        "zuordnung_modell_fuenf": series(5),
        "ueberlappende_erstlaeufe": [pending["A"], first_b],
        "B_bereits_erfuellt": ("B", "X") in results,
        "lernvorrang_alt_neue_leistung_neue_umgebung_nachmessung": priorities,
    }


def prefetch_probe(tmp, pytest_dir):
    """Übertrage harmlose Testbytes im RAM und beobachte getrennt echten Pytest-Start und seine Phasen."""
    work = tmp / "worker"
    work.mkdir()
    witness = tmp / "phasen"
    module = """from pathlib import Path
import os
import pytest
def mark(event):
    with Path(os.environ["SP9_PHASEN"]).open("a") as out:
        print(event,file=out)
mark("import")
@pytest.fixture
def bereit():
    mark("setup")
    yield
    mark("teardown")
def test_start(bereit):
    mark("call")
"""
    data = module.encode("utf-8")
    binding = ("A", "snapshot-1", "block-1", "H1", 4, 7)

    def can_take(offer, actual, n, clean, authorized):
        return offer == actual and n == len(data) and clean and authorized

    tx, rx = socket.socketpair()
    with tx, rx:
        first = data[:19]
        tx.sendall(first)
        with rx.makefile("rb") as stream:
            received = bytearray(stream.read(len(first)))
            assert not can_take(binding, binding, len(received), True, True)
            tx.sendall(data[len(first) :])
            tx.shutdown(socket.SHUT_WR)
            received.extend(stream.read())
    assert bytes(received) == data
    arrived = hashlib.sha256(received).hexdigest()
    changes = [
        ("B", *binding[1:]),
        (binding[0], "snapshot-2", *binding[2:]),
        (*binding[:2], "block-2", *binding[3:]),
        (*binding[:3], "H2", *binding[4:]),
        (*binding[:4], 5, binding[5]),
        (*binding[:5], 8),
    ]
    accepted = [can_take(binding, c, len(received), True, True) for c in changes]
    assert accepted == [False] * 6 and not list(work.iterdir()) and not witness.exists()
    assert not can_take(binding, binding, len(received), False, True)
    assert not can_take(binding, binding, len(received), True, False)
    assert can_take(binding, binding, len(received), True, True)
    (work / "test_start.py").write_bytes(received)
    env = {
        k: v for k, v in os.environ.items() if not k.startswith(("PYTEST", "PYTHON"))
    }
    env.update(
        PYTHONPATH=str(pytest_dir),
        PYTEST_DISABLE_PLUGIN_AUTOLOAD="1",
        SP9_PHASEN=str(witness),
    )
    cmd = [sys.executable, "-B", "-S", "-m", "pytest"]
    version = subprocess.run(
        [*cmd, "--version"],
        env=env,
        cwd=work,
        capture_output=True,
        check=True,
        text=True,
        timeout=20,
    ).stdout.strip()
    assert version == "pytest 9.2.0"
    subprocess.run(
        [*cmd, "-q", "-p", "no:cacheprovider", "test_start.py"],
        env=env,
        cwd=work,
        capture_output=True,
        check=True,
        timeout=20,
    )
    phases = witness.read_text().splitlines()
    assert phases == ["import", "setup", "call", "teardown"]
    return {
        "pytest": version,
        "nutzbytes": len(data),
        "teilbytes": len(first),
        "sha256": arrived,
        "abweichende_bindungen_uebernommen": accepted,
        "dateien_vor_bestaetigung": 0,
        "phasen_vor_bestaetigung": [],
        "phasen_nach_bestaetigung": phases,
        "ssh_produktlauf": False,
    }


def copies_probe(tmp):
    """Vergleiche Commit-Reihenfolgen mit einer Vormerkung und einem späten Abschluss."""
    records = []
    for index, order in enumerate([("original", "kopie"), ("kopie", "original")]):
        path = tmp / f"kopien-{index}.db"
        with sqlite3.connect(path) as db:
            db.execute(
                "create table logischer_test(id primary key, gewinner, ergebnis)"
            )
            db.execute("insert into logischer_test(id) values ('X')")
            db.execute("create table versuch(id primary key, zustand, ausgang)")
            db.executemany(
                "insert into versuch values (?,?,NULL)",
                [
                    ("original", "laufend"),
                    ("kopie", "laufend"),
                    ("zusatz", "vorgemerkt"),
                ],
            )

        def deliver(path, attempt, status):
            with sqlite3.connect(path) as db:
                db.execute(
                    "update versuch set zustand='bestaetigt', ausgang=? where id=?",
                    (status, attempt),
                )
                changed = db.execute(
                    "update logischer_test set gewinner=?,ergebnis=? where id='X' and gewinner is null",
                    (attempt, status),
                ).rowcount
                if changed:
                    db.execute(
                        "update versuch set zustand='aufgehoben' where zustand='vorgemerkt'"
                    )
                return changed

        result = {"original": "failed", "kopie": "passed"}
        first, late = order
        assert deliver(path, first, result[first]) == 1
        with sqlite3.connect(path) as db:
            after_first = dict(db.execute("select id,zustand from versuch"))
        assert after_first[late] == "laufend" and after_first["zusatz"] == "aufgehoben"
        assert (
            deliver(path, late, result[late]) == 0
            and deliver(path, first, result[first]) == 0
        )
        with sqlite3.connect(path) as db:
            winner = db.execute(
                "select gewinner,ergebnis from logischer_test"
            ).fetchone()
            observed = dict(
                db.execute("select id,ausgang from versuch where zustand='bestaetigt'")
            )
        assert winner == (first, result[first]) and observed == result
        records.append(
            {
                "gewinner_und_ausgang": winner,
                "laufender_gegenversuch": late,
                "vorgemerkter_nach_erstem": after_first["zusatz"],
                "bestaetigte_versuche": observed,
            }
        )
    return records


def prefetch_rights():
    occupied = {}

    def reserve(host, size):
        if host in occupied or size > 8:
            return False
        occupied[host] = size
        return True

    initial = reserve("H1", 6)
    during = reserve("H1", 2)
    other = reserve("H2", 2)
    # Der Empfangsabschluss übergibt den Block noch keinem Worker.
    complete = reserve("H1", 2)
    del occupied["H1"]
    oversized = reserve("H1", 9)
    next_block = reserve("H1", 8)
    states = [initial, during, other, complete, oversized, next_block]
    assert states == [True, False, True, False, False, True]
    return states


HOST_MODULE = """from hashlib import sha256
import pytest

@pytest.mark.parametrize("wert",[7],ids=["sieben"])
def test_wert(wert):
    assert sha256(bytes([wert])).hexdigest().startswith("ca3587")
"""
HOST_REPORTER = """import json, os
from pathlib import Path
events=[]
def pytest_runtest_logreport(report):
    events.append([report.nodeid,report.when,report.outcome])
def pytest_sessionfinish(session,exitstatus):
    Path(os.environ["SP9_BERICHT"]).write_text(json.dumps(events))
"""


def host_probe(package, label):
    with tempfile.TemporaryDirectory(prefix="sp9-hostprobe-") as folder:
        root = Path(folder)
        checkout = root / "checkout"
        checkout.mkdir()
        (checkout / "test_identisch.py").write_text(HOST_MODULE)
        (root / "probenbericht.py").write_text(HOST_REPORTER)
        env = {
            k: v
            for k, v in os.environ.items()
            if not k.startswith(("PYTEST", "PYTHON"))
        }
        env.update(
            PYTHONPATH=os.pathsep.join(map(str, [root, package])),
            PYTEST_DISABLE_PLUGIN_AUTOLOAD="1",
            SP9_BERICHT=str(root / "bericht.json"),
        )
        cmd = [sys.executable, "-B", "-S", "-m", "pytest"]
        version = subprocess.run(
            [*cmd, "--version"],
            env=env,
            cwd=checkout,
            capture_output=True,
            check=True,
            text=True,
            timeout=20,
        ).stdout.strip()
        subprocess.run(
            [
                *cmd,
                "-q",
                "-p",
                "no:cacheprovider",
                "-p",
                "probenbericht",
                "test_identisch.py::test_wert[sieben]",
            ],
            env=env,
            cwd=checkout,
            capture_output=True,
            check=True,
            timeout=20,
        )
        assert version == "pytest 9.2.0"
        return {
            "lauf": label,
            "host": socket.gethostname().split(".")[0],
            "pytest": version,
            "quelle_sha256": hashlib.sha256(
                (checkout / "test_identisch.py").read_bytes()
            ).hexdigest(),
            "phasen": json.loads((root / "bericht.json").read_bytes()),
        }


def verify_hosts(rows):
    assert [(r["lauf"], r["host"]) for r in rows] == [
        ("A", "elitedesk"),
        ("B", "elitedesk1"),
        ("C", "elitedesk2"),
        ("D", "elitedesk"),
    ]
    expected = [
        ["test_identisch.py::test_wert[sieben]", p, "passed"]
        for p in ["setup", "call", "teardown"]
    ]
    checksum = hashlib.sha256(HOST_MODULE.encode()).hexdigest()
    assert all(
        r["quelle_sha256"] == checksum
        and r["phasen"] == expected
        and r["pytest"] == "pytest 9.2.0"
        for r in rows
    )
    return rows


def main():
    if len(sys.argv) > 1 and sys.argv[1] == "--client":
        return child()
    if len(sys.argv) > 1 and sys.argv[1] == "--hostprobe":
        print(
            json.dumps(
                host_probe(Path(sys.argv[2]).resolve(), sys.argv[3]), ensure_ascii=False
            )
        )
        return 0
    package, hostfile, out = (Path(arg).resolve() for arg in sys.argv[1:])
    with tempfile.TemporaryDirectory(prefix="fachreview9-") as td:
        tmp = Path(td)
        data = {
            "host": socket.gethostname().split(".")[0],
            "python": platform.python_version(),
            "programm_sha256": hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
            "verfahren": {
                "cli": "Private Referenzprozesse mit SQLite, getrennten Ausgabekanälen und unterbrochenem Unix-Socket.",
                "kalibrierung": "Deterministisches Orakel mit kontrollierten Abschlusszeiten.",
                "lernen": "Vier direkte Pytest-Läufe mit vorgegebener Hostfolge auf drei realen Runnern. Zahlenbeispiele und Hostwahl des Schedulers werden im Modell geprüft.",
                "vorpuffer": "RAM-Bytestrom über einen lokalen Socket, danach echte Pytest-Phasen eines temporären Moduls.",
            },
            "hostlaeufe": verify_hosts(json.loads(hostfile.read_bytes())),
            "cli": cli_probe(tmp),
            "kopien": copies_probe(tmp),
            "pufferrechte": prefetch_rights(),
            "kalibrierung": calibration_probe(),
            "lernen": learning_probe(),
            "vorpuffer": prefetch_probe(tmp, package),
        }
        out.write_text(
            json.dumps(data, ensure_ascii=False, indent=2, sort_keys=True) + "\n"
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
