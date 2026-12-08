# Schlüssigkeitsprüfung von ShardPacer

Am 5. Dezember 2026 wurden die Produktspezifikation und ihr einziger nativer W/R/C-Plan mit dem aktuellen SpecRoad-Arbeitsbaum aus `specroad-apply` auf `elitedesk2` ohne sudo geprüft. Im überarbeiteten Entwurf deckt der Plan alle 17 Anforderungen ab. Jeder der 74 Abnahmefälle hat genau einen verantwortlichen R-Teil, der die dafür benötigten Arbeitsschritte erreichen kann. 01.W kann beginnen. Die 45 Teilaufgaben und die Produktabnahmen stehen offen. [Spezifikation](../../SPECIFICATION.md) · [Nativer Implementierungsplan](../spec/implementation-plans/SR-IPLAN-17MFV9QNPAKVNRVN2HM4K2BPG2.md)

## Fachliche Befunde und Entscheidungen

| Thema | Verbindliches Verhalten | Abnahme |
|---|---|---|
| Batch-Abschluss | Letztes verwertbares Pflichtresultat, bestätigter Abbruch und endgültiger Infrastrukturfehler erhalten eine eindeutige serverseitige Reihenfolge. Derselbe gespeicherte Endzustand gilt nach Neustart und erneutem Warten. Ausstehende Versuchsdaten werden weiterhin quittiert. Vorübergehende Blockade und ein lokaler Verbindungsfehler verändern den Batch-Endzustand nicht. | AK-52, AK-53, AK-74 |
| Leere Testauswahl | Eine vollständig gelesene leere Liste und eine erfolgreich ermittelte leere Suite werden vor der Annahme mit Exitcode 2 abgewiesen. So kann weder ein leerer CI-Lauf als Erfolg durchgehen noch ein Batch auf sein erstes Ergebnis warten. | AK-72 |
| Wiederbelegter Slot | Freigaben beziehen sich auf Host, Slot und die aktuelle Belegungs-ID. Eine verspätete Bestätigung für den früheren Versuch A lässt den inzwischen laufenden Versuch B auf seinem Slot. | AK-15 |
| Gemeinsame Pytest-Session | Einzelergebnisse erhalten getrennte ACKs. Der Slot wird nach dem letzten erforderlichen ACK, dem Fixture-Abbau und geprüftem Cleanup frei. Ein Teardown-Fehler muss wie in der Referenzausführung zugeordnet werden. Ein zwingend unteilbarer Verbund braucht einen geeigneten Runner. | AK-23, AK-25 |
| Unbestimmte Endzeit | Fehlt eine berechenbare Restdauer, liefert der Dienst für beide Zeitfelder `null` samt Wartegrund. Sobald Kapazität und Messdaten eine Prognose erlauben, zeigt der Monitor wieder Uhrzeit und Restdauer. | AK-07, AK-31 |

Für den frühen Runner-Durchstich verlangt 03.W einen Nachweis der auf dem EliteDesk verfügbaren Schreibisolation einschließlich Kindprozessen. Die Machbarkeitsstudie dokumentiert Grenzen bei unprivilegierten Mounts. Der Nachweis der tatsächlichen Produktisolation bleibt Teil der Implementierung. [Machbarkeitsstudie](../../ShardPacer_Machbarkeitsstudie_Ergebnisse.md)

## Reihenfolge der Abnahmen

Für jedes Prüforakel wurden die benötigten Produktfunktionen aus seinem Wortlaut bestimmt und mit den transitiven Voraussetzungen seines R-Teils im nativen Plan verglichen. Im Ausgangsplan lagen bei 22 Kriterien Funktionen außerhalb dieser Abhängigkeitskette. 21 Abnahmen wurden verlegt. Bei AK-45 bleibt 08.R zuständig und erhält zusätzlich 07.C als Voraussetzung, damit der Test mit aktiviertem Projektbytecode laufen kann. Nach der Änderung erreicht jede Abnahme alle für sie geprüften Voraussetzungen.

| Zuständiger R-Teil | Früherer R-Teil und verschobene Kriterien | Grund |
|---|---|---|
| 05.R | 03.R → AK-11, AK-12, AK-15 | Echter Pytest-Lauf, dauerhafte Einzelbestätigung und Wiederanlauf stehen gemeinsam bereit. |
| 07.R | 03.R → AK-13<br>04.R → AK-51 | Die geprüfte Umgebung und der persistente Projektbytecode stehen gemeinsam bereit. |
| 08.R | 01.R → AK-26<br>04.R → AK-48<br>05.R → AK-23 | Fixture-Lebenszyklus, Übertragungsblock und Einzelbestätigung lassen sich am selben realen Lauf beobachten. |
| 10.R | 02.R → AK-56, AK-57, AK-58<br>05.R → AK-06<br>09.R → AK-62 | Fokuswechsel, Lernarbeit, Vorpuffer, begrenzter Rücktransport und Ready-Queue lassen sich gemeinsam prüfen. |
| 11.R | 02.R → AK-54<br>03.R → AK-09 | Neben regulären und lernenden Versuchen können jetzt echte Kopien um Slots und Startfreigaben konkurrieren. |
| 12.R | 01.R → AK-08<br>03.R → AK-39<br>08.R → AK-31 | Die Auswirkungen auf Monitor, Messqualität, Wartegründe und Endzeitprognose sind beobachtbar. |
| 14.R | 02.R → AK-71, AK-72<br>12.R → AK-63 | Die öffentliche CLI kann die Dienstfunktion über Datei, Standardeingabe, Wiederholung und Statusabfrage nachweisen. |

Die frühen W- und R-Teile prüfen weiterhin ihre eigenen Ergebnisse. Beispielsweise nimmt der Dienst in 02.W zwei Listen mit je 30.000 Node-IDs entgegen. In 14.R wiederholt ein Skript die Einreichung über die öffentliche CLI, liest beide Auswahlen zurück und prüft die Identitäten einschließlich Leerzeichen.

## Ausgeführte SpecRoad-Prüfungen

Die **35 fachlichen CLI-Aufrufe** umfassen den Ausgangsstand, zwei Zwischenstände und den abschließenden Stand. Die neun gezielten Einzelabfragen sind in der Tabelle enthalten. Hilfeaufrufe und die direkte Arbeit mit SpecRoads Python-Modell liegen außerhalb dieser Zählung.

| Befehl | Aufrufe | Zweck und Ergebnis im abschließenden Stand |
|---|---:|---|
| `validate --strict` | 4 | Alle 239 Artefakte geprüft, keine Diagnose. |
| `lint` | 4 | Keine Fehler oder Warnungen. Der Hinweis SRV182 meldet für de-DE fehlende sprachliche Prüfungen einschließlich Widerspruchserkennung. Die fachlichen Aussagen wurden anhand von Text, Pseudocode und Testorakeln abgeglichen. |
| `plan coverage` | 4 | 17 von 17 Anforderungen vollständig und aktuell eingeplant. |
| `plan progress` | 5 | 0 von 45 W/R/C-Teilaufgaben erledigt. Einzelabfrage für 01.W ergibt startbereit. |
| `trace` | 11 | Verknüpfungen zu Quelle und Abnahmefällen nachverfolgt. Die gezielten Abfragen betrafen SP-03, SP-07, SP-08, SP-11, SP-12, SP-13 und SP-15. |
| `query --type implementation_plan` | 1 | Genau ein nativer Implementierungsplan. |
| `render` | 6 | Je drei HTML- und Markdown-Exporte. Die verlinkten Lesefassungen stammen aus dem letzten Prüflauf. |

Der gesonderte Abgleich mit SpecRoads Python-Modell prüfte alle 74 Testorakel wortgleich gegen die nummerierten Kriterien, die genau einmalige Zuständigkeit, den jeweiligen Anforderungsbezug und den zyklenfreien Voraussetzungengraphen. Die 120 `verified_by`-Beziehungen verbinden die Anforderungen mit den geplanten Abnahmen. Die aktuellen und historischen Quellenverweise wurden anhand von Zeilenbereichen und SHA-256 geprüft. [HTML-Fassung](ShardPacer.html) · [Markdown-Fassung](ShardPacer.md) · [Aktuelle Quellfassung](../quellen/SPECIFICATION-r2.md)

## Identität des geprüften Stands

| Gegenstand | Stand bzw. SHA-256 |
|---|---|
| SpecRoad Apply, Git-HEAD mit lokalem Arbeitsstand | `ff304e1e402502dbbbe2dc60125b613b3812cacd` |
| Ausgeführter SpecRoad-Quellbaum | `15ad2cd7396af9254fa6086923097c8aac3cab03520d24ee0079e30451395ab8` |
| Spezifikation im Projektstamm und aktuelle Quellfassung | `e07af85fb7ad3ea2838e92f2211db5d6f60af06285798116ae75051a4ea36e2b` |
| Nativer W/R/C-Plan | `d6394675ade78420d1ee67fb310b11f24b9795e994533a12b9bf1e09797256e7` |
| Modellwurzel beider SpecRoad-Exporte | `bd7c436a823e1060e4e1dc2f1bd99accccd97add7f077b2961cbb740b3c378ce` |
| HTML-Export | `37b88e8c0ed21018e0086995d476f466e83d767f2111104536158864d55d5ae7` |
| Markdown-Export | `128af73de43dd992571786b4ac14fbca1e70eb25ab0740370a215237c721342e` |

Der Fingerabdruck des ausführbaren Quellbaums berücksichtigt die Dateien unter `src/specroad` ohne Python-Bytecode. In sortierter Pfadreihenfolge gehen der relative Pfad ab `src`, ein Nullbyte und der binäre SHA-256 der Datei in den Gesamthash ein.
