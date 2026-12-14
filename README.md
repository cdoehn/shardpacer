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

## Linux-Build für V1

Das Standardpaket für Linux x86-64 mit glibc enthält das Programm und den nativen Pytest-Adapter. Das Ziel `x86_64-unknown-linux-gnu` behält die CPU-Basis x86-64. Der Build benötigt die in `rust-toolchain.toml` festgelegte Rust-Version, einen C-Compiler für SQLite und eine passende Python-Installation für PyO3.

```bash
cargo build --locked --release
target/release/shardpacer --version
```

Der Standard verwendet Optimierungsstufe 3, ThinLTO, 16 Codegen-Einheiten und keine inkrementelle Kompilierung. Für eine Installation außerhalb des Workspace gehören `target/release/shardpacer` nach `bin/shardpacer` und `target/release/libshardpacer_pytest.so` nach `lib/shardpacer/_shardpacer_pytest.so` unter demselben Präfix. Das Releasearchiv hat diese Struktur bereits. ShardPacer benötigt zum Betrieb weder SpecRoad noch das Entwicklungs-Repository.

Optionaler Eigenbau mit FatLTO und einer Codegen-Einheit

```bash
cargo build --locked --profile release-max
```

Das Wahlprofil `release-max` ist **ungetestet**. Für dieses Profil liegt kein Geschwindigkeitsnachweis vor. Beide Profile behalten die portable Zielbasis bei. Die Buildoptionen betreffen ausschließlich ShardPacer.

## Veröffentlichung und Abnahme

Der [GitHub-Actions-Job](.github/workflows/release.yml) erstellt im privaten Repository den Entwurf für `v1.0.0`. Der [Paketbau](specroad/auslieferung/paket.py) prüft beide Compileraufrufe und ordnet die direkten, transitiven und eingebetteten Bestandteile des Linux-Builds den Lizenzunterlagen zu. Die Volltexte und Hinweise stehen im Paket und als eigener Anhang bereit. Für die gewählten Komponenten gibt es derzeit keinen zusätzlich angeforderten Quellanhang. Unbekannte Zuordnungen oder fehlende Pflichtdateien sperren die Veröffentlichung.

Die [Entwicklungsschleife](tools/entwicklungsschleife.py) ruft die [Übergabe](specroad/auslieferung/uebergabe.py) nach dem geprüften und gepushten Schritt 15.C mit dem Prüfgrund `release` auf. Sie prüft den bestehenden Tag vor jeder Wiederaufnahme. Die Originalanhänge bleiben bis zur [Produktabnahme](specroad/README.md) im Entwurf. Die Zuordnung in `release/auswahl.json` bindet jeden der 116 V1-Fälle an seinen R-Schritt, die Linux-Konfiguration sowie den Hash jeder Eingabedatei. Laufprotokolle und Ergebnisse bleiben im privaten Serienverzeichnis. Eine fehlende oder unvollständige Abnahme sperrt die Veröffentlichung.

Die Tests für den Übergabeweg verwenden lokale Test-Tags und isolierte Prüfdaten. Für die Integrationstests der Freigabe wird derselbe Python-Interpreter wie für SpecRoad verwendet.

```bash
"$(dirname "$(realpath "$(command -v specroad)")")/python3" -B -m unittest discover -s specroad/auslieferung/tests -v
```

Für den Kurztest mit 1.500 Fällen wird `SHARDPACER_BENCH_V1=1` gesetzt. `SHARDPACER_TEST_BINARY` benennt den absoluten Programmpfad im entpackten Paket und `SHARDPACER_BENCH_REPORT` die lokale Ausgabedatei. Die drei lokalen SSH-Endpunkte verwenden je einen Slot und eigene Arbeitsverzeichnisse auf Disk. Für den Paarvergleich werden zusätzlich `SHARDPACER_BENCH_REFERENCE` und `SHARDPACER_BENCH_CANDIDATE` auf die beiden installierten Programme gesetzt. Auf derselben Maschine und CPU mit derselben Python-Umgebung laufen bei vergleichbarer Hintergrundlast je ein Warmlauf pro Variante, fünf Referenzpaare und fünf wechselnde Vergleichspaare. Die vorbereiteten Caches bleiben je Variante getrennt. Das Protokoll erfasst die Last vor und nach jedem Batch. Eine einzelne Ausführung prüft nur den Aufbau.

```bash
cargo test --locked -p shardpacer --test runners -- runner_case::public_cli_measure:: --test-threads=1
```
