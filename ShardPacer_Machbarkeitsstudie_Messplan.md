# ShardPacer – Vorgehensweise und Messplan für die Machbarkeitsstudie

**Stand:** 02.12.2026  
Die Durchführung vom 5. Dezember 2026 ist im [Ergebnisbericht mit Messdaten](ShardPacer_Machbarkeitsstudie_Ergebnisse.md) dokumentiert. Die folgenden Abschnitte halten den ursprünglichen Messplan fest.  
**Grundlagen:** [Spezifikation](specroad/generated/ShardPacer.html) und [Beschreibung der Machbarkeitsstudie](ShardPacer_Machbarkeitsstudie_Beschreibung.md).

Dieses Dokument hält die im Gespräch erarbeitete Messstrategie für Phase 0 fest. Jede Maßnahme soll einzeln zeigen, welche Kosten sie spart, was sie zusätzlich kostet und unter welchen Bedingungen sie sich lohnt. Anschließend werden ihre Wechselwirkungen untersucht.

Die hier beschriebenen Vergleichsvarianten dienen der Studie. Sie ändern keine verbindlichen Produktregeln und erteilen keine Freigabe zur produktiven Aktivierung einer Optimierung. Vergleichspfade, die bewusst von der vorgesehenen Architektur abweichen, bleiben auf den isolierten Messaufbau beschränkt. Sicherheits-, Isolations- und Ergebnisgarantien dürfen nicht zugunsten besserer Laufzeiten abgeschwächt werden.

## 1. Gemeinsame Bewertung aller Maßnahmen

Jeder Vergleich liefert drei Arten von Ergebnissen:

1. **Gesamtdauer:** Zeit vom Eingang des Batches bis zur dauerhaften serverseitigen Bestätigung aller erforderlichen Ergebnisse und Artefakte.
2. **Ressourcenverbrauch:** CPU-Sekunden, tatsächlicher Speicherbedarf, Netzwerkverkehr und Datenträgerzugriffe.
3. **Korrektheit:** Dieselben Tests mit denselben Ergebnissen, gültiger Isolation und vollständiger Bereinigung.

Zusätzlich wird die Zeit bis zur vollständigen Bereinigung und erneuten Verfügbarkeit aller Worker ausgewiesen. Aufräumarbeit darf nicht hinter einem früher gemeldeten Batch-Ende verschwinden. Bei Lernversuchen, die nach Erfüllung der logischen Batch-Aufgaben weiterlaufen, sind deren zusätzliche Dauer und Ressourcen gesondert sichtbar.

Eine schnellere Einzelphase gilt erst dann als nutzbringende Beschleunigung, wenn sie die relevante Gesamtzeit oder einen belegten Engpass verbessert. Mehrverbrauch und Nachteile anderer Testprofile bleiben Bestandteil der Bewertung.

Für identische vollständige Batches kann die relative Zeitersparnis so angegeben werden:

```text
Zeitersparnis in Prozent = 100 × (T_Referenz − T_Variante) / T_Referenz
```

Zusätzlich werden stets absolute Sekunden und die Unsicherheit des Vergleichs berichtet. Die Kosten einer erstmaligen Einrichtung oder Cache-Befüllung gehören in die Bilanz.

## 2. Versuche zu Cache, Dateisystem und Python

| Nr. | Maßnahme | Vergleich und Messstrategie |
|---:|---|---|
| 1 | **Code-Cache überhaupt** | Wiederholte vollständige Bereitstellung gegen Wiederverwendung des persistenten Disk-Code-Caches. Dieselbe Revision mehrfach, anschließend kleine Änderungen und Projektwechsel. Übertragene Bytes, Hashprüfung, Bereitstellungszeit und Batchdauer messen. |
| 2 | **Zusätzlicher tmpfs-Code-Cache** | Disk-Code-Cache mit ausgeschaltetem RAM-Tier gegen eingeschalteten RAM-Tier. Dabei Linux-Dateicache, Bytecode, Workerzahl und Arbeitsverzeichnis kontrollieren. Zusätzlichen Zeitgewinn gegenüber bereits warmem Disk-Cache, RAM-Bedarf, Kopierkosten und Swap messen. |
| 3 | **Normalen Python-Bytecode vorhalten** | Bei jedem frischen Python-Prozess neu kompilieren gegen nachweislich verwendete, passende `.pyc`-Dateien. Importzeit, Kompilierungszeit, CPU und tatsächlich vermiedene Kompilierungen messen. |
| 4 | **Pytest-Bytecode vorhalten** | Den Cache der von Pytest umgeschriebenen Assertions getrennt ein- und ausschalten. Sichtbar machen, welcher Gewinn aus normalen Imports und welcher aus eingespartem Assertion-Rewriting kommt. |
| 5 | **Gemeinsamer Snapshot für alle Worker** | Vollständige isolierte Codekopien je Worker als Referenz gegen gemeinsam gelesenen, unveränderlichen Snapshot mit getrennten Schreibbereichen. Materialisierung, belegte Bytes, Speicherbedarf und Kosten geänderter Dateien messen. |
| 6 | **tmpfs als Worker-Arbeitsverzeichnis** | Identische Tests auf Disk und im Worker-tmpfs. Viele kleine Dateien, große Dateien, häufiges Erzeugen und Löschen sowie dateiarme CPU-Tests verwenden. Setup, Test und Cleanup getrennt messen. |
| 7 | **RAM-Größe und Disk-Fallback** | Beispielsweise global 128 gegenüber 512 MB testen. Erstkontakt mit zu großen Tests und spätere Läufe mit bekanntem Disk-Fallback getrennt messen. Die Kosten des fehlgeschlagenen RAM-Versuchs einschließlich Bereinigung und Neustart mitzählen. |
| 8 | **2Q-Verdrängung** | Bei gleichem Bytebudget gegen eine einfache Vergleichspolitik wie LRU messen. Häufig genutzte Projekte mit vielen einmalig verwendeten Revisionen mischen. Treffer, Wiederladen, verdrängte Bytes, Verwaltungsaufwand und Gesamtzeit erfassen. Aktive Inhalte bleiben in beiden Varianten geschützt. |
| 9 | **Python-/Pytest-Umgebung vorhalten** | Dieselbe Umgebung vollständig neu erstellen gegen Wiederverwendung einer passenden, geprüften Umgebung. Zunächst mit identischem lokalem Paketbestand vergleichen; Paketdownloads separat untersuchen. Aufbau, Prüfung, Speicherbedarf und Umgebungswechsel erfassen. |
| 10 | **Plugin-Laden optimieren** | Autoload gegen explizites Laden derselben Plugins; anschließend eine geprüfte Auswahl ausschließlich benötigter Plugins. Suchkosten und Kosten überflüssiger Plugins getrennt sichtbar machen. Benötigte Fixtures und Plugin-Funktionen bleiben erhalten. |
| 11 | **Mehrere Tests in einer Pytest-Session** | Frische Prozesse je Test gegen kompatible Gruppen, beispielsweise 5 oder 20 Tests. Prozessstart, Collection, Imports und Fixtures getrennt messen. Nur Gruppen verwenden, deren Fixture- und Isolationsverhalten nachweislich passt. |

### 2.1 Drei Speicherbereiche getrennt halten

Die folgenden Bereiche haben unterschiedliche Aufgaben und werden unabhängig gemessen:

- **Host-Code-Cache:** Gemeinsame, versionsgebundene Quellcode- und Bytecode-Inhalte; persistente Disk-Ebene und optionaler RAM-Tier.
- **Worker-Arbeitsverzeichnis:** Isolierte, beschreibbare und nach jedem Versuch bereinigte Testdateien; RAM- oder Disk-Modus.
- **SSH-Vorladepuffer:** Begrenzter Prozessspeicher für bereits übertragene Bytes und Manifeste; kein Worker-Dateisystem und kein Code-Cache.

Die globale Größe eines Worker-Dateisystems und die globale Größe des RAM-Code-Caches werden nicht miteinander verwechselt. Die Worker-Dateisystemgröße begrenzt keine Python-Prozessspeicher.

### 2.2 Aussagekräftiger tmpfs-Vergleich

Der entscheidende Vergleich lautet: **zusätzlicher RAM-Code-Cache gegen bereits warmen Disk-Code-Cache**. Ein Vergleich allein gegen eine völlig kalte Festplatte würde den zusätzlichen Nutzen des RAM-Tiers nicht belegen.

Linux-tmpfs kann je nach Konfiguration ausgelagert werden; seine Dateisystemgrenze ist keine vorab reservierte RAM-Menge. Speicherbelegung und Swap müssen daher tatsächlich beobachtet werden. Siehe [Linux-Dokumentation zu tmpfs](https://docs.kernel.org/filesystems/tmpfs.html).

| Ausgangszustand | Zu beantwortende Frage |
|---|---|
| ShardPacer-Code-Cache leer | Was kosten erstmalige Übertragung, Prüfung und Aufnahme? |
| Disk-Code-Cache vorhanden, Linux-Dateicache kalt | Was bringt das Vermeiden einer erneuten Netzwerkübertragung? |
| Disk-Code-Cache vorhanden, Linux-Dateicache warm | Wie schnell ist die einfache Wiederverwendung im Normalbetrieb? |
| RAM-Code-Cache bereits gefüllt | Welchen zusätzlichen Nutzen hat der RAM-Tier? |
| Arbeitssatz größer als Cache oder wenig freier RAM | Was kosten Verdrängung, Wiederladen und Speicherdruck? |

Der erste Lauf und eine Folge wiederholter Batches werden getrennt ausgewiesen. Damit lässt sich bestimmen, ob und nach wie vielen Wiederholungen sich die Cache-Befüllung bezahlt macht.

Die Begriffe „kalt“ und „warm“ beziehen sich immer auf eine konkret benannte Ebene. Vorhandener Host-Code-Cache, Linux-Dateicache, Bytecode-Cache und Python-Umgebung sind getrennte Ausgangszustände. Die Versuchsvorbereitung muss diese Zustände kontrollieren und dokumentieren.

### 2.3 Bytecode tatsächlich wiederverwenden

Bytecode spart Lade- und Kompilierungsarbeit. Er beschleunigt nicht automatisch die eigentliche Berechnung des Tests; Modulinitialisierung bleibt bei einem frischen Prozess erforderlich. Pytests Assertion-Rewriting besitzt zudem einen eigenen Cachemechanismus. Siehe [Python-Dokumentation zu kompilierten Dateien](https://docs.python.org/3/tutorial/modules.html#compiled-python-files) und [Pytest-Dokumentation zum Assertion-Cache](https://docs.pytest.org/en/stable/how-to/assert.html#assertion-rewriting-caches-files-on-disk).

Für den Nachweis gelten folgende Punkte:

- Die bloße Existenz von Cache-Dateien zählt nicht als Treffer; ihre tatsächliche Verwendung und vermiedene Neucompilierungen müssen sichtbar sein.
- Normale Python-Imports und Pytests Assertion-Rewriting werden getrennt betrachtet.
- Wechselnde Worker- und Quellpfade werden geprüft: Ein anderer temporärer Quellpfad kann die Wiederverwendung verhindern.
- Code-, Interpreter-, Optimierungs- und relevante Pytest-Versionen müssen passen. Versionswechsel und beschädigte Einträge müssen korrekt zu Misses führen.
- Die Referenz ohne Wiederverwendung verwendet einen kontrolliert leeren oder isolierten Bytecode-Bestand. `-B` allein ist kein geeigneter Schalter für „keinen vorhandenen Bytecode lesen“; es unterbindet das Schreiben.

Zur Umleitung und Pfadzuordnung siehe [Python-Cache-Steuerung](https://docs.python.org/3/library/sys.html#sys.pycache_prefix).

### 2.4 Umgebung und laufenden Prozess unterscheiden

Eine vorhandene Python-Umgebung spart die erneute Installation. Eine gemeinsame Pytest-Session kann zusätzlich Prozessstarts und Imports einsparen. Diese Effekte werden getrennt gemessen.

Die wiederverwendbare Umgebung muss zu Abhängigkeiten, Interpreter, Plattform und Plugins passen und darf keine veränderlichen Testreste übernehmen. Wiederholte Aufrufe von `pytest.main()` im selben Prozess sind kein allgemeines Wiederverwendungsmodell; importierte Module bleiben dabei gecacht. Siehe [Pytest-Dokumentation](https://docs.pytest.org/en/stable/how-to/usage.html#calling-pytest-from-python-code).

## 3. Versuche zu Transport, Scheduling und Ergebnissen

| Nr. | Maßnahme | Vergleich und Messstrategie |
|---:|---|---|
| 12 | **SSH-Verbindungen wiederverwenden** | Neue Verbindung je Übertragung gegen bestehende Verbindung. Kleine und große Pakete, kurze und längere Netzwerklatenz. Handshakezeit, CPU, Durchsatz und Gesamtdauer messen. |
| 13 | **Transportblöcke** | Beispielsweise 1, 8, 32 und 128 Tests pro Block, soweit Größenlimits passen. Das Pytest-Prozessmodell zunächst unverändert lassen. Zusätzlich Byte- und Laufzeitgrenzen variieren. Transportkosten, Wartezeiten, Umplanbarkeit und verbleibende Langläufer am Ende messen. |
| 14 | **Direktes Streaming** | Direkte Bereitstellung gegen eine zusätzliche Zwischenkopie als reine Messreferenz. Kopierarbeit, tatsächliche Disk-I/O, Speicherbedarf und Zeit bis zur Bereitstellung erfassen. Die Zwischenkopie ist keine neue zulässige Produktvariante. |
| 15 | **SSH-Prefetch** | Ohne Vorladen gegen beispielsweise 1, 2 oder 4 vorgeladene Blöcke bei festem RAM-Budget. Eingesparte Wartezeit nach Worker-Freigabe, Pufferbelegung, ungenutzte Vorladungen und Konkurrenz zum Ergebnisverkehr messen. |
| 16 | **Frühere Rust-Snapshot-Bereitstellung** | Validierung und Cache-Aufnahme nach Worker-Freigabe gegen frühere Bearbeitung parallel zu laufenden Tests. Python-Vorbereitung bleibt getrennt. Prüfen, ob kürzere Startpausen durch langsamere laufende Tests erkauft werden. Diese Variante bleibt ein gesonderter Studienkandidat. |
| 17 | **Schnelle Worker-Nachbelegung** | Aufwendige Neuplanung im unmittelbaren Zuteilungspfad gegen vorberechnete Ready-Queue mit begrenzter Hintergrundoptimierung. Viele kurze Tests verwenden. Zuteilungslatenz, Worker-Leerlauf und Scheduler-CPU messen. |
| 18 | **Bessere Zuordnung und Solver** | Einfache zulässige Zuordnung, hostbewusste Heuristik, lokale Verbesserung und optionalen Solver mit verschiedenen Zeitbudgets vergleichen. Identische Laufzeitinformationen verwenden. Planungsaufwand gegen tatsächlich eingesparte Batchzeit stellen. |
| 19 | **Cachebewusste Host-Auswahl** | Zuordnung ohne und mit Cache- und Übertragungskosten vergleichen. Besonders interessant: schneller Host ohne Daten gegen etwas langsameren Host mit passenden Daten. Lernpflichten und Eignung bleiben gleich. |
| 20 | **Lastglättung** | Ohne Glättung gegen verschiedene zulässige Glättungseinstellungen. Abschlussereignisse, Ergebnisbytes je Zeitfenster, Warteschlangen und reale Batchdauer messen. Eine ruhigere Kurve allein ist noch kein Gewinn. |
| 21 | **Asynchrone Ergebnisübertragung und Bündelung** | Synchronen Ablauf, asynchrone Übertragung und unterschiedliche Bündelgrößen getrennt vergleichen. Kleine Ergebnisse und große Artefakte verwenden. Dieselben Daten müssen dauerhaft bestätigt sein, bevor ein Lauf als fertig zählt. |
| 22 | **Lernen und Lernabbruch** | Paralleles Lernen und die Abbruchregel jeweils getrennt untersuchen. Mehrkosten des Lernens, erreichte Host-Abdeckung und spätere Zeitgewinne über mehrere Batches bilanzieren. Abgebrochene Versuche bleiben unvollständige Messungen. |
| 23 | **Beschleunigungskopien und Neustarts** | Ohne Eingriff, mit einer Kopie, mehreren Kopien und gezieltem Neustart vergleichen. Eingesparte Restzeit gegen zusätzliche CPU-Sekunden, Transfer und verlorene Vorarbeit stellen. |
| 24 | **Worker-Kalibrierung** | Dieselbe vollständige Testauswahl mit verschiedenen zulässigen Workerzahlen ausführen. Für CPU-, I/O- und RAM-lastige Profile getrennt prüfen, wann weitere Worker helfen oder schaden. |

### 3.1 Transportblock und Pytest-Session unabhängig variieren

Ein Transportblock mit mehreren Tests bedeutet nicht, dass diese in einer gemeinsamen Python-Session laufen.

Zuerst wird allein die Transportgruppierung verändert, bei unverändertem Prozessmodell. Die gemeinsame Session wird anschließend separat untersucht. Andernfalls wäre unklar, ob ein Gewinn durch weniger SSH-Aufwand oder weniger Python-Starts entsteht.

Auch Prefetch und frühere Snapshot-Bereitstellung sind getrennte Versuche: Der reguläre Prefetch überträgt ausschließlich Bytes in den Host-RAM-Puffer. Eine frühere Rust-Validierung oder Cache-Aufnahme ist ein zusätzlicher Studienkandidat. Python-Imports, Collection und Fixtures werden dadurch nicht vorgezogen.

### 3.2 Scheduler-Vergleiche fair halten

Scheduler-Varianten erhalten dieselben Ausgangsinformationen, Test-Host-Eignungen, Kapazitätsgrenzen und Lernpflichten. Die Reihenfolge der Varianten darf nicht dazu führen, dass nur eine Variante bereits vollständig gelernte Laufzeiten oder warme Caches vorfindet.

Für isolierte Cache-Versuche bleibt die Host-Zuordnung zunächst fest. Erst die anschließenden Gesamtversuche erlauben die freie Optimierung durch den Scheduler.

Bei Lern- und Beschleunigungsversuchen werden logische Testabschlüsse und tatsächlich ausgeführte Versuche getrennt gezählt. Zusätzliche Kopien dürfen den Durchsatz nicht scheinbar erhöhen, indem dasselbe logische Ergebnis mehrfach gezählt wird.

## 4. Repräsentative Testprofile

Die Versuchsauswahl umfasst:

1. Viele sehr kurze Tests mit hoher Start- und Abschlussrate.
2. Importlastige Tests mit vielen Modulen und Plugins.
3. Dateilastige Tests mit vielen kleinen Dateien.
4. Tests mit größeren Dateien und häufigem Erzeugen, Ändern und Löschen.
5. Lange CPU-intensive Tests mit wenig Datei-I/O.
6. Speicherintensive Tests und begrenzte Host-RAM-Budgets.
7. Tests mit großen Logs und Ergebnisartefakten.
8. Gemischte kurze, mittlere und lange Tests.
9. Wechsel zwischen mehreren Projekten, Revisionen und Python-Umgebungen.
10. Mindestens eine repräsentative echte Pytest-Suite.

Die zehn langsamsten Tests allein reichen nicht aus: Sie können Start-, Import-, Transport- und Verwaltungsprobleme vieler kurzer Tests verdecken.

Die Profile werden zunächst auf einem Host untersucht und anschließend auf mehreren unterschiedlich schnellen Hosts sowie mit konkurrierenden Batches. Workerzahlen werden innerhalb der zulässigen Grenzen gewählt. Die manuelle Worker-Kalibrierung bleibt ein eigener Versuch; sie verändert nicht unbemerkt die Vergleichsbedingungen anderer Messreihen.

## 5. Versuchsdesign und Wechselwirkungen

### 5.1 Einzelne Effekte bestimmen

Zunächst wird jeweils nur eine Maßnahme oder ein Parameter verändert. Testliste, Revision, Interpreter, Plugins, Workerzahl, Ressourcenbudgets und die übrigen Einstellungen bleiben identisch.

Neben Referenzpfaden ohne die untersuchte Maßnahme braucht die Gesamtbewertung eine vernünftige praktische Ausgangskonfiguration. Eine Kombination unnötiger Neuinstallationen, neuer SSH-Verbindungen und vollständiger Codeübertragungen bei jedem Test darf nicht als alleiniger Vergleich dienen.

### 5.2 Kombinationen untersuchen

Einzelne Effekte werden anschließend in gezielten Kombinationen geprüft. Ein Beispiel sind die vier Ein-/Aus-Entscheidungen:

- zusätzlicher RAM-Code-Cache;
- Worker-tmpfs;
- Bytecode-Wiederverwendung;
- Wiederverwendung der Python-Umgebung.

Das ergibt **16 Kombinationen**. Der persistente Disk-Code-Cache bleibt in dieser Versuchsgruppe die gemeinsame Basis. Die Kombinationen müssen dieselben definierten Ausgangszustände und gleichwertige Korrektheit besitzen.

Diese vollständige Kombination wird zunächst für ausgewählte aussagekräftige Testprofile eingesetzt. Nicht jede denkbare Parametervariation muss sofort mit jeder anderen kombiniert werden.

### 5.3 Vom Gesamtpaket einzelne Maßnahmen entfernen

Zusätzlich wird aus der besten gültigen Gesamtkonfiguration jeweils eine Maßnahme entfernt. Damit wird geprüft:

> Bringt dieser Baustein noch etwas, wenn die anderen Optimierungen bereits aktiv sind?

Einzelgewinne dürfen nicht addiert werden. Weniger Prozessstarts können beispielsweise den zusätzlichen Nutzen des Bytecode-Caches verkleinern. Ein zusätzlicher RAM-Tier kann unter Speicherdruck Vorteile anderer Maßnahmen aufheben.

### 5.4 Wiederholungen und Unsicherheit

- Mindestens fünf vollständige Wiederholungen pro praktikabler Konfiguration als Einstieg entsprechend der Spezifikation.
- Variantenreihenfolge wechseln oder randomisieren.
- Aufwärmen und gemessene Wiederholungen getrennt dokumentieren; erstmalige Aufbaukosten zusätzlich bilanzieren.
- Unterschiede zwischen gepaarten Vergleichsläufen, Median, Streuung und geeignete Unsicherheitsangaben berichten.
- Für kleine Unterschiede oder stark schwankende Ergebnisse weitere Wiederholungen vorsehen.
- Teure Langläufer nur mit dokumentierter, statistisch begründeter Ausnahme reduzieren.
- Aus fünf Batchläufen keine belastbare p99-Batchdauer ableiten. Viele Dispatch-Ereignisse und wenige komplette Batches sind unterschiedliche Stichproben.
- Unvollständige, abgebrochene oder fehlerhafte Versuche nicht als vollständig erledigte Testarbeit werten.

## 6. Messung und Diagnose trennen

Leichte strukturierte Phasenmessung begleitet die Vergleichsläufe. Umfangreiche Instrumentierung erfolgt in zusätzlichen Diagnoseläufen, deren Einfluss gesondert bestimmt wird.

| Instrumentierung | Zweck |
|---|---|
| Strukturierte Phasenereignisse | Gesamtablauf, Wartezeiten, Überlappungen und Worker-Freigabe nachvollziehen. |
| Importzeitprofiling und Python-Profile | Start, Imports, Plugin-Laden, Collection und Python-seitige Engpässe erklären. |
| Systemaufruf-Tracing, beispielsweise strace | Tatsächliche Dateiwege, Zugriffe, Prozessstarts und unerwartete Disk-Zwischenkopien untersuchen. |
| CPU-Profile für Rust und Python | Rechenzeit für Scheduling, Hashprüfung, Paketierung, Kompilierung und Tests zuordnen. |
| System- und Speicherzähler | CPU-Sekunden, Dateisystem- und Netzwerk-I/O, Speicherbedarf, Page Faults, Swap und Ressourcenengpässe erfassen. |
| Cache-Ereignisse | Echte Treffer, Misses, Neucompilierungen, Promotionen, Verdrängungen und ungenutztes Prefetching nachweisen. |

Die endgültige Beschleunigung wird ohne schwere Instrumentierung gemessen. Die Messdaten unterscheiden mindestens:

```text
Collection
Cache-Suche und Prüfung
Paketierung und Übertragung
Materialisierung des Arbeitsbereichs
Umgebungsbereitstellung
Python-Start und Imports
Setup / Call / Teardown
Ergebnisübertragung und dauerhafte Bestätigung
Cleanup und Worker-Freigabe
```

Überlappende Phasen werden nicht zu einer fiktiven Wanduhrdauer addiert. Die Batch-Gesamtzeit misst der Server mit seiner eigenen Uhr. Lokale monotone Zeitstempel verschiedener Hosts dürfen nicht einfach voneinander abgezogen werden; lokale Dauern werden über korrelierte Ereignis- und Versuchsanordnungen zugeordnet.

## 7. Dauerhaft zu speichernde Messdaten

Pro vollständigem Lauf werden mindestens gespeichert:

- eindeutige Laufkennung und Zuordnung zur Referenz- beziehungsweise Versuchsvariante;
- vollständige Konfiguration einschließlich aller Optimierungsschalter und Ressourcenlimits;
- Spezifikations-/Implementierungsstand sowie Code-, Umgebungs- und Testlisten-Hashes;
- Host-, Interpreter-, Pytest- und Plugin-Versionen;
- Workerzahlen und relevante Hostbedingungen;
- definierte Ausgangszustände der einzelnen Caches und der Lernhistorie;
- Batch-, Snapshot-, Test-, Versuch-, Host-, Worker- und Blockkennungen;
- Einzelresultate, Versuchszwecke, Abbrüche, Fehler und Fallbacks;
- Phasenzeiten, Worker-Leerlauf, Gesamtzeit und Zeitpunkt vollständiger Bereinigung;
- Cache-Treffer, Misses, Kompilierungen, Verdrängungen und übertragene Bytes;
- CPU-Sekunden, tatsächlicher Speicherbedarf und Datenträgerzugriffe;
- Profilingmodus und Verweise auf die zugehörigen Rohdaten.

Gemessene, geschätzte und unvollständige Laufzeiten bleiben unterscheidbar. Rohdaten werden erhalten, damit Ergebnisse später neu ausgewertet werden können. Messdatensätze dürfen keine SSH-Schlüssel, Geheimnisse oder unnötigen Testdateiinhalte enthalten.

## 8. Empfohlene Reihenfolge

1. **Machbarkeit und Messpunkte:** Den kleinsten korrekten Ausführungspfad und die Phasenmessung aufbauen; Ergebnisgleichheit, Isolation und Bereinigung nachweisen.
2. **Erste Engpassmessungen:** Umgebungswiederverwendung, Prozess-/Importkosten, Disk-Code-Cache, zusätzlichen tmpfs-Tier und Transportblöcke untersuchen.
3. **Weitere Einzelmaßnahmen:** Bytecode-Details, Worker-Dateisysteme, Verdrängung, Prefetch, Scheduling, Ergebnispipeline und die übrigen aufgeführten Versuche auswerten.
4. **Wechselwirkungen und Belastung:** Ausgewählte Kombinationen, Entfernen einzelner Maßnahmen aus dem Gesamtpaket, Versionswechsel, Speicherdruck und mehrere Hosts/Batches untersuchen.
5. **Entscheidung:** Vorteile, Nachteile, Unsicherheit und geeignete Einsatzbedingungen je Maßnahme dokumentieren; daraus den priorisierten Implementierungsplan ableiten.

Die erste Messserie soll zeigen, ob die wesentlichen Kosten bei Installation, Python-Starts, Datei-I/O, Übertragung oder anderer Verwaltung liegen. Sie legt keine vorweggenommene Rangfolge der tatsächlich wirksamen Optimierungen fest.

## 9. Ergebnis je Maßnahme

Für jede Maßnahme entsteht ein eigener Ergebnisdatensatz beziehungsweise Bericht mit:

| Feld | Inhalt |
|---|---|
| Vergleich | Referenz, Variante und exakt veränderte Einstellungen |
| Einsatzbedingungen | Testprofil, Hostklasse, Workerzahl und Cache-Zustände |
| Nutzen | Absolute Sekunden und relative Änderung der Gesamtzeit |
| Erklärung | Welche Phasen oder Wartezeiten sich verändert haben |
| Mehrkosten | CPU, RAM, Disk, Netzwerk und Einrichtungsaufwand |
| Wiederholungen | Kosten des ersten Laufs, Folgeläufe und gegebenenfalls Amortisation |
| Korrektheit | Testidentitäten, Ergebnisse, Isolation, Fixture-Verhalten und Bereinigung |
| Unsicherheit | Stichprobe, Streuung und Belastbarkeit des Befunds |
| Entscheidung | Übernehmen, optional machen, verwerfen oder später erneut prüfen |

Angestrebte Aussageform:

> Hilft bei diesem Testprofil und dieser Hostklasse um X Sekunden beziehungsweise Y Prozent, benötigt Z zusätzlichen Speicher und lohnt sich ab N Wiederholungen.

Die Platzhalter sind keine Messergebnisse. „Kein Vorteil nachgewiesen“ oder „für diese Hosts abschalten“ sind ebenso gültige Studienergebnisse wie eine belegte Beschleunigung.
