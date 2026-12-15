# Abnahme des Linux-Pakets für V1

[SP-V-01](../../specroad/generated/ShardPacer.html#sp-v-01) verbindet 170 Anforderungen und sechs Fachbereiche mit 116 Abnahmefällen. Der [Fallplan](fallplan.json) nennt die tatsächlich zu startenden Prüfungen. Die ID des SpecRoad-Tests und den verantwortlichen R-Schritt liest der Worker aus dem [Implementierungsplan](../../specroad/spec/implementation-plans/SP-IPLAN-17MFV9QNPAKVNRVN2HM4K2BPG2.md). Die IDs AK-100 bis AK-107 gehören zu späteren Versionen.

## Was die Freigabe belegt

Vor dem unveränderlichen Produkt-Tag prüft die Übergabe die formale Freigabe von SP-V-01, den 170 Anforderungen, sechs Fachbereichen und 116 Abnahmefällen. Bei einer Lücke nennt `freigabestand.json` im privaten Serienverzeichnis die offenen IDs und den betroffenen Commit. Der technische Abschluss von 15.C und die KI-Fachreviews erteilen keine formale Freigabe. Die vollständige native Freigabeprüfung bleibt am tatsächlichen Linux-Paket erforderlich.

Die unabhängige Entwicklungsschleife prüft den vollständigen Git-Stand. Der GitHub-Worker legt das Paket als Entwurf ab. Die lokale [Übergabe](uebergabe.py) kontrolliert den Tag, alle Originaldateien und den verwendeten Compiler. Für die Produktabnahme übergibt sie die entpackte Installation an den [Prüfstand](pruefstand.py).

- Der Controller und die Runner starten das ausgelieferte Programm. Die Pytest-Erweiterung stammt aus demselben Paket. Die Bibliotheks- und CLI-Tests aus dem zugehörigen Quellstand prüfen ergänzend interne Zustände. Jede Fallzuordnung enthält mindestens eine Prüfung am installierten Produkt oder eine besondere Produktprüfung.
- Ein gemeinsamer Lauf kann mehrere Fälle belegen. Cargo muss jeden registrierten Test unter seinem vollen Namen genau einmal als bestanden melden. Der Prüfstand prüft zusätzlich die Gesamtzahl. AK-20, AK-46, AK-47, AK-83 und AK-98 verwenden zusätzlich das Mindestprofil.
- Für AK-01 laufen vier Aufträge auf drei echten SSH-Zielen. In den ersten drei Aufträgen wird jeweils ein anderer Runner vermessen. Der vierte verwendet die Historie. Die Fünf-Host-Simulation und der Test mit überlappenden Batches bleiben eigene Prüfungen.
- Für AK-110, AK-113 und AK-116 gelten die [Messanweisungen](../measurements/README.md). Eine Überschreitung der ermittelten Toleranz bei einer Kennzahl genügt zum Anhalten. Die SSH-Zeiten bleiben getrennt. Das lokale Ziel von 1 ms bleibt mit dem tatsächlichen Befund sichtbar.
- AK-115 vergleicht den gepufferten JSON-Lines-Schreiber mit der direkten Serialisierung am selben Quellstand. Eine getrennte instrumentierte Kopie zählt die CLI-Aufrufe und ordnet jedem Start sein Ergebnis und die Bestätigung zu. Die beiden zeitlich verglichenen Programme enthalten diese Instrumentierung nicht.
- AK-117 startet Programm und Erweiterung mit eingeschränktem CPU-Modell und prüft die Compileroptionen des eingereichten Projekts. Das optionale Eigenbauprofil bleibt ungetestet.
- AK-118 und AK-119 kontrollieren in isolierten Test-Repositories die Lizenztexte, ein Beispiel mit Quellpflicht, einen unterbrochenen Upload, eine erneute Zustellung und die Empfängersicht. Die künstlichen Kontrolldaten dieser beiden Tests bleiben in der Probe.

## Voraussetzungen für den Veröffentlichungsworker

Die Server- und Runner-Programme brauchen SpecRoad nur bei der Entwicklung und Freigabe. Die folgenden Variablen gelten für den lokalen Prüfworker. Sie werden bei der Übergabe im privaten Laufverzeichnis festgelegt.

| Variable | Verwendung |
|---|---|
| `SHARDPACER_TEST_PYTEST_MIN` | Lokaler Python-Interpreter mit Pytest 9.0.0 |
| `SHARDPACER_TEST_PYTEST_REF` | Lokaler Python-Interpreter mit Pytest 9.2.0 |
| `SHARDPACER_RELEASE_HOSTS` | Drei verschiedene, durch Leerzeichen getrennte, freigegebene SSH-Ziele mit bestätigten Hostschlüsseln |
| `SHARDPACER_RELEASE_PYTHON` | Absoluter Pfad zu einem auf allen drei Zielen und dem Steuerungshost vorbereiteten Interpreter mit gleicher Pytest-Version |
| `SHARDPACER_QEMU` | Absoluter Pfad zum lokalen Programm qemu-x86_64 |

Für die Standortprobe werden nur Programm und Erweiterung in ein neues, privates Verzeichnis auf den Runnern kopiert. Alle drei Ziele müssen denselben absoluten Verzeichnispfad unter dem Benutzerkonto verwenden können. Die Standortprobe vergleicht die Dateihashes und die Rechnernamen, bevor sie einen Test startet. Lokale SSH-Testdienste brauchen OpenSSH, Bubblewrap, strace und rsync. Die vollständige Freigabe verwendet den Python-Interpreter der installierten SpecRoad-Version und die gesperrte Rust-Toolchain.

## Nachvollziehen und wiederholen

Der Serienstatus verweist auf `release.log`. Im privaten Verzeichnis `release/` liegen die Originale in `kandidat/`, die Fallzuordnung in `auswahl.json` und die Eingaberollen in `eingaben.json`. Ein Durchlauf schreibt die Rohprotokolle, Messreihen und die verwendete Auswahl zuerst in ein eigenes Verzeichnis `v1-…`. Erst nach vollständigem Erfolg übernimmt der Worker alle Quittungen zusammen nach `laeufe/`.

Zu jedem Fall gehören Laufkennung, Test-ID, Ergebnis, Zeitpunkt, Exitcode, Originaldateihashes und der Hash seines Berichts. Der Bericht verweist auf die zugehörigen Rohprotokolle. Ein abgebrochener Durchlauf bleibt zur Diagnose erhalten. Beim erneuten Start werden vorhandene vollständige Belege gegen das Paket und alle protokollierten Dateien geprüft. Veränderte Protokolle sperren die Veröffentlichung.

Die abschließende native Prüfung erhält die Auswahl in `laufwahl.json` und die Originaldateien. Der vollständige Bericht `freigabe.json` muss alle acht Prüfbereiche ohne offenen Befund ausweisen und `result.ready=true` melden. Die formale Freigabe im SpecRoad-Modell erfolgt gesondert. Nach der Veröffentlichung prüft die Übergabe nochmals die vom Empfänger heruntergeladenen Dateien. `veroeffentlicht.json` bestätigt den Tag, das Release und die Inhaltsdigests.
