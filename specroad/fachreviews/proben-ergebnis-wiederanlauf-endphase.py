"""Referenzbeobachtungen für die Fachreviewrunde zu Ergebnisübernahme und Endphase.

python3 proben-ergebnis-wiederanlauf-endphase.py speicher
python3 proben-ergebnis-wiederanlauf-endphase.py pytest

Die Speicherprobe benötigt die Python-Standardbibliothek und SQLite. Die
Pytest-Probe verwendet eine installierte 9.x-Version. Alle Testdaten entstehen
in einem neuen temporären Verzeichnis. Die Fälle liefern Vergleichswerte für
die spätere Produktabnahme von ShardPacer.
"""

import errno
import hashlib
import json
import os
from pathlib import Path
import platform
import socket
import sqlite3
import subprocess
import sys
import tempfile
import threading
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing, contextmanager


def digest(data):
    return hashlib.sha256(data).hexdigest()


def open_store(path):
    db = sqlite3.connect(path, timeout=10)
    db.execute("PRAGMA synchronous=FULL")
    return db


def deliver(db, attempt, outcome, payload, expected_hash, reason="", phase="call"):
    needs_reason = outcome in ("Abbruch", "Infrastrukturfehler")
    if not payload or digest(payload) != expected_hash or not phase or (needs_reason and not reason):
        return "unvollstaendig"
    binding = (outcome, expected_hash, payload, reason, phase)
    previous = db.execute(
        "SELECT outcome, hash, bytes, reason, phase FROM attempts WHERE id=?", (attempt,)
    ).fetchone()
    if previous is not None:
        return "quittiert" if previous == binding else "konflikt"
    with db:
        db.execute("INSERT INTO attempts VALUES(?,?,?,?,?,?)", (attempt, *binding))
    return "quittiert"


def crash_writer(path, when):
    with closing(open_store(path)) as db:
        data = b"Pflichtdaten A"
        db.execute("BEGIN")
        db.execute(
            "INSERT INTO attempts VALUES(?,?,?,?,?,?)",
            ("A", "bestandener Test", digest(data), data, "", "call"),
        )
        if when == "nach":
            db.commit()
        print("Haltepunkt", flush=True)
        sys.stdin.buffer.read(1)


def crash_probe(path, when):
    with subprocess.Popen(
        [sys.executable, "-B", __file__, "schreiber", str(path), when],
        stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True,
    ) as writer:
        try:
            assert writer.stdout.readline().strip() == "Haltepunkt"
            with closing(open_store(path)) as other:
                visible = other.execute("SELECT id,bytes FROM attempts ORDER BY id").fetchall()
        finally:
            writer.kill()
            writer.wait(timeout=10)
    with closing(open_store(path)) as recovered:
        stored = recovered.execute("SELECT id,bytes FROM attempts ORDER BY id").fetchall()
    assert visible == stored
    return [[attempt, digest(data)] for attempt, data in stored]


def results(tmp):
    path = tmp / "versuche.sqlite"
    with closing(open_store(path)) as db:
        assert db.execute("PRAGMA journal_mode=WAL").fetchone()[0] == "wal"
        db.execute("CREATE TABLE attempts(id TEXT PRIMARY KEY, outcome, hash, bytes BLOB, reason, phase)")
        b = b"Pflichtdaten B"
        assert deliver(db, "B", "benoetigtes Ergebnis", b, digest(b)) == "quittiert"
    before = crash_probe(path, "vor")
    after = crash_probe(path, "nach")
    data = b"Pflichtdaten A"
    with closing(open_store(path)) as db:
        answers = [
            deliver(db, "C", "Ergebnis", data[:-1], digest(data)),
            deliver(db, "C", "Ergebnis", b"!" * len(data), digest(data)),
            deliver(db, "A", "bestandener Test", data, digest(data)),
            deliver(db, "A", "fehlgeschlagener Test", data, digest(data)),
            deliver(db, "A", "bestandener Test", b"anderes Artefakt", digest(b"anderes Artefakt")),
            deliver(db, "A", "bestandener Test", data, digest(data)),
        ]
        for attempt, outcome in [("X", "Abbruch"), ("Y", "Infrastrukturfehler")]:
            probes = [
                (b"", digest(data), "Unterbrechung", "call"),
                (data, digest(b"korrupt"), "Unterbrechung", "call"),
                (data, digest(data), "", "call"),
                (data, digest(data), "Unterbrechung", ""),
                (data, digest(data), "Unterbrechung", "call"),
                (data, digest(data), "Unterbrechung", "call"),
            ]
            for payload, bound_hash, reason, phase in probes:
                answers.append(deliver(db, attempt, outcome, payload, bound_hash, reason, phase))
        final = db.execute("SELECT id,outcome,bytes FROM attempts ORDER BY id").fetchall()
    return {
        "sichtbar_nach_absturz_vor_commit": before,
        "sichtbar_nach_absturz_nach_commit": after,
        "lieferantworten": answers,
        "endbestand": [[name, outcome, digest(body)] for name, outcome, body in final],
    }


def copy_right(tmp):
    path = tmp / "rechte.sqlite"
    with closing(open_store(path)) as db:
        db.execute("CREATE TABLE rights(batch, physical_host, attempt, PRIMARY KEY(batch,physical_host))")
    ready = threading.Barrier(2)
    counter = tmp / "starts"
    def candidate(slot):
        with closing(open_store(path)) as db:
            ready.wait(timeout=10)
            try:
                with db:
                    db.execute("INSERT INTO rights VALUES(?,?,?)", ("A", "H2", slot))
            except sqlite3.IntegrityError:
                return False
            subprocess.run(
                [sys.executable, "-c",
                 "from pathlib import Path\nimport sys\nwith Path(sys.argv[1]).open('ab') as out:\n    out.write(b'S')", str(counter)],
                check=True, timeout=10,
            )
            return True
    with ThreadPoolExecutor(max_workers=2) as pool:
        started = sorted(pool.map(candidate, ("H2/Slot1", "alias-von-H2/Slot2")))
    with closing(open_store(path)) as db:
        with db:
            again = db.execute(
                "INSERT OR IGNORE INTO rights VALUES(?,?,?)", ("A", "H2", "nach Neustart")
            ).rowcount
    return {"angenommen": started, "erneute_annahme": again, "echte_prozessstarts": len(counter.read_bytes())}


def cleanup_probe(tmp):
    occupied = tmp / "belegung"
    occupied.mkdir()
    with subprocess.Popen(
        [sys.executable, "-c",
         "from pathlib import Path\nimport sys\nPath(sys.argv[1]).write_bytes(b'ausstehend')\n"
         "print('bereit', flush=True)\nsys.stdin.buffer.read(1)",
         str(occupied / "pflicht")],
        stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True,
    ) as child:
        try:
            assert child.stdout.readline().strip() == "bereit"
            alive = child.poll() is None
            try:
                occupied.rmdir()
            except OSError as error:
                if error.errno not in (errno.ENOTEMPTY, errno.EEXIST):
                    raise
                held = (occupied / "pflicht").read_bytes() == b"ausstehend"
            else:
                raise AssertionError("Belegter Bereich wurde als leer behandelt")
            child.communicate("x", timeout=10)
            assert child.returncode == 0
        finally:
            if child.poll() is None:
                child.kill()
                child.wait(timeout=10)
    (occupied / "pflicht").unlink()
    occupied.rmdir()
    return {"kind_lebte": alive, "belegter_bereich_erhalten": held, "ruecksetzung_nach_ende": not occupied.exists()}


def fixed_examples():
    # Alle Eingaben sind festgelegte Zeitpunkte oder Kosten in derselben Einheit.
    arrivals = {"Eingang": 100, "Testkoerper": 130, "Pflichtcommit": 142,
                "erneutes_ACK": 148, "Lernabschluss": 151, "Slot_frei": 159}
    cases = [(1, 8, (1, 1, 3, 2)), (1, 8, (1, 2, 3, 2)),
             (1, 8, (1, 2, 3, 3)), (1, 8, None), (2, 8, (1, 1, 3, 2))]
    selections = [
        "Kopie" if missing == 1 and costs is not None and sum(costs) < remaining else "Nachfolger"
        for missing, remaining, costs in cases
    ]
    return {"serverereignisse": arrivals,
            "batchdauer": arrivals["Pflichtcommit"] - arrivals["Eingang"],
            "kosten_der_kopie": [sum(c) if c else None for _, _, c in cases],
            "slotentscheidung": selections}


CONFTEST = '''import json, os, socket
import pytest

channel = socket.socket(fileno=int(os.environ["SP_CHANNEL_FD"]))

def emit(*fields):
    channel.sendall((json.dumps(fields) + "\\n").encode())

def pause(name):
    emit("haltepunkt", name)
    assert channel.recv(1) == b'g'

def pytest_runtest_logreport(report):
    emit("phase", report.nodeid, report.when, report.outcome, report.duration >= 0)
'''
GROUP = '''import os
import pytest
from conftest import emit, pause

@pytest.fixture(scope="module", autouse=True)
def shared():
    emit("fixture", "aufbau", os.getpid())
    yield
    emit("fixture", "abbau", os.getpid())
    if os.environ["SP_RUN"] == "abbaufehler":
        pause("abbau")
        pytest.fail("kontrollierter Abbaufehler")

def test_a1():
    emit("start", "a1", os.getpid())
    if os.environ["SP_RUN"] == "gruppenstart":
        pause("a1")

def test_a2():
    emit("start", "a2", os.getpid())

def test_a3():
    emit("start", "a3", os.getpid())
'''
INDEPENDENT = '''import os
from conftest import emit

def test_b():
    emit("start", "b", os.getpid())
'''


@contextmanager
def pytest_child(tmp, selection, mode):
    parent, child = socket.socketpair()
    with parent, child:
        parent.settimeout(20)
        env = dict(os.environ, SP_CHANNEL_FD=str(child.fileno()), SP_RUN=mode,
                   PYTEST_DISABLE_PLUGIN_AUTOLOAD="1", PYTHONDONTWRITEBYTECODE="1")
        env.pop("PYTEST_ADDOPTS", None)
        with subprocess.Popen(
            [sys.executable, "-m", "pytest", "-q", "--color=no", "-p", "no:cacheprovider", selection],
            cwd=tmp, env=env, pass_fds=(child.fileno(),),
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
        ) as process:
            child.close()
            try:
                with parent.makefile("rb") as stream:
                    yield process, parent, stream
            finally:
                if process.poll() is None:
                    process.kill()
                    process.wait(timeout=10)


def read_events(stream, stop=None):
    rows = []
    for line in stream:
        event = json.loads(line)
        rows.append(event)
        if stop is not None and event == ["haltepunkt", stop]:
            break
    if stop is not None:
        assert rows and rows[-1] == ["haltepunkt", stop], rows
    return rows


def pytest_probe(tmp):
    for name, content in [("conftest.py", CONFTEST), ("test_a.py", GROUP), ("test_b.py", INDEPENDENT)]:
        (tmp / name).write_text(content, encoding="utf-8")
    reports = []
    for mode, marker, code in [("gruppenstart", "a1", 0), ("abbaufehler", "abbau", 1)]:
        with pytest_child(tmp, "test_a.py", mode) as (proc, channel, stream):
            head = read_events(stream, marker)
            with pytest_child(tmp, "test_b.py", "unabhaengig") as (other, _, b_stream):
                b_events = read_events(b_stream)
                stdout = other.communicate(timeout=10)[0]
                assert other.returncode == 0, stdout
            still_running = proc.poll() is None
            channel.sendall(b"g")
            tail = read_events(stream)
            stdout = proc.communicate(timeout=10)[0]
            assert proc.returncode == code, stdout
        events = head + tail
        group_pids = {r[-1] for r in events if r[0] in ("start", "fixture")}
        other_pids = {r[-1] for r in b_events if r[0] == "start"}
        reports.append({
            "haltepunkt": marker, "gruppen_exit": code,
            "unabhaengiger_prozess_beendet_waehrend_gruppe_wartet": still_running and group_pids.isdisjoint(other_pids),
            "ein_gruppenprozess": len(group_pids) == 1,
            "gruppenstarts_vor_haltepunkt": [r[1] for r in head if r[0] == "start"],
            "gruppenstarts_gesamt": [r[1] for r in events if r[0] == "start"],
            "fixtures": [r[1] for r in events if r[0] == "fixture"],
            "phasen": [r[1:] for r in events if r[0] == "phase"],
            "unabhaengige_phasen": [r[1:] for r in b_events if r[0] == "phase"],
        })
    import pytest
    return {"version": pytest.__version__, "laeufe": reports}


def main():
    if len(sys.argv) > 1 and sys.argv[1] == "schreiber":
        crash_writer(Path(sys.argv[2]), sys.argv[3])
        return
    with tempfile.TemporaryDirectory(prefix="shardpacer-fachreview-") as directory:
        tmp = Path(directory)
        if sys.argv[1:] == ["speicher"]:
            data = {"ergebnisse": results(tmp), "hostrecht": copy_right(tmp),
                    "bereinigung": cleanup_probe(tmp), "zeitbeispiele": fixed_examples()}
        elif sys.argv[1:] == ["pytest"]:
            data = pytest_probe(tmp)
        else:
            raise SystemExit("Modus speicher oder pytest angeben")
    print(json.dumps({"host": socket.gethostname(), "python": platform.python_version(),
                      "sqlite": sqlite3.sqlite_version, "modus": sys.argv[1],
                      "programm_sha256": digest(Path(__file__).read_bytes()),
                      "beobachtungen": data}, ensure_ascii=False, sort_keys=True))


if __name__ == "__main__":
    main()
