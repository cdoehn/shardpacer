# Abnahme des Linux-Pakets für V1

Der [Fallplan](fallplan.json) verknüpft 213 Anforderungen und sechs Fachbereiche mit 148 Abnahmen. Die Zuordnung stammt aus dem [V1-Plan](../../specroad/spec/implementation-plans/SP-IPLAN-17MFV9QNPAKVNRVN2HM4K2BPG2.md) und dem [Plan für v1.0.7](../../specroad/spec/implementation-plans/SP-IPLAN-5TZ1TZREZ994PRHDFWN9FCACNS.md). 116 bestehende und 32 neue Fälle zählen jeweils einmal. AK-100 bis AK-107 betreffen spätere Versionen.

## Was die Freigabe belegt

SpecRoad 1.1.0 liefert den kompakten Bericht `release-readiness-v2`. Der Prüfstand verlangt `summary.complete` und einen Lauf ohne erzwungene Entscheidung. Er vergleicht die Hashwerte im kompakten Format, prüft die gemeinsamen Ausschlüsse einmal gegen das Inventar und kontrolliert für jede erwartete Zuordnung die Verweise auf diese Gruppen. Alte Berichte bleiben unverändert archiviert. Eine Freigabe für v1.0.8 benötigt einen aktuellen Nachweis.

Vor dem Tag prüft die Übergabe alle 45 bisherigen und 48 neuen W/R/C-Schritte, den Stand auf dev und den strikten Vollnachweis. In `freigabestand.json` stehen die ausstehenden Freigaben und der Commit. Der Nachtrag 108.C zu 107-16.C verbindet die fünf Pytest-Korrekturen mit der Paketprüfung für v1.0.8.

Für v1.0.8 gilt die Entscheidung des Auftraggebers vom 21. Dezember 2026. Die Prüfung gleicht den tatsächlichen Freigabeumfang, die fehlenden Bestätigungen der Entwürfe und die bislang ungeprüften Beziehungen mit der privaten SpecRoad-Kopie des Paketlaufs ab. Für SP-R-01 bis SP-R-03 müssen auch die Dateiprüfsummen mit dem akzeptierten Stand übereinstimmen. Andere Risiken, negative Reviews und fehlende technische Nachweise sperren die Veröffentlichung. Das lokale 1-ms-Ziel wird gesondert ausgewiesen. Die paarweisen Leistungstests bleiben verbindlich. `freigabe.json` enthält den unveränderten Bericht. `freigabeausnahme.json` dokumentiert die betroffenen IDs und den Hash des Berichts. Im Modell bleiben Reifegrade und Reviews unverändert.

Die unabhängige Entwicklungsschleife prüft den vollständigen Git-Stand. Der GitHub-Worker legt das Paket als Entwurf ab. Die lokale [Übergabe](uebergabe.py) kontrolliert den Tag, alle Originaldateien und den verwendeten Compiler. Für die Produktabnahme übergibt sie die entpackte Installation an den [Prüfstand](pruefstand.py).

- Der Controller und die Runner starten das ausgelieferte Programm. Die Pytest-Erweiterung stammt aus demselben Paket. Die Bibliotheks- und CLI-Tests aus dem zugehörigen Quellstand prüfen ergänzend interne Zustände. Jede Fallzuordnung enthält mindestens eine Prüfung am installierten Produkt oder eine besondere Produktprüfung.
- Ein gemeinsamer Lauf kann mehrere Fälle belegen. Cargo muss jeden registrierten Test unter seinem vollen Namen genau einmal als bestanden melden. Der Prüfstand prüft zusätzlich die Gesamtzahl. AK-20, AK-46, AK-47, AK-83 und AK-98 verwenden zusätzlich das Mindestprofil.
- Für AK-01 laufen vier Aufträge auf drei echten SSH-Zielen. In den ersten drei Aufträgen wird jeweils ein anderer Runner vermessen. Der vierte verwendet die Historie. Die Fünf-Host-Simulation und der Test mit überlappenden Batches bleiben eigene Prüfungen.
- Für AK-110, AK-113 und AK-116 gelten die [Messanweisungen](../measurements/README.md). Eine Überschreitung der ermittelten Toleranz bei einer Kennzahl genügt zum Anhalten. Die SSH-Zeiten bleiben getrennt. Das lokale Ziel von 1 ms bleibt mit dem tatsächlichen Befund sichtbar.
- AK-115 vergleicht den gepufferten JSON-Lines-Schreiber mit der direkten Serialisierung am selben Quellstand. Eine getrennte instrumentierte Kopie zählt die CLI-Aufrufe und ordnet jedem Start sein Ergebnis und die Bestätigung zu. Die beiden zeitlich verglichenen Programme enthalten diese Instrumentierung nicht.
- AK-117 startet Programm und Erweiterung mit eingeschränktem CPU-Modell und prüft die Compileroptionen des eingereichten Projekts. Das optionale Eigenbauprofil bleibt ungetestet.
- AK-118 und AK-119 kontrollieren in isolierten Test-Repositories die Lizenztexte, ein Beispiel mit Quellpflicht, einen unterbrochenen Upload, eine erneute Zustellung und die Empfängersicht. Die künstlichen Kontrolldaten dieser beiden Tests bleiben in der Probe.

Für den Wiederanlauf prüft der Paketlauf fünf Fälle. Ein nachweislich noch nicht gestarteter Einzelversuch (AK-120), eine Gruppe (AK-95 und AK-120) oder eine Endkopie (AK-66) muss nach einer unterbrochenen Übergabe sicher zurückgenommen werden können. Eine verspätete Nachricht darf keine neue Belegung verändern. Bei einem verlorenen Einzel-ACK im laufenden Bündel bleibt genau ein Ergebnis erhalten (AK-92 und AK-110). Nach Abbruch der Kalibrierung bleibt der Host bis zur Wiederherstellung seines Slotlimits exklusiv belegt (AK-09 und AK-97). Der Prüfstand vergleicht vor dem Schreiben der Abnahmebelege die einzelnen Testnamen mit dem Fallplan.

AK-137 und AK-138 laufen separat einschließlich der beiden ressourcenintensiven Rust-Tests. AK-155 verwendet zwei echte Terminalmonitore. Für AK-156 wird die geprüfte Referenz v1.0.7 unter `/opt/shardpacer/1.0.7` mit dem entpackten Paket bei leerer und danach gelernter Historie verglichen. Identische Eingaben, Ergebnisse, Batchzeiten und P99-Werte sind im Laufverzeichnis nachvollziehbar.

Der Prüfstand verlangt für die Lernphase vier, für den SSH-Vergleich drei und für jede der vier Vergleichsreihen genau 60 nummerierte Messdateien. Er prüft die Dateinamen und die zugehörigen Metadaten vor der ersten Registrierung und bei jeder Wiederaufnahme. Eine neu berechnete Prüfsumme kann eine fehlende Datei im Nachweis nicht ersetzen.

## Voraussetzungen für den Veröffentlichungsworker

Die Server- und Runner-Programme brauchen SpecRoad nur bei der Entwicklung und Freigabe. Die folgenden Variablen gelten für den lokalen Prüfworker. Sie werden bei der Übergabe im privaten Laufverzeichnis festgelegt.

| Variable | Verwendung |
|---|---|
| `SHARDPACER_TEST_PYTEST_MIN` | Lokaler Python-Interpreter mit Pytest 9.0.0 |
| `SHARDPACER_TEST_PYTEST_REF` | Lokaler Python-Interpreter mit Pytest 9.2.0 |
| `SHARDPACER_RELEASE_HOSTS` | Drei verschiedene, durch Leerzeichen getrennte, freigegebene SSH-Ziele mit bestätigten Hostschlüsseln |
| `SHARDPACER_COMPARISON_HOSTS` | Optional zwei unterschiedliche Ziele aus der freigegebenen Liste für getrennte Vergleichsreihen. Monitor und SQLite beginnen parallel. Das jeweils freie Ziel übernimmt die nächste ganze Reihe für den langsamen Leser oder das Compilerprofil. Alle 15 Referenzpaare und 15 Vergleichspaare einer Reihe bleiben auf derselben Maschine. Ohne Angabe laufen alle Reihen lokal. |
| `SHARDPACER_RELEASE_BWRAP_DIR` | Optionaler absoluter Pfad zum vorinstallierten Bubblewrap auf Runnern, die einen eigenen Startpfad benötigen |
| `SHARDPACER_RELEASE_PYTHON` | Absoluter Pfad zu einem auf allen drei Zielen und dem Steuerungshost vorbereiteten Interpreter mit gleicher Pytest-Version |
| `SHARDPACER_QEMU` | Absoluter Pfad zum lokalen Programm qemu-x86_64 |

Für die Standortprobe werden Programm, Erweiterung und bei Bedarf ein Startskript in ein neues, privates Verzeichnis auf den Runnern kopiert. Alle drei Ziele müssen denselben absoluten Verzeichnispfad unter dem Benutzerkonto verwenden können. Die Standortprobe vergleicht die Dateihashes und die Rechnernamen, bevor sie einen Test startet. Lokale SSH-Testdienste brauchen OpenSSH, Bubblewrap, strace und rsync. Die vollständige Freigabe verwendet den Python-Interpreter der installierten SpecRoad-Version und die gesperrte Rust-Toolchain.

## Nachvollziehen und wiederholen

Der Serienstatus verweist auf `release.log`. Im privaten Verzeichnis `release/` liegen die Originale in `kandidat/`, die Fallzuordnung in `auswahl.json` und die Eingaberollen in `eingaben.json`. Ein Durchlauf schreibt die Rohprotokolle, Messreihen und die verwendete Auswahl zuerst in ein eigenes Verzeichnis `v1-…`. Erst nach vollständigem Erfolg übernimmt der Worker alle Quittungen zusammen nach `laeufe/`.

Zu jedem Fall gehören Laufkennung, Test-ID, Ergebnis, Zeitpunkt, Exitcode, Originaldateihashes und der Hash seines Berichts. Der Bericht verweist auf die zugehörigen Rohprotokolle. Ein abgebrochener Durchlauf bleibt zur Diagnose erhalten. Beim erneuten Start werden vorhandene vollständige Belege gegen das Paket und alle protokollierten Dateien geprüft. Veränderte Protokolle sperren die Veröffentlichung.

Die abschließende native Prüfung erhält die Auswahl in `laufwahl.json` und die Originaldateien. Der vollständige Bericht `freigabe.json` muss alle acht Prüfbereiche belegen. Bei `ready=false` darf ausschließlich die obige Ausnahme zutreffen. Die Liste der fehlenden Bestätigungen muss mit dem Modell übereinstimmen. Die formale Freigabe im SpecRoad-Modell erfolgt gesondert. Nach der Veröffentlichung prüft die Übergabe nochmals die vom Empfänger heruntergeladenen Dateien. `veroeffentlicht.json` bestätigt den Tag, das Release und die Inhaltsdigests.
