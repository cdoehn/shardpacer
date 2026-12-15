# Planvergleich für ein Zeitbudget von 10 oder 100 ms

Bei 1.000 Tests und zusätzlicher Belegung eines Runners ergaben 100 ms in allen sieben Vergleichen eine frühere prognostizierte Fertigstellung. Der Median der sieben gepaarten Verbesserungen betrug 0,921 Sekunden. Bei den untersuchten Batches mit 100 und 5.570 Tests war die prognostizierte Endzeit bei beiden Budgets gleich. Für ShardPacer sind 10 ms pro Hintergrundrunde als einstellbarer Standard festgelegt. [SP-10.04](../../../specroad/generated/ShardPacer.html#sp-10-04)

## Ergebnisse

Die Zeiten sind prognostizierte Restdauern in Sekunden ab der Neuplanung. Jede Tabellenzelle zeigt den Median aus sieben Läufen. Die Verbesserung ist der Median der Differenzen innerhalb derselben Wiederholung.

| Datengrundlage | Zusätzliche Belegung auf Runner 1 | Restdauer bei 10 ms | Restdauer bei 100 ms | Verbesserung |
|---|---:|---:|---:|---:|
| 10 gemessene Phase-0-Aufgaben | 0 % | 1,145 | 1,145 | 0,000 |
| 10 gemessene Phase-0-Aufgaben | 10 % | 1,191 | 1,191 | 0,000 |
| 8 gemessene CPU-Aufgaben | 0 % | 1,045 | 1,045 | 0,000 |
| 8 gemessene CPU-Aufgaben | 10 % | 1,113 | 1,113 | 0,000 |
| 100 SpecRoad-Tests | 0 % | 3,953 | 3,953 | 0,000 |
| 100 SpecRoad-Tests | 10 % | 4,089 | 4,089 | 0,000 |
| 1.000 SpecRoad-Tests | 0 % | 44,773 | 44,706 | 0,067 |
| 1.000 SpecRoad-Tests | 10 % | 47,244 | 46,322 | 0,921 |
| 5.570 SpecRoad-Tests | 0 % | 249,146 | 249,146 | 0,000 |
| 5.570 SpecRoad-Tests | 10 % | 267,388 | 267,388 | 0,000 |

## Messaufbau

Am 8. Dezember 2026 lief die optimierte Rust-Suche auf einem einzelnen fest zugewiesenen CPU-Kern eines Studienrunners. Die erste Verteilung verwendet die Greedy-Funktion der Machbarkeitsstudie. Pro Suchdurchlauf werden zunächst einzelne Aufgaben verschoben und danach Paare getauscht. Das beste bis zur Frist gefundene Ergebnis zählt auch bei einem unvollständigen Suchdurchlauf. Die Zeiten der drei belegten Slots werden pro Kandidat inkrementell berechnet. Gegenüber der vollständigen Neuberechnung wurde das Ergebnis auf beiden kleinen gemessenen Matrizen geprüft. [Ursprüngliche Scheduler-Logik](../../policies.rs)

Die beiden kleinen Matrizen enthalten je Aufgabe gemessene Zeiten auf allen drei Runnern. Für die größeren Batches stammen die Ausgangszeiten aus SpecRoad-Lauf 798. Verwendet wurden 5.570 vollständig erfolgreiche Versuche auf den drei Studienrunnern mit gemeinsamem Umgebungsfingerprint. Jeder Test hat in diesem Lauf eine tatsächlich gemessene Laufzeit. Für die beiden jeweils anderen Runner wurden Zeiten anhand der Geschwindigkeitsverhältnisse aus der Phase-0-Matrix modelliert. Die kleineren Teilmengen sind deterministisch nach dem Hash der Testkennung ausgewählt. [Eingaben und Versuchscode](planvergleich.tar.gz)

Die sieben Wiederholungen verwenden dieselben Kosten, rotieren aber die Reihenfolge der Aufgaben und wechseln die Ausführungsreihenfolge der Budgets. Im Szenario mit zusätzlicher Belegung verlängert sich die feste Restlast des ersten Runners nach der ursprünglichen Zuteilung um zehn Prozent der prognostizierten Batchdauer. Jeder Runner hat in diesem Versuch einen Slot. Für die großen Matrizen nutzte die Suche in beiden Einstellungen praktisch das volle Budget. Bei den beiden kleinen Matrizen war die lokale Suche bereits vor der 10-ms-Grenze abgeschlossen. [140 Einzelmessungen](messwerte.csv)

Gemessen wurden die Rechenzeit der Suche und die daraus resultierende Planprognose. Der Versuch führte keine Testsuite neu aus. Tatsächliche Batchdauer und Latenz bis zum nächsten Worker-Start sind Gegenstand der Produktabnahme in Schritt 10.R. [Implementierungsplan](../../../specroad/generated/ShardPacer-Implementierungsplan.html#phase-10-r)

## Wiederholen

In einem leeren Arbeitsordner das Archiv entpacken und die vorhandene Datei `phase0/policies.rs` als `policies.rs` dazulegen. Anschließend auf dem Studienrunner ausführen. Die Messung schreibt `replay-results.csv`.

```bash
rustc --edition=2021 -C opt-level=3 replay.rs -o replay
taskset -c 3 python3 run.py
```
