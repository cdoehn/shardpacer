# ShardPacer-Machbarkeitsstudie

Das eigenständige SpecRoad-Projekt mit dem Kürzel `MS` beschreibt die Versuche der Phase 0 und die Kriterien für ihre Auswertung. [Studienspezifikation als HTML](generated/Machbarkeitsstudie.html) · [Markdown mit Quellenlinks](sources/SPECIFICATION.md)

MS-AK-01 bis MS-AK-05 beschreiben, wie sich die Studienbelege prüfen lassen. Der Ergebnisbericht enthält die Entscheidungsmatrix zu 24 Maßnahmen und verlinkt auf die Rohdaten und die beiden ergänzenden Vergleiche. [Ergebnisbericht](../ShardPacer_Machbarkeitsstudie_Ergebnisse.md) · [Messharness](../README.md) · [Messdaten](../results/) · [Produktspezifikation](../../specroad/generated/ShardPacer.html)

| Studienanforderung | Gegenstand | Bisherige Produktnummer | Studiennachweis |
|---|---|---|---|
| MS-01 | Vergleich und Entscheidung | SP-16 | MS-AK-01 |
| MS-02 | Workloads und Topologien | SP-16.01 | MS-AK-02 |
| MS-03 | Versuchsbedingungen und Auswertung | SP-16.02 | MS-AK-03 |
| MS-04 | Phasenprofile und Kennzahlen | SP-16.03 | MS-AK-04 |
| MS-05 | Messpunkte und Korrelation | SP-16.04 | MS-AK-05 |

## Zuordnung der Messwerte

Jeder Studienfall verlinkt in der [Leseansicht](generated/Machbarkeitsstudie.html) seine eigene Verifikation, den datierten Messnachweis und die Originaldateien. Die übergeordnete Studienabnahme fasst dieselben fünf Nachweise zusammen und bleibt wegen MS-AK-05 offen. Die [Auswahl der Läufe mit SHA-256-Eingabemanifest](messauswertung.json) gehört zur nachträglichen Archivprüfung. Vier Fälle sind durch die zugeordneten Belege gedeckt. Bei MS-AK-05 sind das Messende und die Dauer belegt. Für die vollständige Korrelation über alle Kennungen und die Trennung später Lernbestätigungen fehlt ein durchgehender Nachweis.

Mit `python3 phase0/experiments/messzuordnung.py` aus dem Repository-Stamm lässt sich die Auswertung der gespeicherten Messreihen wiederholen. Die Ausgabe enthält je Abnahme Kennzahlen, Laufkennungen, Quellen und Aussagegrenzen.

## Mit SpecRoad prüfen und exportieren

Im Verzeichnis `phase0/specroad` ausführen. Die Leseansicht ergänzt den nativen HTML-Export um anklickbare Verweise auf den Ergebnisbericht und die Messdaten.

```bash
specroad validate --project . --strict --jobs 6
specroad render --project . MS-DOC-36TGN2SNMF0FW6KBGYC24NVW1H --output-format html --format json | python3 lesefassung.py
```
