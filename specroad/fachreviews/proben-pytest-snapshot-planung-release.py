"""Ausführbare, vom Produkt unabhängige Gegenproben der achten V1-Fachreviewrunde.

Aufruf mit Python ab 3.11 unter Linux:
python3 proben-pytest-snapshot-planung-release.py SPEC.md PYTEST_900_DIR PYTEST_920_DIR RUST_TOOLCHAIN_DIR AUSGABE.json
Die beiden Pytest-Verzeichnisse enthalten die jeweilige Distribution und ihre Abhängigkeiten.
Für den Rust-Linker wird auf dem Referenzhost GNU ld mit den System-Startobjekten verwendet.
"""

import heapq
import json
import os
import platform
import py_compile
import re
import socket
import sqlite3
import subprocess
import sys
import tarfile
import tempfile
import tomllib
from hashlib import sha256
from pathlib import Path
from statistics import median


def digest(data):
    return sha256(data).hexdigest()


def put(path, content):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content, encoding="utf-8")


def run(command, cwd, env=None, codes=(0,)):
    result = subprocess.run(
        command, cwd=cwd, env=env, text=True, capture_output=True, check=False
    )
    if result.returncode not in codes:
        raise RuntimeError(
            f"{command[0]} lieferte {result.returncode}\n{result.stdout[-3000:]}\n{result.stderr[-2400:]}"
        )
    return result


PLUGIN = """import pytest
@pytest.fixture
def farbe():
    return 'blau'
"""
OBSERVER = """import json, os
import pytest
from pathlib import Path
rows=[]
fixture_events=[]
param_values=[]
@pytest.hookimpl(hookwrapper=True)
def pytest_fixture_setup(fixturedef,request):
    if fixturedef.argname=='gemeinsam':
        fixture_events.append('aufbau')
        request.addfinalizer(lambda:fixture_events.append('abbau'))
    yield
def pytest_collection_finish(session):
    rows.append({'collection':[item.nodeid for item in session.items]})
    for item in session.items:
        if hasattr(item,'callspec') and 'wert' in item.callspec.params:
            value=item.callspec.params['wert']
            param_values.append([item.nodeid,type(value).__name__,value])
def pytest_runtest_logreport(report):
    rows.append([report.nodeid,report.when,report.outcome,str(getattr(report,'wasxfail','')), 'XPASS(strict)' in str(report.longrepr), 'subtest' in type(report).__name__.lower()])
def pytest_sessionfinish(session,exitstatus):
    Path(os.environ['SP_PRUEFBERICHT']).write_text(json.dumps(rows,ensure_ascii=False))
    Path(os.environ['SP_FIXTUREBERICHT']).write_text(json.dumps([fixture_events,param_values],ensure_ascii=False))
"""
SUITE = """import pytest
@pytest.fixture(scope='module')
def gemeinsam():
    return []
@pytest.mark.parametrize('wert',[1,'1'],ids=['Ganzzahl 1','Zeichen 1'])
def test_typ(wert,farbe,gemeinsam):
    assert farbe=='blau'
    gemeinsam.append(type(wert).__name__)
    assert len(gemeinsam) in (1,2)
def test_skip():
    pytest.skip('Beispiel')
@pytest.mark.xfail(reason='erwartet')
def test_xfail():
    assert False
@pytest.mark.xfail(reason='erwartet')
def test_xpass():
    pass
@pytest.mark.xfail(reason='erwartet',strict=True)
def test_xpass_streng():
    pass
@pytest.fixture
def kaputt():
    raise RuntimeError('Setup')
def test_setup(kaputt):
    pass
@pytest.fixture
def nachher():
    yield
    raise RuntimeError('Teardown')
def test_teardown(nachher):
    pass
def test_unterfaelle(subtests):
    for i in [1,2]:
        with subtests.test(i=i):
            assert i==1
"""


def pytest_probes(tmp, packages):
    repo, ext = tmp / "beispielrepo", tmp / "extern"
    put(repo / "test_beispiel.py", SUITE)
    put(repo / "pytest.ini", "[pytest]\naddopts = -p no:cacheprovider\n")
    put(repo / "anderes.c", "int unit(void) { return 1; }\n")
    put(ext / "spmini.py", PLUGIN)
    put(ext / "beobachter.py", OBSERVER)
    put(
        ext / "spmini-1.0.dist-info/METADATA",
        "Metadata-Version: 2.1\nName: spmini\nVersion: 1.0\n",
    )
    put(ext / "spmini-1.0.dist-info/entry_points.txt", "[pytest11]\nspmini = spmini\n")
    for_version = {}
    prints = []

    def tree():
        return {p.name: digest(p.read_bytes()) for p in repo.iterdir() if p.is_file()}

    initial = tree()
    selector = "test_beispiel.py::test_typ[Zeichen 1]"
    for idx, package in enumerate([packages[0], packages[1], packages[0]]):
        report = tmp / f"pytest{idx}.json"
        env = {
            k: v
            for k, v in os.environ.items()
            if not k.startswith(("PYTEST", "PYTHON"))
        }
        env.update(
            PYTHONPATH=os.pathsep.join(map(str, [ext, package])),
            SP_PRUEFBERICHT=str(report),
            SP_FIXTUREBERICHT=str(tmp / "fixture.json"),
            PYTHONDONTWRITEBYTECODE="1",
        )
        py = [sys.executable, "-B", "-S"]
        version = run([*py, "-m", "pytest", "--version"], repo, env).stdout.strip()
        assert version == ["pytest 9.0.0", "pytest 9.2.0", "pytest 9.0.0"][idx]
        # Eingabedateien, Versionsreihe, ABI und Plattform werden unabhängig vom Testcode erfasst.
        packages_sig = {
            p.parent.name: digest(p.read_bytes())
            for p in sorted(package.glob("*.dist-info/RECORD"))
        }
        assert packages_sig and not any(
            "xdist" in name.lower() for name in packages_sig
        )
        fp = digest(
            json.dumps(
                [
                    sys.version,
                    sys.implementation.cache_tag,
                    platform.machine(),
                    sys.platform,
                    packages_sig,
                    digest(PLUGIN.encode()),
                    digest(
                        (ext / "spmini-1.0.dist-info/entry_points.txt").read_bytes()
                    ),
                ],
                sort_keys=True,
            ).encode()
        )
        prints.append(fp)

        def execute(settings, args, exitcode, *, report=report, py=py, env=env):
            report.unlink(missing_ok=True)
            out = run(
                [*py, "-m", "pytest", "-q", "-p", "beobachter", *args],
                repo,
                {**env, **settings},
                (exitcode,),
            )
            rows = json.loads(report.read_bytes())
            assert out.returncode == exitcode
            return rows

        normal = execute({}, [selector], 0)
        explicit = execute(
            {"PYTEST_DISABLE_PLUGIN_AUTOLOAD": "1"}, ["-p", "spmini", selector], 0
        )
        assert normal == explicit and normal[0]["collection"] == [selector]
        assert [x[1:3] for x in normal[1:]] == [
            ["setup", "passed"],
            ["call", "passed"],
            ["teardown", "passed"],
        ]
        einzel = json.loads((tmp / "fixture.json").read_bytes())
        assert einzel == [["aufbau", "abbau"], [[selector, "str", "1"]]]
        if idx == 2:
            break
        missing = execute({"PYTEST_DISABLE_PLUGIN_AUTOLOAD": "1"}, [selector], 1)
        assert any(row[1:3] == ["setup", "failed"] for row in missing[1:]) and not any(
            row[1] == "call" for row in missing[1:]
        )
        suite = execute({}, ["test_beispiel.py"], 1)
        assert suite == execute(
            {"PYTEST_DISABLE_PLUGIN_AUTOLOAD": "1"},
            ["-p", "spmini", "test_beispiel.py"],
            1,
        )
        gemeinsam, parameter = json.loads((tmp / "fixture.json").read_bytes())
        assert gemeinsam == ["aufbau", "abbau"] and [x[1:] for x in parameter] == [
            ["int", 1],
            ["str", "1"],
        ]
        test_versions = ["8.4.0", "9.0.0", "9.2.0", "10.0.0"]
        version_check = run(
            [
                *py,
                "-c",
                'from packaging.specifiers import SpecifierSet; import json,sys; print(json.dumps([v in SpecifierSet(">=9.0.0,<10.0.0") for v in sys.argv[1:]]))',
                *test_versions,
            ],
            repo,
            env,
        )
        grenzen = dict(
            zip(test_versions, json.loads(version_check.stdout), strict=True)
        )
        assert list(grenzen.values()) == [False, True, True, False]
        phases = suite[1:]

        def event(name, phase, outcome, *, phases=phases):
            return [
                x
                for x in phases
                if x[0].endswith("::" + name) and x[1:3] == [phase, outcome]
            ]

        assert (
            len(suite[0]["collection"]) == 9
            and event("test_skip", "call", "skipped")
            and event("test_xfail", "call", "skipped")[0][3]
        )
        assert (
            event("test_xpass", "call", "passed")[0][3]
            and event("test_xpass_streng", "call", "failed")[0][4]
        )
        assert event("test_setup", "setup", "failed") and event(
            "test_teardown", "teardown", "failed"
        )
        assert any(x[5] and x[2] == "failed" for x in phases)
        for_version[version] = {
            "auswahl": suite[0]["collection"],
            "parameter": parameter,
            "fixture_im_gemeinsamen_aufruf": gemeinsam,
            "versionsorakel": grenzen,
            "phasen": phases,
            "autoload_und_explizit_gleich": True,
            "einzelauswahl": selector,
            "plugin_fehlt": missing[1:],
        }
    assert prints[0] == prints[2] and prints[0] != prints[1] and tree() == initial
    bc = tmp / "snapshot.pyc"
    py_compile.compile(str(repo / "test_beispiel.py"), cfile=str(bc), doraise=True)
    good = digest(bc.read_bytes())
    bc.write_bytes(b"beschaedigte Datei")
    assert digest(bc.read_bytes()) != good
    put(repo / "test_beispiel.py", SUITE + "\n# anderer Teststand\n")
    changed = tree()
    assert initial["test_beispiel.py"] != changed["test_beispiel.py"]
    return {
        "versionen": for_version,
        "folge_umgebungsfingerprints": prints,
        "snapshot_vorher": initial,
        "snapshot_nach_quellaenderung": changed,
        "pyc_soll_und_manipuliert": [good, digest(bc.read_bytes())],
        "repo_unveraendert_waehrend_pytest": True,
    }


def cache_probes(tmp):
    objects = tmp / "objekte"
    objects.mkdir()
    content = {
        name: d
        for name, d in [
            ("basis", b"X" * 4096),
            ("helferA", b"A" * 2048),
            ("helferB", b"B" * 2048),
        ]
    }
    payloads = []
    bindings = []
    manifests = {}
    executions = []
    passes = []
    transitions = []
    accepted = {}

    def transfer(data, expected, length):
        dest = objects / expected
        out = tmp / "eingang.part"
        sender = sha256()
        receiver = sha256()
        sent = received = 0
        tx, rx = socket.socketpair()
        with tx, rx, out.open("wb") as f:
            for start in range(0, len(data), 512):
                chunk = data[start : start + 512]
                sender.update(chunk)
                sent += len(chunk)
                tx.sendall(chunk)
            tx.shutdown(socket.SHUT_WR)
            while chunk := rx.recv(300):
                receiver.update(chunk)
                f.write(chunk)
                received += len(chunk)
                assert not dest.exists()
        good = (
            received == length
            and receiver.hexdigest() == expected
            and sender.hexdigest() == receiver.hexdigest()
        )
        if good:
            os.replace(out, dest)
        else:
            out.unlink()
        return good, sent, received

    def snapshot(source, revision, helper):
        manifest = {
            "basis.py": digest(content["basis"]),
            "hilfe.py": digest(content[helper]),
        }
        binding = digest(
            json.dumps([source, revision, manifest], sort_keys=True).encode()
        )
        key = (source, revision, tuple(manifest.items()))
        if key in accepted:
            assert accepted[key] == binding and manifests[binding] == manifest
        else:
            manifests[binding] = manifest
            accepted[key] = binding
        total = 0
        for key in ["basis", helper]:
            raw = content[key]
            oid = digest(raw)
            if not (objects / oid).exists():
                good, sent, received = transfer(raw, oid, len(raw))
                assert good
                total += sent
                passes.append([sent, received])
        for oid in manifest.values():
            assert digest((objects / oid).read_bytes()) == oid
        payloads.append(total)
        bindings.append(binding)
        executions.append(len(executions) + 1)

    snapshot("A", "1", "helferA")
    snapshot("A", "1", "helferA")
    wanted = digest(content["helferB"])
    for damaged in [content["helferB"][:1024], b"C" * 2048]:
        good, sent, n = transfer(damaged, wanted, 2048)
        assert sent == n
        assert (
            not good
            and not (objects / wanted).exists()
            and (objects / digest(content["helferA"])).read_bytes()
            == content["helferA"]
        )
        transitions.append(n)
    snapshot("A", "2", "helferB")
    snapshot("B", "2", "helferB")
    for client, value in [("eins", "A"), ("zwei", "B")]:
        put(tmp / "versuche" / client / "gleich.txt", value)
    writes = [
        (tmp / "versuche" / c / "gleich.txt").read_text() for c in ["eins", "zwei"]
    ]
    assert (
        writes == ["A", "B"]
        and payloads == [6144, 0, 2048, 0]
        and len(set(bindings)) == 3
    )
    assert accepted[("A", "2", tuple(manifests[bindings[2]].items()))] != bindings[3]
    assert accepted[("B", "2", tuple(manifests[bindings[3]].items()))] != bindings[2]
    node = "tests/test_basis.py::test_rechnen"
    testids = [
        digest(
            json.dumps([src, manifests[b], "pytest", node, []], sort_keys=True).encode()
        )
        for src, b in zip(["A", "A", "A", "B"], bindings, strict=True)
    ]
    assert testids[0] == testids[1] and len(set(testids)) == 3
    return {
        "testidentitaeten": testids,
        "fremde_snapshotbindung_verworfen": True,
        "nutzbytes": payloads,
        "snapshotbindungen": bindings,
        "manifestanzahl": len(manifests),
        "neue_modellversuche": executions,
        "bytes_je_strom_sender_empfaenger": passes,
        "abgelehnte_laengen": transitions,
        "soll_laenge": 2048,
        "private_schreibdaten": writes,
    }


def plan_probes():
    cx = sqlite3.connect(":memory:")
    cx.execute("create table schaetzung(id integer primary key, rang integer)")
    cx.executemany("insert into schaetzung values(?,?)", ((n, n) for n in range(30000)))
    trace = []
    cx.set_trace_callback(trace.append)
    scores = dict(cx.execute("select id,rang from schaetzung"))
    heap = [(-s, n) for n, s in scores.items()]
    heapq.heapify(heap)
    cold = len(trace)
    scores[17] = 40000
    heapq.heappush(heap, (-40000, 17))
    del scores[29999]
    expected = sorted(scores, key=scores.get, reverse=True)[:2]
    trace.clear()
    selected = []
    while len(selected) < 2:
        rev, k = heapq.heappop(heap)
        if scores.get(k) == -rev:
            selected.append(k)
            del scores[k]
    assert selected == expected == [17, 29998] and cold == 1 and not trace

    def ready(when, deadline, generation, active):
        return when <= deadline and generation == active

    trials = [[9, 10, 1, 1], [11, 10, 1, 1], [11, 100, 1, 1], [9, 100, 1, 2]]
    accepted = [ready(*x) for x in trials]
    assert accepted == [True, False, True, False]

    def finish(busy, prep, tx, duration, ack):
        return busy + prep + tx + duration + ack

    ends = [finish(8, 0, 0, 2, 1), finish(0, 1, 1, 2, 1), finish(7, 1, 1, 2, 1)]
    assert ends == [11, 5, 12]

    def choose(active_work, active_end, learn_h1, cache_h2):
        if not active_work and not active_end:
            return None
        batch = "A" if active_work else "B"
        return [batch, "H1" if learn_h1 or not cache_h2 else "H2"]

    order = [
        choose(True, False, True, True),
        choose(True, False, False, True),
        choose(False, False, False, True),
        choose(False, True, False, True),
    ]
    assert order == [["A", "H1"], ["A", "H2"], None, ["B", "H2"]]

    def allocation(state, old_finish, new_finish, fenced):
        if state == "vorgemerkt" or (state == "freigabe_versandt" and fenced):
            return "neuer Slot" if new_finish < old_finish else "bisheriger Slot"
        return "gebunden"

    allocation_cases = [
        allocation(s, 11, n, f)
        for s, n, f in [
            ("vorgemerkt", 5, False),
            ("vorgemerkt", 12, False),
            ("freigabe_versandt", 5, False),
            ("freigabe_versandt", 5, True),
            ("laufend", 5, False),
        ]
    ]
    assert allocation_cases == [
        "neuer Slot",
        "bisheriger Slot",
        "gebunden",
        "neuer Slot",
        "gebunden",
    ]
    return {
        "vormerkung_langsamer_unbestaetigt_gezaeunt_laufend": allocation_cases,
        "aufgaben": 30000,
        "plan_select_kalt": cold,
        "sql_im_startpfad": len(trace),
        "starts": selected,
        "frist_und_generation": trials,
        "verbesserung_uebernommen": accepted,
        "abschluss_alt_frei_belegt": ends,
        "wahl_lernen_cache_fokus_endphase": order,
    }


def build_probes(tmp, spec, tool):
    profiles = re.search(r"```toml\n(\[profile\.release\][\s\S]*?)\n```", spec).group(1)
    parsed = tomllib.loads(profiles)["profile"]
    assert parsed == {
        "release": {
            "opt-level": 3,
            "lto": "thin",
            "codegen-units": 16,
            "incremental": False,
        },
        "release-max": {"inherits": "release", "lto": "fat", "codegen-units": 1},
    }
    work = tmp / "rustprojekt"
    put(
        work / "Cargo.toml",
        '[package]\nname="profilprobe"\nversion="0.1.0"\nedition="2021"\n'
        + profiles
        + "\n",
    )
    put(work / "src/main.rs", 'fn main() { println!("Gepruefter Stand"); }\n')
    libs = tmp / "libs"
    libs.mkdir()
    syslibs = Path("/usr/lib/x86_64-linux-gnu")
    (libs / "libgcc_s.so").symlink_to(syslibs / "libgcc_s.so.1")
    env = {k: v for k, v in os.environ.items() if not k.startswith(("RUST", "CARGO"))}
    args = [
        "-C",
        "linker=/usr/bin/ld",
        "-C",
        "linker-flavor=ld",
        "-L",
        f"native={libs}",
    ]
    for arg in [
        *(str(syslibs / n) for n in ["Scrt1.o", "crti.o", "crtn.o"]),
        "--dynamic-linker=/lib64/ld-linux-x86-64.so.2",
    ]:
        args += ["-C", "link-arg=" + arg]
    env.update(
        RUSTC=str(tool / "bin/rustc"),
        CARGO_HOME=str(tmp / "cargo-home"),
        CARGO_ENCODED_RUSTFLAGS="\x1f".join(args),
    )
    cargo = str(tool / "bin/cargo")
    run([cargo, "generate-lockfile", "--offline"], work, env)

    def build(target, overrides):
        result = run(
            [
                cargo,
                "build",
                "--locked",
                "--release",
                "-vv",
                "--message-format=json-render-diagnostics",
            ],
            work,
            {**env, "CARGO_TARGET_DIR": str(tmp / target), **overrides},
        )
        (artifact,) = [
            json.loads(line)["executable"]
            for line in result.stdout.splitlines()
            if json.loads(line).get("executable")
        ]
        verbose = next(
            line
            for line in result.stderr.splitlines()
            if "--crate-name profilprobe" in line
        )
        flags = {
            k: re.search(r"-C " + k + r"=([^\s\x27`]+)", verbose).group(1)
            for k in ["opt-level", "lto", "codegen-units"]
        }
        flags["incremental"] = "-C incremental=" in verbose
        return Path(artifact), flags

    binary, active = build("standard", {})
    _, wrong = build("gegenprobe", {"CARGO_PROFILE_RELEASE_CODEGEN_UNITS": "1"})
    assert active == {
        "opt-level": "3",
        "lto": "thin",
        "codegen-units": "16",
        "incremental": False,
    }
    assert wrong == {**active, "codegen-units": "1"}
    archive = tmp / "release.tar"
    with tarfile.open(archive, "w") as f:
        f.add(binary, arcname="bin/profilprobe")
    with tarfile.open(archive) as f:
        raw = f.extractfile("bin/profilprobe").read()
    measured = tmp / "gemessen"
    measured.write_bytes(raw)
    measured.chmod(0o700)
    assert run([str(measured)], tmp).stdout.strip() == "Gepruefter Stand"
    hashes = [digest(binary.read_bytes()), digest(raw), digest(measured.read_bytes())]
    assert len(set(hashes)) == 1 and digest(raw + b"X") != hashes[0]

    def permitted(reference, pairs, correct=True):
        tol = [median(abs(a - b) for a, b in series) for series in reference]
        diff = [median(c - r for c, r in series) for series in pairs]
        return correct and all(d <= t for d, t in zip(diff, tol)), tol, diff

    refs = [[(0, d) for d in [1, 2, 3, 2, 2]], [(0, d) for d in [0, 1, 1, 2, 2]]]
    good = [[(20, 18)] * 5, [(11, 10)] * 5]
    late = [[(4, 10)] * 5, [(13, 10)] * 5]
    perf = [permitted(refs, good), permitted(refs, late), permitted(refs, good, False)]
    assert [row[0] for row in perf] == [True, False, False]
    return {
        "cargo": run([cargo, "--version"], work, env).stdout.strip(),
        "rustc": run([str(tool / "bin/rustc"), "--version"], work, env).stdout.strip(),
        "wirksam_standard": active,
        "wirksam_gleichnamiger_gegenlauf": wrong,
        "digest_bau_paket_ausgefuehrt": hashes,
        "fremde_bytes_digest": digest(raw + b"X"),
        "wahlprofil_nur_gelesen": parsed["release-max"],
        "bibliothek_synthetische_messpaare": perf,
    }


def main():
    spec, p1, p2, tool, out = (Path(arg).resolve() for arg in sys.argv[1:])
    with tempfile.TemporaryDirectory(prefix="fachproben-", dir=out.parent) as tmpdir:
        tmp = Path(tmpdir)
        data = {
            "host": socket.gethostname().split(".")[0],
            "python": platform.python_version(),
            "verfahren": {
                "pytest": "Echte direkte Referenzläufe mit zwei installierten Pytest-Versionen und einem externen Fixture-Plugin.",
                "cache": "Dateisystemmodell mit echten Inhaltsbytes und atomarem Rename. Nutzbytes ohne SSH-Protokollkosten. Keine Zeitmessung.",
                "planung": "Kontrolliertes Orakel mit SQLite und RAM-Heap. Rechenbeispiele für Regeln und Fristen.",
                "build": "Echter Cargo-Standardbuild einer kleinen Rust-Referenz und Negativkontrolle mit einem wirksamen Override. Entscheidungsgrenzen für Leistung anhand synthetischer Zahlen.",
            },
            "programm_sha256": digest(Path(__file__).read_bytes()),
            "pytest": pytest_probes(tmp, [p1, p2]),
            "cache": cache_probes(tmp),
            "planung": plan_probes(),
            "build": build_probes(tmp, spec.read_text(), tool),
        }
        out.write_text(
            json.dumps(data, ensure_ascii=False, indent=2, sort_keys=True) + "\n"
        )


if __name__ == "__main__":
    main()
