# Linux-Abnahme für 15.R

Die Messprogramme laufen außerhalb des eingereichten Testverzeichnisses. Sie benötigen ein privates Arbeitsverzeichnis auf der Platte, drei nutzbare lokale SSH-Endpunkte, einen vorhandenen Pytest-Interpreter, OpenSSH mit sshd, Bubblewrap, einen C-Compiler und Make. Die CPU-Probe verwendet zusätzlich qemu-x86_64. Für den isolierten Veröffentlichungstest wird der Python-Interpreter der installierten SpecRoad-Version verwendet.

## Vergleich vorbereiten

Die Befehle laufen vom sauberen Git-Kandidaten aus. M bezeichnet ein neues privates Verzeichnis außerhalb des Checkouts, PY den absoluten Pfad zum Interpreter der Pytest-Umgebung. Der Standardbuild verwendet den Linux-Paketbauer. Die Cargo-Kontrolle entfernt in einer Kopie die beiden Profile. Die SQLite-Kontrolle tauscht in einer anderen Kopie die Aufrufe der vorbereiteten Anweisungen zur Ergebnisübernahme gegen direkte SQLite-Aufrufe aus. Bibliotheksversion, Schreibthread, WAL, FULL und Transaktionsgrenzen bleiben erhalten. Die Testkopie bricht bei unerwarteten SQL-Fehlern ab. Sie dient ausschließlich dem Vergleich gültiger Lieferungen.

```
umask 077
mkdir "$M"
P=tools/measurements
for profile in linux cargo native; do
    python3 -B "$P/vergleich.py" "$profile" "$M/$profile" || exit 1
done
APP="$M/linux/bin/shardpacer"
python3 -B "$P/kontrollen.py" "$M/zeit" --binary "$APP" --python "$PY"
python3 -B "$P/kontrollen.py" "$M/cpu" --binary "$APP" --python "$PY" --emulator "$QEMU"
"$SPECROAD_PYTHON" -B tools/release/tests/releaseprobe.py "$M/linux" "$M/cargo"
```

Der Test für AK-118 und AK-119 legt je Variante ein temporäres lokales Bare-Repository mit eigenem Tag an und bedient eine kontrollierte Release-API. Die 156 künstlichen Laufbelege sind ausschließlich Positiv- und Negativkontrollen der Kandidatenbindung. Der echte Freigabeprozess braucht die Produktnachweise für den konkreten Releasekandidaten.

## Zeitreihen erheben

Jede Reihe hat einen eigenen Rechner oder ein eigenes Zeitfenster. Vor jedem Lauf entstehen ein frischer Dienstzustand und drei lokale Runner mit je einem Slot. Die ersten drei Gruppen wärmen die Runner auf. Die gemessenen 1.500 Fälle nutzen 30 ausdrücklich zusammengehörende Gruppen mit je 50 Fällen. Pro Fall gibt es ein eigenes bestätigtes Ergebnis. Für die Startquantile zählen 30 unabhängige Freigaben. Die Auswertung prüft die Ränge anhand der nach Freigabe zusammengefassten Werte. Der Einzeltestlauf ohne Gruppenvorgabe läuft separat mit SHARDPACER_BENCH_V1 und dem Rust-Test public_cli_measure.

```
for mode in monitor slow; do
    python3 -B "$P/paarlauf.py" "$M/vergleich-$mode" --variant "$mode" \
        --reference "$APP" --python "$PY" || exit 1
done
python3 -B "$P/paarlauf.py" "$M/vergleich-cargo" --variant cargo \
    --reference "$M/cargo/bin/shardpacer" --candidate "$APP" --python "$PY"
python3 -B "$P/paarlauf.py" "$M/vergleich-sqlite" --variant sqlite \
    --reference "$M/native/bin/shardpacer" --candidate "$APP" --python "$PY"
```

Jede Reihe beginnt mit fünfzehn Referenzpaaren für eigene Toleranzen von Batchdauer und p99. Danach folgen fünfzehn Paare mit wechselnder Reihenfolge. Die Einzelwerte stehen in run-*.json. Negative Differenzen bedeuten kürzere Zeiten beim Kandidaten. Der Median der Differenzen darf je Kennzahl höchstens die zugehörige Toleranz erreichen.

## Transport und Auswertung

Für die SSH-Reihe müssen das Linux-Paket und die Pytest-Umgebung auf drei unterschiedlichen registrierbaren Rechnern unter denselben absoluten Pfaden bereitstehen. Die Rechnernamen bezeichnen bekannte SSH-Ziele. Der Dienst legt unter dem gewählten privaten Laufpfad auf jedem Ziel eigene Runner-Daten an. Nach der Prüfung können diese versuchsspezifischen Verzeichnisse entfernt werden.

```
python3 -B "$P/transport.py" "$M/ssh" --binary "$APP" --python "$PY" --hosts "$H1" "$H2" "$H3"
python3 -B "$P/auswertung.py" "$M" --builds "$M"
```

Die Auswertung bindet alle Programme und den Adapter an ihre SHA-256-Werte und prüft die Rohzeiten, Ergebnisgleichheit, Monitorbeobachtung und Grenzwerte erneut. Sie schreibt auswertung.json und meldet verfehlte Paarvergleiche mit einem Fehlerstatus. AK-113 setzt für jeden lokalen Referenzbatch im Linux-Standardprofil das Ziel p99 unter 600 ms. Bei 30 Startfreigaben für je 50 Tests entspricht p99 nach der Rangregel dem größten Einzelwert. Die Auswertung vergleicht ungerundete Nanosekunden und meldet Ziel, Maximum, Anzahl der Batches, Zielverfehlungen und Gesamtbefund separat unter local_reference_p99. Ab 600 ms ist das Ziel verfehlt. Die Paarvergleiche für Startlatenz und Batchdauer bleiben eigenständig verbindlich. Beim Paketlauf sperrt die Option `--release` zusätzlich die Freigabe, sobald ein lokaler Linux-Referenzbatch das Ziel verfehlt. Der Messbericht wird auch dann gespeichert. Für reale SSH-Verbindungen gibt es daraus keinen pauschalen Grenzwert.

## AK-01 und AK-115 wiederholen

Für die vier Einreichungen aus AK-01 nimmt `transport.py` zusätzlich `--learning` an. Das Zielverzeichnis muss neu sein. Die drei Rechnernamen, die Programmdigests, alle Versuchs- und Batchkennungen sowie die Zuordnung zu den Runnern stehen in `setup.json` und `summary.json`.

Den Protokollvergleich führt der [Prüfstand](../release/README.md) getrennt von den vorstehenden 1.500er-Reihen aus. Er verwendet 24 kurze Pytest-Fälle auf einem Runner mit zwei Slots und einer Pflichtdatei von einem MiB. `vergleich.py stream` baut die direkte Serialisierung, `vergleich.py trace` das gesonderte Zählprogramm. Der veröffentlichte Kandidat bleibt unverändert. Die Beobachtung im schreibgeschützten Testprozess darf den Nachrichtenaustausch nicht verändern. Im getrennten Auswertungsprozess müssen die 24 vollständigen Zuordnungen trotzdem vorliegen.

Die Referenzphase vergleicht zwei eigene, gleich aufgewärmte Instanzen der Referenz über zwölf Paare. Vor dem Variantenvergleich hält der Test die Toleranzen beider Kennzahlen in `protocol-pairs.limits.json` fest. Für die zweite Phase starten zwei frische Instanzen mit jeweils einem Warmlauf. Ein Referenzdienst mit den zusätzlichen Batches der ersten Phase hätte einen anderen Lern- und Cachezustand. Die zweite Phase umfasst zwölf Paare mit je sechs Starts in beiden Reihenfolgen. Jede Messung wartet vor der Einreichung auf die Freigabe der vorherigen Belegung. Die ausgewertete Batchdauer endet weiterhin mit dem letzten erforderlichen Commit. Für p50 zählt der Median und für p95 und p99 der aufgerundete Rang. Alle Einzelmessungen stehen in `protocol-pairs.json`.

## AK-155 · Live monitor comparison

Run the installed package on the controller with three temporary loopback SSH endpoints and one slot each. Use a new private directory under the user's home for results and temporary SSH keys.

~~~sh
python3 tools/measurements/monitor_live.py "$HOME/sp-monitor-run" /absolute/path/bin/shardpacer /absolute/path/to/pytest/bin/python
~~~

Each pair uses a fresh database and the same three warm-up groups per run. The order alternates. The open variant uses two interactive monitors at 80 × 24 and 140 × 40 and a read-only status reader to record the update cadence. The first interval is excluded because the initial snapshot may have been cached. Each run verifies identities, artifacts, committed receipts and all start timestamps. The JSON files preserve the raw values for analysis. This diagnostic supplements the separate release measurements.
