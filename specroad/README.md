# ShardPacer mit SpecRoad

[Produktspezifikation als HTML](generated/ShardPacer.html) · [Implementierungsplan als HTML](generated/ShardPacer-Implementierungsplan.html) · [Spezifikation als Markdown](quellen/SPECIFICATION-r14.md)

Der aktive Entwurf verwendet das Projektkürzel `SP`. Die Kurznummer führt im Fließtext zur einzelnen Anforderung mit ihrem Wortlaut, den zugehörigen Abnahmefällen und dem verantwortlichen Implementierungsschritt. In der Leseansicht lassen sich zum Beispiel der [aktive Testaufruf](generated/ShardPacer.html#sp-01), die [SQLite-3-Datenbank](generated/ShardPacer.html#sp-02-01), die [SSH-Hostschlüsselprüfung](generated/ShardPacer.html#sp-02-03) und die [Kopiengrenze je Host](generated/ShardPacer.html#sp-12) direkt öffnen.

## Aufbau des Projekts

Ein Batch ist ein einzelner Testauftrag mit eigener, live änderbarer Priorität. Seine Codequelle wird bei der Einreichung angegeben. In der Endphase starten freie Runner bereits Tests des nächsten Auftrags. Laufzeiten werden über wiederkehrende Batches erlernt. Jede Änderung am eingereichten Code ergibt eine neue Testidentität. [Priorität je Batch](generated/ShardPacer.html#sp-01-02)

140 Anforderungen sind sieben fachlichen Bereichen zugeordnet. Die früheren Kurznummern SP-01 bis SP-17 bezeichnen jetzt jeweils eine konkrete Kernregel ihres Themas. Weitere eigenständig prüfbare Regeln tragen Nummern wie SP-02.01. Die sieben Bereiche sind native SpecRoad-Fähigkeiten und Dokumentabschnitte. Jede Anforderung verweist über `refines` auf ihren Bereich. Bei einer fachlichen Verfeinerung verweist sie zusätzlich auf die übergeordnete Anforderung.

Das Dokument enthält 46 Abschnitte. Der erzählende Text, Beispiele, Tabellen und Pseudocode bleiben neben den verbindlichen Regeln lesbar. Die 89 geplanten Abnahmefälle sind über 294 Beziehungen vom Typ `verified_by` zugeordnet. Ein Abnahmefall kann mehrere Regeln prüfen. AK-80 prüft den vorgezogenen Start des nächsten Batches. AK-81 prüft die Identität über Batches und bei Codeänderungen. [AK-82](generated/ShardPacer.html#ak-82) prüft, dass ein über die CLI neu aufgenommener Runner einen wartenden Test des laufenden Batches übernimmt. [AK-83 bis AK-86](generated/ShardPacer.html#ak-83) prüfen unveränderte Pytest-Repositories, Standardverteilung, gemeinsame Aufrufe und die optionale Gruppeneingabe. Die fünf ergänzten Abnahmefälle AK-75 bis AK-79 machen die Nachweise für SSH, SQLite, Disk, historische Messdaten und die Planungswerte im Speicher ausdrücklich.

[AK-87](generated/ShardPacer.html#ak-87) prüft den JSON-Lines-Austausch mit dem Pytest-Adapter nach einer unterbrochenen Nachricht oder einem verlorenen ACK. [AK-88](generated/ShardPacer.html#ak-88) prüft eine Pytest-Sitzung über mehrere Transportblöcke. [AK-89](generated/ShardPacer.html#ak-89) prüft die Nachforderung bei einer Verlangsamung und die nächste Startfreigabe nach einem Prioritätswechsel. [Messbericht zur Batchlaufzeit](../phase0/ergebnisse/20261208-batchlaufzeit/Auswertung.html)

Der eine Implementierungsplan enthält 15 Arbeitsschritte mit je drei W/R/C-Teilen. W liefert den ersten funktionsfähigen Stand. R prüft Korrektheit, Grenzfälle und Wiederanlauf. C bereinigt die Umsetzung und wiederholt die W- und R-Abnahmen. Für jeden Abnahmefall ist genau ein R-Teil verantwortlich. Die 45 Teilaufgaben sind offen. [Nativer Plan](spec/implementation-plans/SP-IPLAN-17MFV9QNPAKVNRVN2HM4K2BPG2.md)

SpecRoad hat die Fassung r14 mit 539 Artefakten im strengen Modus ohne Diagnosen geprüft. Alle 140 Anforderungen sind mit aktuellen Verweisen im Implementierungsplan abgedeckt. Die Produktabnahme ist im Implementierungsplan vorgesehen.

## Entscheidungen und Quellen

Alle fünf Implementierungsentscheidungen sind getroffen. Server und Adapter verwenden [versionierte JSON Lines](generated/ShardPacer.html#sp-03-15). Der Server verwendet [SQLite 3](generated/ShardPacer.html#sp-02-01). Ein gemeinsamer Vergleichstest genügt für den [mittleren Hostfaktor](generated/ShardPacer.html#sp-09-06). Die lokale Planverbesserung hat ein [einstellbares Budget von standardmäßig 10 ms](generated/ShardPacer.html#sp-10-04). Der Monitor zeigt [eine voraussichtliche Endzeit ohne Spanne](generated/ShardPacer.html#sp-13-08). Die Produktabnahmen stehen in 01.R, 05.R, 09.R, 10.R und 12.R.

Die aktuelle vollständige Quellfassung liegt im SpecRoad-Projekt. Sie berücksichtigt die acht im Gmail-Verlauf gefundenen versandten Fassungen, die lokalen Entscheidungen und die Messgrundlage. [Quellfassung r14](quellen/SPECIFICATION-r14.md) · [Studienbeschreibung](../ShardPacer_Machbarkeitsstudie_Beschreibung.md) · [Ergebnisse](../ShardPacer_Machbarkeitsstudie_Ergebnisse.md) · [Messharness](../phase0/README.md)

## Herkunft der IDs

Der Projektname und die Projekt-UUID sind erhalten. Im aktiven Entwurf tragen alle Artefakt-IDs und alle Planverweise das Präfix SP. Bestehende Artefakte sind an ihrem unveränderten 26-stelligen Schlüssel zu erkennen. Frühere HTML-Sprungziele für übernommene Artefakte führen weiterhin zum entsprechenden Eintrag. Neue Regeln erhalten eigene Schlüssel.

Die letzte Fassung mit SR-Präfix einschließlich des nativen Modells, der historischen Dateipfade und der damaligen Exporte ist als Archiv verfügbar. Frühere Prüfberichte beschreiben jeweils den damaligen Stand. [SR-Projekt vor dem Präfixwechsel](historie/ShardPacer-SR-r5.tar.gz) · [Frühere Konsistenzprüfung](generated/Konsistenzpruefung-2026-12-06.md) · [Früherer Planungsabgleich](generated/Schluessigkeitspruefung.md) · [Erster Vorschlag](vorschlaege/ShardPacer.json) · [Ausgangsprojekt für diesen Vorschlag](basis/specroad.json)

## Lesen, prüfen und erneut exportieren

Änderungen an der Spezifikation erfolgen direkt auf dem Git-Branch `dev` im ShardPacer-Repository. Zum Prüfen und Exportieren wird der Befehl `specroad` benötigt. Die folgenden Befehle beginnen im Projektstamm. Der Plan stammt aus dem nativen JSON-Export. Die HTML-Leseansicht übernimmt das gerenderte SpecRoad-Dokument und ergänzt kurze Sprungziele, einen Themenindex sowie Links zwischen Regel, Abnahme und Plan. Der unveränderte native Markdown-Export steht in [generated/ShardPacer.md](generated/ShardPacer.md).

```bash
cd specroad

specroad validate --project . --strict
specroad query --project . --type requirement --select /display_id --select /title --sort /display_id:asc
specroad trace --project . --direction out --depth 1 SP-REQ-7N0Y3HXPFRJBWTF0P3Z687ZZFG
specroad plan coverage --project . SP-IPLAN-17MFV9QNPAKVNRVN2HM4K2BPG2
specroad plan progress --project . SP-IPLAN-17MFV9QNPAKVNRVN2HM4K2BPG2
specroad query --project . --type issue --select /display_id --select /issue_status --sort /display_id:asc

sr_export=$(mktemp -d)
specroad render --project . SP-DOC-7Y83HF8RKFKTQ5B7GM467H5GNF --output-format html --format json > "$sr_export/dokument.json"
specroad render --project . --plan SP-IPLAN-17MFV9QNPAKVNRVN2HM4K2BPG2 --output-format json --output-root "$sr_export" --output plan.json
python3 -c 'import json, pathlib, sys; p=pathlib.Path(sys.argv[1]); (p/"dokument.html").write_bytes(json.loads((p/"dokument.json").read_bytes())["result"]["rendered"]["utf8"].encode())' "$sr_export"
python3 lesefassung.py "$sr_export/dokument.html" "$sr_export/plan.json"
```

## Erfahrungen bei der ursprünglichen Übernahme

- Die Hilfe beschreibt Eingaben, Seiteneffekte und Exitcodes pro Befehl. Die JSON-Ausgabe macht die Ergebnisse prüfbar. Besonders bei `trace` lässt sich damit eine fachliche Frage bis zu den konkreten Abnahmekriterien verfolgen.
- `import plan` bietet CSV, NDJSON, ReqIF und ReqIFZ an. Für das bestehende Markdown habe ich Abschnitte, Tabellen und Anforderungen über das Python-Modell von SpecRoad aufgebaut. Alle fünf Tabellen und fünf Codeblöcke sind übertragen. Zehn ursprüngliche Markdown-Links erscheinen im nativen Fließtext als Beschriftung mit Zielpfad.
- `validate --strict` prüft das geladene Modell. `proposal validate` prüft die Struktur und Anwendbarkeit des Vorschlags. `proposal check` vergleicht zusätzlich Ausgangs- und Zielmodell, prüft Auswirkungen und rendert das Hauptdokument. Der vollständige Vergleich lief auf dem Testhost ohne sudo in 3 Minuten und 26 Sekunden. Der Änderungsbericht enthält 616 Hinweise auf insgesamt 308 noch ausstehende Beziehungsreviews.
- Bei `project inspect` lieferte die Standard-CLI das korrekte Inventar und meldete für drei erforderliche Prüfschritte `VALIDATION_UNAVAILABLE` (Exitcode 5). Die oben gezeigten Abfragen und `validate --strict` liefen vollständig durch. Zum Registrieren eines Vorschlags verlangt `proposal create` eine vom ausführenden Host bereitgestellte Schreibberechtigung. Der exportierte Entwurf lässt sich unmittelbar mit `proposal validate` und `proposal check` prüfen.
