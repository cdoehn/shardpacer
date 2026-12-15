"""Ergänzt im nativen SpecRoad-Export die lokalen Beleglinks aus der Studienquelle."""
from html import escape
import json
from pathlib import Path
import re
import sys


def main():
    project = Path(__file__).resolve().parent
    receipt = json.load(sys.stdin)
    if receipt["status"] != "success":
        raise SystemExit(receipt["diagnostics"])
    html = receipt["result"]["rendered"]["utf8"]
    source = (project / "sources/SPECIFICATION.md").read_text()
    evidence = source.split("## Ergebnisse und Belege\n", 1)[1]
    for name, path in re.findall(r"^- \[([^\]]+)\]\((\.\./\.\./[\w./-]+)\)$", evidence, re.M):
        label = escape(name)
        url = escape(path, quote=True)
        original = f"<p>{label} (<code>{url}</code>)</p>"
        if html.count(original) != 1:
            raise ValueError(f"Beleg fehlt im SpecRoad-Export: {name}")
        html = html.replace(original, f'<p><a href="{url}">{label}</a></p>')
    evaluation = json.loads((project / "messauswertung.json").read_bytes())
    state = evaluation["evaluated_subject"]["state_sha256"]
    seen = set()
    for path in sorted((project / "spec/evidence").glob("*.json")):
        record = json.loads(path.read_bytes())
        context = record.get("run_context") or {}
        if context.get("subject_state_sha256") != state:
            continue
        case_id = context.get("check_id", "")
        if not re.fullmatch(r"MS-AK-[0-9]{2}", case_id):
            continue
        if case_id in seen:
            raise ValueError(f"Doppelter Messnachweis für {case_id}")
        seen.add(case_id)
        contract, = [b["artifact_id"] for b in record["subjects"] if b["artifact_id"].startswith("MS-VER-")]
        marker = "<p><strong>" + case_id + " · "
        if html.count(marker) != 1:
            raise ValueError(f"Abnahmefall fehlt im Export: {case_id}")
        html = html.replace(marker, '<p id="' + case_id.lower() + '"><strong>' + case_id + ' · ', 1)
        end = html.index("</p>", html.index('id="' + case_id.lower() + '"')) + 4
        outcome = "belegt" if record["result"] == "passed" else "teilweise belegt"
        anchors = [
            ("Messnachweis · " + outcome, "../spec/evidence/" + path.name),
            ("Verifikationsvertrag", "../spec/verifications/" + contract + ".json"),
            ("Lauf- und Eingabemanifest", "../messauswertung.json"),
        ]
        for name in record["environment"]["quellen"]:
            anchors.append((name, "../../" + name))
        links = " · ".join(f'<a href="{escape(href, quote=True)}">{escape(label)}</a>' for label, href in anchors)
        html = html[:end] + "<p>" + links + "</p>" + html[end:]
    if seen != {run["check_id"] for run in evaluation["required_runs"]}:
        raise ValueError("Unvollständige Messnachweise für die aktuelle Auswertung")
    html = html.replace(
        "</head>",
        '<meta name="viewport" content="width=device-width, initial-scale=1">'
        '<style>body{overflow-wrap:anywhere}</style></head>',
        1,
    )
    output = project / "generated/Machbarkeitsstudie.html"
    output.parent.mkdir(exist_ok=True)
    output.write_text(html)


if __name__ == "__main__":
    main()
