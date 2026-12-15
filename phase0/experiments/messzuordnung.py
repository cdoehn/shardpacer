"""Liest die Phase-0-Originalbelege erneut und gibt die Befunde je Studienabnahme aus."""
import csv
import gzip
import hashlib
import io
import json
import math
from pathlib import Path
import re
from statistics import median, quantiles
import tarfile


ROOT = Path(__file__).resolve().parents[1]
MAIN = "results/20261205-4e31b7/"
BATCH = "results/20261208-batchlaufzeit/messbelege.tar.gz"
PRE = "results/20261209-vorabmessungen/messbelege.tar.gz"
REPORT = "ShardPacer_Machbarkeitsstudie_Ergebnisse.md"
ARCHIVE = MAIN + "elitedesk.tar.gz"


def number(value, places=0):
    return f"{value:,.{places}f}".translate(str.maketrans(",.", ".,"))


def require(condition, message):
    if not condition:
        raise ValueError(message)


def csv_rows(name):
    with (ROOT / name).open(newline="", encoding="utf-8") as stream:
        return list(csv.DictReader(stream))


def json_rows(archive, member):
    with archive.extractfile(member) as stream:
        return [json.loads(line) for line in stream]


def observation(summary, sources, members, values, limit, result="passed"):
    return dict(zusammenfassung=summary, quellen=sources, archivmitglieder=members,
                messwerte=values, aussagegrenze=limit, ergebnis=result)


def evaluate():
    variants = csv_rows(MAIN + "varianten.csv")
    pairs = csv_rows(MAIN + "paarvergleiche.csv")
    register = csv_rows(MAIN + "versuchsregister.csv")
    original = json.loads((ROOT / MAIN / "pruefung.json").read_bytes())
    report = (ROOT / REPORT).read_text()
    verified_archives = []
    for line in (ROOT / MAIN / "SHA256SUMS").read_text().splitlines():
        digest, name = line.split()
        require(hashlib.sha256((ROOT / MAIN / name).read_bytes()).hexdigest() == digest, name)
        verified_archives.append(MAIN + name)
    require(len(verified_archives) == 3, "Drei Originalarchive erwartet")
    with tarfile.open(ROOT / ARCHIVE) as archive:
        batches = json_rows(archive, "raw/batches.jsonl")
        extra = json_rows(archive, "raw/extra.jsonl")
        binary_hash = archive.extractfile("raw/pacer.sha256").read().decode().split()[0]
        compiler = archive.extractfile("raw/rust-version.txt").read().decode().strip()
    with tarfile.open(ROOT / BATCH) as archive:
        checks = json.load(archive.extractfile("verification.json"))
        evidence = json.load(archive.extractfile("evidence.json"))
        inputs = json.load(archive.extractfile("inputs.json"))
        later_runs = json_rows(archive, "runs.jsonl")
    selection = [r for r in batches if r["case"] == "real-session" and r["variant"] in {"g1", "g20"}]
    require(len(selection) == 10 and {r["tests"] for r in selection} == {57}, "Testauswahl real-session")
    require(len({(r["node_hash"], r["useful_outcomes"]) for r in selection}) == 1, "Identität und Ausgänge")
    matrix = report.split("## Messvergleich der 24 Maßnahmen", 1)[1].split("\n\n", 2)[1]
    require([int(i) for i in re.findall(r"^\| (\d+) \|", matrix, re.M)] == list(range(1, 25)), "24 Maßnahmen")
    require(checks["integrity_check"] == evidence["reopened_integrity_check"] == "ok", "SQLite-Wiederanlauf")
    require((checks["batches"], checks["results"], checks["verified_artifacts"], checks["verified_bytes"]) ==
            (len(later_runs), evidence["attempts"], evidence["verified_files"], evidence["verified_bytes"]), "Quittungen")
    cases = {}
    cases["MS-AK-01"] = observation(
        f"24 Maßnahmen sind im Bericht aufgeschlüsselt. Die Hauptprüfung zählt {number(original['batches_mit_wiedergeprueften_quittungen'])} quittierte Batches mit {number(original['logische_testabschluesse_dieser_batches'])} Abschlüssen. Die ergänzende Dateiprüfung bestätigt {number(checks['verified_artifacts'])} Artefakte mit {number(checks['verified_bytes'])} Bytes.",
        [REPORT, "README.md", "experiments/reproduce.sh", MAIN+"paarvergleiche.csv", MAIN+"pruefung.json", MAIN+"SHA256SUMS", *verified_archives, BATCH],
        ["raw/batches.jsonl", "evidence.json", "verification.json", "runs.jsonl"],
        {"vergleichszellen": len(pairs), "quittierte_batches": original["batches_mit_wiedergeprueften_quittungen"],
         "logische_abschluesse": original["logische_testabschluesse_dieser_batches"], "ergaenzung": checks,
         "beispiel_laeufe": [r["label"] for r in selection], "node_sha256": selection[0]["node_hash"],
         "ergebnis_sha256": selection[0]["useful_outcomes"]},
        "Die Zahlen stammen aus zwei getrennten Kampagnen. Vergleichbarkeit und Fixture-Grenzen sind je Maßnahme im Bericht angegeben.")
    series = {}
    for row in register:
        series.setdefault(row["reihe"], set()).add(row["variante"])
    require({"one","three"} <= series["topology"] and {"w1","w12"} <= series["real-workers"], "Topologie und Slots")
    require({"short-session","heavy-long","heavy-sync","workspace-large","capacity","calibration"} <= set(series), "Workloads")
    focus = [r for r in extra if r.get("family") == "focus" and r["variant"] == "demotion"]
    require(len(focus) == 5, "Fünf Fokusläufe")
    expected = {"add A A2":"A1 1", "add B B1":"A1 1", "priority B 2":"B1 2", "priority B -1":"A1 3", "done A1":"A2 4"}
    for row in focus:
        observed = {e["request"]:e["response"] for e in row["events"]}
        require(all(observed[k] == v for k,v in expected.items()), "Fokuswechsel und Gleichstand")
    observations = sum(int(r["messzeilen"]) for r in register)
    require(observations == original["messzeilen_im_register"], "Registersumme")
    cases["MS-AK-02"] = observation(
        f"{observations:,} Einzelbeobachtungen in {len(register)} Registerzeilen auf drei Hosts. Fünf Ereignisfolgen belegen Gleichstand, Prioritätswechsel und Rückkehr zum wartenden Auftrag.".replace(",", "."),
        [MAIN+"versuchsregister.csv", MAIN+"pruefung.json", ARCHIVE, "experiments/followthrough.py", REPORT],
        ["raw/batches.jsonl", "raw/extra.jsonl"],
        {"hosts":sorted({r["host"] for r in register}), "workloads":sorted(series), "worker_varianten":sorted(series["real-workers"]),
         "topologien":sorted(series["topology"]), "fokus_wiederholungen":[r["rep"] for r in focus]},
        "Die physischen Hosts sind baugleich. Abweichende CPU-Kapazitäten wurden kontrolliert begrenzt.")
    measured = {}
    for variant in ("g1", "g20"):
        group = [r for r in selection if r["variant"] == variant]
        require(sorted(r["rep"] for r in group) == list(range(1, 6)), variant)
        times = [r["ack_s"] for r in group]
        stats = {"min":min(times), "median":median(times), "p95_linear":quantiles(times, n=100, method="inclusive")[94], "max":max(times)}
        published = next(r for r in variants if (r["reihe"],r["variante"],r["metrik"]) == ("real-session",variant,"ack_s"))
        require(all(math.isclose(float(published[k]),v,abs_tol=1e-8) for k,v in stats.items()), "Quittungszeiten "+variant)
        measured[variant] = {"laeufe":[r["label"] for r in group], "ack_s":times, **stats}
    cases["MS-AK-03"] = observation(
        f"Für dieselben 57 Tests ergeben fünf vollständige Wiederholungen je Variante {number(measured['g1']['median'], 3)} s Median mit Einzelstarts und {number(measured['g20']['median'], 3)} s mit 20er-Gruppen. Median, p95 und Extremwerte stimmen mit der veröffentlichten Tabelle überein.",
        [ARCHIVE, MAIN+"varianten.csv", MAIN+"paarvergleiche.csv", REPORT, "README.md", BATCH],
        ["raw/batches.jsonl", "raw/pacer.sha256", "raw/rust-version.txt", "inputs.json"],
        {"laufreihenfolge":[r["label"] for r in sorted(selection,key=lambda r:r["time_utc"])], "statistik_sekunden":measured,
         "node_sha256":selection[0]["node_hash"], "messprogramm_sha256":binary_hash, "compiler":compiler,
         "specroad_revision":inputs["specroad"], "laufparameter":{r["variant"]:r["options"] for r in selection}},
        "p95 ist bei fünf Wiederholungen deskriptiv. Paarweise Einzelwerte, Warm-up-Regel und Begründungen reduzierter Vergleiche stehen im Bericht.")
    profiles = re.findall(r"^\| ([^|]+?) \|", report.split("## Engpässe und sieben Profiling-Bereiche",1)[1].split("Die leichte Instrumentierung",1)[0], re.M)[1:]
    require(len(profiles) == 7, "Sieben Profilbereiche")
    metrics = {r["metrik"] for r in variants}
    require({"ack_s","slot_s","ack_spread_s","cpu_s","wall_p95_ns","wall_p99_ns","commits_s"} <= metrics, "Profilkennzahlen")
    with tarfile.open(ROOT / PRE) as archive:
        dispatch = next(r for r in json_rows(archive,"dispatch.jsonl") if r["tag"] == "D000")
        with archive.extractfile("dispatch-events.csv.gz") as payload, gzip.GzipFile(fileobj=payload) as compressed, io.TextIOWrapper(compressed) as stream:
            events = [r for r in csv.DictReader(stream) if r["run"] == dispatch["tag"]]
        comparison = json.load(archive.extractfile("pruefung.json"))
    require(len(events) == dispatch["n"] == len({r["id"] for r in events}), "Anzahl eindeutiger Dispatch-Ereignisse")
    require(all(int(r["eligible_us"]) <= int(r["start_us"]) <= int(r["ack_us"]) for r in events), "Ereignisreihenfolge")
    delays = sorted(int(r["start_us"])-int(r["eligible_us"]) for r in events)
    for pct in (50,95,99):
        require(dispatch[f"p{pct}_us"] in (delays[(len(delays)-1)*pct//100],delays[len(delays)*pct//100]), f"p{pct}")
    require(max(int(r["ack_us"]) for r in events) == dispatch["lastack_us"], "Letztes ACK")
    require((dispatch["lastack_us"]-dispatch["admit_us"]) / 1e6 == dispatch["batch_s"], "Gemessene Wanduhrdauer")
    cases["MS-AK-04"] = observation(
        f"Der Bericht ordnet Messreihen sieben Profilbereichen zu. In D000 liegen bei {number(len(events))} Freigaben Median, p95 und p99 bei {number(dispatch['p50_us'])}, {number(dispatch['p95_us'])} und {number(dispatch['p99_us'])} µs.",
        [REPORT, MAIN+"varianten.csv", PRE, ARCHIVE], ["dispatch-events.csv.gz","dispatch.jsonl","pruefung.json","raw/batches.jsonl"],
        {"profilbereiche":profiles, "lauf":"D000", "freigaben":len(events), "latenz_us":{x:dispatch[x] for x in ("p50_us","p95_us","p99_us")}, "kampagne":comparison},
        "D000 misst den instrumentierten Dispatch-Pfad. Reale Pytest-Läufe, Profilaufwand und Testumgebungen sind gesondert ausgewiesen.")
    cases["MS-AK-05"] = observation(
        f"Für D000 ergeben das letzte ACK bei {number(dispatch['lastack_us'])} µs und die Aufnahme bei {number(dispatch['admit_us'])} µs eine Batchdauer von {number(dispatch['batch_s'], 6)} s. Der ergänzende Lauf bestätigt dauerhafte Artefakte. Die vollständige Korrelation ist offen.",
        [PRE, BATCH, ARCHIVE], ["dispatch-events.csv.gz","dispatch.jsonl","verification.json","runs.jsonl","raw/batches.jsonl"],
        {"lauf":"D000", "aufgenommen_us":dispatch["admit_us"], "letztes_ack_us":dispatch["lastack_us"], "dauer_s":dispatch["batch_s"],
         "dispatch_spalten":list(events[0]), "sqlite_integritaet":checks["integrity_check"]},
        "Die zugeordneten Spuren weisen keine gemeinsame Ereigniskette mit Snapshot-, Versuchs-, Worker- und Block-ID bis zum dauerhaften Pflicht-ACK samt separaten späten Lern-ACKs und Slotfreigaben nach.", "inconclusive")
    return cases


if __name__ == "__main__":
    print(json.dumps(evaluate(), indent=2, ensure_ascii=False))
