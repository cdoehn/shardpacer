# Phase 0 auf drei EliteDesks nachstellen

Die [Studienspezifikation](specroad/generated/Machbarkeitsstudie.html) enthält die Anforderungen an den Versuchsaufbau und seine Auswertung. Der [Ergebnisbericht](ShardPacer_Machbarkeitsstudie_Ergebnisse.md) beschreibt den Lauf vom 5. Dezember 2026. Die [lokale Ergebnisablage](results/20261205-4e31b7/) enthält die Rohdaten aller drei Rechner, Prüfsummen, Listen der Testidentitäten sowie aus den Quittungen berechnete Tabellen.

Die [Vorabmessungen vom 9. Dezember](results/20261209-vorabmessungen/Auswertung.html) vergleichen Aries für die Gesamtplanung und CP-SAT für die lokale Planverbesserung. Sie enthalten auch die gemessenen Startlatenzen, Batchzeiten, Monitor- und SQLite-Versuche sowie verifizierte 5-GiB-Übertragungen auf einem einzelnen Studienhost.

## Voraussetzungen und Start

Die vorhandenen SSH-Aliase `elitedesk`, `elitedesk1` und `elitedesk2` müssen mit dem normalen Benutzerkonto erreichbar sein. Der erste EliteDesk führt auch den Rust-Server aus. Der Arbeitsplatz sendet Skripte und Git-Archive und holt die Belege ab. Der Runner benötigt Linux, Python mit venv, OpenSSH, rsync, tar, setpriv mit Landlock und die im Bericht genannten delegierten systemd-Controller. Das Skript richtet Compiler, Wheels und einen öffentlichen Ubuntu-Kernel für den Gast im privaten Laufverzeichnis ein. Die Paketquellen müssen für die Erstinstallation erreichbar sein. Der Verzeichnispfad unter `/var/tmp` muss auf Disk und `/dev/shm` auf tmpfs liegen.

In diesem Verzeichnis mit einem neuen Laufnamen starten. Der erste Parameter bezeichnet den lokalen SpecRoad-Checkout mit dem festgelegten Git-Objekt.

```bash
./experiments/reproduce.sh /home/christian/Codex/specroad/specroad-apply wiederholung-01
```

Der Ablauf wartet auch den 1.800-Sekunden-Versuch ab. `cluster.py` akzeptiert ausschließlich die drei benannten Hosts. Jeder Lauf erhält eigene kurzlebige SSH-Hostschlüssel, einen auf die Messmaschinen beschränkten Client-Schlüssel, ein privates Verzeichnis, eigene SSH-Sockets und eigene Caches. Der Controller verwendet SSH mit gepinnten Hostschlüsseln. Die normalen SSH-Konfigurationsdateien bleiben in der Verantwortung des Betreibers. Für die isolierte Wiederholung sind keine Änderungen daran vorgesehen.

## Versuchsaufbau

| Einstieg | Inhalt |
|---|---|
| `make_inputs.py`, `wide_inputs.py`, `prepare.py` | Git-Archive für SpecRoad-Apply1, synthetische Quellen, SHA-256, Knotensammlungen und Hostinventar |
| `build.sh`, `pacer.rs`, `execute.py`, `adapter.py` | Rust-Server und -Runner, SSH-Blöcke, Python-Kindprozesse, Ergebnisquittungen, Bereinigung und Phasenmessung |
| `campaign.py`, `components.py`, `environment.py` | Grundmatrix, Workerzahlen, kontrollierte Dateicache- und Bytecode-Treffer, reale Pytest-Referenzen sowie 16 Faktorbedingungen |
| `policies.rs`, `extra.py`, `learning.py`, `capacity.py`, `rust_profile.py` | Kalibrierung, Scheduling, Fokuswechsel, Lernabbruch, Kopien, zugeteilte CPU-Kapazitäten und getrennt instrumentierter Rust-Server |
| `transport_trials.py`, `faults.py`, `confirmation.py` | Direkte Übertragung, SQLite-Commits, verlorene Bestätigungen, Pytest-Ergebnistypen und Gegenproben mit 5 oder 12 Wiederholungen |
| `diagnostics.py`, `platform_probes.py`, `fallback.py`, `quota_guest.py`, `limits.py` | Dateisynchronisierung, CPU-Last, Versions- und Pfadwechsel, Speicherdruck, nativer Mountversuch, tmpfs-Grenzen im Linux-Gast und 1-GiB-Codecache |
| `wide.py` | Neun Originalmodule im Messadapter und im projektnativen SpecRoad-Backend, vollständiger Vergleich der Subtests und Identitätsabgleich zwischen Pytest-Versionen |
| `followthrough.py` | Herabsetzen der Priorität während eines laufenden Versuchs, Wheel-Download und Rückkehr zu einer vorherigen, versionsgebundenen Python-Umgebung |

Der synthetische Input wird deterministisch erzeugt. Die SpecRoad-Module stammen aus Commit `ff304e1e402502dbbbe2dc60125b613b3812cacd`. Für den nativen Vergleich wird der vollständige Git-Stand in ein frisches Versuchsverzeichnis ausgepackt. Die projektspezifische SQLite-Historie entsteht innerhalb dieses Verzeichnisses.

## Ergebnisse nachrechnen

```bash
cd results/20261205-4e31b7
sha256sum --check SHA256SUMS
python3 -B ../../experiments/analyse.py .
tar -tzf elitedesk.tar.gz | head
```

`analyse.py` liest aus temporär entpackten Kopien. Für die verglichenen Rust-Batches prüft es jede gespeicherte JSON- und Artefaktquittung, jeden logisch gezählten Test und das letzte dauerhafte ACK erneut. `varianten.csv` enthält je Reihe, Host und Metrik Stichprobengröße, Minimum, Median, interpoliertes p95 und Maximum. `paarvergleiche.csv` vergleicht dieselbe Wiederholung mit ihrer Referenz. Eine positive Differenz bedeutet eine kürzere Dauer. `versuchsregister.csv` erfasst zusätzlich funktionale Kontrollen und Versuche ohne Zeitmetrik.

Unter `raw/batches/<lauf>/` liegen die Zeitstempel in `blocks.tsv`, Einzelquittungen in `receipts-*.tsv` und die bestätigten Ergebnisse. ACK- und Blockzeitstempel verwenden die monotone Uhr des Servers, lokale Pytest-Intervalle jeweils die monotone Uhr ihres Workers. Nur Differenzen innerhalb derselben Uhr werden ausgewertet. Für die Zusatzversuche liegen die Einzelbeobachtungen in `raw/extra.jsonl`, für lokale Komponenten in `raw/components.jsonl`. `raw/host.json` enthält die tatsächlichen Python-Pakete und Wheel-Prüfsummen des jeweiligen Rechners.

Der Harness arbeitet mit den im Lauf erzeugten, vertrauenswürdigen Archiven. Die Schreibbegrenzung durch Landlock dient dem Vergleich der Testprofile. Quoten, Netzwerk- und Prozessisolation für beliebige Nutzerprojekte müssen für einen produktiven Runner eigenständig nachgewiesen werden.
