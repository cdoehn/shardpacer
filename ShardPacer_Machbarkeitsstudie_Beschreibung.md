# ShardPacer – Inhalt der Machbarkeitsstudie (Phase 0)

**Grundlage:** Die damalige Spezifikation (Stand 02.12.2026), Abschnitt „Phase 0 – Machbarkeitsstudie und Performance-Profiling (verbindlich)“ und „Performance-Optimierungen – Kandidaten für Machbarkeitsstudie“.

## Ziel und verbindliches Entscheidungstor

Vor der umfassenden Produktimplementierung wird mit austauschbaren Proof-of-Concepts und reproduzierbaren Benchmarks geprüft, ob die Architektur zuverlässig funktioniert und wo die reale Zeit verloren geht. Hauptmaß ist der **End-to-End-Makespan**: die Zeit vom Batch-Eingang bis zur dauerhaften Bestätigung des letzten erforderlichen Ergebnisses auf dem ShardPacer-Server. Eine schnellere Einzelphase gilt nur dann als Verbesserung, wenn der tatsächliche Gesamtprozess profitiert. Korrektheit, Testisolation, Datenintegrität und Pytest-Semantik dürfen dafür nicht eingeschränkt werden.

## 1. Nachweis der technischen Machbarkeit

Prüfung der Kette Rust-Server → SSH → Rust-Runner → Python-/Pytest-9.x-Adapter → Ergebnisserver. Der Nachweis umfasst stabile Testidentitäten, reproduzierbare Code-Snapshots, Blocktransport, korrekte Einzeltestresultate, RAM- und Disk-Arbeitsbereiche, Isolation, sicheres Cleanup sowie die dauerhafte Speicherung von Ergebnissen. Die Lernabdeckung über Hosts, Lastglättung, konfigurierbare 30-Minuten-Abbruchregel und Neuplanung werden auf realistischen Verwaltungsaufwand geprüft.

## 2. Sieben verpflichtende Profiling-Bereiche

1. **End-to-End-Batch:** Batch-Gesamtzeit, gewichteter Testdurchsatz, Worker-Leerlaufzeit, Nachzügler-/Tail-Zeit, ETA-Prognosefehler und gehäufte Abschluss-/Transferereignisse.
2. **Python/Pytest:** Interpreterstart, Imports, Plugin-Laden, Collection, Setup/Call/Teardown, Assertion-Rewriting, `.pyc`-Treffer und -Fehlschläge, einzelne vs. gemeinsame Pytest-Sessions, Fixture-Korrektheit.
3. **Rust/Scheduler:** Zuteilungslatenz nach Worker-Freigabe (Median/p95/p99), CPU-Zeit, Replan-Häufigkeit und -Dauer, Lock-Contention, Allokationen und optional Solver-Budget.
4. **SSH/Transfer:** Verbindungswiederverwendung, übertragene Bytes, Kopien, Datenrate, Pufferspeicher, Blockgrößen, asynchrones Prefetching, Stau/Backpressure und Konkurrenz zum Ergebnisrücktransport.
5. **Cache/Dateisystem/RAM:** 1-GB-RAM-Code-Cache an/aus, Disk-Code-Cache, Linux-Page-Cache kalt/warm, `.pyc`-Reuse, Worker-`tmpfs` gegen Disk, 2Q-Verdrängung, I/O, Page Faults, RAM-Spitzen, Swap und Cleanup.
6. **Python-Umgebungen:** Kosten von Neuerstellung/Neuinstallation gegenüber korrekter Wiederverwendung einer versionierten Python-Umgebung; Wechsel zwischen Umgebungen.
7. **Ergebnisse/Datenbank:** Serialisierung, Log-/Artefaktgrößen, Rücktransport, dauerhafter Schreib-Ack, Warteschlangen, Synchronisierung und sichere Überlappung mit weiteren Tests.

## 3. Acht gezielt zu vergleichende Optimierungskandidaten

1. Geeignete Testgruppen in einer gemeinsamen Pytest-Session statt wiederholter Python-Prozessstarts ausführen – nur bei nachweislich korrekter Isolation und Fixtures.
2. Unveränderliche Code-Snapshots durch Rust bereits vor der Worker-Freigabe validieren/materialisieren – **nur als Studienvariante**; Python-Preparation bleibt weiterhin nach der Worker-Zuteilung.
3. Python-Start, Pytest-Plugin-Autoload, Imports und `.pyc`-Wiederverwendung optimieren, ohne notwendige Plugins zu verlieren.
4. Reproduzierbare, versionsgebundene Python-Umgebungen wiederverwenden.
5. Worker-Slots im Rust-Scheduler sofort aus einer vorberechneten Ready-Queue nachbelegen; rechenintensive globale Neuplanung separat und begrenzt ausführen.
6. Cache-Treffer, Transfer- und Bereitstellungskosten zusätzlich zu Host-Laufzeiten in der Host-Zuordnung berücksichtigen, ohne die Host-Lernabdeckung auszuschalten.
7. Kleine Ergebnisse früh dauerhaft bestätigen und große Logs/Artefakte asynchron übertragen – nur bei garantierter Datenintegrität und sicherem Cleanup.
8. RAM-Code-Cache (`tmpfs`, standardmäßig 1 GB je Host) gegen Disk-Code-Cache und Linux-Page-Cache vergleichen, insbesondere bei Hosts mit deaktiviertem RAM-Tier.

Diese acht Punkte sind **Versuchskandidaten, keine ungeprüften Produktpflichten**. Die Baseline-Architektur bleibt maßgeblich, bis die Studie einen Nutzen und korrekte Funktion belegt.

## 4. Versuchsmatrix und Messmethodik

- **Testklassen:** viele sehr kurze Tests; gemischte Testdauern; wenige lange CPU-Tests; I/O-intensive Tests mit vielen kleinen Dateien; speicherintensive Tests; mehrere Code-Snapshots und Python-Umgebungen. Soweit möglich wird eine echte repräsentative Pytest-Suite ergänzt.
- **Topologien:** ein Host mit verschiedenen Workerzahlen; mehrere heterogene Hosts; mehrere parallele Batches; RAM-schwacher Host mit abgeschaltetem RAM-Code-Cache.
- **Vergleiche:** identische Tests, Abhängigkeiten, Workerzahlen, Snapshot-Versionen und Ergebnisanforderungen; Baseline gegen jede Variante; Cold- und Warm-Cache getrennt. Referenzen: normales Pytest und, soweit vergleichbar, pytest-xdist **nur im Benchmark**.
- **Statistik:** mindestens fünf vollständige Wiederholungen je praktikabler Konfiguration als Ausgangspunkt; bei teuren Langläufern dokumentierte statistisch begründete Ausnahmen. Variante-Reihenfolge wechseln, Aufwärmphase dokumentieren, Median, p95, Streuung und nach Möglichkeit Konfidenzintervalle ausweisen. Keine unvollendeten Tests als erledigte Arbeit zählen.
- **Korrektheit:** dieselben Tests und Ergebnisse, gleiche Fixture-/Side-Effect-Semantik, sichere Bereinigung und Persistenz. Profiling-Overhead und Ressourcenverbrauch werden getrennt gemessen.

## 5. Instrumentierung

Monotone Zeitstempel und korrelierte IDs für Batch, Snapshot, Test, Versuch, Host, Worker und Übertragungsblock. Tracing der Phasen `collect`, `cache_lookup`, `transfer`, `materialize`, `python_start`, `import`, `setup`, `call`, `teardown`, `result_upload`, `result_durable_ack` und `cleanup`. Überlappende Phasen dürfen nicht zu einer fiktiven Gesamt-Wanduhrzeit addiert werden. Geheimnisse, SSH-Schlüssel und Testinhalte dürfen nicht im Profiling erscheinen.

## 6. Verbindliche Ergebnisse der Phase 0

1. Reproduzierbarer Benchmark-/Profiling-Harness mit dokumentierten Testlisten und Konfigurationen.
2. Baselinebericht mit Zeitprofilen und priorisierter Engpassliste.
3. Messbasierte Vergleiche der acht Optimierungskandidaten, soweit technisch prüfbar.
4. Nachweise zu Testisolation, Ergebnisgleichheit und Datenintegrität.
5. Entscheidungsmatrix: **übernehmen / optional machen / verwerfen / später erneut prüfen**, jeweils mit Nutzen, Aufwand, Speicherkosten, Risiken und Unsicherheit.
6. Priorisierter Implementierungsplan sowie begründete Konfigurations- und Sicherheitsgrenzen.

Erst nach dieser Bewertung werden die performancekritischen Varianten verbindlich für den Produktbetrieb entschieden. Diese Beschreibung ist eine lesbare Zusammenfassung der bestehenden Spezifikation und keine zusätzliche Änderung ihrer Vorgaben.
