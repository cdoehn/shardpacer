# ShardPacer · Wie ein Batch schneller fertig wird

**Messung vom 8. Dezember 2026.** Den größten wiederholbaren Gewinn brachte eine frische, batchgebundene Pytest-Sitzung je belegtem Slot, die mehr als ein Transportpaket abarbeiten darf. Bei 282 SpecRoad-Tests sank die Zeit mit dauerhafter Startfreigabe und Einzelbestätigung von **3,29 auf 1,57 Sekunden**. Der Vorteil blieb mit vorbereitetem Projektbytecode messbar. Die anschließende Wahl der Verteilung hängt davon ab, wie gut sich die Arbeit im Voraus vorhersagen lässt. [Alle Einzelmessungen](messwerte.csv)

## Paketgröße, Sitzungsdauer und Nachfordern

Zeiten in Sekunden bis zum letzten bestätigten Pflichtresultat. Jede Zelle ist der Median aus fünf Läufen. Alle vier Varianten führten dieselben Tests aus und bestätigten jedes Ergebnis dauerhaft.

| Testauswahl | Frischer Prozess je 24er-Paket | Eine Sitzung auf einem Runner | Feste Verteilung auf drei Runner nach Laufzeit | Drei Runner mit Nachschub nach Testanzahl |
|---|---:|---:|---:|---:|
| 12 kurze SpecRoad-Tests | 0,20 | 0,20 | 0,19 | 0,19 |
| 282 SpecRoad-Tests | 3,09 | 2,38 | 1,48 | 1,52 |
| Dieselben 282, ein Runner wird langsamer | 3,73 | 2,38 | 4,54 | 1,99 |
| 64 SpecRoad-Transaktionstests | 13,20 | 18,54 | 6,94 | 8,37 |
| 18 rechenintensive Tests | 5,56 | 5,56 | 1,95 | 2,02 |
| 66 gemischte Tests mit 12 MiB Pflichtartefakten | 0,70 | 0,90 | 0,50 | 0,60 |

Für den Vergleich wurde die 24er-Paketierung aus der früheren Machbarkeitsstudie erneut gemessen. Ein freier Slot übernimmt das nächste Paket in Einreichreihenfolge. Bei 282 Tests entstehen 12 Pytest-Starts. Bei 12 oder 18 Tests erhält ein einziger Slot das gesamte Paket. Die feste Drei-Runner-Variante verteilt zuvor die voraussichtlich längsten Tests auf den jeweils am frühesten verfügbaren Slot und startet auf jedem belegten Slot einmal Pytest. Bei den 18 CPU-Tests entsteht der große Gewinn durch die Verteilung auf drei Worker. Bei den zwölf kurzen Tests liegen Solo und die schnelleren verteilten Varianten nur Millisekunden auseinander. [Vergleichsvarianten im Versuchscode](versuchscode.tar.gz)

Die Sitzungsgrenze lässt sich vom bloßen Vorplanen trennen. Bei den 282 Tests brauchte die feste Verteilung mit weiterhin höchstens 24 Tests je Sitzung **3,61 s**, mit derselben Vorverteilung und durchgehenden Sitzungen **1,48 s**. Eine zusätzliche Gruppierung nach Quellmodul verringerte die über die Slots summierten Modul-Collections von 27 auf 9. Im gepaarten Zusatzvergleich sank die Zeit von **1,48 auf 1,17 s**. Bei den Transaktionstests kostete die Modulgruppierung 7,97 s gegenüber 6,94 s mit gleichmäßigerer Verteilung nach Laufzeit. [Einzelmessungen und Referenzdaten](messbelege.tar.gz)

## Welche Verteilung sich im Betrieb lohnt

In der folgenden Reihe erhielt jeder unabhängige Test unmittelbar vor dem Setup eine eigene, dauerhaft registrierte Startfreigabe über SSH. Ein Pflichtverbund erhielt die gemeinsame Freigabe am Gruppenanfang. Damit ist der Zeitvergleich näher am vorgesehenen Produktpfad.

| Testauswahl | 24er-Pakete | Feste Laufzeitverteilung | Nachfordern nach Anzahl |
|---|---:|---:|---:|
| 282 SpecRoad-Tests | 3,29 | 1,69 | 1,57 |
| Dieselben 282, ein Runner wird langsamer | 3,85 | 4,80 | 2,05 |

Bei der künstlichen Bremsung um 25 ms je Test auf einem Runner gewann das Nachfordern gegen die feste Vorverteilung in **allen fünf Paaren**. Es wurden ausschließlich noch unbegonnene Pflichtversuche zugeteilt. Der Gewinn entstand ohne Wiederholung oder Beschleunigungskopie. Für einen unbekannten Testplan wurde das Nachfordern auch in regulärer Collection-Reihenfolge ganz ohne frühere Einzellaufzeiten ausprobiert. Es erreichte bei den ungebremsten 282 Tests 1,44 s und bei den Transaktionen 7,13 s. [Messwerte](messwerte.csv)

In einer eigenen anschließenden Gegenprobe erhielten die Runner weiterhin einzelne Startfreigaben. Bei der festen Modulzuordnung wurden große Module aufgeteilt, sobald ihre erwartete Laufzeit den Zielanteil eines Runners überstieg. Beim dynamischen Nachfordern packte eine Variante bis zu 16 Einheiten nach Anzahl. Die andere verwendete die erwartete Restarbeit geteilt durch das Sechsfache der Slotzahl als Zeitrichtwert, mit mindestens 5 ms und höchstens 32 unabhängigen Tests pro Antwort. Eine lange unteilbare Einheit bekam ihr eigenes Paket. Das sind Versuchsparameter.

| Testauswahl | Feste Zuteilung nach Modul und Laufzeit | Nachfordern nach Anzahl | Nachfordern nach erwarteter Laufzeit |
|---|---:|---:|---:|
| 282 SpecRoad-Tests | 1,37 | 1,58 | 1,59 |
| Dieselben 282, ein Runner wird langsamer | 4,25 | 2,06 | 1,94 |
| 64 SpecRoad-Transaktionstests | 8,16 | 8,42 | 6,88 |

Bei den Transaktionen gewann die zeitbasierte Paketbildung in **allen fünf** direkten Vergleichen gegen die Zuteilung nach Stückzahl. Die gewöhnliche, feste Drei-Slot-Verteilung kam in dieser Reihe auf 7,03 s. Mit warmem Projektbytecode und denselben Startfreigaben lagen die 282 Tests bei **2,34 s** für 24er-Pakete, **1,22 s** für drei fest verteilte Sitzungen, **1,15 s** mit Modulgruppierung und **1,15 s** für zeitbasierte Nachforderung. Auf jedem Rechner lagen 1.202 vorbereitete Bytecodedateien. Das originale SpecRoad-`conftest.py` schaltet das Schreiben von Bytecode ab. Deshalb wurde der Cache vor der Zeitmessung auf einer eigenen Snapshot-Kopie vorbereitet. Ein regulärer Collection-Lauf mit dem originalen `conftest.py` bestätigte anschließend echte Cachetreffer für alle neun umgeschriebenen Testmodule. In den übrigen Reihen war das Schreiben neuer Projekt-Bytecodes deaktiviert. Installierte Paket- und Standardbibliotheks-Bytecodes standen zur Verfügung. [Bytecode-Beleg und Rohdaten](messbelege.tar.gz)

## Wie viele Maschinen helfen?

Bei identischer Verteilung, drei gleichzeitig laufenden Pytest-Prozessen, SSH sowie dauerhafter Start- und Ergebnisbestätigung beeinflusste auch die Platzierung die Zeit. Bei 282 SpecRoad-Tests erreichten drei Slots auf **einem Rechner 1,92 s**, je ein Slot auf **drei Rechnern 1,69 s**. Bei den CPU-Tests waren es 2,13 und 2,00 s, bei der Mischlast 0,63 und 0,60 s. Der große Sprung bei der CPU-Last entstand bereits durch parallele Worker. Für den zusätzlichen Hostnutzen zählen die tatsächliche Last und die Kapazität des jeweiligen Rechners. [Topologiemessungen](messwerte.csv)

Die Laufzeitdatenbank von SpecRoad erklärt, warum eine feste Testanzahl schlecht zur Arbeit passt. Von 5.570 vollständig erfolgreichen Versuchen auf den drei Studienrunnern in Lauf 798 brauchten **3.904 weniger als 100 ms**. Die **557 langsamsten Tests** verursachten **57,6 %** der summierten Setup-, Call- und Teardown-Zeit. Die Prozentwerte beschreiben aufsummierte Testzeit. Eine Prognose für die Gesamtdauer der parallelen Suite erfordert zusätzlich deren Slotbelegung und Sitzungskosten. [Datenbankauswertung und Herkunft](messbelege.tar.gz)

## Vorschlag für die Spezifikation

1. **Zuerst die Sitzungsgrenze präzisieren.** „Ein belegter Slot darf seine frische Pytest-Sitzung für weitere kompatible Tests desselben Batches und Snapshots über Transportblockgrenzen hinweg fortführen. Für jeden Einzelstart bzw. zwingenden Gruppenstart prüft der Server die aktuelle Freigabe. Der Adapter erhält Fixture-Lebensdauer, Schreibisolation, Einzelbestätigung und geprüften Cleanup.“ Die bestehende Freigabe für gemeinsame Sessions und die Regeln für Transportblöcke sind der geeignete Ort. [SP-03.08](../../../specroad/generated/ShardPacer.html#sp-03-08) · [SP-04.02](../../../specroad/generated/ShardPacer.html#sp-04-02)
2. **Den Restplan in erwarteter Zeit bemessen.** Bei gut bekannten Zeiten darf der Scheduler einen günstigen Laufzeitplan samt Modullokalität vorgeben. Weicht die tatsächliche Geschwindigkeit ab, sollen freie geeignete Runner unbegonnene Einheiten nachfordern können. Die erwartete Restdauer, die erneuten Start- und Collection-Kosten und die Kosten des Nachforderns bestimmen die Paketgröße. Ohne Daten bleibt die reguläre Verteilung mit kleinen, nachforderbaren Einheiten möglich. Die automatische Umschaltung zwischen beiden Strategien ist ein aus den Einzelvergleichen abgeleiteter Vorschlag. [SP-10.02](../../../specroad/generated/ShardPacer.html#sp-10-02) · [SP-10.06](../../../specroad/generated/ShardPacer.html#sp-10-06)
3. **Zwei Abnahmefälle machen den Unterschied prüfbar.** Ein Batch mit vielen kurzen kompatiblen Tests überquert mehrere Transportblockgrenzen. Die Prüfung zählt Pytest-Starts und vergleicht alle Resultate mit direktem Pytest. In einem zweiten Lauf wird ein Runner nach dem Start gebremst. Ein freier Runner übernimmt noch unbegonnene Arbeit, eine vorgegebene Gruppe bleibt zusammen und ein inzwischen höher priorisierter Batch erhält an der nächsten sicheren Grenze die gültige Startfreigabe. Die Abnahme erfasst die Zeit bis zur letzten dauerhaften Bestätigung. [Gruppenvertrag](../../../specroad/generated/ShardPacer.html#sp-03-13) · [Live-Freigabe](../../../specroad/generated/ShardPacer.html#sp-01-07)

Die Versuchsreihe umfasst **350 gemessene Batchläufe** und insgesamt **373 Batches** mit Referenz- und Gruppenkontrollen. Die erneut geöffnete SQLite-Datenbank enthielt **61.823 geprüfte Einzelergebnisse** und **258 Pflichtdateien** mit zusammen 516 MiB. Bei den 282er-Läufen stimmten zusätzlich alle **236 Subtest-Ausgänge** je Batch. [Einzelmessungen](messwerte.csv) · [Integritäts- und Rohbelege](messbelege.tar.gz)

## Was tatsächlich gemessen wurde

Der Python-Messprototyp verteilte vom ersten Studienrechner aus echte Pytest-Aufrufe über bestehende, schlüsselgeprüfte SSH-Verbindungen. Der Steuerungsserver des Produkts ist in Rust vorgesehen. Die Stoppuhr begann vor der Annahmebuchung und der Verteilung der bereits aufgelösten Auswahl. Sie endete, sobald der Server das letzte benötigte Einzelergebnis einschließlich aller Pflichtbytes in SQLite 3 dauerhaft gespeichert und sein ACK auf den SSH-Kanal geschrieben hatte. Bis zu 16 Einzelergebnisse konnten parallel auf ihre Bestätigung warten. Jede Bestätigung hatte eine eigene Transaktion mit WAL und `synchronous=FULL`. Auch die Zeit bis zur vollständigen Bereinigung aller Sessions ist pro Lauf erfasst. [Einzelmessungen](messwerte.csv)

Alle drei Rechner hatten einen Core i7-8700 mit sechs physischen Kernen. Python 3.14.4 und Pytest 9.2.0 liefen als gewöhnlicher Benutzer mit privaten Schreibbereichen auf ext4. Der Steuerungsrechner war zugleich Runner. Die Programme verwendeten einen warmen Snapshot, eine installierte Umgebung und bestehende SSH-Verbindungen. Start des frischen Python-Prozesses, Importe, erneute Collection der benötigten Module, Testausführung, Ergebnistransfer und dauerhafte Bestätigung lagen innerhalb der Messung. Die erstmalige Übertragung des Snapshots, Installation und Auflösung des Auftragsmanifests liegen davor. In der Verteilungsreihe hatte jeder Rechner einen freien Slot. In der Topologiereihe lagen dieselben drei Slots abwechselnd auf einem oder auf drei Rechnern. [Umgebung und Rohdaten](messbelege.tar.gz)

Die neun SpecRoad-Module und die zwei zusätzlichen Transaktionsmodule stammen aus Git-Stand `ff304e1e402502dbbbe2dc60125b613b3812cacd`. Die Tests liefen aus unveränderten Quellen. Alle Varianten verwendeten dasselbe Adapterprofil der Machbarkeitsstudie. Der konkurrierende SpecRoad-Verteiler, das automatische Laden externer Pytest-Plugins und der Pytest-Schreibcache waren für den Vergleich ausgeschaltet. Der synthetische Mischbatch enthielt 66 CPU-, Speicher-, Datei- und Kurztests einschließlich sechs verschiedener Pflichtartefakte zu je 2 MiB. Der CPU-Batch enthielt 18 unterschiedlich lange Rechenaufgaben. [Eingaben, Prüfsummen und Referenzergebnisse](messbelege.tar.gz)

Die Laufzeitgewichte stammen aus je einem separaten Referenzlauf auf jedem der drei Runner. Pro Test wurden in jedem Referenzlauf Setup, Call und Teardown addiert. Das Gewicht war der Median dieser drei Summen. Die fünf Wiederholungen einer Messreihe änderten diese Gewichte nicht. Ihre Reihenfolge war innerhalb der Wiederholungen durch einen festen Zufallsstart gemischt. Bei Einzel- und Zwei-Host-Läufen wechselte der bevorzugte Rechner. Für die Laständerung bekam jeweils ein wechselnder Runner nach der Kalibrierung pro tatsächlich dort gestarteten Test zusätzlich 25 ms Wartezeit im Setup. In zwei der fünf Solo-Läufe traf die Bremsung den ausgewählten Rechner. Die fünf Einzelwerte reichten daher von 2,36 bis 12,13 Sekunden. Der direkte Vergleich zwischen zwei Drei-Runner-Strategien hat in jeder Wiederholung denselben gebremsten Rechner. [Versuchscode](versuchscode.tar.gz)

## Bedeutung für ein beliebiges Pytest-Repository

Die Berichte aller ausgewählten Node-IDs wurden je Batch gegen den regulären Pytest-Ausführungsablauf auf demselben Snapshot geprüft. Dazu gehörten Setup, Call, Teardown, Subtest-Ausgänge und die Hashes der Pflichtartefakte. Ein eigener Abnahmeversuch enthielt eine vorgegebene Gruppe mit veränderlicher gemeinsamer Fixture, vorgeschriebener Reihenfolge und einem absichtlich fehlschlagenden Fixture-Abbau. Die Gruppe lief zusammen im selben Prozess. Der Fehler blieb wie im Referenzlauf dem zweiten Test zugeordnet. Ihre Einzel-ACKs warteten bis zum Gruppenende. Die Kontrollreihen mit Startfreigabe bestätigten zusätzlich jeden Einzelstart bzw. den Gruppenstart vom Server vor dem Setup über SSH und schrieben die Zuordnung dauerhaft in SQLite. [Versuchscode und Kontrollfälle](versuchscode.tar.gz)

Beim Übertragen ins Produkt gelten die bestehenden Grenzen für Teilbarkeit, isolierte Schreibpfade, Fixture-Abbau, aktuelle Batch-Priorität und geprüften Cleanup. Der Versuchstreiber verwendete frische Prozesse und private Disk-Verzeichnisse je Session. Er untersuchte die ausgewählten, geprüften Kombinationen. Beliebige Projektplugins mit eigenem Ausführungsloop, konkurrierende Batches mit Live-Prioritätswechsel, Verbindungsabbrüche und die vollständige Bereinigung nach jedem Einzelversuch innerhalb einer fortgeführten Session gehören zur Produktabnahme. Die Messwerte gelten für die warmen Bedingungen des lokalen Netzes. [Gemeinsame Sessions](../../../specroad/generated/ShardPacer.html#sp-03-08) · [Startfreigaben](../../../specroad/generated/ShardPacer.html#sp-01-07) · [Bereinigung](../../../specroad/generated/ShardPacer.html#sp-07-02)

Verwandte Verfahren sind die Lastverteilung mit `worksteal` in pytest-xdist und die Ausführung nach Fixture-Geltungsbereich in Pytest. Der gemessene Versuchstreiber verteilt noch unbegonnene Arbeit aus einer zentralen Warteschlange über SSH. Die Zeitwerte gehören zu diesem ShardPacer-Prototyp mit einzeln bestätigten Ergebnissen. [pytest-xdist zur Verteilung](https://pytest-xdist.readthedocs.io/en/stable/distribution.html) · [Pytest zu Fixture-Geltungsbereichen](https://docs.pytest.org/en/stable/how-to/fixtures.html)

## Versuche wiederholen

Das Codearchiv enthält die Startskripte für die drei freigegebenen SSH-Aliase. `reproduce.py` erwartet den vorhandenen Phase-0-Ordner, ein SpecRoad-Git-Repository mit dem angegebenen Commit und einen neuen Ausgabeordner. Es richtet kurzlebige private Arbeitsbereiche ein, prüft die Messdateien und räumt seine Ressourcen wieder ab. `summarize.py` erzeugt daraus die Tabelle. `history.py` wertet zusätzlich Lauf 798 aus der vorhandenen SpecRoad-Laufzeitdatenbank nur lesend aus. [Versuchscode](versuchscode.tar.gz) · [Belege der dokumentierten Messung](messbelege.tar.gz)
