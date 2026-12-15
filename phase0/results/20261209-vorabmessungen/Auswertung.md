# ShardPacer · Vorabmessungen auf elitedesk1

Messung vom 9. Dezember 2026 · Phase 0 · Drei Runner-Prozesse auf einem Linux-Rechner

[Gesamtplanung](#gesamtplanung-auf-dem-steuerungsserver) · [Lokale Optimierung](#lokale-verbesserung-eines-vorhandenen-plans) · [Startfreigaben](#freier-slot-bis-startfreigabe) · [Monitor](#monitor-mit-500-ms-aktualisierung) · [Dateitransfer](#5-gib-eingabe-und-5-gib-ergebnis-uber-ssh)

**Für die erste Version empfehle ich die hostbewusste Greedy-Verteilung auf dem Steuerungsserver.** Die günstigste Verbesserung im Versuch war, für eine lokale Runde gezielt wenige ungestartete Tests auszuwählen. Aries lohnt sich auf ausgewählten kleinen, heterogenen Matrizen als Referenz für die Planqualität. CP-SAT half in einzelnen lokalen Runden. Bei der realen Ausführung der Vergleichspläne ergab sich kein verlässlicher Zeitgewinn durch einen Solver.

**Für kurze Tests brachte ein eigener SQLite-Schreibthread den größten belegten Gewinn im Startpfad.** Bei 1.500 Tests und unveränderter dauerhafter Bestätigung sank die Verzögerung bis zur Startfreigabe bei p99 von 4,801 auf 0,025 ms. Der Median der realen Batchdauer fiel von 2,594 auf 2,102 s.

Beim Transport brachte SHA-256 während des Lesens und Schreibens einen größeren, direkt messbaren Gewinn. Der vollständige Auftrag mit 5 GiB Eingabe und 5 GiB Ergebnis dauerte im Median **75,8 s**. Getrennte Prüfläufe benötigten **113,0 s**. Das entspricht **33,0 %** kürzerer Dauer auf diesem Host.

## Gesamtplanung auf dem Steuerungsserver

Aries durfte jeden noch ungestarteten Test des betrachteten Batches einem von drei geeigneten Slots zuweisen. Ein gemeinsames Modell minimierte die späteste Fertigstellung bei additiven Hostlaufzeiten in ganzen Millisekunden. Für neue Aufträge berechnete Greedy zuerst eine gültige Zuteilung unter Berücksichtigung der bereits belegten Kapazität. Aries erhielt deren Endzeit als obere Schranke. Ein startbereiter Worker konnte diesen ersten Plan sofort verwenden.

Hier war ein Runner zu Beginn um 10 % der ursprünglichen Greedy-Dauer zusätzlich belegt. Die Tabellenwerte sind prognostizierte Sekunden bis zum letzten Abschluss. Je Zelle stehen die Mediane von drei Reihenfolgen. Die 1- und 5-Sekunden-Versuche geben der Gesamtplanung ausdrücklich mehr Rechenzeit als einer lokalen Standardrunde.

| Auftrag | Greedy | Aries 10 ms | 100 ms | 1 s | 5 s |
|---|---|---|---|---|---|
| 8 gemessene CPU-Aufgaben | 1,112 | 1,112 | 1,112 | 1,112 | 1,112 |
| 10 gemessene Aufgaben | 1,279 | 1,190 | 1,190 | 1,190 | 1,190 |
| 100 SpecRoad-Tests | 4,146 | 4,133 | 4,132 | 4,106 | 4,074 |
| 1.000 SpecRoad-Tests | 46,277 | 46,277 | 46,277 | 46,277 | 46,277 |
| 5.570 SpecRoad-Tests | 258,005 | 258,005 | 258,005 | 258,005 | 258,005 |
| 30.000 modellierte Tests | 1.389,095 | 1.389,095 | 1.389,095 | 1.389,095 | 1.389,095 |

Bei den zehn gemessenen Aufgaben verkürzte Aries bei belegtem Runner den Plan von 1,279 auf 1,190 s. Eine vollständige Aufzählung aller Zuteilungen bestätigte das Optimum. Bei den acht CPU-Aufgaben erreichte Greedy ohne Zusatzlast bereits das Optimum von 1,044 s. Im 30.000er-Modell lieferte Aries bei fünf Sekunden Budget in 0 von 6 Läufen rechtzeitig einen besseren Plan. Die längste Rückkehrzeit betrug 7,70 s.

Bei den 100 SpecRoad-Tests sparte die globale Suche mit zusätzlicher Belegung gepaart 72 ms prognostizierte Restdauer. Die Entscheidung kam nach median 2,66 s zurück. Das spricht dafür, freie Worker sofort aus Greedy zu bedienen, selbst wenn der Server parallel eine genauere Planung prüft.

Bei 30.000 modellierten Tests und bereits bekannter Zusatzbelegung stellte die kapazitätsbewusste Greedy-Variante median nach 1,98 ms einen vollständigen gültigen Plan bereit.

Eingabematrix und native Bibliothek lagen zu Beginn der Entscheidungsuhr im Prozessspeicher. Die Uhr umfasste Modellaufbau, Suche, Rückgabe und Zuteilungsprüfung. Ein verspätetes Ergebnis ließ den vorhandenen Plan in Kraft. In 12 globalen Läufen gab es intern eine Verbesserung, deren Rückgabe die Frist verfehlte. Die Rohdaten halten intern gefundenen und fristgerecht nutzbaren Wert getrennt fest. Für eine Integration ist diese Unterscheidung relevant, weil Solver-Aufräumen nach Ablauf der Suchfrist dauern kann.

## Lokale Verbesserung eines vorhandenen Plans

Der zweite Versuch ließ die zusätzliche Belegung erst nach der Erstplanung auftreten. Verglichen wurden die bisherige Suche über den Restplan und zwei Verfahren mit identischer Auswahl von höchstens 18 Tests. Pro Runner enthielt die Auswahl bis zu vier lange und zwei mittellange Tests. Alle übrigen Zuteilungen blieben gültig. Ein Verfahren verschob oder tauschte einzelne Tests. Das andere verwendete natives Google OR-Tools CP-SAT mit einer Suchspur und dem bestehenden Plan als Startvorschlag.

| Auftrag | Gesamter Restplan, Tauschen (s) | Auswahl, Tauschen (s) | Auswahl, CP-SAT (s) | CP-Gewinn gepaart (ms) | Rechenzeit Auswahl Tausch / CP (ms) |
|---|---|---|---|---|---|
| 8 gemessene CPU-Aufgaben | 1,112 | 1,112 | 1,112 | 0 | 0,005 / 3,495 |
| 10 gemessene Aufgaben | 1,190 | 1,190 | 1,202 | -12 | 0,008 / 9,681 |
| 100 SpecRoad-Tests | 4,106 | 4,099 | 4,119 | 1 | 0,031 / 9,592 |
| 1.000 SpecRoad-Tests | 46,900 | 46,432 | 46,394 | 38 | 0,072 / 9,694 |
| 5.570 SpecRoad-Tests | 267,183 | 262,741 | 262,741 | 0 | 0,275 / 2,072 |
| 30.000 modellierte Tests | 1.469,261 | 1.450,406 | 1.450,406 | 0 | 1,412 / 1,801 |

Angegeben sind Mediane aus sieben Wiederholungen mit 10 ms Gesamtbudget. Ein positiver gepaarter Gewinn bedeutet einen kürzeren Plan durch CP-SAT für dieselbe Eingabereihenfolge. Der Median der Einzeldifferenzen kann von der Differenz der beiden Spaltenmediane abweichen. Die Zeit für Auswahl und Modellaufbau zählt mit. Geprüft wurden auch 100 ms sowie freie Runner ohne Zusatzbelegung.

Bei 1.000 SpecRoad-Tests sparte die gezielte Auswahl mit einfachem Tauschen gegenüber der Suche über den ganzen Restplan gepaart 0,469 prognostizierte Sekunden. CP-SAT gewann auf derselben Auswahl zusätzlich 38 ms im Median und war in 6 von sieben Runden besser.

Bei 5.570 SpecRoad-Tests sparte die gezielte Auswahl mit einfachem Tauschen gegenüber der Suche über den ganzen Restplan gepaart 4,441 prognostizierte Sekunden. CP-SAT gewann auf derselben Auswahl zusätzlich 0 ms im Median und war in 0 von sieben Runden besser.

Für den 1.000er-Fall mit Zusatzbelegung brachte CP-SAT bei 100 ms gegenüber der einfachen Suche auf derselben Auswahl gepaart 120 ms prognostizierten Gewinn. Ein längeres Budget senkt die reale Batchdauer nur dann, wenn die Verbesserung rechtzeitig nutzbar ist und die Laufzeitschätzung trägt.

## Dieselben Pläne tatsächlich ausführen

Zwölf unterschiedliche Pytest-Aufgaben erzeugten CPU-Arbeit mit einem festgelegten Profil je logischem Runner. Fünf Kalibrierungen je Aufgabe und Runner lieferten die Kostenmatrix. Danach wurden pro Verfahren neun vollständige Batches in wechselnder Reihenfolge ausgeführt. Die letzte SQLite-Bestätigung schloss die Zeitmessung ab. Die angegebenen Batchzeiten beginnen bei der Annahme mit bereitstehenden, bereits gestarteten Runnern und separat vorliegendem Plan.

| Verfahren | Prognose (ms) | Planrechnung (ms) | Reale Batchdauer (ms) | Min.–Max. (ms) |
|---|---|---|---|---|
| Greedy | 150 | 0,003 | 270,0 | 164,9–481,7 |
| Aries, Gesamtplan | 123 | 5,635 | 327,3 | 290,2–366,3 |
| Tauschen, Restplan | 136 | 0,013 | 347,8 | 238,4–396,2 |
| Tauschen, Auswahl | 136 | 0,017 | 329,7 | 148,4–370,2 |
| CP-SAT, Auswahl | 123 | 7,607 | 323,1 | 138,1–365,8 |

Eine unabhängige Aufzählung aller 531.441 Zuteilungen ergab für die gemessene 12er-Matrix ein eindeutiges rechnerisches Optimum von 123 ms. Dieses Optimum erreichten beide Solver. Die kürzeste gemessene mediane Batchdauer erzielte Greedy.

Aries und CP-SAT wählten in allen neun Wiederholungen dieselbe Zuteilung. Die tatsächlichen Zeiten schwankten selbst bei identischem Plan. Die kleine Matrix erfasste die Laufzeit im Pytest-Protokoll. Der reale Batch umfasste zusätzlich Prozesskommunikation, konkurrierende Arbeit und synchrone Bestätigungen. Diese 45 Batches begründen keine allgemeine Rangfolge der Solver nach realer Laufzeit.

## Freier Slot bis Startfreigabe

Drei getrennte Pytest-Prozesse meldeten einen freien Slot nach der Bestätigung des vorigen Ergebnisses. Ein Rust-Thread erfasste die Zeit unmittelbar beim Dekodieren der Meldung. Die Latenz begann, sobald freie Kapazität und passende Arbeit beide bekannt waren, und endete nach dem Schreiben der Startfreigabe. Der Server prüfte alle 32 Artefaktbytes und bestätigte jeden Test nach einem SQLite-WAL-Commit mit synchronous=FULL. Für jeden Lauf wurden alle gespeicherten Ergebnisse aus der wieder geöffneten Datenbank geprüft.

| Tests | Suche (ms) | Runner bei Annahme | Batches | p50 (ms) | p95 (ms) | p99 (ms) | Batch bis ACK (s) |
|---|---|---|---|---|---|---|---|
| 1.500 | 0 | vorbereitet | 7 | 0,719 | 4,104 | 5,478 | 3,236 |
| 1.500 | 10 | vorbereitet | 7 | 0,674 | 3,951 | 4,643 | 2,560 |
| 1.500 | 100 | vorbereitet | 7 | 0,706 | 3,893 | 4,705 | 2,597 |
| 1.500 | 10 | Prozessstart eingeschlossen | 3 | 0,635 | 3,817 | 4,646 | 2,747 |
| 6.000 | 10 | vorbereitet | 3 | 0,608 | 2,946 | 4,386 | 7,089 |
| 30.000 | 10 | vorbereitet | 1 | 0,607 | 1,471 | 3,006 | 28,486 |

Bei vorbereiteten Runnern war die Collection der konkreten Items bereits abgeschlossen. Die Kaltmessung erfasst zusätzlich den Start und die Collection der drei Prozesse. Die Perzentile beziehen sich auf alle Einzelstarts innerhalb eines Batches. Jede Zelle mit Wiederholungen zeigt den Median dieser Batch-Kennzahlen. Beim 30.000er-Lauf sind die Werte eines einzelnen Skalierungsversuchs angegeben. Die Arbeit pro Test wurde für die Größenklassen variiert. Wandzeiten verschiedener Größenklassen sind daher kein reiner Skalierungsvergleich.

In 14 gezielten Weckversuchen warteten alle drei Worker bereits. Während einer laufenden 10- oder 100-ms-Suche wurde neue Arbeit über einen separaten Ereigniskanal gemeldet. 42 von 42 ersten Freigaben trafen noch in derselben Suchrunde ein. Alle 42 erfolgten vor dem nächsten 500-ms-Termin. Die längste dieser Freigaben dauerte 0,045 ms. Bei den regulären 1.500er-Batches mit 10 ms Hintergrundsuche lagen 8.662 von 10.500 Paaren aus Freimeldung und Start vollständig innerhalb derselben laufenden Suche.

### Einfluss des SQLite-Schreibens

Ein zusätzlicher gepaarter Vergleich verwendete pro Ergebnis denselben dauerhaften Commit und dieselbe Bestätigungsregel. Eine Variante erledigte den Commit im Zuteilungsthread, die andere auf einem eigenen Thread mit eigener SQLite-Verbindung. Jede Variante lief siebenmal mit 1.500 Tests und einer 10-ms-Hintergrundsuche.

| Speicherpfad | p50 (ms) | p95 (ms) | p99 (ms) | Batch bis ACK (s) |
|---|---|---|---|---|
| Commit im Zuteilungsthread | 0,641 | 3,942 | 4,801 | 2,594 |
| Eigener Schreibthread | 0,009 | 0,013 | 0,025 | 2,102 |

Der eigene Schreibthread änderte p99 gepaart um -4,788 ms und die Batchdauer um -0,508 s. Es gab weder ein zeitgesteuertes Sammeln noch mehrere Ergebnisse je Transaktion. Diese Referenz ermöglicht es, den Produktserver mit derselben Messgrenze zu prüfen.

Die p99-Latenz sank in 7 von sieben Paaren, die reale Batchdauer in 6. Bei einzelnen Läufen war die Batchdauer deutlich länger. Alle Messungen sind enthalten. Über die sieben Läufe mit Schreibthread lag p99 zwischen 0,013 und 0,047 ms. Als erstes Vergleichsziel für den späteren Produktserver bietet sich p99 unter 1 ms mit demselben lokalen Profil an. Ein Grenzwert über reale SSH-Hosts erfordert eine Messung mit dem Produkttransport.

## Monitor mit 500 ms Aktualisierung

Der Publisher las wenige Zähler aus dem Serverspeicher und sendete alle 500 ms einen 4-KiB-Schnappschuss über einen nichtblockierenden Unix-Datagramm-Socket. Ein normaler Leser las alle 500 ms. Der langsame las alle zwei Sekunden. Bei vollem Socket verwarf der Publisher eine Zwischenansicht. Die Darstellung auf einem Terminal war außerhalb dieser Messgrenze.

| Tests | Monitor | Batches | Start p99 (ms) | Batch bis ACK (s) | Bilder gesendet / verworfen |
|---|---|---|---|---|---|
| 1.500 | Aus | 7 | 4,643 | 2,560 | 0 / 0 |
| 1.500 | 500-ms-Leser | 7 | 4,656 | 2,595 | 42 / 0 |
| 1.500 | Langsamer Leser | 7 | 4,635 | 2,565 | 32 / 27 |
| 6.000 | Aus | 3 | 4,386 | 7,089 | 0 / 0 |
| 6.000 | 500-ms-Leser | 3 | 4,417 | 7,094 | 45 / 0 |
| 6.000 | Langsamer Leser | 3 | 4,425 | 7,104 | 18 / 27 |

Bei 1.500 Tests mit normalem Leser änderte sich die Batchdauer gegenüber ausgeschaltetem Monitor innerhalb derselben Wiederholung um median 0,000 s (Spannweite -0,012 bis 0,054 s).

Bei 1.500 Tests mit langsamem Leser änderte sich die Batchdauer gegenüber ausgeschaltetem Monitor innerhalb derselben Wiederholung um median -0,001 s (Spannweite -0,032 bis 8,488 s).

## SHA-256 für eine tatsächlich belegte 5-GiB-Datei

Deterministische AES-CTR-Daten belegten 5.368.709.120 Byte auf ext4. Vor jeder der fünf Messungen je Kombination prüfte mincore die Anteile residenter Dateiseiten. Für einen kalten Linux-Dateicache wurden Seiten der eigenen Datei per posix_fadvise freigegeben. Ein warmer Lauf las die Datei vorab und hielt die Abbildung während der Messung. Die Prüfungen verwendeten denselben CPU-Kern. Ein Vorlauf brach ab, als nur 86,1 % der Seiten warm waren. Nach einer zusätzlichen seitenweisen Vorwärmung begann die vollständige 30er-Serie erneut. Die zwei abgeschlossenen Vorlaufzeilen liegen gesondert im Rohdatenarchiv. Der SSD-interne Cache war nicht steuerbar.

| Pfad | Dateicache | Resident (%) | Wandzeit (s) | CPU-Zeit (s) | MiB/s |
|---|---|---|---|---|---|
| Lesen | kalt | 0,0 | 2,325 | 0,787 | 2.201,9 |
| Lesen | warm | 100,0 | 0,347 | 0,346 | 14.769,5 |
| GNU sha256sum | kalt | 0,0 | 23,910 | 23,837 | 214,1 |
| GNU sha256sum | warm | 100,0 | 23,634 | 23,551 | 216,6 |
| RustCrypto sha2 | kalt | 0,0 | 22,073 | 19,832 | 232,0 |
| RustCrypto sha2 | warm | 100,0 | 19,409 | 19,336 | 263,8 |

Die beiden Hashpfade wurden für diesen Vergleich jeweils als frischer Prozess gestartet. Der Rust-Pfad verwendete genau die in den Transfer integrierte SHA-256-Funktion. Beide lieferten denselben unabhängig bestimmten SHA-256. Die Kontrollvariante las alle Bytes und verwarf sie. Der i7-8700 meldete keine SHA-NI-Instruktionen.

## 5 GiB Eingabe und 5 GiB Ergebnis über SSH

Ein Skript auf dem logischen Runner erzeugte aus jeder Eingabe erneut ein anderes 5-GiB-Objekt. Eine unabhängige Referenz legte den erwarteten Ergebnis-Hash vorab fest. Verglichen wurden vollständige gesonderte Prüfdurchläufe bei Sender und Empfänger sowie die identische Prüffunktion während des Sendens und Empfangens. Die Ergebnisversiegelung beim Erzeuger ist in beiden Varianten enthalten. Die Serveruhr endete erst nach dauerhafter Bestätigung des Auftrags. Vier Wiederholungen wechselten die Reihenfolge der beiden Verfahren.

| Inhaltscache | Prüfung | Hin / zurück (GiB) | Eingabe (s) | Skript + Versiegelung (s)¹ | Rückgabe (s) | Bis ACK (s) |
|---|---|---|---|---|---|---|
| Beide Objekte fehlen | Im Datenstrom | 5 / 5 | 26,0 | 23,9 | 26,0 | 75,8 |
| Beide Objekte fehlen | Getrennte Prüfläufe | 5 / 5 | 44,5 | 23,9 | 44,7 | 113,0 |
| Eingabe vorhanden | Im Datenstrom | 0 / 5 | 0,0 | 26,0 | 26,3 | 52,5 |
| Eingabe vorhanden | Getrennte Prüfläufe | 0 / 5 | 0,0 | 25,5 | 44,8 | 70,3 |
| Beide Objekte vorhanden | Im Datenstrom | 0 / 0 | 0,0 | 28,2 | 0,0 | 28,3 |
| Beide Objekte vorhanden | Getrennte Prüfläufe | 0 / 0 | 0,0 | 28,3 | 0,0 | 28,4 |

¹ Die Spalte addiert die Einzelmediane von Skript und Versiegelung. Der letzte Wert ist der Median der gemessenen Gesamtzeiten. Ein Cachetreffer setzt ein bereits vollständig verifiziertes Objekt mit passender Inhalts-ID und Länge voraus. Die Linux-Seiten der Quelldatei wurden vor jeder Transfermessung vorgewärmt. Die Nutzbytezahlen schließen SSH-Rahmen und kurze Protokollantworten aus. Die Abbildung zeigt die arithmetischen Mittel der vier Datenphasen. Der abschließende SQLite-Commit ist in der Gesamtzeit der Tabelle enthalten.

Über die 24 Aufträge wurden insgesamt 120 GiB Nutzdaten per SSH gesendet. Bei fehlenden Objekten war die Prüfung im Datenstrom in 4 von vier Paaren schneller. Die je Paar eingesparte Zeit lag zwischen 37,0 und 37,5 s.

![Zeitanteile eines Auftrags mit fehlendem Eingabe- und Ergebnisobjekt](Transferzeiten.png)

### Wiederaufnahme nach einem Verbindungsabbruch

| Richtung | Vor Abbruch bestätigt (GiB) | Intakt übernommen (GiB) | Neu gesendet (GiB) | Prüfen (s) | Fortsetzen (s) |
|---|---|---|---|---|---|
| Eingabe | 4,0625 | 4 | 1 | 9,4 | 14,9 |
| Ergebnis | 4,0625 | 4 | 1 | 9,1 | 14,0 |

Je Richtung wurde ein echter SSH-Kanal nach 65 bestätigten Blöcken zu 64 MiB mitten im nächsten Block geschlossen. Der Empfänger verwarf 1 MiB unbestätigte Daten. Ein bereits bestätigter Block wurde gezielt beschädigt. Vor der Veröffentlichung prüfte der Empfänger erneut Gesamtlänge und SHA-256. Beide Dateien waren byteidentisch mit der jeweiligen Referenz. Eine verlorene Abschlussbestätigung war nach erneutem Öffnen der Datenbank unter derselben Versuchskennung abrufbar. Das Ausführungsskript lief einmal.

## Aussagebereich und Wiederholung

Alle Messprogramme liefen ohne sudo auf elitedesk1 (Intel Core i7-8700, sechs Kerne und zwölf logische CPUs, rund 30,6 GiB RAM, NVMe/ext4). Der Rust-Controller, drei getrennte Pytest-Prozesse und die Hintergrundsuche nutzten fest zugewiesene Kerne. Steuerung und Runner teilten sich dieselbe Hardware. SSH verwendete einen bestehenden, nur auf Loopback erreichbaren Kanal mit fest geprüftem Hostschlüssel, AES-GCM und deaktivierter Kompression. Das isoliert die Kosten von Verifikation und Datenbewegung. Die Übertragungszeiten eines physischen LANs müssen dort gemessen werden.

Es wurden Phase-0-Prototypen ausgeführt. Der Startpfad nutzte lokale Prozesskanäle, SQLite mit dauerhaften Einzeltransaktionen und echte Pytest-Protokollaufrufe. Der Monitorversuch umfasste Socket und Abonnent. Der Planvergleich modellierte unabhängige, für alle drei Slots zulässige Aufgaben. Die beiden kleinsten Matrizen enthalten Messungen auf allen drei historischen Runnern. Für größere Matrizen stammt eine Hostzeit je Test aus SpecRoad-Lauf 798. Die beiden anderen wurden mit Kalibrierfaktoren geschätzt. Die 30.000er-Planungsmatrix wiederholt die 5.570 historischen Zeilen. Der reale 30.000er-Dispatchversuch verwendete separat 30.000 verschiedene kurze Pytest-Fälle.

Die Zeitbudgets gelten pro Hintergrundrunde für die lokale Verbesserung. Für die globale Aries-Untersuchung wurden zusätzliche Budgets bis fünf Sekunden als Versuchsparameter gewählt. Bibliotheken und Werkzeuge sind im Versuchsarchiv auf Version oder Commit und im Maschinenprotokoll auf Prüfsummen festgelegt. [Aries-Quellstand](https://github.com/plaans/aries/tree/128e3285154a5d5ff12350a8f5aa0ec20cffb111) · [Google OR-Tools 9.15](https://github.com/google/or-tools/releases/tag/v9.15) · [CP-SAT-Modellierung](https://developers.google.com/optimization/cp/cp_solver)

Der Versuchscode enthält die Eingabematrizen, Cargo.lock, den privaten Werkzeugaufbau und den unabhängigen Prüflauf. Das Rohdatenarchiv enthält alle Pläne, Ereignisse und Prüfnachweise. Die 5-GiB-Objekte werden bei der Wiederholung deterministisch neu erzeugt. [Versuchscode](versuchscode.tar.gz) · [Rohdaten](messbelege.tar.gz) · [Bisheriger Planvergleich](../20261208-planbudget/Vergleich.md) · [Scheduling-Anforderungen](../../../specroad/generated/ShardPacer.html#sp-10-04)

Auf einem passenden Ubuntu-amd64-Runner das Versuchsarchiv in einen neuen, benutzereigenen Ordner unmittelbar unter /var/tmp entpacken. Die Version mit allen Wiederholungen benötigt Platz für mehrere vollständige Eingabe- und Ergebnisobjekte. Die folgenden Befehle erfolgen aus dem entpackten Verzeichnis.

```bash
bash src/reproduce.sh
python3 -B src/validate.py out matrices
```
