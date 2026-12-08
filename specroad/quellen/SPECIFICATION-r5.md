# ShardPacer – Spezifikation

**Stand 06.12.2026.** Diese Fassung enthält den Abgleich mit den versandten Spezifikationsfassungen, die Projektprioritäten vom 02.12.2026 und die Produktentscheidungen aus Phase 0.

**Grundlage:** Spezifikation vom 30.11.2026, Repository-Stand `d019aaa`

**Erste Version.** Rust verteilt die Tests eines aktiven Batches über bestehende SSH-Verbindungen. Je Host dienen ein verifizierter Disk-Code-Cache und passende Python-Umgebungen mehreren Workern. Der Runner kann einen Transportblock in den Prozess-RAM vorladen. Jeder Versuch schreibt seine Testdateien in einen isolierten Disk-Arbeitsbereich ohne Größenbegrenzung durch ShardPacer. Für den letzten offenen Test auf einem langsamen Host ist höchstens eine zusätzliche Beschleunigungskopie je anderem geeigneten Host zulässig.

Zur ersten Version gehört die vollständige Kommandozeile `shardpacer` für Bedienung, Verwaltung und CI-Betrieb. [CLI-Befehle und Beispiele](#kommandozeile-cli)

## Ziel

ShardPacer ist ein eigenständiger Scheduler für verteilte Aufgaben. Mehrere Projekte beziehungsweise Repositorys können Testaufrufe als Batches beim zentralen Server anmelden. **Der Server konzentriert neue Testzuteilungen immer auf genau einen aktiven Batch eines Projekts und versucht, diesen Testaufruf fertigzustellen.** Die **zur Laufzeit änderbare Projektpriorität** bestimmt, welches Projekt den Fokus erhält; weitere Batches warten. Alle für den aktiven Batch geeigneten freien Worker werden in seine Verteilung einbezogen. Bereits laufende Versuche eines zuvor aktiven Batches dürfen beim Fokuswechsel geordnet auslaufen. Der erste Adapter unterstützt **Pytest ab Version 9.0.0** (unterstützte Hauptversion 9.x). ShardPacer erhält Produktcode, Testcode und die auszuführende Testauswahl und führt die Python-Tests auf geeigneten Hosts aus. **Rust übernimmt das Scheduling und die gesamte Verteilung; pytest-xdist ist keine Abhängigkeit.** Der Kern arbeitet mit generischen Aufgaben, sodass weitere Testframeworks und beliebige Rechenprozesse später ergänzt werden können.

ShardPacer verfolgt drei aufeinander aufbauende Ziele:

1. **Ein Testaufruf im Fokus:** Zuerst wird anhand der aktuellen Projektprioritäten genau ein aktiver Batch ausgewählt. Ohne höher priorisierten Gegenauftrag bleibt dieser bis zum Abschluss bevorzugt; es gibt keine reguläre gleichzeitige Verteilung neuer Tests auf mehrere Batches.
2. **Systematische Laufzeitkenntnis im aktiven Batch:** Jede wiederkehrende Aufgabe soll auf jedem **geeigneten Runner-Host** mindestens einmal ausgeführt werden, um die Laufzeitdatenbank zu vervollständigen. Das hat innerhalb des ausgewählten Batches in der initialen Lernplanung Vorrang vor dessen reiner Beschleunigung. Lernbedarf eines wartenden Projekts überstimmt nicht die Projektpriorität. Die ausdrücklich geregelte Abbruch- und Schätzausnahme für extrem langsame Hosts bleibt zulässig.
3. **Früheste dauerhafte Fertigstellung.** Bei jeder Zuteilung berücksichtigt der Scheduler die verbleibende Arbeit, gemessene Hostlaufzeiten und freie Kapazitäten. Er gleicht die Restlast geeigneter Worker aus. Begrenzte Ergebnisübertragungen und Rückstaukontrolle schützen Server und Runner bei vielen gleichzeitigen Abschlüssen.

Das Ziel „alle ausgelastet und möglichst gleichzeitig fertig“ bezieht sich auf die **nützliche Arbeit der beteiligten geeigneten Worker und Hosts am aktiven Testaufruf**. Es verbindet einen möglichst kleinen spätesten Abschluss (Makespan) mit geringer vermeidbarer Leerlaufzeit und ausgewogenen prognostizierten Restlasten. Es ist keine Garantie exakt identischer Endzeiten: Unteilbare Tests, Laufzeitunsicherheit, Eignung, Abhängigkeiten und Ressourcenlimits bleiben maßgeblich. Künstliches Warten oder nutzlose Zusatzarbeit nur für eine gleichzeitige Endanzeige ist unzulässig.

## Projektprioritäten und ein aktiver Testaufruf (verbindlich)

**Nutzerentscheidung vom 02.12.2026:** ShardPacer versucht jeweils genau einen Testaufruf eines Projekts fertigzustellen. Projektprioritäten sind während des Betriebs änderbar und können den Fokus zu einem anderen Projekt verschieben. Die frühere allgemeine Verteilung neuer Tests über sämtliche angemeldeten Batches wird damit ersetzt.

1. **Projekt und Testaufruf unterscheiden:** Jedes Projekt hat eine stabile `project_id`; jeder angemeldete Testaufruf eine eigene `batch_id` mit genau einer Projektzuordnung. Ein Batch bindet seine Testauswahl, Codeversion und Umgebung. Mehrere Batches desselben Projekts bleiben getrennte Aufrufe und werden nicht zusammengelegt.
2. **Priorität je Projekt:** `project_priority` ist eine gespeicherte ganze Zahl, Standard **0**; ein größerer Wert bedeutet höhere Priorität. Alle noch offenen und später angemeldeten Batches dieses Projekts verwenden dessen jeweils aktuellen Wert. Der Wert gehört zum Projekt und wird nicht als dauerhaft eingefrorene Einzeltestpriorität kopiert.
3. **Genau ein Fokus für neue Zuteilungen:** Unter den zugelassenen Batches ohne dauerhaften Endzustand wird das Projekt mit der höchsten Priorität gewählt. Innerhalb dieses Projekts gilt die serverseitige Eingangsreihenfolge der offenen Testaufrufe. Ein unterbrochener Aufruf behält seinen ursprünglichen Platz. Bei gleicher höchster Priorität bleibt der bereits aktive Batch im Fokus; andernfalls entscheidet die älteste serverseitige Eingangsfolge eindeutig. Ein gleich priorisierter neuer Aufruf verdrängt den laufenden nicht. Gibt es keinen zugelassenen offenen Batch, bleibt der Fokus leer.
4. **Live ändern und wechseln:** Der Bediener kann die Priorität eines Projekts während laufender Tests erhöhen oder senken, ohne Server oder Runner neu zu starten. Der Server speichert die Änderung, bewertet den Fokus sofort neu und aktualisiert Warteschlange und Prognosen. Wird dadurch ein anderes Projekt bevorzugt, werden neue Zuteilungen für den bisherigen Batch gestoppt; frei werdende geeignete Worker erhalten anschließend Arbeit des neu aktiven Batches.
5. **Begonnene Arbeit geordnet behandeln:** Ein Prioritätswechsel allein bricht laufende Tests nicht ab und setzt keine Ergebnisse zurück. Begonnene Versuche laufen unter den bisherigen Fehler-, Abbruch-, Ergebnis- und Bereinigungsregeln aus. Bereits begonnene, nachgewiesen nicht unterbrechbare Fixture-/Session-Gruppen dürfen nur bis zu ihrer sicheren Gruppengrenze weiterlaufen; diese Grenze und ihre Auswirkung auf den Wechsel werden angezeigt. Andere noch nicht begonnene Tests eines bereits übertragenen Blocks bleiben zurückgestellt. Vorübergehend können deshalb Versuche verschiedener Projekte laufen; neue Startentscheidungen haben trotzdem genau einen Batch im Fokus.
6. **Restarbeit erhalten:** Abgeschlossene Ergebnisse und Messungen des zurückgestellten Batches bleiben gültig, soweit ihre bisherigen Bindungen gelten. Noch offene Tests, Lernbedarf und bereits begonnene Versuche bleiben eindeutig zugeordnet. Wenn dieser Batch wieder den Fokus erhält, werden nur seine noch erforderlichen Versuche geplant; erfolgreiche logische Tests werden nicht allein wegen des Fokuswechsels wiederholt.
7. **Alte Reservierungen und Prefetch binden den Fokus nicht:** Noch nicht begonnene Zuteilungen und Vorladeaufträge tragen eine Plan-/Fokusgeneration. Nach einem Wechsel dürfen veraltete Aufträge keinen neuen Teststart auslösen. Nicht benötigte Vorpuffer werden sicher freigegeben oder nachvollziehbar zurückgestellt, ohne den aktiven Batch zu behindern; verifizierte Code-Cache-Inhalte dürfen bestehen bleiben. Vor einer neuen Startfreigabe werden Fokus, Priorität, Planstand, Eignung und reale freie Kapazität erneut geprüft.
8. **Alle Versuchsarten folgen dem Fokus.** Innerhalb des aktiven Batches haben geeignete Lernmessungen Vorrang vor regulärer Arbeit. Als letzte Möglichkeit zur Beschleunigung gilt die Regel für den letzten offenen Test. Nach einem Fokuswechsel laufen bereits gestartete Versuche unter ihrer ursprünglichen Batch-ID aus. Der Scheduler rechnet ihre belegten Slots dem jeweiligen Host an.
9. **Abschluss und begrenzte Parallelität:** Nach Erfüllung aller erforderlichen Batch-Ergebnisse einschließlich dauerhafter Bestätigung wählt der Server den nächsten offenen Aufruf nach denselben Prioritätsregeln. Noch laufende Lern-, Rücktransport- oder Cleanup-Arbeit bleibt sichtbar und belegt ihre tatsächlichen Ressourcen bis zur Freigabe. Bei zu wenig parallelisierbarer Arbeit, ungeeigneten Hosts oder einer Blockade wird der Grund angezeigt; andere wartende Projekte werden nicht automatisch als Lückenfüller gestartet. Die Projektpriorität kann vom Bediener geändert werden, um einen anderen Aufruf vorzuziehen.
10. **Nachvollziehbarkeit.** CLI, API und Monitor zeigen die gespeicherte Projektpriorität, den aktiven Batch, Wartegründe, Fokuswechsel und deren Auslöser. Die Projektpriorität lässt sich über CLI und Monitor zur Laufzeit ändern. Auslaufende Versuche werden ihrem ursprünglichen Batch zugeordnet und nicht als neu zugeteilte Arbeit des aktuellen Fokus gezählt. Wiederholte Änderungen verwenden den zuletzt bestätigten Stand.

**Beispiel:** Projekt A und Projekt B haben Priorität 0. A1 läuft, A2 und B1 warten; ein neuer gleich priorisierter Aufruf startet keine zweite Verteilung. Der Bediener setzt B auf Priorität 10. Bereits laufende A1-Tests laufen geordnet aus, neue freie Slots werden mit B1 belegt. Nach Abschluss von B1 wird – sofern keine höher priorisierte Arbeit wartet – A1 mit seinem erhaltenen Rest fortgesetzt, bevor A2 an die Reihe kommt. Eine Absenkung der Priorität kann denselben Wechsel auslösen.

## Phase 0 und Entscheidung für die erste Version

Die Machbarkeitsstudie ist abgeschlossen. Auf drei EliteDesks wurden 24 Maßnahmen verglichen und 563 quittierte Vergleichsbatches mit 18.479 logischen Testabschlüssen geprüft. Der Messplan, der Ergebnisbericht und der reproduzierbare Harness dokumentieren auch die untersuchten Alternativen. [Messplan](ShardPacer_Machbarkeitsstudie_Messplan.md) · [Ergebnisbericht](ShardPacer_Machbarkeitsstudie_Ergebnisse.md) · [Messharness](phase0/README.md)

Für die erste Version gelten vier Entscheidungen.

1. **Wiederkehrende Einrichtung vermeiden.** Worker lesen denselben verifizierten Disk-Snapshot. Sie verwenden passende Python-Umgebungen und bestehende SSH-Verbindungen erneut. Der Adapter bündelt ausdrücklich kompatible Tests in einer Pytest-Session und meldet jede Testidentität und jedes Ergebnis einzeln.
2. **Nach gemessener Hostleistung planen.** Die hostbewusste Greedy-Zuordnung, lokale Verschiebungen und Tausche sowie eine vorbereitete Ready-Queue bilden den Scheduler. Die geringste erwartete Zeit bis zur dauerhaften Ergebnisbestätigung bestimmt den Plan. Bei vergleichbaren Laufzeiten darf ein Treffer im Disk-Code-Cache die Hostwahl entscheiden.
3. **Übertragung begrenzen.** Rust lädt je Host höchstens einen kommenden Block als Bytes und Manifest vor. Nach Worker-Zuteilung folgen Snapshot-Prüfung, Bereitstellung und Python-Vorbereitung. Ergebnisse und Pflichtartefakte werden mit begrenzter Parallelität übertragen und je Versuch dauerhaft bestätigt.
4. **Am Batch-Ende auf anderen Hosts mitrechnen.** Läuft nur noch der letzte benötigte Test auf einem langsamen Host, darf jeder andere geeignete, voraussichtlich früher fertige Host höchstens eine zusätzliche Kopie dieses Tests übernehmen. [Beschleunigungskopien für den letzten offenen Test](#beschleunigungskopien-für-den-letzten-offenen-test)

Tiefere Vorladepuffer und eine Rust-Materialisierung bereits vor der Worker-Zuteilung sind für eine spätere Neubewertung zurückgestellt. Der Messharness enthält die Vergleichsvarianten.

### Reproduzierbare Versuchsmatrix

- **Workloads:** mindestens (a) viele sehr kurze Tests mit hoher Ereignisrate, (b) gemischte kurze/mittlere/lange Tests, (c) wenige langlaufende CPU-intensive Tests, (d) I/O-intensive Tests mit vielen kleinen Dateien, (e) speicherintensive Tests und (f) Projektwechsel zwischen mehreren Code-Snapshots und Python-Umgebungen. Wo möglich zusätzlich eine **reale repräsentative Pytest-Suite**; synthetische Tests ersetzen keine realen Vergleichsmessungen.
- **Topologien.** Ein Host mit verschiedenen Workerzahlen, mehrere Hosts mit unterschiedlichen nutzbaren Kapazitäten und mehrere angemeldete Batches mit genau einem aktiven Fokus. Messungen umfassen knappes Host-RAM, Erhöhung und Absenkung der Projektpriorität, Gleichstände und mehrere Aufrufe desselben Projekts. Auslaufende Versuche werden ihrem ursprünglichen Batch zugerechnet. Die manuelle Worker-Kalibrierung ist ein eigenes Produktfeature.
- **Kontrollierte Vergleiche:** für jede Optimierung eine verständliche **Baseline** ohne die Option und wenigstens eine Versuchsvariante mit Option, bei identischen Tests, Code-Snapshots, Abhängigkeiten, Workerzahlen, Ergebnisanforderungen und – soweit möglich – Systemlast. Sowohl **Cold-Cache**- als auch **Warm-Cache**-Betrieb getrennt ausweisen. Als externe Referenz sind **gewöhnliches Pytest ohne ShardPacer** und, wo vergleichbar, **pytest-xdist ausschließlich im Benchmark** zulässig; xdist wird dadurch ausdrücklich **keine ShardPacer-Laufzeitabhängigkeit**. Die Reihenfolge von Varianten alternieren/randomisieren; Warm-up und Messphase dokumentieren.
- **Wiederholbarkeit:** genügend vollständige Durchläufe und abgeschlossene Tests je Variante erfassen, um Streuung sichtbar zu machen. Mindestens fünf Wiederholungen pro praktikabler Konfiguration als Ausgangspunkt; bei teuren Langläufern ist ein dokumentierter statistisch begründeter reduzierter Versuchsplan zulässig. Keine anteilige erfundene Testarbeit als Messwert. Median, p95, Streuung und – soweit die Stichprobe es erlaubt – Unsicherheits- beziehungsweise Konfidenzintervalle berichten. Knapp unterschiedliche Werte sind **kein nachgewiesener Geschwindigkeitsgewinn**.
- **Fairness und Korrektheit:** Anzahl und Identität ausgeführter Tests, Fixture-Semantik, Side Effects, Ergebnisgleichheit, Fehlerbilder, Testisolation, Ressourcenlimits und Datenpersistenz müssen gleichwertig bleiben. Ein schnellerer Lauf mit ausgelassenen oder anders ausgeführten Tests gilt **nicht** als Optimierung. Zusätzliche CPU-/RAM-Last und Profiling-Overhead separat messen.

### Profilings und Kennzahlen (Pflichtumfang)

| Profiling | Verpflichtende Messgrößen und Vergleiche |
|---|---|
| **End-to-End-Batchprofil** | Wanduhrdauer vom Batch-Eingang bis zur **dauerhaften serverseitigen Bestätigung des letzten erforderlichen logischen Ergebnisses samt Pflichtartefakten** (`C_max`), getrennte Wartezeit ohne Fokus und aktive Bearbeitungsdauer, Durchsatz gewichteter abgeschlossener Testarbeit, nützliche Worker-Auslastung, vermeidbare und begründete Leerlaufzeit, Streuung prognostizierter/tatsächlicher letzter Arbeitsabschlüsse der beteiligten Worker, Tail-Zeit, ETA-Prognosefehler und Peak-Ende-/Transferereignisse. |
| **Python-/Pytest-Profil** | Interpreterstart, Imports, Plugin-Autoload, Collection, Setup/Call/Teardown, Assertion-Rewriting und `.pyc`-Hit/Miss, Kosten einzelner vs. gemeinsamer Pytest-Sessions und Fixture-Auswirkungen. Messung mit Pytest-Hooks; optional `python -X importtime`, `cProfile` und geeigneten Import-/CPU-Tracern. |
| **Rust-/Scheduler-Profil** | CPU-Zeit, Zuteilungslatenz nach Worker-Freigabe (Median/p95/p99), Zeit von bestätigter Prioritätsänderung bis Fokuswechsel und erstem zulässigen Start, auslaufende Arbeit, Häufigkeit und Dauer lokaler Neuplanung, Lock-Contention und Allokationen bei steigender Test- und Hostanzahl. Jede Freigabe trägt ihre Fokus- und Plangeneration. |
| **SSH-/Transfer-Profil** | Verbindungswiederverwendung, Snapshot-Hits/Misses, übertragene Bytes, Kopien, Datenrate, Pufferspeicher, Blockgrößen, Vorlade-Treffer, Stau/Backpressure, Zeitpunkt der Bereitstellung sowie Konflikte mit Ergebnistransfers. |
| **Cache-/Dateisystem-/RAM-Profil** | Disk-Code-Cache und kalter/warmer Betriebssystem-Dateicache, validierte Projekt-`.pyc`, Belegung des temporären Disk-Arbeitsbereichs und freigegebene Bytes, I/O, Page Faults, RAM-Spitzen, Swap und Cleanup-Zeit. |
| **Abhängigkeiten-/Umgebungs-Profil** | Kosten von Neuerstellung/Neuinstallation vs. Wiederverwendung einer reproduzierbaren, versionierten Python-Umgebung; Korrektheit bei Umgebungswechseln. |
| **Ergebnis-/Datenbank-Profil** | Serialisierung, Log-/Artefaktgrößen, Rücktransport, dauerhafter Schreib-Ack, Warteschlangen, Sync-Anteile und sichere Überlappung mit weiterer Testarbeit. |

**Messpunkt-Vertrag:** Für die Nachverfolgung sind mindestens monotone Start-/Endzeitstempel und Korrelationen `project_id`, `batch_id`, `snapshot_id`, `test_id`, `attempt_id`, `host_id`, `worker_id`, `block_id` sowie getrennte Phasen für `collect`, `cache_lookup`, `transfer`, `materialize`, `python_start`, `import`, `setup`, `call`, `teardown`, `result_upload`, `result_durable_ack` und `cleanup` vorzusehen. Prioritätsänderungen, Fokuswechsel und Startfreigaben binden außerdem die aktuelle Projektpriorität und Plan-/Fokusgeneration. Ein Ereignis enthält nach Möglichkeit Bytezahlen, Treffer oder Miss im Disk-Code-Cache und verwendete Workerzahl. Überlappende Phasen dürfen **nicht zu einer scheinbaren Wanduhr-Gesamtdauer aufsummiert** werden. Profile dürfen keine Geheimnisse, Testdateiinhalte oder SSH-Schlüssel protokollieren.

### Nachweise und Abnahme

Zeitprofile, Engpassrangfolge, Entscheidungsmatrix und Implementierungsprioritäten stehen im Ergebnisbericht. Für die Produktabnahme gelten die Akzeptanzkriterien dieser Fassung. Gleiche Testidentitäten, Fixture-Semantik, Isolation und vollständige Ergebnisbestätigung sind bei jeder Leistungsoptimierung nachzuweisen. Zur Abnahme des gewählten Ausführungsmodus wird die Isolation auf dem Zielhost geprüft.

## Server und Runner

- Der zentrale Steuerungsserver verwendet **SQLite 3** auf dem Steuerungshost. Dort speichert er Versuche, Ergebnisse, Artefaktzuordnungen, Bestätigungszustände und Laufzeitmessungen dauerhaft.
- Der Server registriert Projekte und ihre Batches, speichert die zur Laufzeit änderbaren Projektprioritäten und bestimmt genau einen aktiven Testaufruf. Er plant dessen neue Aufgaben und Versuche, berücksichtigt alle noch belegten Slots und speichert Ergebnisse und Messwerte dauerhaft. Anmeldung weiterer Batches startet keine zweite unabhängige Verteilung.
- Jeder Runner-Host braucht einen SSH-Zugang. Der Server initiiert sämtliche Verbindungen zu Runnern ausschließlich mit SSH-Public-Key-Authentifizierung. Die Verbindung muss ohne interaktive Eingabe funktionieren. Passwortauthentifizierung und interaktive SSH-Authentifizierung werden nicht unterstützt. Der Server prüft den registrierten Hostschlüssel.
- Der Server verwendet authentifizierte SSH-Verbindungen je Runner wieder. Während Tests laufen, darf er pro Host **einen** kommenden Testblock in einen eigenen, begrenzten Prozess-RAM-Puffer übertragen. Bereitstellung und Python-Vorbereitung beginnen mit der Zuteilung eines freien, bereinigten Workers.
- Bei freiem, bereinigtem und zugeteiltem Worker schreibt der Runner temporäre Arbeitsdateien direkt aus dem SSH-Datenstrom an ihre Zielpfade im isolierten Disk-Arbeitsbereich. Fehlende unveränderliche Objekte veröffentlicht er nach der Inhaltsprüfung im gemeinsamen Disk-Code-Cache.
- Pro Runner-Host ist die Anzahl gleichzeitig nutzbarer Worker-Slots konfigurierbar. Das Limit gilt gemeinsam für alle Batches und umfasst zusätzliche Lern- und Beschleunigungsversuche. Änderungen wirken live. Beim Absenken laufen bestehende Aufgaben regulär aus, während neue Starts warten, bis unter dem neuen Limit wieder Kapazität frei ist.
- Der Server-Host kann über SSH, etwa über localhost, als gewöhnlicher Runner registriert werden. Er verwendet denselben Ausführungscode und dieselben Regeln für Kapazität, Messung und Bereinigung.
- **Rust ist die verbindliche Implementierungssprache** für den zentralen Server, Scheduler, Dispatcher, SSH-Transport und Runner-Steuerung. Ziele sind niedriger Ressourcenverbrauch und geringe Latenz. Pytest selbst bleibt die Python-Testengine; ein schlanker Python-Adapter/ein Pytest-Plugin darf die dafür benötigten Pytest-Hooks bereitstellen. Die in einer älteren Fassung diskutierte C-Alternative ist keine Anforderung mehr.

## Kommandozeile (CLI)

Alle Bedien- und Verwaltungsaufgaben müssen mit `shardpacer` aus einer Shell oder einem CI-Job ohne interaktives Terminal ausführbar sein. Auf dem Steuerungshost startet `shardpacer server start` den zentralen Dienst. Clientbefehle verwenden das konfigurierte Serverziel oder die globale Option `--server ZIEL`. Mehrere Clients greifen auf dieselbe Warteschlange, dieselben Projektprioritäten und Ergebnisse zu. Mit `shardpacer monitor` lässt sich zusätzlich die Live-TUI öffnen.

### Befehle

| Aufgabe | Befehle nach `shardpacer` | Verhalten |
|---|---|---|
| Steuerungsdienst betreiben | `server start`, `server status`, `server stop` | Dienst starten, Erreichbarkeit prüfen und geordnet beenden. Angenommene Aufrufe und bestätigte Ergebnisse bleiben beim Wiederanlauf zugeordnet. |
| Projekte verwalten | `project add PROJEKT --repo REPO`, `project list`, `project show PROJEKT`, `project set-priority PROJEKT WERT`, `project remove PROJEKT` | Repository und stabile Projekt-ID zuordnen. Eine Prioritätsänderung gilt sofort für alle offenen Aufrufe des Projekts. Abmelden schließt die Annahme neuer Batches. Bereits angenommene Aufrufe werden weiter bearbeitet und ihre Ergebnisse bleiben abrufbar. |
| Runner verwalten | `runner add HOST --ssh ZIEL --slots N`, `runner list`, `runner show HOST`, `runner check HOST`, `runner set-slots HOST N`, `runner remove HOST` | SSH-Ziel und Slots registrieren, Verbindung und Hostschlüssel vom Steuerungshost aus prüfen, Belegung und Sperrgründe anzeigen. Slotänderungen wirken live. Beim Abmelden enden neue Zuteilungen an diesen Host. Laufende Versuche, ausstehende Bestätigungen und Bereinigung werden geordnet abgeschlossen. |
| Tests auswählen und einreichen | `test list --project PROJEKT --snapshot STAND --env UMGEBUNG`, `batch submit --project PROJEKT --snapshot STAND --env UMGEBUNG AUSWAHL` | Der Adapter listet die Pytest-Node-IDs des gewählten Stands auf. Bei der Annahme bindet der Server den Batch an Projekt, aufgelösten Snapshot, Umgebung und Auswahl. |
| Warteschlange und Batches bedienen | `status`, `batch list [--project PROJEKT]`, `batch show BATCH`, `batch tests BATCH`, `batch wait BATCH`, `batch cancel BATCH` | Projektpriorität, Fokus, Wartegründe, Fortschritt, ETA und Einzelteststatus abfragen. Auf Abschluss warten oder einen ausgewählten Batch ausdrücklich abbrechen. |
| Live-Monitor öffnen | `monitor` | Öffnet die interaktive TUI. Skripte lesen Fokus, Wartegründe und Belegung mit `shardpacer --json status`. |
| Ergebnisse, Versuche und Artefakte abrufen | `batch results BATCH [--test TEST]`, `batch attempts BATCH [--test TEST]`, `attempt show VERSUCH`, `attempt logs VERSUCH`, `attempt artifacts VERSUCH`, `artifact get ARTEFAKT --output DATEI` | Logisches Testergebnis und einzelne Versuche mit Host, Zweck, Phasenzeiten und Bestätigungsstand anzeigen. Artefakte anhand der aufgelisteten Kennung herunterladen. |
| Laufzeiten abfragen | `timing list --project PROJEKT [--test TEST] [--runner HOST]` | Laufzeithistorie und Lernabdeckung anzeigen. Messungen, Schätzungen und Teilmessungen tragen ihren jeweiligen Qualitätszustand. |
| Workerzahl kalibrieren | `calibration run HOST --project PROJEKT --snapshot STAND --env UMGEBUNG --tests-from DATEI --workers LISTE`, `calibration list`, `calibration show ID` | Kalibrierung für denselben Testsatz mit den angegebenen Workerzahlen, etwa `4,6,8`, starten. Unter der zurückgegebenen Kalibrier-ID sind die Dauern je Kandidat und der gespeicherte Grenzwert abrufbar. |
| Einstellungen verwalten | `config list`, `config get SCHLÜSSEL`, `config set SCHLÜSSEL WERT` | Gültige Einstellungen und wirksame Werte ausgeben. Projekt- und runnerspezifische Werte werden mit `--project PROJEKT` bzw. `--runner HOST` adressiert. Der Server prüft Wert und Geltungsbereich und bestätigt die Änderung. |

### Einreichen und im Skript auf den Abschluss warten

`batch submit` erwartet eine von drei Auswahlformen. `--all` wählt die vollständige Testsuite des Snapshots. Mit dem wiederholbaren `--test NODE-ID` lassen sich einzelne Tests angeben. `--tests-from DATEI` liest eine UTF-8-Liste mit einer vollständigen Node-ID pro Zeile. `--tests-from -` liest dasselbe Format von der Standardeingabe. Die Textausgabe von `test list` liefert dieses Zeilenformat. So lassen sich auch Aufrufe mit Zehntausenden Tests ohne einzelne Shell-Argumente pro Test einreichen. Der Server gibt den Batch erst frei, wenn der Client die Übertragung seiner Auswahl vollständig abgeschlossen hat. Ergibt die vollständig eingelesene oder per Collection aufgelöste Auswahl null Tests, weist der Server den Aufruf mit Exitcode 2 ab. Es entsteht kein startbarer Batch.

Nach dauerhaft bestätigter Annahme gibt `batch submit` im Textmodus allein die Batch-ID aus. Mit `--json` steht sie im Feld `batch_id`. Der Client kehrt zurück und der Batch läuft unabhängig weiter. Ein Skript kann bei der Einreichung `--request-id SCHLÜSSEL` mitgeben. Der Server bindet den Schlüssel je Projekt atomar an den vollständig angenommenen Auftrag und dessen Batch-ID. Auch bei zwei gleichzeitigen identischen Einreichungen entsteht genau ein Batch. Bei einer Wiederholung vergleicht der Server die eingereichten Auftragsdaten einschließlich Snapshot-Angabe, Umgebung und Auswahl. Für einen passenden Auftrag liefert er die bestehende Batch-ID mit dem ursprünglich aufgelösten Snapshot und der gebundenen Auswahl. Das gilt auch, wenn der angegebene Branch inzwischen einen anderen Stand hat. Abweichende Auftragsdaten meldet er mit Exitcode 2 als Konflikt. Neue, eigenständige Aufrufe dürfen dieselben Tests enthalten.

`batch wait` liefert den dauerhaft gespeicherten Endzustand. Beim regulären Abschluss speichert der Server mit dem letzten erforderlichen verwertbaren Ergebnis und seinen Pflichtartefakten im selben Transaktionsschritt den Ausgang nach Adapterregeln (Exitcode 0 oder 1). Bei einem bestätigten `batch cancel` speichert er den Abbruch (4). Ist ein noch erforderliches Ergebnis nach einem nachgewiesenen Infrastrukturfehler endgültig unerreichbar und erlaubt der Adapter keine sichere Fortsetzung, speichert er den Infrastrukturfehler samt Grund (3). Vorübergehender Verlust der Verbindung, fehlender Fokus, belegte Slots oder ausstehende Bestätigung halten den Batch offen. Ein Verbindungsfehler des wartenden Clients kann lokal Exitcode 3 liefern und verändert den Batchzustand nicht.

Der Server ordnet konkurrierende Abschluss-, Abbruch- und Fehlerereignisse eindeutig. Der erste dauerhaft festgeschriebene Endzustand bleibt auch nach Neustart verbindlich. Mit diesem Übergang endet die Freigabe neuer Starts. Bereits begonnene Versuche laufen bis zur sicheren Grenze. Der Server bestätigt ihre Pflichtdaten weiterhin je Versuch und führt späte Meldungen in der Historie. Ausstehende und nie gestartete Tests bleiben als solche erkennbar. Ihr fehlendes Ergebnis verzögert weder einen bestätigten Abbruch noch einen endgültigen Infrastrukturfehler. Wer nur das lokale Warten unterbricht, kann sich mit derselben Batch-ID erneut verbinden.

Beispiel für einen registrierten SpecRoad-Stand und eine Testliste in `tests.txt`.

```sh
shardpacer project set-priority specroad 10
batch_id=$(shardpacer batch submit --project specroad --snapshot ff304e1e --env apply1 --tests-from tests.txt)
shardpacer batch wait "$batch_id"
shardpacer --json batch results "$batch_id"
```

### Ausgabe und Exitcodes

`shardpacer --help` und die Hilfe jeder Befehlsgruppe und jedes Unterbefehls beschreiben Syntax, Optionen und Beispiele. `shardpacer --version` nennt die Clientversion. Steuerbefehle und Datenabfragen bieten mit der globalen Option `--json` eine dokumentierte, maschinenlesbare Antwort mit stabilen Feldnamen und IDs. Nutzdaten gehen an die Standardausgabe, Diagnosen an die Standardfehlerausgabe. Eine heruntergeladene Artefaktdatei enthält die Originalbytes.

| Exitcode | Bedeutung |
|---|---|
| `0` | Befehl erfolgreich. Bei `submit` ist der Batch angenommen, bei `wait` ist er nach den Regeln des Adapters erfolgreich abgeschlossen. |
| `1` | `batch wait` meldet einen regulär abgeschlossenen Batch mit Testfehlern. Das Abrufen dieser Ergebnisse mit `batch results` ist eine erfolgreiche Abfrage. |
| `2` | Ungültiger Aufruf oder abgewiesene Eingabe, etwa eine unbekannte ID, ein unzulässiger Konfigurationswert oder ein Schlüsselkonflikt. |
| `3` | Der Befehl scheitert an einem Verbindungs-, Server- oder Infrastrukturfehler, oder `batch wait` meldet einen endgültigen Infrastrukturfehler des Batches. |
| `4` | `batch wait` meldet einen vom Server bestätigten Batch-Abbruch. |

## Pytest-Unterstützung und Ausführungsarchitektur (verbindlich)

Der Adapter liefert stabile Aufgabenidentitäten, übernimmt Vorbereitung, Ausführung und Abbau und meldet Ergebnisse mit Phasenzeiten. Je Aufgabe gibt er zulässige Runner, sichere Wiederholbarkeit und Zulässigkeit paralleler Ausführungen an. Diese Angaben steuern Lernversuche, die Beschleunigung des letzten offenen Tests und erforderliche Wiederholungen nach bestätigten Infrastrukturfehlern.

1. **Unterstützte Versionen:** Die erste ShardPacer-Pytest-Integration unterstützt **`pytest >=9.0.0,<10.0.0`**, Mindestversion **9.0.0**. Stand 02.12.2026 ist **9.2.0** eine veröffentlichte Version und die **Referenzversion für Entwicklung und Integrationstests**; die untere Grenze 9.0.0 und die zugelassene 9.x-Reihe sind vor der Implementierungsabnahme gegen reale Testsuiten zu verifizieren. Pytest 9.x benötigt Python **3.10 oder neuer**. Ältere Pytest-Hauptversionen werden durch diese Erstfassung ausdrücklich nicht zugesichert. Eine spätere Erweiterung des Versionsbereichs bedarf eines Kompatibilitätstests und einer Spezifikationsänderung.
2. **Umgebung prüfen und wiederverwenden.** Der Runner prüft vor dem Start Interpreter, ABI, Plattform, Pytest, Abhängigkeiten und benötigte Plugins. Ein Fingerprint einschließlich Paketversionen und Inhaltsprüfsummen bezeichnet die isolierte Umgebung. Ein Treffer verwendet die geprüfte Umgebung unmittelbar. Bei einem Miss baut der Runner die passende Umgebung isoliert auf und veröffentlicht sie erst nach erfolgreicher Prüfung. Parallel genutzte Umgebungen sind gegen Löschung gesperrt. Der Versuch speichert den tatsächlich verwendeten Fingerprint. Eine nicht erfüllbare Anforderung liefert eine verständliche Diagnose.
3. **Eingaben:** ShardPacer erhält einen definierten Stand des **Produktcodes**, den dazugehörigen **Testcode**, relevante Konfigurationen (`pyproject.toml`, `pytest.ini`, `conftest.py` usw.), einen Abhängigkeits-/Umgebungsverweis und eine Testauswahl (einzelne Tests oder mehrere Tests). Der Code-Stand wird für einen Batch eindeutig versioniert bzw. per Inhalts-Hash identifiziert.
4. **Testermittlung und Identität.** Der Adapter liefert über Pytest-Hooks die Node-ID und eine strukturierte logische Identität für jeden ausgewählten Test einschließlich seiner Parameter. Der Batch bindet Snapshot, Adapter- und Umgebungsversion. Bei unterschiedlichen Pytest-Anzeigenamen darf eine Zusammenführung nur anhand eines eindeutigen, geprüften Parameterbezugs erfolgen. Dieser kann bei geeigneten Parametern aus Position und Fingerprint des tatsächlichen Werts bestehen.
5. **Keine zweite Verteilungsinstanz:** **pytest-xdist wird nicht für Scheduling oder Verteilung verwendet und ist keine benötigte Laufzeitabhängigkeit** von ShardPacer. Der Rust-Scheduler entscheidet selbst, welcher Host/Worker welche Tests und Testgruppen erhält, einschließlich Lernen, spekulativer Versuche, Kapazitätsgrenzen und Replanungen. Der Pytest-Aufruf erfolgt auf dem Zielhost lokal, z. B. über `python -m pytest` mit gezielt ausgewählten Node-IDs. Pytest führt weiterhin Testfunktionen, Fixtures, Parametrisierung, Setup, Call und Teardown aus. Auf xdist-spezifische Plugins oder Fixtures angewiesene Tests können zusätzliche Kompatibilitätsanpassungen benötigen; solche Fälle müssen erkennbar sein.
6. **Strukturierte Rückmeldungen.** Der Adapter meldet je Test und Versuch Node-ID, Ausgang, Fehlerdetails, Setup-/Call-/Teardown-Phasen, Laufzeiten und Log-/Artefaktreferenzen. Subtests, Skip, XFail, XPass sowie Setup-, Teardown- und Collection-Fehler sind jeweils zuordenbar. Der Server erhält die Einzelresultate auch bei einer gemeinsamen Session oder einer teilweise bearbeiteten Gruppe. Solange ein für den Testausgang erforderlicher Teardown aussteht, bleibt die Meldung vorläufig. Der Adapter ordnet auch einen Fehler beim gemeinsamen Fixture-Abbau den betroffenen Ergebnissen gemäß der Referenzausführung zu.
7. **Kompatible Sessions.** Der Adapter kennzeichnet, welche Tests eine frische Pytest-Session gemeinsam nutzen können, welche Fixture-Verbünde zusammen ausgeführt werden müssen und welche Tests einen eigenen Prozess benötigen. ShardPacer verwendet Gruppen für die nachweislich kompatiblen Tests. Voraussetzung sind die korrekte Lebensdauer der Fixtures sowie ein überprüfbar sauberer Zustand an jeder zulässigen Testgrenze. Fehlt die Freigabe für eine gemeinsame Session, laufen unabhängig ausführbare Tests einzeln. Erfordert die Fixture-Semantik einen unteilbaren Verbund, muss dieser als Ganzes sicher isolierbar sein. Andernfalls meldet der Adapter die fehlende Eignung auf diesem Runner vor dem Start. Eine unteilbare Gruppe darf nur an ihrer sicheren Grenze unterbrochen werden. Ein Transportblock kann mehrere getrennte Sessions enthalten. Wiederholte Aufrufe von `pytest.main()` in einem langlebigen Prozess sind kein Ausführungsmodus.
8. **Plugin-Auswahl.** Ein geprüftes Projektprofil lädt alle benötigten Plugins und Fixtures explizit und kann Autoload abschalten. Fehlt ein solcher Nachweis, gelten die Plugin-Einstellungen des Projekts. Die Assertion-Introspektion bleibt Teil des Ergebnisvertrags.

**Dokumentationsgrundlage (Stand 02.12.2026):** [Pytest-Versionshistorie](https://docs.pytest.org/en/stable/changelog.html), [Python-Kompatibilität](https://docs.pytest.org/en/stable/backwards-compatibility.html), [Pytest-Aufruf und Hinweis zu `pytest.main`](https://docs.pytest.org/en/stable/how-to/usage.html), [Fixture-Lebenszyklen](https://docs.pytest.org/en/stable/how-to/fixtures.html). Die Festlegung der Mindestversion ist eine **ShardPacer-Produktentscheidung**, keine technische Mindestanforderung für das Ausführen einzelner Tests mit Pytest allgemein.

## Blockweise Übertragung von Testgruppen (verbindlich)

**Ziel:** Den SSH-, Paketierungs- und Start-Overhead vieler kleiner Tests vermindern, ohne das feingranulare, lernende Rust-Scheduling aufzugeben. Der Server **bildet übertragbare Testblöcke** und sendet die benötigten Dateien und Testlisten in Blöcken an die ausgewählten Hosts/Worker; **jedes Testelement bleibt eine einzeln identifizierbare, messbare und disponierbare Aufgabe**.

1. **Blockbildung.** Ein Block besitzt Block-ID, Repository-/Snapshot-ID, ausgewählte Node-IDs, Umgebungsverweis und ein Manifest mit Dateipfaden, Inhalts-Hashes und Größen. Rust bildet Blöcke für denselben Zielhost anhand der erwarteten Laufzeit, Paketgröße, vorhandener Inhalte, Fixture-Grenzen und noch verteilbarer Arbeit. Auch bei kleinen Restmengen sollen geeignete Slots sinnvoll ausgelastet werden.
2. **Produkt- und Testcode.** Das Manifest referenziert die unveränderlichen Inhalte im gemeinsamen Disk-Code-Cache des Zielhosts. Über SSH werden nur fehlende Inhaltsobjekte übertragen. Mehrere Revisionen und Projekte können denselben Host und identische verifizierte Objekte nutzen. Die Bindung an den konkreten Snapshot und die passende Python-Umgebung gilt für jeden Versuch.
3. **SSH-Transport und Worker-Vorbereitung.** Beim Vorladen empfängt Rust Bytes und Manifest im begrenzten Host-RAM-Puffer. Erst nach Zuteilung eines freien, bereinigten Workers prüft und veröffentlicht der Runner die fehlenden Snapshot-Objekte. Er entpackt die Arbeitsdateien aus dem Puffer oder direkt aus dem SSH-Strom in den Disk-Arbeitsbereich. Darauf folgt die Python-/Pytest-Vorbereitung. Der Datenstrom wird stückweise mit Flusskontrolle verarbeitet. Archivpfade und Symlinks dürfen Schreibzugriffe ausschließlich innerhalb des zugewiesenen Bereichs erlauben.
4. **Blöcke nach Platzbedarf aufteilen.** Überschreitet ein teilbarer Block die konfigurierte Paketgröße oder reicht der tatsächlich freie Platz für seine Bereitstellung nicht aus, bildet der Dispatcher kleinere Blöcke unter Beachtung der Fixture-Grenzen. Bereits vorhandene Snapshot-Objekte werden gemeinsam gelesen und benötigen beim Bereitstellen keinen zusätzlichen Platz.
5. **Ausführung und Einzelmessungen:** Ein empfangener Block stellt Dateien und die Liste der geplanten Tests bereit. Der Rust-Runner kontrolliert die Ausführung und gibt den im Block enthaltenen Tests weiterhin **einzeln nachweisbare** Status, Zeiten und Ergebnisse. Wo die Isolation es zulässt, darf eine gemeinsame Pytest-Session den Python-Startoverhead reduzieren. Andernfalls reduziert die Blockübertragung nur den Transport-/Vorbereitungs-Overhead, während die Tests separat gestartet werden. Der Server darf Gruppenzeiten nicht mit individuellen Testlaufzeiten verwechseln; Paketierungs-, SSH-, Entpack-, Python-Start- und Teardown-Zeiten bleiben gesondert messbar.
6. **Inkrementelle Verteilung.** Blockgrenzen erhalten die Möglichkeit, noch nicht begonnene Tests bei geänderter Laufzeit, Kapazität oder Projektpriorität neu zuzuordnen. Je Host kann während der Ausführung ein kommender Block im SSH-Puffer liegen. Bei Planwechsel wird seine Bindung erneut geprüft. Bei Teilbearbeitung werden bestätigte Einzelresultate übernommen. Für offene Tests wird vor einem neuen Versuch der tatsächliche Stand des alten Versuchs abgeglichen.
7. **Konfigurierbare Gruppierung:** Blockbildung ist eine reguläre Funktion mit konfigurierbaren Grenzen für **Tests je Block**, **Paketgröße** und optional eine **geschätzte Blocklaufzeit**. Die erste Version braucht keinen selbstlernenden Parameter-Tuner: Der Scheduler verwendet feste, überprüfbare Regeln und zeigt die Transport-/Gruppierungskosten in der Messdatenbank. Bei expliziter Einzeltest-Auswahl kann ein Block aus nur einem Test bestehen.
8. **Keine Veränderung des Sicherheitsvertrags:** In den Blöcken dürfen keine Dateien anderer Batches unkontrolliert verbleiben. Vor jedem separaten Testversuch beziehungsweise vor jeder als sicher gemeinsam ausgeführten Testgruppe ist eine saubere schreibbare Umgebung sicherzustellen; der Runner setzt die versuchseigenen Schreibpfade nach Einzelbestätigung zurück. Nur ausdrücklich freigegebener Fixture-Zustand bleibt bis zum sicheren Gruppenende bestehen. Können Gruppen- und Fixture-Semantik oder diese Isolation nicht gleichzeitig erfüllt werden, hat **Isolation Vorrang**, auch wenn dies den erhofften Startzeitgewinn reduziert.
9. **Blockgrenzen überstimmen keine Projektpriorität:** Neu disponierte Blöcke enthalten ausschließlich Tests des aktiven Batches. Auch ein bereits übertragener oder einem Worker vorgemerkter Block darf nach einem Fokuswechsel keine noch nicht begonnenen Tests des alten Batches starten; nur bereits begonnene, nachgewiesen nicht unterbrechbare Gruppen dürfen bis zur sicheren Grenze auslaufen. Vorladen, Cache-Treffer und große Gruppen rechtfertigen weder einen zweiten aktiven Batch noch eine alte Startfreigabe. Die Gruppierungsstrategie muss ihre maximale Verzögerung eines Prioritätswechsels messbar machen.

**Datenfluss:**

```text
Produktcode + Python-Testcode + Testauswahl
  -> Pytest-Adapter: Collection / Node-IDs
  -> Rust-Scheduler: genau einen Batch nach Projektpriorität auswählen
  -> dessen Lern-/Makespan-Restplan bei neuer Zuteilung erneut optimieren
  -> Zuordnung je Test mit aktueller Plan-/Fokusgeneration
  -> Rust-Dispatcher: Snapshot-/Hash-Manifest abgleichen; nur fehlende Inhalte übertragen
  -> SSH-Prefetch: je Host höchstens ein kommender Block (fehlende Bytes + Manifest)
  -> Worker wird frei, ist bereinigt und wird zugeteilt
  -> Rust prüft und veröffentlicht fehlende Inhalte im gemeinsamen Disk-Code-Cache
  -> Snapshot schreibgeschützt bereitstellen, isolierten Disk-Arbeitsbereich öffnen
  -> geprüfte Python-Umgebung: Pytest, Setup, Fixtures, Einzeltest bzw. kompatible Gruppe
  -> Ergebnis je Versuch und Pflichtartefakte asynchron zum Server übertragen
  -> dauerhafte Einzelbestätigung, Bereinigung und bestätigte Slot-Freigabe
```

## Asynchrones Vorausladen von Testblöcken

1. **Ein kommender Block je Host.** Rust darf während laufender Tests einen Block aus fehlenden Bytes und Manifest in gewöhnlichen Prozess-RAM übertragen. Eine Reservierung zählt ab Beginn der Übertragung bis zur Übergabe an einen zugeteilten Worker oder bis zum sicheren Verwerfen. Alle Slots eines Hosts teilen diese eine Vorlademöglichkeit. Ein Block, den ein Worker bereits übernommen hat, gilt als in Bearbeitung.
2. **Zustände und Reihenfolge.** Es gilt `planned → transferring → buffered_in_host_ram → worker_assigned → materializing_workspace → python_preparation → running → result_pending → durable_ack → cleanup → done`. Bis zur Worker-Zuteilung hat der Runner ausschließlich Transportbytes und Manifest im Puffer. Snapshot-Validierung, Entpacken, Veröffentlichung im Code-Cache, Imports, Collection und Fixtures beginnen erst nach der Zuteilung.
3. **Rückstau.** Das hostweite RAM-Budget begrenzt die Vorladebytes. Bei belegtem Puffer oder überschrittenem Budget wartet der nächste Vortransport. Ein freier Worker kann regulär direkt über SSH beliefert werden. Steuerdaten, laufende Versuche und notwendiger Ergebnisrücktransport haben Vorrang.
4. **Bindung und Fehler.** Der Runner prüft Batch, Fokus-/Plangeneration, Block und Snapshot vor der Verwendung. Überholte oder unvollständige Puffer werden verworfen. Ein Verbindungsabbruch und eine erneute Zustellung können keine doppelte Startfreigabe auslösen.
5. **Messung.** `prefetch_started` und `prefetch_buffered` erfassen Transferzeit, Nutzbytes und Pufferbelegung. `workspace_materialized`, `python_preparation_started`, `python_preparation_finished` und `test_started` erfassen die Schritte nach Zuteilung. Die ETA rechnet mit der verbleibenden Bereitstellungszeit.

## Gemeinsamer Disk-Code-Cache und isolierte Arbeitsbereiche

ShardPacer setzt für Arbeitsbereiche und Disk-Code-Cache keine Größenobergrenze. Jeder Versuch kann in seinem eigenen Arbeitsbereich den tatsächlich verfügbaren Platz des Dateisystems nutzen.

| Bereich | Inhalt und Lebensdauer |
|---|---|
| SSH-Vorpuffer im Prozess-RAM | Bytes und Manifest eines kommenden Blocks je Host bis zur Übernahme oder zum Verwerfen. |
| Persistenter Disk-Code-Cache je Host | Verifizierte, unveränderliche Snapshots aus Produktcode, Testcode und Konfiguration sowie gezielt freigegebener Projektbytecode. Alle Worker lesen denselben Snapshot schreibgeschützt. Der reguläre Betriebssystem-Dateicache kann häufig gelesene Seiten im RAM halten. |
| Temporärer Worker-Arbeitsbereich | Frischer, isolierter Schreibbereich auf Disk je Versuch. Der Runner ordnet Arbeitsverzeichnis, temporäre Dateien, Test-Home und schreibbare Test-Caches diesem Bereich zu. |

Der Runner bindet jeden Snapshot an Projekt, Revision und Inhaltsmanifest. Er veröffentlicht nur vollständig geprüfte Objekte atomar. Parallele Leser sehen eine vollständige Version. Ein erneuter Versuch mit unverändertem Stand fordert nur fehlende Objekte über SSH an. Aktive Referenzen schützen die benötigten Objekte vor Löschung, auch bei konkurrierender Cache-Pflege und beim Wiederanlauf.

Fehlt auf dem Datenträger Platz für einen neuen Start oder für neue Cache-Inhalte, entfernt der Runner nachweislich ungenutzte, rekonstruierbare ShardPacer-Objekte in der Reihenfolge ihrer letzten Nutzung. Er prüft nach jeder Löschung den freien Platz. Reicht er für neue Inhalte weiterhin nicht aus, wartet deren Aufnahme. Die Bereinigung eines Versuchs entfernt seine Schreibdaten und verwaiste Puffer. Andere aktive Versuche behalten ihre Referenzen. Die isolierten, geprüften Python-Umgebungen haben eine eigene Versionsbindung und denselben Schutz während der Nutzung.

Im Monitor erscheinen die Belegung des Disk-Code-Caches, der freie Platz auf dem Datenträger, Treffer, Misses, eingesparte Übertragungen, Verdrängungen und gepinnte Snapshots je Host. Für die RAM-Budgetierung zählen der Vorpuffer und der tatsächliche beziehungsweise erwartete Speicherbedarf der Prozesse. Ladezeit und übertragene Bytes fließen in die Prognose der Bereitstellungsdauer ein.

## Gezielte Wiederverwendung von Python-Bytecode

1. **Auswahl.** Die geprüfte Python-Umgebung verwendet die regulären Bytecode-Pfade für Standardbibliothek und installierte Pakete. Die zusätzliche Cache-Verwaltung beschränkt sich auf freigegebene Produkt- und Testmodule im Disk-Code-Cache. Der Runner respektiert die Bytecode-Schreibverbote des Projekts. Die optionale Wiederverwendung von Pytests Assertion-Rewriting-Bytecode setzt einen nachgewiesenen Treffer bei korrekter Assertion-Ausgabe voraus.
2. **Bindung.** Für einen Treffer müssen Quellinhalt, Snapshot, Quellpfadzuordnung, Python-Implementierung, Cache-Tag, Optimierungsmodus und relevante Umgebung passen. Für umgeschriebene Module gehören Pytest-Version, Rewriting-Konfiguration und erforderliche Plugins zum Schlüssel. Bei einem beschädigten Eintrag oder unklarer Zuordnung verwendet Python die Quelle. Die normale Python-Validierung bleibt wirksam.
3. **Schreibgrenzen.** Der Worker liest den Snapshot schreibgeschützt. Soweit das Projekt Schreiben erlaubt, entstehen neue `.pyc` während der Ausführung zunächst isoliert. Ausschließlich der Runner darf ein geprüftes Objekt atomar veröffentlichen. Bei parallelen Importen bleibt die veröffentlichte Version vollständig. Temporäre oder verworfene Artefakte verschwinden mit dem Versuch.
4. **Nachweis.** Der Monitor unterscheidet Projektbytecode-Belegung, tatsächliche Treffer, Misses und Neukompilierungen von eingesparten SSH-Übertragungen. Nach Versions- oder Pfadwechsel prüft der Adapter die Zuordnung erneut. [Pytest-Dokumentation zum Assertion-Rewriting](https://docs.pytest.org/en/stable/how-to/assert.html#assertion-introspection-details)

## Manuelle Worker-Kalibrierung (separates Feature)

- ShardPacer bietet eine **eigenständige, explizit startbare Kalibrierfunktion** für einen ausgewählten Host. Sie ist vom regulären Scheduler getrennt; während normaler Batches findet **keine automatische Workerzahl-Nachregelung** statt.
- Eingaben sind (a) eine **konkrete Testliste** und (b) eine **frei konfigurierbare Liste zu erprobender Workerzahlen**, z. B. `4, 6, 8, 10, 12`. Die Werte müssen auf dem Zielhost zulässig sein.
- Für **jede** Workerzahl wird **dieselbe vollständige Testliste** auf dem gewählten Host ausgeführt. Maßzahl ist die tatsächlich gemessene **Wanduhr-Gesamtdauer des vollständig abgeschlossenen Test-Batches**, einschließlich der in der Kalibrierung relevanten Phasen. Es gibt **keine festen Fünf-/Zehn-Minuten-Fenster** und keine anteiligen Schätzungen laufender Tests.
- Die Konfiguration mit der **kürzesten gültig gemessenen Gesamtdauer** gewinnt. ShardPacer zeigt je Workerzahl Dauer und Ergebnis der Kalibrierung an und speichert den gewählten Worker-Grenzwert für den Host. Nicht vergleichbare oder fehlgeschlagene Kalibrierläufe werden nicht stillschweigend als gültige Messungen gewertet.
- Eine Kalibrierung verändert nicht während regulärer Testläufe selbsttätig die Workerzahl. Falls zu einem späteren Zeitpunkt eine erneute Kalibrierung gewünscht ist, wird sie wiederum ausdrücklich gestartet.
- Für jede verglichene Workerzahl verwendet die Kalibrierung dieselbe Testliste, dieselbe Python-Umgebung und vergleichbare Disk- und Cachebedingungen.

## Begriffe, Identitäten und Messdaten

- Ein **Projekt** besitzt eine stabile `project_id` und die aktuelle `project_priority`. Mehrere Codeversionen und Testaufrufe gehören weiterhin demselben Projekt; eine neue Revision erzeugt keine neue Prioritätsdomäne.
- Ein **Batch** ist genau ein angemeldeter Testaufruf eines Projekts und enthält logisch einmal auszuführende **Aufgaben/Tests** mit stabilen Identitäten. Er besitzt eine eigene `batch_id` und serverseitige Eingangsfolge. Eine konkrete Ausführung einer Aufgabe auf einem Worker ist ein **Versuch**.
- Der **aktive Batch** ist der einzige Fokus für neue Testzuteilungen. **Zurückgestellte Batches** behalten Ergebnisse und Restarbeit; ihre bereits begonnenen Versuche können noch auslaufen. Ein Fokuswechsel ist kein neuer Batch, kein Testfehler und kein Zurücksetzen der Lernhistorie.
- Ein **Host** kann mehrere Worker-Slots haben. Die Lernabdeckung wird je **Test und geeignetem Host** erfasst; der Scheduler verplant die konkrete Kapazität je **Worker-Slot**. Soweit die Slots eines Hosts in ihrer Leistungsfähigkeit erheblich differieren, muss die Leistungsidentität entsprechend feiner abgebildet werden.
- Jeder Versuch hat eine eigene `attempt_id` und den Zweck `learning` (Hostmessung), `regular` (reguläre Bearbeitung) oder `speculative` (Beschleunigungskopie des letzten offenen Tests). Alle Versuche belegen reale Worker-Slots. Die Beschleunigungsgrenze bezieht sich auf die stabile `host_id` des Rechners über alle seine Worker und SSH-Verbindungen hinweg.
- Der Adapter meldet Ausgang, Aufbauzeit, Ausführungszeit und Abbauzeit getrennt. Der Server persistiert je Versuch Batch, Test, Host, Worker, Zweck, Ergebnis, Zeitstempel, Phasenzeiten und Abbruchgrund. Aufrufer können Status, Ergebnisse und Messwerte nach Batch und Aufgabe abfragen.
- Laufzeitwerte haben ausdrücklich unterschiedliche Qualitätszustände: `measured` (vollständig tatsächlich gemessen), `estimated` (aus anderen Messungen geschätzt) und `incomplete/censored` (abgebrochen, nur eine untere Schranke beziehungsweise Teilmessung bekannt). Ein geschätzter Wert darf niemals stillschweigend wie ein Messwert behandelt werden.
- Schätzungen enthalten Herkunft, verwendeten Referenzhost und Referenzwert, Geschwindigkeitsfaktor, Stichprobengrundlage sowie die bekannte minimale verstrichene Laufzeit. Ein späterer vollständiger Messwert kann die Schätzung ersetzen; die Historie bleibt nachvollziehbar.
- Der Rust-Scheduler hält die für die aktuelle Planung relevanten Laufzeitschätzungen je Aufgabe und Runner im Arbeitsspeicher.
- Die Datenbank muss berücksichtigen können, wenn sich Testinhalt, Runner-Hardware oder relevante Laufzeitumgebung ändern und historische Messungen deshalb nicht mehr vergleichbar sind.

## Lernphase und vollständige Host-Abdeckung

1. **Lernphase beginnt innerhalb des Fokus zuerst.** Sobald ein Batch den Fokus erhält, identifiziert ShardPacer dessen fehlende Test-Host-Kombinationen. Die bloße Anmeldung eines wartenden Batches startet keine Lernversuche. Ganz neue Tests ohne jede Laufzeitmessung werden im aktiven Batch besonders früh berücksichtigt, weil sie unerkannt sehr lange dauern könnten. Fehlende Kombinationen erhalten dort zunächst Vorrang vor der reinen Beschleunigungsoptimierung; sie überstimmen nicht die Projektpriorität.
2. **Jeder Test auf jedem geeigneten Host.** Über mehrere Batches hinweg werden noch nicht erprobte Kombinationen gezielt eingeplant. Ein Host gilt nur als geeignet, wenn die Aufgabe dort sicher und technisch zulässig ist. Eine bloße Schätzung ist keine vollständige Messung; eine durch die Abbruchregel beendete Ausführung wird ausdrücklich als *versucht, aber nur geschätzt* geführt und nicht endlos erneut zur Pflichtmessung eingeplant.
3. **Paralleles Lernen.** Derselbe Test darf zu Messzwecken gleichzeitig auf mehreren, auch auf allen fünf geeigneten Hosts laufen, sofern parallele Ausführung für den Test zugelassen und die Umgebungen isoliert sind. Damit können die fünf Laufzeiten in einem Batch erhoben werden. Parallele Ausführung darf nicht unbeabsichtigt Seiteneffekte oder Ergebnisverfälschungen auslösen.
4. **Keine globale Lernbarriere.** Die initiale Zuteilung der Lernversuche des aktiven Batches hat Vorrang, aber sein regulärer Testlauf darf bereits beginnen, während Lernversuche auf anderen Hosts noch laufen. Sobald ein freier Worker keine vorrangige geeignete Lernarbeit dieses Batches übernehmen muss, kann er dessen reguläre Aufgaben ausführen. Lern- und reguläre Versuche teilen dieselben Kapazitätsgrenzen; es ist keine vollständige Beendigung sämtlicher Lernversuche nötig, um den Regelbetrieb aufzunehmen. Nach einem Fokuswechsel beginnen keine neuen Lernversuche des zurückgestellten Batches; bereits laufende dürfen nach ihren bisherigen Regeln auslaufen.
5. **Lernversuche ausmessen.** Ein noch laufender Lernversuch wird nicht allein deshalb beendet, weil auf einem anderen Host bereits ein gültiges Ergebnis desselben Tests vorliegt. Er läuft bis zur vollständigen Messung oder bis zu einer ausdrücklich zugelassenen Abbruchbedingung weiter.
6. **Ergebnis einmal übernehmen.** Das erste vollständig verwertbare, einschließlich seiner Pflichtartefakte dauerhaft gespeicherte Testergebnis erfüllt den logischen Test einmal. Weitere Lernversuche liefern unabhängige Messwerte. Widersprechende vollständige Testergebnisse erscheinen als Abweichung.
7. **Nach Lernabdeckung normal optimieren.** Für Test-Host-Kombinationen mit abgeschlossener Messung wird keine verpflichtende Exploration mehr erzeugt. Schätzwerte und Streuungen bleiben für Planung und Prognose nutzbar; erneute Messungen können zur Aktualisierung historischer Daten erfolgen.

Die Exploration darf die Dauer einzelner Batches erhöhen; dies ist eine bewusste Priorität zugunsten des langfristig vervollständigten Laufzeitmodells. Sie darf weder Projektpriorität und Batch-Fokus noch Host-Eignung, Sicherheitsregeln oder Slot-Limits verletzen.

## Sonderregel: extrem langsame Lernversuche abbrechen und schätzen

Bei einem Lernversuch für Test `t` auf einem langsamen Host `h_slow` wird geprüft, ob derselbe Test auf einem nachgewiesenen schnelleren geeigneten Host `h_fast` bereits vollständig gemessen wurde.

- Konfigurierbarer Schwellwert `learning_excess_timeout`: **Standard 30 Minuten**.
- Erreicht die **verstrichene Laufzeit** des Lernversuchs mindestens `gemessene_Laufzeit(t, h_fast) + learning_excess_timeout`, prüft der Scheduler, ob das logische Ergebnis in diesem Batch bereits dauerhaft vorliegt oder für diesen Batch ein konkreter, nach Adapterregeln sicherer Ersatzweg verfügbar ist. Nur dann bricht er den Lernversuch kontrolliert ab. Ist er die einzige sichere Möglichkeit für das noch fehlende Ergebnis, läuft er weiter. Der Worker wird nach dauerhafter Bestätigung seines Abbruchstatus und geprüftem Cleanup der zugehörigen Belegung frei.
- Der Scheduler ermittelt aus bereits **auf beiden Hosts tatsächlich gemessenen anderen Tests** einen repräsentativen Geschwindigkeitsfaktor `factor(h_slow, h_fast)`, beispielsweise als robusten Median der Laufzeitquotienten. Ausreißer, nicht vergleichbare Umgebungen und unsichere Daten sind zu berücksichtigen.
- Geschätzte Gesamtlaufzeit: `estimate(t,h_slow) = max(elapsed(t,h_slow), measured(t,h_fast) * factor(h_slow,h_fast))`. Die Schätzung kann nie kleiner sein als die bereits wirklich verstrichene Zeit.
- Der Eintrag wird mit `estimated` markiert. Die abgebrochene Ausführung und die gesicherte untere Laufzeitgrenze bleiben separat gespeichert. Die Schätzung darf nicht als voll vermessen ausgegeben werden.
- Wenn kein belastbarer Faktor aus vergleichbaren Referenzmessungen abgeleitet werden kann, wird **kein erfundener Schätzwert** gespeichert. Der Versuch darf trotzdem zum definierten Zeitpunkt beendet werden; er bleibt dann `incomplete/censored`, bis ein Faktor verfügbar ist oder eine echte Messung erfolgt.
- Die 30-Minuten-Regel gilt ausdrücklich für das zeitaufwendige Vervollständigen der Messdaten. Sie darf ein bereits benötigtes reguläres Batch-Ergebnis nicht ohne Ersatzstrategie beseitigen.

**Beispiel:** Ein Test benötigt auf einem schnellen Host 120 Minuten. Ein Lernversuch auf dem langsameren Host läuft noch. Liegt das Ergebnis für den aktuellen Batch bereits dauerhaft vor, wird der Lernversuch bei 150 Minuten (`120 + 30`) abgebrochen. Bei belastbarem Host-Faktor erhält die Laufzeithistorie eine gekennzeichnete Schätzung.

## Optimierungsziel nach der Lernplanung

Nach Auswahl des aktiven Batches anhand der Projektprioritäten behandelt der Scheduler die Zuordnung seiner unabhängigen Tests zu unterschiedlich schnellen Workern als Variante des **Unrelated Parallel Machine Scheduling (`R||Cmax`)**, sobald verwertbare Laufzeitwerte vorliegen. Neue Zuteilungen anderer Batches sind nicht Teil dieser Optimierung. Für Test `t` und Worker `w` bezeichnet `p[t,w]` die prognostizierte Dauer einschließlich relevanter Aufbau-, Ausführungs- und Abbauanteile; `x[t,w]` ist 1 bei Zuordnung, sonst 0.

Für den aktiven Batch im vereinfachten Fall ohne zusätzliche Reihenfolge- oder Kommunikationsabhängigkeiten gilt:

```text
minimize T
subject to:
    sum_w x[t,w] = 1                 für jeden noch regulär auszuführenden Test t
    sum_t p[t,w] * x[t,w] <= T       für jeden Worker-Slot w
    x[t,w] = 0                       für ungeeignete Kombinationen
    x[t,w] ∈ {0,1}
```

Mehrere Slots auf demselben Host bleiben durch die Host-Kapazität begrenzt. Bereits laufende Versuche einschließlich auslaufender Arbeit zuvor aktiver Batches, Wartezeiten, Datenübertragung, nicht parallelsichere Tests und gegenseitige Leistungsbeeinflussung sind im realen Scheduler zusätzlich zu berücksichtigen. Wartende Batches konkurrieren über ihre Projektpriorität um den Fokus; ihre offenen Tests werden nicht als zusätzliche Last in den aktiven Verteilungsplan aufgenommen.

Der Scheduler minimiert `C_max`, den Zeitpunkt der dauerhaften serverseitigen Bestätigung des letzten Pflichtresultats einschließlich seiner Pflichtartefakte. Unter vergleichbar schnellen Plänen bevorzugt er hohe nützliche Auslastung und ausgeglichene Restlasten. Tatsächliche Warteschlangen, Transfer und Ergebnisbestätigung fließen in die ETA ein.

## Scheduling mit hostbewusster Zuordnung und Ready-Queue

1. **Fokus und feste Belegung ermitteln.** Der Rust-Scheduler berücksichtigt Projektpriorität, Eingangsfolge, Host-Eignung und die aktuelle Kapazität. Laufende Versuche aller Batches, noch unbestätigte Rücktransfers, Bereinigung und gültige Reservierungen zählen zur belegten Kapazität. Er plant zuerst fehlende zulässige Lernmessungen des aktiven Batches.
2. **Greedy zuordnen.** Der Scheduler betrachtet für verbleibende Tests besonders die Bindung an wenige schnelle oder zulässige Hosts. Er wählt die Zuordnung mit günstigem prognostiziertem spätesten Abschluss, einschließlich Bereitstellung, Ausführung und dauerhafter Bestätigung. Cache-Treffer und fehlende Transferbytes dürfen bei vergleichbarer Laufzeit die Wahl beeinflussen. Sie überstimmen weder Eignung noch Fokus oder Lernpflicht.
3. **Restplan lokal verbessern.** Der Scheduler verschiebt oder tauscht noch nicht begonnene Aufgaben innerhalb eines begrenzten Rechenbudgets. Bei jeder Zuteilung aktualisiert er den Restplan und die Reservierungen. Längere geeignete Aufgaben können zuerst starten, soweit dies zum Plan und zu den Fixture-Grenzen passt.
4. **Freie Slots aus der Ready-Queue belegen.** Ein gültiger Plan stellt sofort startbare Aufgaben in einer priorisierten Queue bereit. Vor jeder Freigabe prüft der Scheduler aktuelle Fokus-/Plangeneration, Eignung, Slot- und RAM-Kapazität sowie bestätigtes Cleanup. Aufwendigere Planverbesserungen laufen getrennt vom Startpfad. Ihr Ergebnis darf nur für einen weiterhin aktuellen Zustand übernommen werden.
5. **Auf Änderungen reagieren.** Neue Ergebnisse, veränderte Restzeiten, Limits, Fokuswechsel und freie Slots lösen eine inkrementelle Neubewertung aus. Begonnene Arbeit läuft weiter. Bei einem letzten offenen Test prüft der Scheduler die unten definierte Kopienregel. Bei vielen gleichzeitigen Abschlüssen begrenzen Übertragungsparallelität und Rückstau die tatsächliche Last.

### Pseudocode für Planung und Ergebnisübernahme

```text
on_batch_registered_or_priority_changed(event):
    persist_event_and_update_open_batches(event)
    refresh_dispatch()

refresh_dispatch():  # auch bei Abschluss eines Batches oder geänderter Restzeit
    state = read_open_batches_attempts_capacities_and_runtime_models()
    state.active_batch = select_and_publish_focus_by_priority_and_FIFO(state, keep_active_on_tie=true)
    invalidate_obsolete_unstarted_reservations(state)
    account_for_running_attempts_pending_transfers_and_cleanup(state)
    if state.active_batch is none:
        publish_idle_focus_and_outstanding_work()
        return
    refresh_ready_queue_incrementally(state, initial_plan=host_aware_greedy, learning_first=true)
    improve_pending_assignments_in_background_by_moves_and_swaps(state.generation)
    form_bounded_transport_blocks_for_active_batch()
    prefetch_bytes_if_host_buffer_free(max_upcoming_blocks_per_host=1)
    for slot in free_clean_slots():
        task = next_eligible_unreserved_learning_or_regular_assignment(state.active_batch, slot)
        if task exists:
            revalidate_and_reserve_then_start(task, slot, current_focus_and_plan)
        else:
            try_last_test_copy(state.active_batch, slot)
        update_remaining_plan_and_capacities()
    publish_server_completion_ETA()

try_last_test_copy(batch, slot):
    test = sole_logical_test_still_missing_a_durable_result(batch)
    if test is absent:
        return
    origin = original_attempt_still_executing(batch, test)
    if origin is absent or not comparable_runtime_forecasts_available(test, origin, slot):
        return
    if not independently_parallel_safe_and_eligible(test, slot):
        return
    if slot.host_id == origin.host_id or host_is_running_or_reserved_for(batch, test, slot.host_id):
        return
    if predicted_durable_finish_of_copy_from_now(test, slot) >= expected_durable_finish_of(origin):
        return
    key = (batch.id, test.id, slot.host_id)
    reserve_once_durably_and_start_idempotently(key, slot, origin,
        recheck_focus_last_test_ETA_learning_priority_and_capacity=true)

on_attempt_result(attempt, result):
    verify_result_and_all_required_artifacts(attempt, result)
    with durable_transaction_for_batch(attempt.batch):
        delivery = record_or_compare_attempt_delivery(attempt, result)
        if delivery.conflicts_with_stored_content:
            return report_content_conflict(attempt.id)
        if batch_is_open(attempt.batch) and result_is_usable(delivery.stored_result):
            accept_first_logical_result_once(attempt, delivery.stored_result)
            if all_required_logical_results_are_durable(attempt.batch):
                record_adapter_outcome_and_revoke_unstarted_work(attempt.batch)
    acknowledge_this_attempt_and_stored_content(attempt.id, delivery.content_binding)
    if logical_result_is_durable(attempt.batch, attempt.test):
        retire_redundant_nonlearning_attempts_and_reservations(attempt.batch, attempt.test)
    refresh_dispatch()

on_confirmed_cancel_or_definitive_infrastructure_failure(batch, reason):
    with durable_transaction_for_batch(batch):
        if batch_is_open(batch):
            record_terminal_outcome_and_revoke_unstarted_work(batch, reason)
    refresh_dispatch()

on_cleanup_confirmed(host, slot, occupancy_id):
    release_if_current_occupancy_matches_and_all_started_attempts_acknowledged(
        host, slot, occupancy_id, require_verified_cleanup_and_safe_boundary=true)
    refresh_dispatch()

on_learning_attempt_progress(attempt):
    reference = measured_runtime_on_demonstrably_faster_eligible_other_host(attempt.test, attempt.host)
    if reference exists and needed_logical_result_is_secured_or_recoverable(attempt) and
       attempt.elapsed >= reference.duration + learning_excess_timeout:
        stop_learning_attempt(attempt)
        factor = robust_host_slowdown_factor_from_other_measured_tests(
                     attempt.host, reference.host)
        if factor is sufficiently_supported:
            estimate = max(attempt.elapsed, reference.duration * factor)
            persist_estimate_with_provenance(attempt, estimate, factor)
        else:
            persist_censored_lower_bound(attempt, attempt.elapsed)
        complete_result_transfer_and_cleanup_then_replan()
```

## Ergebnisübertragung und dauerhafte Einzelbestätigung

Ergebnisse, Logs und Pflichtartefakte fließen asynchron über die bestehenden SSH-Verbindungen. Ein konfiguriertes Limit beschränkt die Zahl ausstehender Übertragungen. Erreicht der Empfänger sein Limit, hält der Runner weitere Sendungen zurück und schützt die zugehörigen Daten. Andere verfügbare Slots können unter ihren eigenen Kapazitätsgrenzen weiterarbeiten.

Der Server prüft pro Versuch die Identität, die Vollständigkeit des Ergebnisses und die Inhaltsprüfsummen seiner Pflichtartefakte. Er übernimmt die Ergebnisreferenzen und die einmalige Zuordnung zum logischen Test atomar. **Jeder Versuch erhält sein eigenes dauerhaftes ACK**, sobald seine Pflichtdaten gesichert sind. Die Bestätigung wartet auf keinen anderen Versuch. Vorab sichtbare Metadaten kennzeichnen ausstehende Pflichtdaten. Optionale Artefakte dürfen bei ausdrücklicher Kennzeichnung separat eintreffen. Auch bei einem bereits beendeten Batch bleiben nachgelieferte Versuchsdaten ihrer ursprünglichen Belegung zugeordnet. Die Bestätigung ändert den festgeschriebenen Batch-Ausgang nicht.

Geht eine Verbindung nach Speicherung und vor Bestätigung verloren, liefert der Runner dieselbe `attempt_id` samt Inhaltsbindung erneut. Der Server prüft die bereits gespeicherten Daten und bestätigt die bestehende Aufnahme. Abweichendes Ergebnis oder abweichende Pflichtartefakt-Hashes unter derselben Versuchs-ID meldet der Server als Konflikt. Die erste gespeicherte Lieferung bleibt maßgeblich. Eine positive Bestätigung gilt ausschließlich für ihre Inhaltsbindung. Der Runner gibt einen Slot erst nach Einzelbestätigung und geprüftem Cleanup frei. Die logische Fertigstellung eines regulären Batches kann deshalb vor der Freigabe seiner letzten belegten Slots liegen.

## Beschleunigungskopien für den letzten offenen Test

**Auslöser.** Im aktiven Batch fehlt genau **ein** logisches Testergebnis. Alle anderen benötigten Ergebnisse und Pflichtartefakte sind dauerhaft bestätigt. Auf dem Ursprungshost läuft für diesen letzten Test noch die eigentliche Ausführung. Ein wartender Test, ein bereits beendeter Test mit ausstehendem Upload oder reiner Cleanup erfüllen die Bedingung nicht.

**Zielhost wählen.** Der Adapter muss die isolierte parallele Einzelausführung dieses Tests zulassen. Ein unteilbarer Fixture-Verbund kann dafür nicht als Gruppe wiederholt werden. Der Zielhost benötigt einen freien, bereinigten Slot, freie Ressourcen und eine passende Umgebung. Ein bereits laufender oder reservierter Versuch desselben Tests auf dem Zielhost hat Vorrang. Vorrangige geeignete Lernarbeit wird berücksichtigt. Mit vergleichbaren Laufzeitdaten muss die prognostizierte Zeit **ab jetzt** bis zum dauerhaften Ergebnis auf dem Zielhost kürzer sein als die erwartete Restzeit bis zum dauerhaften Ergebnis des Originals. In diese Rechnung gehen Bereitstellung, Transfer, Start, Ausführung und Ergebnisbestätigung ein. Bei unzureichender Grundlage läuft der Ausgangsversuch weiter.

**Feste Grenze je Host.** Der Ursprungshost führt das Original aus. **Jeder andere geeignete Host darf für diesen letzten Test in diesem Batch höchstens eine zusätzliche Beschleunigungskopie starten.** Die Grenze gilt über alle Slots und über die gesamte Laufzeit dieses Testaufrufs. Mehrere verschiedene Zielhosts dürfen gleichzeitig je eine Kopie übernehmen. Ein normal laufendes Original wird zur Beschleunigung weder abgebrochen noch auf einen anderen Host verlagert.

**Einmal reservieren und starten.** Der Server reserviert Slot und Kopienrecht atomar mit dem Schlüssel `(batch_id, test_id, host_id)` und einer eindeutigen `attempt_id`. Die Startfreigabe prüft Fokus, Planstand, letzten offenen Test, weiterhin laufendes Original, erwartete Zeitersparnis und freie Kapazität gemeinsam. Sie wird mit konkurrierenden Ergebnisübernahmen und Fokuswechseln in eine eindeutige Reihenfolge gebracht. Konkurrierende Slotmeldungen, Wiederverbindung, Dienstneustart oder ein späterer Fokuswechsel erneuern das Kopienrecht nicht. Ein vor dem Start nachweislich verworfener Auftrag kann freigegeben werden. Bei unklarem Startstatus wird dieselbe Versuchs-ID mit dem Runner abgeglichen. Der Runner behandelt wiederholte Zustellungen idempotent. Eine bereits gestartete Kopie verbraucht das Kopienrecht dieses Zielhosts, auch wenn sie fehlschlägt.

**Ein Ergebnis zählen.** Das erste verwertbare, dauerhaft bestätigte Testergebnis von Original oder Kopie schließt den logischen Test genau einmal ab. Auch ein regulär festgestellter Testfehler ist ein Testergebnis. Infrastrukturabbrüche und unvollständige Übertragungen erfüllen den Test nicht. Weitere vollständige Ausgänge werden dem jeweiligen Versuch zugeordnet, Abweichungen bleiben sichtbar. Ausstehende Kopieraufträge werden aufgehoben. Redundante bereits laufende Versuche werden an einer sicheren Grenze beendet oder laufen geordnet aus. Teilmessungen werden als `incomplete/censored` erfasst. Für jeden gestarteten Versuch werden Ergebnis oder Abbruchstatus, bestätigte Datenübernahme und Cleanup getrennt erfasst. Lernversuche dürfen nach ihren Lernregeln weiter messen.

**Beispiel mit drei Hosts.** Der letzte Test läuft langsam auf A. B und C haben je mehrere freie Slots und würden das Ergebnis jeweils früher liefern. B darf eine Kopie starten, C ebenfalls eine. Auf A, B und C laufen damit höchstens drei Versuche dieses Tests zur Ergebnisbeschaffung. Sobald einer ein verwertbares Ergebnis dauerhaft abgeliefert hat, zählt der Batch genau einen Testabschluss.

Die Kopiengrenze gilt für Beschleunigungsversuche. Parallele Lernmessungen und erforderliche Wiederholungen nach bestätigtem Infrastrukturfehler unterliegen ihren eigenen Eignungs- und Kapazitätsregeln.

## Endzeitprognose und Monitor

- ShardPacer muss für jeden offenen Batch mit berechenbarer Prognose eine **voraussichtliche Fertigstellungsuhrzeit** sowie eine erwartete verbleibende Dauer anzeigen (z. B. „voraussichtlich 09:42 Uhr“). Die Prognose wird bei jeder neuen Zuteilungsrunde, neuen Messungen, Abschluss von Aufgaben, Start/Abbruch von Versuchen, Prioritätsänderungen, Fokuswechseln, Änderung von Kapazitäten und Neubewertung von Wartezeiten aktualisiert.
- Die Prognose reicht bis zur dauerhaften Speicherung des letzten noch erforderlichen logischen Ergebnisses samt Pflichtartefakten. Lernarbeit, Transfer, Fixture-Abbau und Slot-Bereinigung gehen insoweit ein, wie sie diesen Zeitpunkt verzögern. Für danach noch belegte Slots zeigt der Monitor den Nachlauf gesondert. Unsicherheit in den Hostlaufzeiten wird angezeigt. Ein Prognoseintervall kann sie ergänzen.
- Die Live-TUI orientiert sich am SpecRoad-Testmonitor. Die Hauptansicht zeigt je Batch Projekt, aktuelle Projektpriorität, Status und Fortschritt, einschließlich wartender und abgeschlossener Batches. Sie kann auch das Herkunftsrepository des jeweiligen Batches anzeigen. Solange zugelassene offene Aufrufe vorliegen, ist genau ein Batch als aktiver Fokus markiert; andernfalls wird kein aktiver Batch angezeigt. Zurückgestellte Arbeit und noch auslaufende Versuche sind getrennt erkennbar. Die Projektpriorität kann im laufenden Betrieb geändert werden; die bestätigte Änderung und der daraus folgende Fokuswechsel werden sichtbar.
- Die ETA wartender Batches berücksichtigt deren Position hinter höher priorisierter und gleich priorisierter früherer Arbeit. Sie ist eine Prognose unter den aktuellen Prioritäten und Kapazitäten, keine Zusage bei späteren Änderungen. Kann der Server die Restdauer des aktiven oder eines wartenden Batches nicht abschätzen, liefert er für Uhrzeit und Restdauer jeweils `null` samt Wartegrund. Der Monitor zeigt diesen Grund. Sobald wieder eine Prognose möglich ist, erscheinen beide Zeitwerte.
- Für den aktiven Batch zeigt der Monitor die nützliche Worker-Auslastung, begründete Leerlaufzeiten und die erwarteten letzten Arbeitsabschlüsse der beteiligten Worker/Hosts. Damit ist erkennbar, ob die erneute Verteilung verbleibende Arbeit ausgleicht oder ein Langläufer das Ende bestimmt. Auslaufende fremde Batch-Arbeit wird bei Kapazität und Prognose gesondert berücksichtigt.
- Die Versuchsansicht zeigt den Lernfortschritt je Test und Host getrennt vom logischen Batch-Fortschritt. Beim letzten offenen Test zeigt sie Ursprungshost, erwartete Restzeit, mögliche frühere Ziel-ETA, je Zielhost reservierte oder gestartete Kopie, Versuchsstatus und den Ursprung des dauerhaft übernommenen Ergebnisses. Ein gesperrter Versuch oder ein belegter Slot erhält einen nachvollziehbaren Wartegrund.
- Die Runner-Übersicht zeigt je Host Slots, RAM-Budget, freien Platz auf dem Datenträger, Belegung des Disk-Code-Caches, Treffer/Misses, eingesparte SSH-Bytes, Verdrängungen und gepinnte Snapshots. Für Projektbytecode erscheinen Belegung, Treffer/Misses und Neukompilierungen separat. SSH-Vorpuffer, temporäre Disk-Arbeitsbereiche und tatsächliche Rückübertragungswarteschlangen sind einzeln erkennbar.

## Vollständige Isolation und Bereinigung der Testumgebung (verbindlich)

**Ziel und Invariante.** Testprozesse dürfen ausschließlich in ihren isolierten Arbeitsbereich schreiben. Nach jedem Versuch beseitigt der Runner dessen Schreibdaten und temporäre Ressourcen und prüft die Rücksetzung. Diese Regel gilt für reguläre Versuche, Lernmessungen, Beschleunigungskopien und manuelle Kalibrierung, auch nach Fehler, Platzmangel, Abbruch oder Wiederanlauf. Dauerhaft verwaltet der Runner die verifizierten Disk-Snapshots, freigegebenen Projektbytecode und geprüften Python-Umgebungen. Sie sind für Testprozesse schreibgeschützt.

1. **Isolierte, vergängliche Umgebung.** Jeder Versuch erhält im eigenen Disk-Arbeitsbereich frische, eindeutig zugeordnete Schreibpfade für Arbeitsverzeichnis, temporäre Daten, Test-Home, Caches, Artefakte und erzeugte Konfiguration. Der Adapter bindet auch die temporären Pfade von Python, Pytest und Kindprozessen an diesen Bereich. Auch absolute Pfade und Unterprozesse unterliegen der Schreibisolation. Geeignet sind etwa Container-/Mount-Namespaces mit schreibgeschützter Basis und kurzlebigem Overlay. Bei einer vom Adapter freigegebenen gemeinsamen Session darf nur der laut Fixture-Vertrag benötigte Gruppenzustand über die zulässigen Testgrenzen hinweg bestehen. Pflichtdaten bleiben je Versuch getrennt. An der sicheren Gruppengrenze wird auch der gemeinsame Zustand zurückgesetzt.
2. **Kein unkontrollierter Schreibzugriff auf den Host.** Host-Dateien außerhalb der isolierten Testumgebung dürfen weder überschrieben noch gelöscht werden. Benötigt ein Test absichtlich Schreibzugriff auf solche dauerhaften Hostpfade, ist dieser Test in dieser Betriebsart **nicht sicher ausführbar**, solange keine nachweislich vollständige Snapshot-/Rollback-Isolation bereitsteht. Bloßes Löschen des Arbeitsverzeichnisses würde den ursprünglichen Hostzustand **nicht** garantieren. Tests dürfen keine persistenten unkontrollierten Nebenprozesse oder freigegebenen Schreib-Mounts hinterlassen.
3. **Abschlussreihenfolge.** Jede Zuteilung bindet Host und Slot an eine über Wiederanläufe eindeutige Belegungs-ID. Bei einem Einzelstart gehört der Belegung ein Versuch, bei einer gemeinsamen Session gehören ihr die tatsächlich gestarteten Versuche an. Der Runner beendet an der zulässigen Grenze die zugehörigen Restprozesse. Nach dem dauerhaften Einzel-ACK entfernt und prüft er die versuchseigenen Schreibdaten. An der sicheren Gruppengrenze entfernt und prüft er zusätzlich den gemeinsamen Fixture-Zustand. Die Freigabe vergleicht die gemeldete Belegungs-ID atomar mit der aktuellen. Erst wenn die Belegung noch übereinstimmt, alle gestarteten Versuche einzeln bestätigt sind und die vollständige Rücksetzung geprüft ist, wird der Slot erneut zuteilbar. Eine verspätete oder doppelte Freigabe lässt eine spätere Belegung bestehen. Gemeinsam genutzte, schreibgeschützte Disk-Objekte und einem anderen Auftrag zugeordnete Vorpuffer behalten ihre Bindung.
4. **Dauerhafte Datenhaltung.** Laufzeitdatenbank, Ergebnisse, Schätzwerte, Eignung, Versuchshistorie und Bereinigungsstatus gehören auf den Server. Der Runner verwaltet seine verifizierten Basisobjekte, geschützte Daten bis zum Server-ACK und die für sichere Wiederanlieferung, Start-Deduplizierung und Bereinigung nötigen Zustandsdaten.
5. **Wiederanlauf.** Nach Absturz, Verbindungsverlust oder abgebrochenem Cleanup gleicht der Runner eigene Startaufträge und Versuchsverzeichnisse mit dem Server ab. Er übernimmt oder beendet identifizierte Restprozesse kontrolliert und stellt unbestätigte Pflichtdaten erneut zu. Erst wenn Prozesse beendet und erforderliche Daten quittiert sind, darf er verwaiste Bereiche bereinigen. Aktive Versuche und fremde Dateien sind geschützt.
6. **Cleanup-Fehler sind sichtbare Fehler.** Schlägt die vollständige Rücksetzung fehl, wird dies als eigener Status `cleanup_failed` protokolliert und im Server und in der TUI angezeigt. Der betroffene Worker darf keine weiteren Tests starten, bis eine sichere Wiederherstellung und Überprüfung erfolgt ist; bei fehlendem Isolationsnachweis wird der Host beziehungsweise betroffene Slot als nicht verfügbar markiert. Eine bloß teilweise Bereinigung darf nicht als erfolgreich gelten.
7. **Freier Platz vor neuen Starts.** Vor einem neuen Start prüft der Runner den freien Platz auf dem Dateisystem seiner Arbeitsverzeichnisse. Liegt er unter `runner_min_free_disk_space`, bereinigt der Runner zur Löschung freigegebene verwaiste oder unvollständig bereinigte Umgebungen, die älteste zuerst. Nach jeder Löschung prüft er den freien Platz erneut. Bleibt er unter der Schwelle, pausiert der Runner neue Starts und die TUI zeigt den Grund. Laufende Versuche können den verfügbaren Platz weiter nutzen. Aktive Arbeitsbereiche und Daten mit ausstehender Serverbestätigung bleiben geschützt. Scheitert ein Schreibzugriff beim Bereitstellen oder Ausführen tatsächlich an Platzmangel, meldet der Runner den Dateisystemfehler mit Versuchs-ID und Phase. Ein sicherer Neuversuch setzt ausreichend freien Platz voraus.
8. **Messung und Scheduling.** Die Phasenzeiten unterscheiden Testlauf, Ergebnisübertragung und Cleanup. Die für einen neuen Versuch verfügbare Kapazität wird erst nach bestätigter Freigabe der vorherigen Umgebung berücksichtigt. Der Scheduler darf weder einen noch laufenden Test noch einen nicht bereinigten Slot als verfügbar zählen.

**Ablauf eines Einzelversuchs (Implementierungsleitlinie).** Eine gemeinsame Session meldet die Freigabe ihrer Belegung nach den oben genannten Gruppenregeln.

```text
run_attempt(test, host, worker, occupancy_id):
    sandbox = create_isolated_disk_environment(test, worker)
    record_owned_sandbox_for_crash_recovery(sandbox, occupancy_id)
    result = execute_test_capturing_success_failure_or_abort(test, sandbox)
    stop_remaining_test_processes(sandbox)
    if not transfer_result_and_get_durable_server_ack(result):
        mark_pending_transfer_and_retry(sandbox)
        block_worker_release_until_transfer_and_cleanup(worker)
        return  # Versuch und Pflichtdaten bleiben bis zur Bestätigung zugeordnet
    remove_test_generated_files_overlays_mounts_and_workdirs(sandbox)
    if verify_original_host_filesystem_state(sandbox):
        mark_cleanup_succeeded(sandbox)
        report_verified_cleanup(host, worker, occupancy_id)
    else:
        mark_cleanup_failed(sandbox)
        quarantine_worker_until_restored(worker)
```

Der Rücksetzungsanspruch ist **technisch nur für vollständig isolierte Schreibzugriffe garantierbar**. ShardPacer muss daher den Testzugriff entsprechend beschränken oder eine echte Rollback-Umgebung einsetzen; ein unisolierter beliebiger Testprozess mit Schreibrechten auf dem Host lässt sich nicht verlässlich allein durch nachträgliches Aufräumen rückgängig machen.

## Konfiguration

| Parameter | Funktion | Ausgangswert / Vorgabe |
|---|---|---|
| `project_priority` | Gespeicherte Priorität je Projekt; zur Laufzeit änderbar, gilt für dessen offene und künftige Testaufrufe und bestimmt den einzelnen aktiven Batch-Fokus | ganze Zahl, Standard **0**; größerer Wert zuerst; aktiver Batch bleibt bei Gleichstand, sonst Eingangsreihenfolge |
| `profiling_enabled` | Strukturierte End-to-End- und Komponenten-Traces mit gesonderter Messung des Instrumentierungsaufwands | im Messharness aktiv, im Produkt nach Bedarf mit Datenschutzgrenzen |
| `profiling_run_id` | Kennung für vollständige Vergleichsläufe und Instrumentierungsdaten | pro Durchlauf eindeutig |
| `pytest_plugin_autoload_opt` | Im geprüften Projektprofil erforderliche Plugins explizit laden | bei unbekannter Verträglichkeit gelten die Plugin-Einstellungen des Projekts |
| `cache_aware_assignment_opt` | Erwartete Kosten der Bereitstellung aus dem Disk-Code-Cache bei vergleichbaren Hostlaufzeiten als nachrangiges Auswahlkriterium verwenden | nur mit geeigneten Messwerten, nach Fokus, Eignung und Lernabdeckung |
| `learning_excess_timeout` | Toleranz über der gemessenen Referenzlaufzeit, bis ein zu langsamer Lernversuch abgebrochen wird | **30 Minuten** (konfigurierbar) |
| `optimizer_time_budget` | Rechenzeitbudget für lokale Verschiebungen und Tausche im Hintergrund | konfigurierbar, Nachbelegung aus einem gültigen Plan hat Vorrang |
| `transfer_concurrency_limit` | Maximale Zahl gleichzeitig ausstehender Ergebnisübertragungen mit Einzelbestätigung | konfigurierbar, Rückstau bei Erreichen der Grenze |
| `prefetch_enabled` | **Nur SSH-Testblockübertragung** während laufender Tests in einen getrennten Host-RAM-Puffer; Worker-Bereitstellung und Python-Preparation folgen erst nach Freigabe | **ein** (verbindlich unterstützt) |
| `prefetch_host_ram_budget` | Maximale Nutzbytes im Vorpuffer eines Hosts für den einen kommenden Block | global konfigurierbar, hostweites RAM-Sicherheitslimit beachten |
| `runner_worker_slots` | Gleichzeitig nutzbare Slots pro Host; gemeinsames Limit für alle Batch- und Versuchstypen | bestehende Live-Konfiguration |
| `runner_min_free_disk_space` | Untergrenze freien Speicherplatzes auf dem Dateisystem der Arbeitsverzeichnisse vor neuen Starts | je Runner konfigurierbar, z. B. **10 GB** |
| `calibration_worker_counts` | Bei manueller Kalibrierung zu testende Workerzahlen | vom Benutzer übergebene Liste |
| `calibration_test_list` | Bei manueller Kalibrierung für jeden Kandidaten identische Testliste | vom Benutzer übergebene Liste |
| `pytest_version_range` | Versionen, die der erste Pytest-Adapter aktiv unterstützt; nicht unterstützte Versionen werden vor dem Start diagnostiziert | **`>=9.0.0,<10.0.0`**, Referenzversion 9.2.0 (02.12.2026) |
| `pytest_python_executable` | Python-Interpreter in der reproduzierbaren Testumgebung des jeweiligen Hosts | pro Host/Umgebung zu konfigurieren; **Python >=3.10** |
| `test_block_max_tests` | Maximale Zahl logisch getrennter Pytest-Tests in einem Übertragungsblock | konfigurierbar; Startwert bei Implementierung festzulegen |
| `test_block_max_bytes` | Maximale Größe eines Blocks für die SSH-Übertragung | konfigurierbar, beim Vorladen gilt zusätzlich das RAM-Budget des Hosts |
| `test_block_target_duration` | Optionaler Richtwert für die geschätzte Gesamtlaufzeit eines zu übertragenden Blocks | optional konfigurierbar, Startwert bei Implementierung festzulegen |
| `test_block_shared_pytest_session` | Vom Adapter als kompatibel freigegebene Tests in einer frischen Pytest-Session zusammenfassen | für freigegebene Gruppen verwenden, sonst isolierte Einzelprozesse bzw. erforderliche Fixture-Verbünde |

Zwei Obergrenzen gelten unabhängig von der Anzahl der Worker-Slots. Ein Host hat höchstens einen kommenden Prefetch-Block. Für den letzten offenen Test eines Batches erlaubt jeder andere geeignete Zielhost höchstens eine zusätzliche Beschleunigungskopie.

## Akzeptanzkriterien und Testszenarien

1. Bei fünf geeigneten Hosts kann ein neuer, parallel geeigneter Test zeitgleich auf allen fünf Hosts als Lernversuch gestartet werden. Alle vollständigen Laufzeiten werden getrennt gespeichert; der logische Test zählt im Batch höchstens einmal.
2. Ein Runner darf reguläre Tests starten, während ein Lernversuch auf einem anderen Runner noch läuft. Die Lernphase blockiert den Batch nicht global.
3. Liegt für einen Test eine gültige Referenzmessung von 120 Minuten vor, bricht der Scheduler den langsamen Lernversuch bei 30 Minuten Toleranz nach 150 Minuten ab, sofern das aktuelle Batch-Ergebnis gesichert oder ein sicherer Ersatzweg verfügbar ist. Mit gültigem Host-Faktor entsteht eine als `estimated` markierte Schätzung von mindestens 150 Minuten. Nach Bestätigung des Abbruchstatus und abgeschlossener Bereinigung wird der Worker frei. Im Gegenfall liegt nur eine historische Referenz vor und dieser Versuch ist die einzige sichere Möglichkeit für das aktuelle Batch-Ergebnis. Er läuft über die Schwelle hinaus weiter.
4. Ohne belastbaren Host-Faktor wird nach dem kontrollierten Abbruch kein künstlicher Mess- oder Schätzwert erfunden; die bereits verstrichene Laufzeit bleibt als Untergrenze erhalten.
5. Eine optimierte Zuordnung muss in dem Beispiel A=(8,9), B=(7,100), C=(7,100) Minuten auf zwei Hosts die 14-Minuten-Lösung (A auf Host 2; B und C auf Host 1) finden können, statt alle drei Tests 22 Minuten auf Host 1 laufen zu lassen.
6. Enden viele kurze Tests gleichzeitig, belegt der Scheduler freie geeignete Slots aus der gültigen Ready-Queue. Beim Erreichen des Übertragungslimits wird echter Rückstau sichtbar. Jeder Versuch wird einzeln bestätigt, sobald seine Pflichtdaten dauerhaft gespeichert sind.
7. Geänderte Testlaufzeiten, Worker-Limits oder Warteschlangen aktualisieren den Restplan und die ETA. Bei einem gesunden laufenden Versuch kann eine günstigere Prognose auf einem anderen Host ausschließlich die Regel für den letzten offenen Test auslösen. Ist bei fehlender zulässiger Kapazität keine Restdauer bestimmbar, liefern die Zeitfelder null und die Anzeige nennt den Grund. Nach Rückkehr eines geeigneten Slots und bei vorhandenen Laufzeitdaten erscheinen Uhrzeit und Restdauer wieder.
8. Gemessene, geschätzte und nur teilweise beobachtete Laufzeiten dürfen in Datenbank, API und TUI nicht verwechselt werden.
9. Reguläre Versuche, parallele Lernmessungen, Beschleunigungskopien und auslaufende Arbeit zählen gegen die wirklichen Slot- und Ressourcenlimits. Mehrere freie Slots desselben Zielhosts erlauben für den letzten Test dieses Batches insgesamt nur eine Beschleunigungskopie.
10. Mit einer Testliste und Workerzahlen `4, 6, 8` führt die manuelle Kalibrierung jeden Test für jeden Kandidaten vollständig aus, vergleicht die gemessenen Batchdauern und speichert die beste zulässige Workerzahl, ohne reguläre Batch-Workerzahlen automatisch nachzuregeln.
11. Auch auf einem Host mit speicherbasiertem System-Temp liegen die schreibbaren Testpfade auf Disk. Temporärdateien von Python, Pytest und Kindprozessen bleiben im isolierten Arbeitsbereich des Versuchs. Bei ausreichend freiem Platz schreibt ein Test dort erfolgreich eine Datei, die größer als `test_block_max_bytes` ist.
12. Meldet das Dateisystem des Arbeitsbereichs beim Schreiben tatsächlich Platzmangel (`ENOSPC`), erfasst der Runner Versuchs-ID, Phase und Fehler. Er schützt ausstehende Pflichtdaten bis zur Bestätigung und gibt den Slot nach geprüfter Bereinigung frei. Bei einem sicher wiederholbaren Test setzt eine neue Zuteilung ausreichend verfügbaren Platz voraus.
13. Nach Ergebnisbestätigung und Cleanup eines erfolgreichen, fehlgeschlagenen oder abgebrochenen Versuchs sind seine temporären Dateien, Caches, Verzeichnisse und Schreibschichten entfernt. Verifizierte Disk-Snapshots, gezielt freigegebene Projekt-`.pyc` und geprüfte Python-Umgebungen bleiben für weitere Versuche verfügbar.
14. Ein auf Disk ausgeführter Test, der viele Dateien schreibt, hinterlässt nach Abschluss keinen persistierten Test-Arbeitsbereich; 100 solcher Tests dürfen den Datenträger nicht mit Testresten zunehmend füllen. Der nächste Test sieht keine Dateien der vorherigen Testumgebung.
15. Bei Unterprozess-Resten, Cleanup-Fehler, Runner-Absturz oder Wiederanlauf werden ShardPacer-eigene verwaiste Bereiche sicher erkannt und entfernt. Bei fehlendem Nachweis vollständiger Rücksetzung bleibt der betreffende Worker gesperrt und der Zustand `cleanup_failed` ist sichtbar. Nach bestätigter Freigabe von A wird derselbe Slot B zugeteilt. Eine doppelte Freigabemeldung für A nach Wiederanlauf lässt B belegt und löst keinen weiteren Start aus.
16. Ein Test versucht, außerhalb seiner isolierten Testumgebung eine Host-Datei zu ändern. ShardPacer verhindert den Schreibzugriff oder führt den Test nur in einer nachweisbar rücksetzbaren isolierten Umgebung aus; eine fremde Host-Datei darf durch Cleanup nicht gelöscht werden.
17. Testergebnisse und Laufzeiten sind nach bestätigter zentraler Speicherung auch dann verfügbar, wenn auf dem Runner sämtliche testbezogenen Dateien und temporären Übertragungspuffer entfernt wurden.
18. Ergebnisse, Messwerte, Logs und Pflichtartefakte werden aus dem isolierten Arbeitsbereich mit begrenzten Puffern übertragen. Nach Verbindungsabbruch kann der Runner unbestätigte Daten unter derselben Versuchs-ID erneut liefern. Das Löschen des Arbeitsbereichs setzt das dauerhafte Server-ACK voraus. Nach verlorenem ACK erhält eine inhaltsgleiche Wiederholung die Bestätigung der ursprünglichen Speicherung. Eine abweichende Pflichtdatei unter derselben Versuchs-ID ergibt einen Konflikt. Es gibt dafür kein Erfolgs-ACK. Gespeichertes Ergebnis, Artefakthash und Anzahl der logischen Abschlüsse bleiben gleich.
19. Ein fehlerhaftes Archiv mit Pfadbestandteilen wie `../` oder auf außen liegende Pfade verweisenden Symlinks darf beim Streaming-Entpacken keine Host-Dateien außerhalb der isolierten Testumgebung überschreiben.

20. Auf einem kompatiblen Runner kann ShardPacer mit Pytest 9.x (Mindestversion 9.0.0, Referenzversion 9.2.0) einen einzeln ausgewählten Test ausführen. Eine zu alte Pytest-Version wird vorab verständlich abgelehnt; verwendete Python- und Pytest-Versionen werden gespeichert.
21. Der Rust-Scheduler funktioniert **ohne pytest-xdist**. Ein Test-Repository mit mehreren pytest-Dateien und parametrisierten Tests wird über Collection in einzelne Node-IDs zerlegt und ohne konkurrierenden Python-Verteilungsscheduler ausgeführt.
22. Bei Übertragung einer Testgruppe mit Produktcode und beispielsweise 20 geeigneten Pytest-Tests entsteht ein manifestierter gemeinsamer Transportblock. Der Zielhost empfängt benötigte gemeinsame unveränderliche Dateien nicht 20-mal; trotzdem werden **20 einzelne Testidentitäten, Statusmeldungen und Laufzeitmessungen** erfasst.
23. Ein Fehler innerhalb eines Blocks lässt die Ergebnisse bereits abgeschlossener Tests bestehen. Nach einem Verbindungsabbruch und Neuanschluss liefert der Runner unbestätigte Ergebnisse erneut unter derselben Versuchs-ID. Erst der Abgleich über laufende und abgeschlossene Arbeit kann für einen weiterhin offenen und sicher wiederholbaren Test einen neuen Versuch freigeben.
24. Ein teilbarer Sammelblock überschreitet die konfigurierte Paketgröße. Der Dispatcher bildet kleinere Blöcke, erhält unteilbare Fixture-Verbünde und prüft den Platzbedarf der schreibbaren Arbeitsdateien getrennt von bereits vorhandenen Snapshot-Objekten.
25. Eine Pytest-Gruppe mit gemeinsam benötigter `module`-/`session`-Fixture durchläuft auf demselben Slot den vereinbarten Aufbau und Abbau. Ein erstes Einzel-ACK gibt den Slot noch nicht frei. Erst nach allen Einzelbestätigungen, Gruppenabbau und geprüftem Cleanup kann dort neue Arbeit starten. Unabhängige Tests ohne Freigabe für eine gemeinsame Session laufen separat. Kann ein zwingend unteilbarer Verbund auf dem Runner nicht sicher isoliert werden, meldet der Adapter die fehlende Eignung und startet dort kein Gruppenmitglied. Ein gezielt fehlschlagender Fixture-Abbau erzeugt denselben zugeordneten Fehler wie direkter Pytest und kein vorzeitig bestätigtes Erfolgsergebnis.
26. Die Messdaten unterscheiden nachweisbar **Block-Paketierung, SSH-Streaming, Entpacken, Pytest-Start, Testphasen, Ergebnisübertragung und Bereinigung**. Eine Block-Gesamtdauer ersetzt keine individuelle Testlaufzeit.
27. Bei direkter Übertragung an einen zugeteilten Worker werden Arbeitsdateien aus dem SSH-Strom unmittelbar im isolierten Disk-Bereich bereitgestellt. Beim Vorladen empfängt zuerst der Host-RAM-Puffer den Block. In beiden Fällen belegt die Ablaufspur die Bereitstellung ohne zusätzliche vollständige Paketdatei auf Disk sowie die anschließende Python-Vorbereitung.

28. Während auf einem Host alle Worker Tests ausführen, startet ShardPacer den SSH-Prefetch des nächsten Testblocks **nur in den separaten Host-RAM-Puffer**. Kein aktives Worker-Dateisystem wird verändert, und kein Python-Preparation-Code wird ausgeführt. Erst wenn ein Worker vollständig bereinigt und frei ist, wird der Block dort bereitgestellt und Python bereitet die Tests vor. Ein erneuter vollständiger SSH-Transfer ist dann nicht nötig; die Python-Vorbereitungszeit bleibt bestehen.
29. Ist ein Prefetch abgeschlossen, werden bis zur Freigabe eines passenden Workers **keine Python-Importe, Fixtures oder Test-Setup-Schritte** gestartet. Der Rust-Runner verwaltet ausschließlich die Pufferbytes und das Manifest. Erst nach Materialisierung im Testarbeitsbereich findet der Python-Adapter die Arbeitsumgebung vor und kann Preparation ausführen.
30. Zwei freie Übertragungskanäle oder mehrere belegte Worker eines Hosts können zusammen höchstens einen kommenden Block in Übertragung oder im Vorpuffer haben. Ist der Puffer voll, greift Rückstau.
31. Bei Änderung der Host-Zuordnung oder bei Crash darf ein veralteter, unvollständiger oder falschem Code-Snapshot zugeordneter Block nicht ausgeführt werden. Überflüssige Vorpuffer werden sicher gelöscht und die Änderungen in der ETA berücksichtigt.
32. Zwei Worker eines Hosts lesen denselben verifizierten Snapshot direkt aus dem gemeinsamen Disk-Code-Cache. Beide schreiben in getrennte Disk-Arbeitsbereiche. Die referenzierten Quellen werden hostweit nur einmal bereitgestellt.
33. Sind auf demselben Host mehrere Repositorys und unterschiedliche Revisionen registriert, wird jede ausgewählte Test-Node-ID nachweislich mit ihrer korrekten Produkt-/Testcode-/Konfigurationsversion ausgeführt. Ein vorhandener falscher Snapshot zählt niemals als Cache-Treffer.
34. Fehlt auf dem Datenträger Platz für einen neuen Snapshot, verdrängt der Runner ausschließlich ungenutzte, rekonstruierbare ShardPacer-Objekte aus dem Code-Cache. Reicht der Platz danach weiterhin nicht aus, meldet er Rückstau. Laufende Tests behalten Zugriff auf ihre Version.
35. Nach konkurrierender Bereitstellung derselben Revision sehen beide Worker einen vollständigen, geprüften Snapshot. Nach einem abgebrochenen Transfer akzeptiert der Runner nur Objekte, deren Manifest und Inhaltsprüfung gültig sind.
36. Beim Wiederholen eines Tests verkürzt ein Treffer im persistenten Disk-Code-Cache die Bereitstellung. Über SSH werden anhand des Manifests ausschließlich fehlende Inhaltsobjekte nachgefordert.
37. Nach dem Einzel-ACK entfernt der Runner die Schreibdateien, Overlays und Transportreste des bestätigten Versuchs. In einer freigegebenen gemeinsamen Session bleibt der benötigte Fixture-Zustand bis zum sicheren Gruppenabbau verfügbar. Ein gültiger Vorpuffer für den Folgeblock und aktive schreibgeschützte Snapshots bleiben verwendbar. Bei niedrigem Disk-Freiraum löscht die Cache-Pflege ausschließlich ungenutzte, rekonstruierbare ShardPacer-Objekte. Eine fremde Datei bleibt unverändert.
38. Der Monitor zeigt je Host den freien Platz auf dem Datenträger, die Belegung des Disk-Code-Caches, Treffer und Misses, eingesparte SSH-Bytes, Verdrängungen und gepinnte Versionen. Für Projektbytecode, SSH-Vorpuffer und temporäre Disk-Arbeitsbereiche sind die jeweils zugehörigen Werte unterscheidbar.
39. Hostweiter Speicherdruck durch Testprozesse und SSH-Vorpuffer bremst weitere Starts. Sinkt der freie Platz während eines laufenden Versuchs unter `runner_min_free_disk_space`, kann der Versuch weiter schreiben. Bleibt der freie Platz nach der Bereinigung unter der Schwelle, warten neue Starts und der Monitor zeigt den Grund.

40. Die regulären Pfade für Standardbibliothek und installierte Pakete der geprüften Umgebung bleiben beim Aktivieren von Projektbytecode erhalten. Ein bereits importiertes Projektmodul liefert bei passenden Schlüsselwerten einen nachweislich verwendeten Cachetreffer.
41. Zwei Worker importieren nacheinander und parallel dasselbe Test-/Produktmodul mit identischer Snapshot- und Python-/Pytest-Umgebung. Der zweite kann validierten `.pyc`-Bytecode aus demselben Host-Cache nutzen; es entstehen weder beschädigte Concurrent-Write-Artefakte noch unkontrollierte Änderungen an schreibgeschützten Quellen.
42. Eine Änderung am Quelltext oder Wechsel der Python-Implementierung, des Bytecode-/Optimierungstags oder der relevanten Pytest-Assertion-Rewriting-Version führt zu einem Cache-Miss und korrekter Neucompilierung; inkompatibler Bytecode wird niemals ausgeführt.
43. Bei freigegebener Wiederverwendung des Assertion-Rewriting-Bytecodes bleiben Ausgang, Fehlerdetails und Assertion-Introspektion identisch. Bei einer geänderten Rewriting-Konfiguration greift die normale Quellverarbeitung.
44. Nach einem Lauf mit deaktiviertem Bytecode-Schreiben sind weder im schreibgeschützten Snapshot noch in der geprüften Python-Umgebung neue Testdateien entstanden. Für den Versuch temporär erzeugte Daten verschwinden bei der Bereinigung.
45. Während des SSH-Prefetch verwaltet Rust nur Bytes und Manifest. Snapshot-Prüfung, Veröffentlichung, Python-Imports, Bytecode-Erzeugung, Collection und Fixtures für diesen Auftrag beginnen erst nach der Zuteilung eines freien, bereinigten Workers.

46. Der Phase-0-Bericht, der reproduzierbare Harness und die Entscheidungsmatrix sind lokal verfügbar. Die Produktabnahme prüft die hier festgelegten Ausführungs-, Integritäts- und Isolationsregeln auf den vorgesehenen Runnern.
47. **Reproduzierbarkeit/Methodik:** Für dieselbe Testliste liegen vergleichbare vollständige Runs in wechselnder Variantenreihenfolge und getrenntem Cold-/Warm-Zustand vor. Die Studie berichtet Streuung, Median, p95 und wo sinnvoll Konfidenzintervalle; ein unvollendeter Test erzeugt keinen erfundenen abgeschlossenen Arbeitswert. Beim regulären ShardPacer-Batch ist der Messendpunkt die dauerhafte Speicherung des letzten erforderlichen logischen Ergebnisses samt Pflichtartefakten. Ein später beendeter Lernversuch und die letzte Slotfreigabe erhalten eigene Zeitstempel.
48. **Pytest-Prozess- und Plugin-Vergleich:** Ausgewählte kurze Tests werden mit isoliertem Einzelprozess und kompatibler gemeinsamer Session sowie mit/ohne automatisches Pluginladen gemessen. Alle erwarteten Plugins, Fixtures, Node-IDs und Ergebnisse bleiben korrekt; bei Isolationseinbußen wird die gemeinsame Session für diese Tests abgelehnt.
49. Nach `prefetch_buffered` zeigt die Ablaufspur die Zuteilung eines freien Workers, dann die Rust-seitige Snapshot-Bereitstellung und anschließend Python-Preparation. Ein zwischenzeitlicher Fokuswechsel kann den gepufferten Auftrag vor seiner Verwendung verwerfen.
50. **Scheduler-Hot-Path-Lasttest:** Bei vielen sehr kurzen Tests und mehreren Hosts werden p50/p95/p99 der Leerlaufzeit nach Worker-Freigabe, Replan-CPU und Batch-Makespan von Voll-Replan-Baseline und inkrementeller Ready-Queue verglichen; Lernprioritäten und Ergebniszuordnung bleiben korrekt.
51. Ein Wechsel zwischen zwei Python-Umgebungen und zurück verwendet den passenden Fingerprint für Interpreter, ABI, Plattform, Wheels und Plugins. Eine intakte passende Umgebung wird ohne erneute Installation benutzt. Geänderte Quellen und beschädigter Projektbytecode führen zum Miss.
52. **Ergebnispipeline unter Fehlern:** Große Artefakte, künstliche Netzwerklatenz, SSH-Abbruch und Server-Neustart zeigen, ob asynchroner Artefakttransport Tests beschleunigt, ohne fehlende Ergebnisse, verfrühten Cleanup oder falsch als vollständig markierte Batches zu erzeugen.
53. Bleibt ein Pflichtartefakt von Versuch A aus, darf der Server Versuch B mit vollständigen Pflichtdaten bereits dauerhaft bestätigen. Der Slot von A und seine Daten bleiben geschützt. Nach Wiederanlieferung erhält A sein eigenes ACK.

54. **Ein aktiver Testaufruf:** Bei mehreren angemeldeten Projekten erhalten neue reguläre Tests, Lernversuche und spekulative Kopien ausschließlich für einen aktiven Batch Startfreigaben. Zwei Aufrufe desselben Projekts bleiben ebenfalls getrennt; der frühere offene Aufruf wird zuerst bearbeitet.
55. **Gleichstand und Reihenfolge:** Ohne gesetzte Priorität gilt 0. Bei gleicher höchster Priorität bleibt ein aktiver Batch im Fokus. Ohne aktiven Batch entscheidet die serverseitige Eingangsfolge; ein neuer gleich priorisierter Aufruf verdrängt den laufenden nicht.
56. **Priorität live erhöhen und senken:** Während A1 läuft, wird B höher priorisiert. Der Fokus wechselt ohne Dienstneustart; neue freie geeignete Slots erhalten B1. Eine spätere Absenkung kann den Wechsel zurück auslösen. Bereits laufende Tests werden durch die Prioritätsänderung allein nicht abgebrochen, ihre Ergebnisse und Cleanup-Verpflichtungen bleiben erhalten.
57. **Unterbrochenen Batch fortsetzen:** Nach dem Fokuswechsel zurück zu A1 werden nur dessen noch erforderliche Versuche geplant. Bereits erfolgreich abgeschlossene logische Tests zählen unverändert, Messdaten bleiben erhalten und A2 wird nicht vor dem ursprünglichen Rest von A1 gestartet.
58. **Veraltete Pläne und Blöcke:** Ein alter Ready-Queue-Eintrag, eine Reservierung oder ein bereits vorab übertragener Block darf nach einem Fokuswechsel keine neue Arbeit des alten Batches starten. Parallel eintreffende Prioritätsänderungen und Startfreigaben werden mit eindeutiger Reihenfolge und Plan-/Fokusbindung behandelt. Nur nachweislich bereits begonnene, unteilbare Gruppen laufen bis zur sicheren Grenze aus.
59. **Erneut optimieren statt starr abarbeiten:** Während eines Batches ändern sich gemessene Hostlaufzeiten, ein Slot wird frei oder ein Host-Limit wird angepasst. Bei der nächsten Zuteilung verwendet der Scheduler den aktuellen Restplan, verteilt noch nicht begonnene Tests bei Bedarf neu und aktualisiert seine Prognosen. Ein alter Gesamtplan darf nicht ungeprüft weiter abgearbeitet werden.
60. **Auslastung und ausgewogene Endzeiten:** Auf unterschiedlich schnellen Hosts mit ausreichend unabhängigen geeigneten Tests vermeidet der Scheduler unnötigen Leerlauf und gleicht prognostizierte Restlasten anhand der Laufzeiten aus. Die Studie weist Worker-Auslastung, Endzeitstreuung und Batch-Makespan aus. Gleiche Testanzahlen, künstliches Warten oder nutzlose Kopien gelten nicht als Nachweis.
61. **Begrenzte Arbeit und Blockaden:** Sind für den aktiven Batch zu wenige geeignete Tests vorhanden oder fehlen zulässige Ressourcen, wird der Leerlauf-/Blockadegrund angezeigt. Es werden weder Slot-Limits überschritten noch Tests wartender Projekte als automatische Lückenfüller gestartet. Ein Bediener kann den Fokus über die Projektprioritäten ändern.
62. **Lernen, Cache und Ergebnisübernahme erhalten:** Wartender Lernbedarf oder ein warmer Cache eines anderen Projekts überstimmt den Fokus nicht. Bereits laufende alte Lernversuche und Rücktransfers bleiben korrekt zugeordnet; fehlende Ergebnisbestätigung oder Cleanup gibt keinen Slot frei. Ein Fokuswechsel löscht keine gültigen Code-Cache-Inhalte oder serverseitigen Nachweise.
63. **Bedienung und Messnachweis.** CLI, API und Monitor zeigen Projektprioritäten und bei zugelassenen offenen Aufrufen genau einen aktiven Batch. Ist der letzte Batch beendet, melden alle drei einen leeren Fokus, auch wenn noch ein Slot aufräumt. Bei einem Fokuswechsel bleiben zurückgestellte Aufrufe und auslaufende Arbeit erkennbar. Die zur Laufzeit bedienbare Prioritätsänderung ist gespeichert und nachvollziehbar. Phasenmessungen binden Projekt, Batch, Priorität und Plan-/Fokusgeneration. Wartezeit ohne Fokus wird von aktiver Bearbeitungszeit getrennt.

64. **Kopie nur am tatsächlichen Batch-Ende.** Sind noch zwei logische Testergebnisse offen, startet keine Beschleunigungskopie. Sobald nur noch der auf A laufende letzte Test fehlt, darf ein geeigneter, freier und voraussichtlich früher fertiger Host eine Kopie starten. Wartet der Server allein auf Pflichtartefakte oder Cleanup, entsteht keine neue Ausführung.
65. **Eine Kopie je anderem Host.** A führt das Original aus. B und C haben je vier freie Slots. Bei erfüllten Bedingungen können B und C gleichzeitig je eine Kopie starten. Weitere freie Slots auf A, B oder C erhalten keine zusätzliche Ausführung dieses Tests. Insgesamt laufen in diesem Beispiel höchstens drei ergebnisliefernde Versuche, und der Batch zählt genau einen Abschluss.
66. **Grenze bei Rennen und Wiederanlauf.** Zwei zeitgleiche Freimeldungen auf B, ein zweiter SSH-Zugang desselben Hosts, Wiederzustellung der Startnachricht und ein Neustart des Servers oder Runners führen zusammen zu höchstens einem tatsächlich gestarteten Kopienversuch auf B. Ein zurückgekehrter Batch erhält für B kein zweites Kopienrecht.
67. **Eignung und erwartete Zeitersparnis.** Eine ausgeschlossene Hostbindung, fehlende Parallelfreigabe, ein einzeln nicht reproduzierbarer Fixture-Zustand, belegte Slots oder eine ungünstige Ziel-ETA verhindern den Kopienstart. Ein langsames gesundes Original läuft weiter. Ein nachgewiesener Infrastrukturfehler kann einen sicheren regulären Neuversuch erlauben.
68. **Gleichzeitige Ergebnisse.** Treffen Original und Kopien fast gleichzeitig ein, übernimmt der Server das erste verwertbare, einschließlich Pflichtartefakten dauerhaft gespeicherte Ergebnis genau einmal. Auch ein gültig festgestellter Testfehler zählt. Ein späterer abweichender Ausgang ist samt Versuch sichtbar. Ein verlorenes ACK erzeugt weder einen zweiten logischen Abschluss noch einen weiteren Kopienstart.
69. **Fokus und Lernabdeckung.** Wechselt der Fokus nach Reservierung, aber vor Ausführungsbeginn, darf die veraltete Kopie nicht starten. Eine bereits laufende notwendige Lernmessung kann nach Übernahme des logischen Ergebnisses weiterlaufen. Die Tests weisen echte Lernmessungen, Beschleunigungskopien und erforderliche Fehlerwiederholungen getrennt aus.

70. **Ein vollständiger CLI-Lauf.** Ein Skript startet den Dienst ohne TTY, registriert ein Projekt und einen SSH-Runner, prüft die Verbindung und reicht einen Batch ein. Ein zweiter Client findet dieselbe Batch-ID, fragt Status und Versuche ab, wartet auf den Abschluss und lädt ein Pflichtartefakt bytegleich herunter. Nach geordnetem Serverneustart sind das Ergebnis und seine Zuordnung weiter abrufbar.
71. **Große Testlisten.** Zwei Aufrufe mit je 30.000 unterschiedlichen Node-IDs werden am selben Steuerungshost eingereicht, einer aus einer Datei und einer über Standardeingabe. Beide erhalten eigene Batch-IDs. Die per CLI zurückgelesenen Testauswahlen stimmen einschließlich parametrisierter IDs mit Leerzeichen mit der jeweiligen Eingabe überein. Neue Zuteilungen gehen nur an den aktiven Batch.
72. **Wiederholung nach Verbindungsabbruch.** Ein vorzeitig abgebrochener Upload hinterlässt keinen startbaren Teilbatch. Geht nach vollständiger Annahme die Antwort verloren, liefert die Wiederholung mit derselben Request-ID genau die ursprüngliche Batch-ID. Zwei gleichzeitige identische Einreichungen mit demselben Schlüssel erzeugen nur einen Batch. Nach einem Wechsel des ursprünglich angegebenen Branches verweist eine identische Wiederholung weiterhin auf den zuerst gebundenen Snapshot. Eine geänderte Auswahl unter demselben Schlüssel liefert Exitcode 2 und lässt den angenommenen Batch unverändert. Ein unabhängiger Aufruf mit neuer Request-ID erhält seine eigene Batch-ID. Eine vollständig übertragene leere Liste und ein erfolgreich aufgelöstes `--all` mit null Tests werden jeweils mit Exitcode 2 ohne startbaren Batch abgewiesen.
73. **Betrieb aus Skripten.** Änderungen von Projektpriorität und Runner-Slots per CLI erscheinen im Monitor und in einem zweiten CLI-Client. Die manuell gestartete Kalibrierung liefert je Workerzahl ein abfragbares Ergebnis. Eine ungültige Konfigurationsänderung lässt den bisherigen Wert bestehen.
74. **CI-Ergebnisse und Abbruch.** Ein Skript liest die JSON-Ausgabe und unterscheidet anhand der dokumentierten Exitcodes erfolgreiche Tests, Testfehler, ungültige Eingaben, Infrastrukturfehler und expliziten Batch-Abbruch. Nach Unterbrechen von `batch wait` läuft der Batch weiter. Ein ausdrücklich abgebrochener Batch schützt ausstehende Pflichtdaten bis zur Serverbestätigung. Treffen Abbruch und letztes Pflichtresultat in beiden Reihenfolgen ein, behalten erneutes Warten und Serverneustart den zuerst festgeschriebenen Ausgang bei. Ein vorübergehend blockierter Batch bleibt offen. Bei endgültigem Infrastrukturfehler ohne sichere Fortsetzung endet das Warten mit 3, auch wenn ein Test nie gestartet wurde. Nachgelieferte Versuchsdaten bleiben abrufbar, die ausgegebene Entscheidung bleibt bestehen.

## Offene Implementierungsentscheidungen

Festgelegt sind der Rust-Scheduler mit hostbewusster Greedy-Zuordnung, lokaler Verbesserung und Ready-Queue, je ein aktiver Batch, live änderbare Projektprioritäten und die ergebnisbezogene Kopiengrenze je Host. Die Berechnung verwendet vergleichbare Hostlaufzeiten und reale Kapazitätsgrenzen. Die Reihenfolge für Bereitstellung, Ergebnisbestätigung und Slot-Freigabe ist verbindlich.

Die Datenbankwahl ist entschieden (SP-ISS-02). Der Steuerungsserver verwendet SQLite 3. In Schritt 01.R wird der Wiederanlauf des implementierten Dienstes geprüft.

Der Bearbeitungsstand jeder Implementierungsentscheidung steht in ihrem SpecRoad-Issue. Die offene Liste zeigt Issues mit Status `open` oder `in_progress`. Jeder Eintrag hat eine verantwortliche Rolle und Abschlusskriterien. Der zugehörige Arbeitsschritt verweist auf das Issue. Der Phase-0-Harness liefert die Messreferenz für die Implementierung.

Die folgende Tabelle verlinkt die ursprünglich erfassten Fragen und ihre Planschritte. Den aktuellen Stand der offenen Fragen zeigt die aus SpecRoad erzeugte [offene Liste](specroad/generated/ShardPacer.html#artifact-53522d5345432d30575a575859454a4448393648395a303658324330593539514b).

| Issue | Entscheidung | Planschritt |
|---|---|---|
| [SP-ISS-01](specroad/spec/issues/SR-ISSUE-7YV7PREE4BMMCJD6ZYA6JCVS2S.json) | Welches Protokoll verwenden Server und Adapter? | 01.R |
| [SP-ISS-02](specroad/spec/issues/SR-ISSUE-7V9903Z31WG2ME2RBNQH62G7MP.json) | Entschieden. Der Steuerungsserver verwendet SQLite 3. | 01.R (Wiederanlauf prüfen) |
| [SP-ISS-03](specroad/spec/issues/SR-ISSUE-68KR7ZYV43D5NXBSBMKQVRT3A1.json) | Wann ist ein Host-Faktor belastbar? | 09.R |
| [SP-ISS-04](specroad/spec/issues/SR-ISSUE-0H3M65EQEDCBT579KKGWRC7A13.json) | Welches Zeitbudget erhält die lokale Planverbesserung? | 10.R |
| [SP-ISS-05](specroad/spec/issues/SR-ISSUE-0NB4B1TAW64Z3YP2J1ZGXDPN2N.json) | Soll der Monitor Prognoseintervalle anzeigen, und wenn ja, wie? | 12.R |
