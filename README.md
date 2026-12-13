# ShardPacer

ShardPacers Produktcode einschließlich aller Testadapter wird in Rust entwickelt. In Version 1 verteilt es die eingereichten Python-Testaufträge mit Pytest auf registrierte Linux-Runner. Auch der Steuerungsserver läuft auf Linux. Der Scheduler verwendet eine gemeinsame Adapterschnittstelle für lokale Linux-Testwerkzeuge. Version 2 ergänzt Rust-Tests mit Cargo. Version 3 sieht Skriptaufträge mit Gigabyte-Ein- und Ausgaben über den vorhandenen Disk-Code-Cache, CTest für C/C++, Flutter-Unit- und Widget-Tests sowie lokale Kotlin- und Java-Tests für Android auf der Linux-JVM vor. Die Produktspezifikation und der Implementierungsplan werden mit SpecRoad direkt in diesem Repository gepflegt. Der Entwicklungsbranch heißt `dev`.

- [Produktspezifikation als HTML](specroad/generated/ShardPacer.html)
- [Implementierungsplan als HTML](specroad/generated/ShardPacer-Implementierungsplan.html)
- [SpecRoad-Projekt mit Anforderungen, Abnahmefällen und Entscheidungen](specroad/README.md)
- [Anforderungen der Machbarkeitsstudie](phase0/specroad/generated/Machbarkeitsstudie.html) · [Ergebnisbericht](phase0/ShardPacer_Machbarkeitsstudie_Ergebnisse.md)

## Erster Durchstich

Mit `cargo build --locked` entsteht `target/debug/shardpacer`. Auf Linux startet `shardpacer server start` unter dem eigenen Benutzerkonto eine eigene Sitzung. `server status` prüft die Erreichbarkeit, `server stop` beendet den Dienst. `SHARDPACER_STATE_DIR` wählt das Zustandsverzeichnis. Standard ist `$XDG_STATE_HOME/shardpacer` beziehungsweise `~/.local/state/shardpacer`.

In einer Installation liegen das Programm unter `bin/shardpacer` und der native Pytest-Adapter unter `lib/shardpacer/_shardpacer_pytest.so` desselben Installationspräfixes. Der Installationstest im Rust-Workspace startet damit einen Dienst und einen SSH-Runner, führt einen Test in einem gewöhnlichen Git-Repository aus und prüft dessen unveränderten Inhalt. Für diesen Entwicklungstest zeichnet `strace` die Dateizugriffe aller beteiligten Prozesse auf.

Der lokale Dienst nimmt versionierte JSON-Lines-Nachrichten an. Eine Startfreigabe bindet Batch, Test, Versuch, Host und Belegung. Die Binärbytes eines Artefakts werden über eine getrennte Verbindung übertragen, auf Länge und SHA-256 geprüft und dauerhaft abgelegt. Der SQLite-Schreibthread übernimmt Ergebnis, Artefaktverweise, Laufzeit und gegebenenfalls den logischen Abschluss in einer Transaktion. Erst danach sendet er das ACK. Bei einem Verbindungsverlust kann der Absender denselben Abschluss erneut liefern. Der Dienst bestätigt den ursprünglichen Inhalt. Eine abweichende Wiederholung erzeugt einen Konflikt.

Nach einem Neustart zeigt `shardpacer --json attempt show VERSUCH` den gespeicherten Stand. `shardpacer artifact get SHA256 --output DATEI` liest die Originalbytes. Die Rust-Abnahme beendet einen echten Dienstprozess auf beiden Seiten der Commitgrenze und prüft das Verhalten nach Wiederzustellung.
