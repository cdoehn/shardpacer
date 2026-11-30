# ShardPacer – Spezifikation

## Ziel

ShardPacer ist ein eigenständiger Scheduler für verteilte Aufgaben. Mehrere Repositorys können Batches beim zentralen Server anmelden. Der Server vergibt die vorhandenen Worker-Slots über alle Batches hinweg. Sind alle geeigneten Slots belegt, warten weitere Aufgaben. Der erste Adapter unterstützt Pytest. Der Kern arbeitet mit generischen Aufgaben, sodass weitere Testframeworks und beliebige Rechenprozesse später ergänzt werden können.

## Server und Runner

- Der Server registriert Batches, plant Aufgaben und Versuche, verwaltet die Kapazität und speichert Ergebnisse und Messwerte dauerhaft.
- Jeder Runner-Host braucht einen SSH-Zugang. Der Server initiiert sämtliche Verbindungen zu Runnern ausschließlich mit SSH-Public-Key-Authentifizierung. Die Verbindung muss ohne interaktive Eingabe funktionieren. Passwortauthentifizierung und interaktive SSH-Authentifizierung werden nicht unterstützt. Der Server prüft den registrierten Hostschlüssel.
- Der Server soll SSH-Verbindungen je Runner wiederverwenden, um Startkosten zu senken.
- Pro Runner-Host ist die Anzahl gleichzeitig nutzbarer Worker-Slots konfigurierbar. Das Limit gilt gemeinsam für alle Batches und umfasst zusätzliche Versuche. Änderungen wirken live. Beim Absenken laufen bestehende Aufgaben regulär aus, während neue Starts warten, bis unter dem neuen Limit wieder Kapazität frei ist.
- Der Server-Host kann über SSH, etwa über localhost, als gewöhnlicher Runner registriert werden. Er verwendet denselben Ausführungscode und dieselben Regeln für Kapazität, Messung und Bereinigung.
- Rust ist die bevorzugte Sprache für Server und Runner-Komponenten. Ziele sind niedriger Ressourcenverbrauch und geringe Latenz bei der Verteilung. C wurde als mögliche Alternative besprochen.

## Messung und Scheduling

- Ein Batch enthält Aufgaben mit stabiler Identität. Eine Ausführung einer Aufgabe auf einem Worker ist ein Versuch. Der Adapter meldet für jeden Versuch den Ausgang und misst Aufbau, Ausführung und Abbau getrennt.
- Der Server persistiert die Messungen pro Versuch mit Batch, Aufgabe und Runner. Aufrufer können Status, Ergebnisse und Messwerte nach Batch und Aufgabe über den Server abfragen. Abgebrochene Versuche bleiben als solche erkennbar. Teilmessungen zählen nicht als vollständige Laufzeiten.
- Der Scheduler hält relevante Schätzwerte pro Aufgabe und Runner im Speicher. Er lernt aus vergangenen Versuchen und sorgt bei wiederkehrenden Aufgaben gezielt für Messungen auf möglichst allen geeigneten Runnern. Fehlende Messwerte lösen begrenzte Exploration aus, wenn die erwartete Auswirkung auf den Batch vertretbar ist.
- Die Planung minimiert die erwartete Zeit bis zum letzten Abschluss im Batch. Dazu verteilt sie Aufgaben anhand der runnerabhängigen Schätzungen und der verfügbaren Slots, sodass die beteiligten Worker möglichst zeitnah zueinander fertig werden. Laufzeitstreuung und fehlende Messwerte bleiben Teil der Schätzung.
- Der Pytest-Adapter stellt die Testidentitäten bereit, richtet die Ausführung ein, meldet Testergebnis und Phasenzeiten und räumt nach einem Versuch auf. Weitere Adapter nutzen denselben Vertrag. Aufgaben können angeben, auf welchen Runnern sie ausgeführt werden dürfen und ob Neustarts oder parallele Versuche zulässig sind.

## Live-Eingriffe und überlange Aufgaben

Ein laufender Versuch lässt sich gezielt abbrechen und als neuer Versuch auf einem anderen Worker desselben oder eines anderen geeigneten Hosts starten. Der Scheduler unterstützt außerdem folgende Strategien für Aufgaben, die voraussichtlich den Batch aufhalten.

1. **Abbrechen und neu starten.** Der Scheduler reserviert den schnellsten geeigneten Ziel-Worker, bricht den bisherigen Versuch kontrolliert ab und startet die Aufgabe von vorn. Er vergleicht die geschätzte Restzeit des laufenden Versuchs mit der erwarteten Endzeit nach dem Wechsel. Dazu zählen Wartezeit auf den Ziel-Worker, Abbruchkosten, Aufbau, Laufzeit und Abbau.
2. **Eine Kopie parallel starten.** Der ursprüngliche Versuch läuft weiter. Eine Kopie startet auf dem freien geeigneten Worker mit der frühesten prognostizierten Fertigstellung für diese Aufgabe.
3. **Mehrere Kopien parallel starten.** Gegen Batch-Ende kann ShardPacer die wenigen verbleibenden langsamen Aufgaben auf allen freien geeigneten Workern erneut ausführen. Der ursprüngliche Versuch läuft weiter. Bei der Verteilung können zusätzliche Hosts und Aufgaben mit wenigen Kopien zuerst berücksichtigt werden, wie beim SpecRoad-Testmonitor zugrunde liegenden Scheduler.

Reguläre wartende Arbeit hat Vorrang vor spekulativen Starts. Alle Versuche belegen reguläre Slots. Bei parallelen Versuchen zählt der erste vollständig abgeschlossene Versuch mit verwertbarem Ergebnis. Der Server übernimmt genau ein Ergebnis und beendet die übrigen Versuche kontrolliert. Parallele Versuche setzen isolierte Arbeitsverzeichnisse und dafür geeignete Aufgaben voraus. Die TUI zeigt die Versuche, ihre Zuordnung und den Grund für einen Wechsel oder eine Kopie.

## Automatische Bereinigung

Pro Runner ist eine Mindestmenge freien Speicherplatzes auf dem Dateisystem der Arbeitsverzeichnisse konfigurierbar, zum Beispiel 10 GB. Unterschreitet der freie Platz diese Grenze, löscht ShardPacer seine ältesten abgeschlossenen Testumgebungen zuerst und misst den freien Platz nach jeder Löschung erneut. Aktive Arbeitsverzeichnisse sind geschützt. Ergebnisse und Messdaten in der Server-Datenbank bleiben erhalten. Reicht die Bereinigung nicht aus, pausiert der Runner neue Starts und die TUI zeigt den Grund.

## Terminal-Monitor

ShardPacer hat eine Live-TUI nach dem Vorbild des SpecRoad-Testmonitors. Die Hauptansicht zeigt Batches mit Status und Fortschritt, einschließlich wartender und abgeschlossener Batches. Ein Batch kann seine Herkunft aus einem Repository anzeigen. In der Detailansicht stehen Aufgaben, Worker und Runner, laufende und zusätzliche Versuche, gemessene Phasen und Gründe für Wartestatus oder Verlagerungen. Die Runner-Übersicht zeigt Belegung, konfiguriertes Limit und Speicherstatus.

## Offene Implementierungsentscheidungen

Das konkrete Serverprotokoll zur Anmeldung und Abfrage, die Datenbank, die Adapter-Schnittstelle und die genaue Planungsheuristik werden bei der Umsetzung festgelegt. Die erste Lieferung dieses Repositorys ist die Spezifikation.
