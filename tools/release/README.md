# Abnahme des Linux-Pakets für v1.5.1

Der [Fallplan](fallplan.json) verknüpft 287 Anforderungen und sechs Fachbereiche mit 217 Abnahmen. Die Zuordnung stammt aus dem [Hauptplan](../../specroad/spec/implementation-plans/SP-IPLAN-17MFV9QNPAKVNRVN2HM4K2BPG2.md), dem [Plan für v1.0.7](../../specroad/spec/implementation-plans/SP-IPLAN-5TZ1TZREZ994PRHDFWN9FCACNS.md), dem [Plan SP-1.2.0](../../specroad/spec/implementation-plans/SP-IPLAN-4E71X8X5VM8248F0H1Y0PP08MK.md), dem [Plan SP-1.3.0](../../specroad/spec/implementation-plans/SP-IPLAN-6DKAQAWWV597HAT50TYADZG717.md), dem [Plan SP-1.4.0](../../specroad/spec/implementation-plans/SP-IPLAN-5P7YEGPPT18B0AEHZ62T3RGM8Q.md) und dem [Plan SP-1.5.0](../../specroad/spec/implementation-plans/SP-IPLAN-5SPGK0XRVR8ZFB4EB3RYT557EF.md). Der Offplan-Commit `151.C` knüpft an den abgeschlossenen Schritt `150-05.C` an. Jeder Fall zählt einmal. Zusammen prüfen sie 543 Zuordnungen zu Anforderungen und 190 zu Fachbereichen. Spätere Wiederholungen bleiben dem ursprünglichen Prüfschritt zugeordnet.

Der öffentliche Tag v1.2.0 und sein unveröffentlichter Entwurf bleiben unverändert. Die Übergabe verwendet ausschließlich den Entwurf des geprüften v1.5.1-Commits. Auch bei einer Wiederaufnahme müssen alle Nachweise zu diesem Paket gehören.

## Was die Freigabe belegt

SpecRoad 1.2.2 liefert den kompakten Bericht `release-readiness-v2`. Der Prüfstand verlangt `summary.complete` und einen Lauf ohne erzwungene Entscheidung. Er vergleicht die Hashwerte im kompakten Format, prüft die gemeinsamen Ausschlüsse einmal gegen das Inventar und kontrolliert für jede erwartete Zuordnung die Verweise auf diese Gruppen. Alte Berichte bleiben unverändert archiviert. Eine Freigabe für v1.5.1 benötigt einen aktuellen Nachweis.

Vor dem Tag prüft die Übergabe alle 243 Teilschritte der sechs Pläne (63, 48, 39, 39, 39 und 15), den Stand auf dev und den strikten Vollnachweis. Der Offplan-Nachtrag 151.C zu 150-05.C bindet die Paketprüfung an den gemeinsamen Umfang. In `freigabestand.json` stehen die ausstehenden Freigaben und der Commit.

Eine frühere Freigabe gilt ausschließlich für den damaligen Tag. Bei fehlenden Bestätigungen bleibt v1.5.1 gesperrt. Nur eine ausdrücklich erteilte, separat protokollierte Entscheidung des Auftraggebers darf die formalen Entwürfe, ausstehende Beziehungsreviews und die unveränderten Risiken SP-R-01 bis SP-R-03 abdecken. Der Release-Worker stellt diese Entscheidung niemals selbst aus. Er prüft den privaten Vermerk `owner-decision-v1.5.1.json` im Serienverzeichnis gegen Repository, Release-ID, Tag, geprüften Commit und Umfang. Er prüft den Vermerk erneut vor dem Tag und vor der Veröffentlichung. Alle technischen Prüfungen bleiben verbindlich.

Die Übergabe prüft vor dem Tag das öffentliche Originalrepository mit der ID 1478152172. Der GitHub-Workflow für v1.5.1 schließt Forks und gelöschte Tags aus. Der Abgleich von Tag und Commit sowie die Kontrolle der Entwurfsdateien bleiben vor der Veröffentlichung verbindlich.

Vor dem Tag prüft die Übergabe den manuellen Workflow `tests.yml` für den bestätigten Commit auf dev. Fehlt der Lauf, fordert sie ihn einmal an. Beide Aufträge für Ubuntu 24.04 und 26.04 müssen erfolgreich sein. Bei einer unterbrochenen Übergabe prüft sie den bestehenden Lauf erneut. Die Datei `ubuntu.json` nennt die Laufkennung und beide Ergebnisse. Anschließend gleicht die Übergabe den Commit erneut mit dem geprüften Serienstand ab.

Die unabhängige Entwicklungsschleife prüft den vollständigen Git-Stand. Der GitHub-Worker legt das Paket als Entwurf ab. Die lokale [Übergabe](uebergabe.py) kontrolliert den Tag, alle Originaldateien und den verwendeten Compiler. Für die Produktabnahme übergibt sie die entpackte Installation an den [Prüfstand](pruefstand.py).

- Der Controller und die Runner starten das ausgelieferte Programm. Die Pytest-Erweiterung stammt aus demselben Paket. Die Bibliotheks- und CLI-Tests aus dem zugehörigen Quellstand prüfen ergänzend interne Zustände. Jede Fallzuordnung enthält mindestens eine Prüfung am installierten Produkt oder eine besondere Produktprüfung.
- Ein gemeinsamer Lauf kann mehrere Fälle belegen. Cargo muss jeden registrierten Test unter seinem vollen Namen genau einmal als bestanden melden. Der Prüfstand prüft zusätzlich die Gesamtzahl. AK-20, AK-46, AK-47, AK-83, AK-98, AK-189, AK-203 und AK-208 bis AK-217 verwenden zusätzlich das Mindestprofil.
- Für AK-01 laufen vier Aufträge auf drei echten SSH-Zielen. In den ersten drei Aufträgen wird jeweils ein anderer Runner vermessen. Der vierte verwendet die Historie. Die Fünf-Host-Simulation und der Test mit überlappenden Batches bleiben eigene Prüfungen.
- Für AK-110, AK-113 und AK-116 gelten die [Messanweisungen](../measurements/README.md). Eine Überschreitung der ermittelten Toleranz bei einer Kennzahl genügt zum Anhalten. Die SSH-Zeiten bleiben getrennt. Für die lokalen Linux-Referenzbatches weist der Bericht das Ziel p99 unter 600 ms samt Maximum und Zahl der Verfehlungen getrennt aus.
- AK-115 vergleicht den gepufferten JSON-Lines-Schreiber mit der direkten Serialisierung am selben Quellstand. Eine getrennte instrumentierte Kopie zählt die CLI-Aufrufe und ordnet jedem Start sein Ergebnis und die Bestätigung zu. Die beiden zeitlich verglichenen Programme enthalten diese Instrumentierung nicht.
- AK-117 startet Programm und Erweiterung mit eingeschränktem CPU-Modell und prüft die Compileroptionen des eingereichten Projekts. Das optionale Eigenbauprofil bleibt ungetestet.
- AK-118 und AK-119 kontrollieren in isolierten Test-Repositories die Lizenztexte, ein Beispiel mit Quellpflicht, einen unterbrochenen Upload, eine erneute Zustellung und die Empfängersicht. Die künstlichen Kontrolldaten dieser beiden Tests bleiben in der Probe.

Für den Wiederanlauf prüft der Paketlauf fünf Fälle. Ein nachweislich noch nicht gestarteter Einzelversuch (AK-120), eine Gruppe (AK-95 und AK-120) oder eine Endkopie (AK-66) muss nach einer unterbrochenen Übergabe sicher zurückgenommen werden können. Eine verspätete Nachricht darf keine neue Belegung verändern. Bei einem verlorenen Einzel-ACK im laufenden Bündel bleibt genau ein Ergebnis erhalten (AK-92 und AK-110). Nach Abbruch der Kalibrierung bleibt der Host bis zur Wiederherstellung seines Slotlimits exklusiv belegt (AK-09 und AK-97). Der Prüfstand vergleicht vor dem Schreiben der Abnahmebelege die einzelnen Testnamen mit dem Fallplan.

AK-137 und AK-138 laufen separat einschließlich der beiden ressourcenintensiven Rust-Tests. AK-155 verwendet zwei echte Terminalmonitore. Für AK-156 wird die geprüfte Referenz v1.5.0 unter `/opt/shardpacer/1.5.0/bin/shardpacer` oder aus `SHARDPACER_RELEASE_BASELINE` mit dem entpackten Paket bei leerer und danach gelernter Historie verglichen. Eingaben und Ergebnisse müssen übereinstimmen. Die Batchzeiten und p99-Werte stehen getrennt nach Version und Historie im Laufverzeichnis. Für das p99-Ziel in AK-113 zählen die lokalen Linux-Referenzbatches mit jeweils 1.500 Tests und 30 Startfreigaben. Bereits ein Wert ab 600 ms sperrt die Veröffentlichung.

Der Prüfstand verlangt für die Lernphase vier, für den SSH-Vergleich drei und für jede der vier Vergleichsreihen genau 60 nummerierte Messdateien. Er prüft die Dateinamen und die zugehörigen Metadaten vor der ersten Registrierung und bei jeder Wiederaufnahme. Eine neu berechnete Prüfsumme kann eine fehlende Datei im Nachweis nicht ersetzen.

## Voraussetzungen für den Veröffentlichungsworker

Die Server- und Runner-Programme brauchen SpecRoad nur bei der Entwicklung und Freigabe. Die folgenden Variablen gelten für den lokalen Prüfworker. Sie werden bei der Übergabe im privaten Laufverzeichnis festgelegt.

| Variable | Verwendung |
|---|---|
| `SHARDPACER_TEST_PYTEST_MIN` | Lokaler Python-Interpreter mit Pytest 9.0.0 |
| `SHARDPACER_TEST_PYTEST_REF` | Lokaler Python-Interpreter mit Pytest 9.2.0 |
| `SHARDPACER_RELEASE_HOSTS` | Drei verschiedene, durch Leerzeichen getrennte, freigegebene SSH-Ziele mit bestätigten Hostschlüsseln |
| `SHARDPACER_COMPARISON_HOSTS` | Optional zwei unterschiedliche Ziele aus der freigegebenen Liste für getrennte Vergleichsreihen. Monitor und SQLite beginnen parallel. Das jeweils freie Ziel übernimmt die nächste ganze Reihe für den langsamen Leser oder das Compilerprofil. Alle 15 Referenzpaare und 15 Vergleichspaare einer Reihe bleiben auf derselben Maschine. Ohne Angabe laufen alle Reihen lokal. |
| `SHARDPACER_RELEASE_BWRAP_DIR` | Optionales absolutes Verzeichnis für Bubblewrap auf Runnern und in den temporären SSH-Diensten beider Vergleichsvarianten. Fehlt dort die Datei, gilt der Systempfad. Die lokalen Messungen prüfen vor der Testermittlung, ob --overlay-src verfügbar ist. |
| `SHARDPACER_RELEASE_PYTHON` | Absoluter Pfad zu einem auf allen drei Zielen und dem Steuerungshost vorbereiteten Interpreter mit gleicher Pytest-Version |
| `SHARDPACER_QEMU` | Absoluter Pfad zum lokalen Programm qemu-x86_64 |

Für die Standortprobe werden Programm, Erweiterung und bei Bedarf ein Startskript in ein neues, privates Verzeichnis auf den Runnern kopiert. Alle drei Ziele müssen denselben absoluten Verzeichnispfad unter dem Benutzerkonto verwenden können. Die Standortprobe vergleicht die Dateihashes und die Rechnernamen, bevor sie einen Test startet. Lokale SSH-Testdienste brauchen OpenSSH, Bubblewrap, strace und rsync. Die vollständige Freigabe verwendet den Python-Interpreter der installierten SpecRoad-Version und die gesperrte Rust-Toolchain.

## Nachvollziehen und wiederholen

Der Serienstatus verweist auf `release.log`. Im privaten Verzeichnis `release/` liegen die Originale in `kandidat/`, die Fallzuordnung in `auswahl.json` und die Eingaberollen in `eingaben.json`. Ein Durchlauf schreibt die Rohprotokolle, Messreihen und die verwendete Auswahl zuerst in ein eigenes Verzeichnis `v1-…`. Erst nach vollständigem Erfolg übernimmt der Worker alle Quittungen zusammen nach `laeufe/`.

Zu jedem Fall gehören Laufkennung, Test-ID, Ergebnis, Zeitpunkt, Exitcode, Originaldateihashes und der Hash seines Berichts. Der Bericht verweist auf die zugehörigen Rohprotokolle. Ein abgebrochener Durchlauf bleibt zur Diagnose erhalten. Beim erneuten Start werden vorhandene vollständige Belege gegen das Paket und alle protokollierten Dateien geprüft. Veränderte Protokolle sperren die Veröffentlichung.

Die abschließende native Prüfung erhält die Auswahl in `laufwahl.json` und die Originaldateien. Der vollständige Bericht `freigabe.json` muss alle acht Prüfbereiche belegen. Bei `ready=false` darf ausschließlich die obige Ausnahme zutreffen. Die Liste der fehlenden Bestätigungen muss mit dem Modell übereinstimmen. Die formale Freigabe im SpecRoad-Modell erfolgt gesondert. Nach der Veröffentlichung prüft die Übergabe nochmals die vom Empfänger heruntergeladenen Dateien. `veroeffentlicht.json` bestätigt den Tag, das Release und die Inhaltsdigests.

## Diagnoseabnahmen für v1.5.1

Die Gegenproben umfassen das fehlende Programm sowie eine gleichnamige fehlende Eingabedatei, eine über ctypes angeforderte Bibliothek, leere Standardausgaben und die Auswahl eines sicheren Beispielnamens pro Fehlergruppe. Der Paketlauf muss die Befunde für CLI und Monitor bestätigen.

AK-100 bis AK-107 und AK-157 bis AK-217 laufen mit dem entpackten GitHub-Programm. Dieselben Umgebungsvariablen wie in der [Testanleitung](../../README.md#ci) stellen CTest, Flutter, das JDK, die Android-Werkzeuge und den vorbereiteten Gradle-Wrapper bereit. Die Prüfsummen von Programm und Pytest-Erweiterung der Vergleichsversion sind fest hinterlegt. Alle Fälle ab AK-157 erfordern mindestens einen Test über einen Runner. Die zehn Diagnosefälle AK-208 bis AK-217 enthalten 48 Zuordnungen zu 33 verschiedenen Testfunktionen. Die 13 beteiligten Runner-Tests laufen mit Pytest 9.0.0 und 9.2.0.

AK-208 bis AK-210 prüfen Fehlermeldungen zu Speicherplatz, Zugriffsrechten und fehlenden Komponenten. Die Gegenproben unterscheiden Umgebungsprobleme von Fehlern, für die eine gemeinsame Pytest-Sitzung helfen kann. AK-211 bis AK-213 und AK-216 prüfen die Gruppierung nach Ursache und Runner, die Monitoransicht und die Abfrage über die CLI. AK-214 und AK-215 prüfen die Fähigkeiten eines Runners im bestehenden Schutzkontext. AK-217 prüft die Vorschau und die erneute Einreichung als eigenen Auftrag. Geänderte Quellen, unvollständige Gruppen und fehlende Nachweise sperren den Start. Bei einem Wechsel des Pytest-Profils bleibt die Vorschau verfügbar. Erst beim Einreichen wird die abweichende Umgebung gemeldet. Mit dem ursprünglichen Profil lässt sich derselbe Anfrageschlüssel anschließend erfolgreich verwenden.

AK-103 überträgt über SSH 5 GiB plus 17 Bytes und prüft vier Aufträge mit unterschiedlichen Cache-Zuständen. AK-104 unterbricht beide Richtungen nach mehr als 4 GiB, beschädigt je einen bestätigten Teil der privaten Testdatei, kontrolliert die exakten Nachlieferungen und simuliert eine verlorene Ergebnisbestätigung. Die Prüfläufe nutzen getrennte temporäre Verzeichnisse und erfassen dort auch die CPU-Zeit.

Für AK-110 verwendet die getrennt gebaute SQLite-Vergleichsvariante dieselben SQL-Anweisungen und schreibt auch die Kennzeichnung des Lernwerts. Bei unbekannten Anweisungen oder verschobenen Transaktionsgrenzen bricht die Vorbereitung ab.

Nach der Veröffentlichung werden die Anhänge erneut heruntergeladen und geprüft. Erst danach wird das Paket für das signierte [APT-Angebot](https://cdoehn.github.io/shardpacer/) erstellt. Die bisherige Paketquelle, der öffentliche Schlüssel und die älteren Versionen bleiben erreichbar.
