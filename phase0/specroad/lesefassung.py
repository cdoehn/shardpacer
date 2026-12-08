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
    source = (project / "quellen/SPECIFICATION.md").read_text()
    evidence = source.split("## Ergebnisse und Belege\n", 1)[1]
    for name, path in re.findall(r"^- \[([^\]]+)\]\((\.\./\.\./[\w./-]+)\)$", evidence, re.M):
        label = escape(name)
        url = escape(path, quote=True)
        original = f"<p>{label} (<code>{url}</code>)</p>"
        if html.count(original) != 1:
            raise ValueError(f"Beleg fehlt im SpecRoad-Export: {name}")
        html = html.replace(original, f'<p><a href="{url}">{label}</a></p>')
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
