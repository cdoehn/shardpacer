# ShardPacer – Machbarkeitsstudie

Diese Studie untersucht, welche Maßnahmen die Zeit vom Eingang eines Pytest-Batches bis zur dauerhaften Bestätigung seines letzten Pflichtresultats verkürzen. Sie spezifiziert die Vergleichsläufe, Messpunkte und Nachweise des Versuchsaufbaus.

## MS-01 · Vergleich und Entscheidung

**MS-01 · Optimierungen kontrolliert vergleichen.** Zu jeder untersuchten Optimierung gehört eine verständliche Basisvariante mit vergleichbarer Testauswahl, Fixture-Semantik und vollständigen Ergebnisbestätigungen. Die Entscheidungsmatrix hält Auswirkungen und Korrektheit fest.

- **Kontrollierte Vergleiche:** für jede Optimierung eine verständliche **Baseline** ohne die Option und wenigstens eine Versuchsvariante mit Option, bei identischen Tests, Code-Snapshots, Abhängigkeiten, Workerzahlen, Ergebnisanforderungen und – soweit möglich – Systemlast. Sowohl **Cold-Cache**- als auch **Warm-Cache**-Betrieb getrennt ausweisen. Als externe Referenz sind **gewöhnliches Pytest ohne ShardPacer** und, wo vergleichbar, **pytest-xdist ausschließlich im Benchmark** zulässig; xdist wird dadurch ausdrücklich **keine ShardPacer-Laufzeitabhängigkeit**. Die Reihenfolge von Varianten alternieren/randomisieren; Warm-up und Messphase dokumentieren.

- **Fairness und Korrektheit:** Anzahl und Identität ausgeführter Tests, Fixture-Semantik, Side Effects, Ergebnisgleichheit, Fehlerbilder, Testisolation, Ressourcenlimits und Datenpersistenz müssen gleichwertig bleiben. Ein schnellerer Lauf mit ausgelassenen oder anders ausgeführten Tests gilt **nicht** als Optimierung. Zusätzliche CPU-/RAM-Last und Profiling-Overhead separat messen.

Der Ergebnisbericht enthält Zeitprofile, eine Rangfolge der Engpässe, die Entscheidungsmatrix und die daraus abgeleiteten Implementierungsprioritäten. Aufgeschobene Varianten wie tiefere SSH-Vorladepuffer und die Materialisierung vor der Zuteilung sind als Versuchsvarianten erkennbar.

**MS-AK-01 · Vergleichspaar und Entscheidungsmatrix.** Für jede untersuchte Maßnahme sind Basisvariante, geänderte Bedingung, Zahl und Identität der Tests, Fixture-Semantik, Isolation und vollständige Ergebnisbestätigungen nachvollziehbar. Bericht, Entscheidungsmatrix, ausführbarer Messharness und Rohbelege sind lokal auffindbar. Die Entscheidung nennt Nutzen, zusätzliche Kosten und verbleibende Grenzen. **Messbefund.** 24 Maßnahmen sind im Bericht aufgeschlüsselt. Die Hauptprüfung zählt 563 quittierte Batches mit 18.479 Abschlüssen. Die ergänzende Dateiprüfung bestätigt 258 Artefakte mit 541.065.216 Bytes. Die Zahlen stammen aus zwei getrennten Kampagnen. Vergleichbarkeit und Fixture-Grenzen sind je Maßnahme im Bericht angegeben.

## MS-02 · Workloads und Topologien

**MS-02 · Workloads und Topologien abdecken.** Die Vergleichsmatrix enthält kurze, gemischte, lange und datenintensive Arbeit, unterschiedliche Workerzahlen und Hostkapazitäten sowie Konkurrenz um den Fokus. Die Auswahl der real verwendeten Workloads und Topologien ist nachvollziehbar.

- **Workloads:** mindestens (a) viele sehr kurze Tests mit hoher Ereignisrate, (b) gemischte kurze/mittlere/lange Tests, (c) wenige langlaufende CPU-intensive Tests, (d) I/O-intensive Tests mit vielen kleinen Dateien, (e) speicherintensive Tests und (f) Wechsel zwischen mehreren Code-Snapshots und Python-Umgebungen. Wo möglich zusätzlich eine **reale repräsentative Pytest-Suite**; synthetische Tests ersetzen keine realen Vergleichsmessungen.

- **Topologien.** Ein Host mit verschiedenen Workerzahlen, mehrere Hosts mit unterschiedlichen nutzbaren Kapazitäten und mehrere angemeldete Batches mit einem vorrangigen Auftrag und möglichen vorgezogenen Starts am Batch-Ende. Messungen umfassen knappes Host-RAM, Erhöhung und Absenkung der Batch-Priorität, Gleichstände und mehrere Batches mit derselben Codequelle. Auslaufende Versuche werden ihrem ursprünglichen Batch zugerechnet.

**MS-AK-02 · Abdeckung der Versuchsmatrix.** Das Versuchsregister ordnet die tatsächlich gelaufenen Fälle den Workloads und Topologien zu. Es belegt die reale Pytest-Stichprobe, unterschiedliche Hostkapazitäten und Workerzahlen sowie konkurrierende Batches mit Prioritätswechsel und Gleichstand. Abweichungen und fehlende Vergleichsmöglichkeiten sind ausgewiesen. **Messbefund.** 1.186 Einzelbeobachtungen in 232 Registerzeilen auf drei Hosts. Fünf Ereignisfolgen belegen Gleichstand. Prioritätswechsel und Rückkehr zum wartenden Auftrag. Die physischen Hosts sind baugleich. Abweichende CPU-Kapazitäten wurden kontrolliert begrenzt.

## MS-03 · Versuchsbedingungen und Auswertung

**MS-03 · Versuchsbedingungen reproduzierbar festhalten.** Vergleichsläufe halten Versionen, Parameter, Umgebung, Cachezustand, Testauswahl und Wiederholungen fest. Vollständige Läufe machen Streuung und Messaufwand nachvollziehbar.

- **Wiederholbarkeit:** genügend vollständige Durchläufe und abgeschlossene Tests je Variante erfassen, um Streuung sichtbar zu machen. Mindestens fünf Wiederholungen pro praktikabler Konfiguration als Ausgangspunkt; bei teuren Langläufern ist ein dokumentierter statistisch begründeter reduzierter Versuchsplan zulässig. Keine anteilige erfundene Testarbeit als Messwert. Median, p95, Streuung und – soweit die Stichprobe es erlaubt – Unsicherheits- beziehungsweise Konfidenzintervalle berichten. Knapp unterschiedliche Werte sind **kein nachgewiesener Geschwindigkeitsgewinn**.

**MS-AK-03 · Reproduzierbarkeit und Aussagesicherheit.** Für dieselbe Testauswahl sind Versionen, Parameter, Umgebung, Cachezustand, Warm-up, Variantenreihenfolge und Einzelwiederholungen belegt. Pro praktikabler Konfiguration liegen mindestens fünf vollständige Wiederholungen vor oder der reduzierte Plan ist begründet. Median, p95 und Streuung sowie bei tragfähiger Stichprobe Unsicherheitsintervalle sind aus den Belegen nachvollziehbar. Unvollendete Tests liefern keinen abgeschlossenen Arbeitswert. **Messbefund.** Für dieselben 57 Tests ergeben fünf vollständige Wiederholungen je Variante 6,292 s Median mit Einzelstarts und 1,001 s mit 20er-Gruppen. Median, p95 und Extremwerte stimmen mit der veröffentlichten Tabelle überein. p95 ist bei fünf Wiederholungen deskriptiv. Paarweise Einzelwerte, Warm-up-Regel und Begründungen reduzierter Vergleiche stehen im Bericht.

## MS-04 · Phasenprofile und Kennzahlen

**MS-04 · Engpässe anhand von Phasenprofilen zuordnen.** Für die Vergleiche werden die in der Profiling-Tabelle definierten End-to-End-, Pytest-, Scheduler-, Transfer-, Cache-, Umgebungs- und Ergebnisprofile gemessen. Die End-to-End-Zeit endet mit dem letzten dauerhaften Pflichtresultat.

| Profiling | Verpflichtende Messgrößen und Vergleiche |
|---|---|
| **End-to-End-Batchprofil** | Wanduhrdauer vom Batch-Eingang bis zur **dauerhaften serverseitigen Bestätigung des letzten erforderlichen logischen Ergebnisses samt Pflichtartefakten** (`C_max`), tatsächliche Wartezeit vor dem ersten Start, überlappende Bearbeitungszeit der Batches und aktive Bearbeitungsdauer, Durchsatz gewichteter abgeschlossener Testarbeit, nützliche Worker-Auslastung, vermeidbare und begründete Leerlaufzeit, Streuung prognostizierter/tatsächlicher letzter Arbeitsabschlüsse der beteiligten Worker, Tail-Zeit, ETA-Prognosefehler und Peak-Ende-/Transferereignisse. |
| **Python-/Pytest-Profil** | Interpreterstart, Imports, Plugin-Autoload, Collection, Setup/Call/Teardown, Assertion-Rewriting und `.pyc`-Hit/Miss, Kosten einzelner vs. gemeinsamer Pytest-Sessions und Fixture-Auswirkungen. Messung mit Pytest-Hooks; optional `python -X importtime`, `cProfile` und geeigneten Import-/CPU-Tracern. |
| **Rust-/Scheduler-Profil** | CPU-Zeit, Zuteilungslatenz nach Worker-Freigabe (Median/p95/p99), Zeit von bestätigter Prioritätsänderung bis Fokuswechsel und erstem zulässigen Start, auslaufende Arbeit, Häufigkeit und Dauer lokaler Neuplanung, Lock-Contention und Allokationen bei steigender Test- und Hostanzahl. Jede Freigabe trägt ihre Fokus- und Plangeneration. |
| **SSH-/Transfer-Profil** | Verbindungswiederverwendung, Snapshot-Hits/Misses, übertragene Bytes, Kopien, Datenrate, Pufferspeicher, Blockgrößen, Vorlade-Treffer, Stau/Backpressure, Zeitpunkt der Bereitstellung sowie Konflikte mit Ergebnistransfers. |
| **Cache-/Dateisystem-/RAM-Profil** | Disk-Code-Cache und kalter/warmer Betriebssystem-Dateicache, validierte `.pyc` aus dem Snapshot, Belegung des temporären Disk-Arbeitsbereichs und freigegebene Bytes, I/O, Page Faults, RAM-Spitzen, Swap und Cleanup-Zeit. |
| **Abhängigkeiten-/Umgebungs-Profil** | Kosten von Neuerstellung/Neuinstallation vs. Wiederverwendung einer reproduzierbaren, versionierten Python-Umgebung; Korrektheit bei Umgebungswechseln. |
| **Ergebnis-/Datenbank-Profil** | Serialisierung, Log-/Artefaktgrößen, Rücktransport, dauerhafter Schreib-Ack, Warteschlangen, Sync-Anteile und sichere Überlappung mit weiterer Testarbeit. |

Die Auswertung erfasst den Einfluss von Prozess- und Pluginstart, Umgebungstreffern, Scheduler-Neuplanung und überlapptem Ergebnistransport. Sie weist Worker-Auslastung, Endzeitstreuung und Batch-Makespan gemeinsam aus.

**MS-AK-04 · Sieben Phasenprofile und Engpässe.** Der Bericht ordnet Messungen den sieben Profilbereichen zu. Er vergleicht isolierte und gemeinsame Pytest-Sessions, Plugin-Autoload, Umgebungswechsel, Vollneuplanung und inkrementelle Ready-Queue sowie den überlappten Ergebnistransport bei Fehlern. Für den Scheduler sind Nachbelegungslatenz (p50/p95/p99), Replan-CPU, Worker-Auslastung, Endzeitstreuung und Batch-Makespan ausgewiesen. Messaufwand, Gleichwertigkeit und Grenzen sind je Vergleich nachvollziehbar. **Messbefund.** Der Bericht ordnet Messreihen sieben Profilbereichen zu. In D000 liegen bei 1.500 Freigaben Median, p95 und p99 bei 727, 4.082 und 5.406 µs. D000 misst den instrumentierten Dispatch-Pfad. Reale Pytest-Läufe, Profilaufwand und Testumgebungen sind gesondert ausgewiesen.

## MS-05 · Messpunkte und Korrelation

**MS-05 · Messpunkte je Lauf korrelieren.** Phasen erhalten monotone Start- und Endzeitpunkte sowie die vorgesehenen Korrelationskennungen. Überlappende Intervalle gehen nur einmal in die gemessene Endzeit ein.

**Messpunkt-Vertrag:** Für die Nachverfolgung sind mindestens monotone Start-/Endzeitstempel und Korrelationen `batch_id`, `snapshot_id`, `test_id`, `attempt_id`, `host_id`, `worker_id`, `block_id` sowie getrennte Phasen für `collect`, `cache_lookup`, `transfer`, `materialize`, `python_start`, `import`, `setup`, `call`, `teardown`, `result_upload`, `result_durable_ack` und `cleanup` vorzusehen. Prioritätsänderungen, Fokuswechsel und Startfreigaben binden außerdem die aktuelle Batch-Priorität und Plan-/Fokusgeneration. Ein Ereignis enthält nach Möglichkeit Bytezahlen, Treffer oder Miss im Disk-Code-Cache und verwendete Workerzahl. Überlappende Phasen dürfen **nicht zu einer scheinbaren Wanduhr-Gesamtdauer aufsummiert** werden. Profile dürfen keine Geheimnisse, Testdateiinhalte oder SSH-Schlüssel protokollieren.

**MS-AK-05 · Korrelation und Messende.** Eine Ablaufspur ordnet überlappende Phasen mit lokalen monotonen Zeitstempeln den jeweiligen Batches, Versuchen, Hosts, Workern und Blöcken zu. Der Messendpunkt auf der Serveruhr ist das letzte dauerhaft bestätigte Pflichtresultat samt Artefakten. Spätere Lernbestätigungen und Slotfreigaben sind separat ablesbar. Die Spur enthält ausschließlich zugelassene Metadaten. **Messbefund.** Für D000 ergeben das letzte ACK bei 3.483.267 µs und die Aufnahme bei 176.098 µs eine Batchdauer von 3,307169 s. Der ergänzende Lauf bestätigt dauerhafte Artefakte. Die vollständige Korrelation ist offen. Die zugeordneten Spuren weisen keine gemeinsame Ereigniskette mit Snapshot-, Versuchs-, Worker- und Block-ID bis zum dauerhaften Pflicht-ACK samt separaten späten Lern-ACKs und Slotfreigaben nach.

## Ergebnisse und Belege

Auf drei Testhosts wurden 24 Maßnahmen verglichen. Die Hauptauswertung umfasst 563 quittierte Vergleichsbatches mit 18.479 logischen Testabschlüssen. In der ergänzenden Auswahl mit 282 SpecRoad-Tests und warmem Projektbytecode betrugen die gemessenen Zeiten 2,34 s mit einem Pytest-Start pro 24er-Paket und 1,15 s mit fortgeführter Sitzung und laufzeitbasiertem Nachschub.

- [Ergebnisbericht mit Entscheidungsmatrix](../../ShardPacer_Machbarkeitsstudie_Ergebnisse.md)
- [Versuchsaufbau und Wiederholung](../../README.md)
- [Versuchsregister mit Einzelreihen](../../ergebnisse/20261205-4e31b7/versuchsregister.csv)
- [Prüfsummen der Originalbelege](../../ergebnisse/20261205-4e31b7/SHA256SUMS)
- [Vergleich von 10 und 100 ms Planungsbudget](../../ergebnisse/20261208-planbudget/Vergleich.md)
- [Vergleich der Pytest-Sitzungen und Verteilverfahren](../../ergebnisse/20261208-batchlaufzeit/Auswertung.html)
