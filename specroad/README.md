# ShardPacer mit SpecRoad

[Produktspezifikation als HTML](generated/ShardPacer.html) · [WRC-Plan v1.0.7](generated/ShardPacer-Implementierungsplan-v1.0.7.html) · [Bisheriger Plan für V1 bis V3](generated/ShardPacer-Implementierungsplan.html) · [Markdown-Export](generated/ShardPacer.md)

**Verbindlicher Stand**

Das native [SpecRoad-Projekt ShardPacer](specroad.json) ist die einzige verbindliche Quelle der Produktspezifikation. Der Einstieg ist das [Produktdokument](spec/documents/SP-DOC-7Y83HF8RKFKTQ5B7GM467H5GNF.json). Inhalte, Anforderungen, Abnahmen, Entscheidungen, Risiken und Planbindungen liegen in [spec/](spec/). Pflege sie dort und erzeuge die Leseansichten anschließend neu. Die HTML- und Markdown-Dateien in `generated/` sind abgeleitete Ausgaben.

Für den Wechsel auf SpecRoad 1.2.0 bleibt das unterstützte Projektschema 0.3.0 erhalten. Die bestehenden Artefakte und Profile verwenden weiterhin ihre eigenen Versionen. Projektkennung, Kurznummern und Plan-IDs bleiben stabil.

Der aktive Entwurf verwendet das Projektkürzel `SP`. Die Kurznummer führt im Fließtext zur einzelnen Anforderung mit ihrem Wortlaut, den zugehörigen Abnahmefällen und dem verantwortlichen Implementierungsschritt. In der Leseansicht lassen sich zum Beispiel der [aktive Testaufruf](generated/ShardPacer.html#sp-01), die [SQLite-3-Datenbank](generated/ShardPacer.html#sp-02-01), die [SSH-Hostschlüsselprüfung](generated/ShardPacer.html#sp-02-03) und die [Kopiengrenze je Host](generated/ShardPacer.html#sp-12) direkt öffnen.

## Entwicklung von v1.6.0

Der [WRC-Plan v1.6.0](generated/ShardPacer-Implementierungsplan-v1.6.0.html) beginnt mit Gradle für Java und Kotlin ohne Android. Go folgt mit ganzen Paketen, Vitest und Jest mit vollständigen Testdateien. Der fünfte Schritt umfasst den gemeinsamen Betrieb und die Veröffentlichung auf dev und main. Die [native Planquelle](spec/implementation-plans/SP-IPLAN-7XHV4A1XPB8J6AHJSQ1GZHPT2P.md) enthält die Abhängigkeiten und den geprüften Umsetzungsstand. Die 18 zusätzlichen Anforderungen gehören zu [SP-V-1.6.0](generated/ShardPacer.html#sp-v-1-6-0). AK-218 bis AK-235 ergänzen die Paketabnahme.

SpecRoad 1.2.2 verarbeitet das bestehende Schema 0.3.0. Vor dem Versionsvergleich mit v1.5.1 sind die vollständigen Bindungen der sieben Pläne zu prüfen.

## Diagnosekorrekturen in v1.5.1

[SP-V-1.5.1](generated/ShardPacer.html#sp-v-1-5-1) übernimmt den Umfang von v1.5.0. Der Offplan-Commit `151.C` ist ein Nachtrag zu `150-05.C` im [bestehenden Plan](generated/ShardPacer-Implementierungsplan-v1.5.0.html). Die Abnahmen AK-209 bis AK-211, AK-213 und AK-216 prüfen die Python-Fehler, leere Ausgaben und die Anzeige der Fehlergruppen. AK-156 vergleicht v1.5.1 mit v1.5.0. Die sechs Pläne und 217 Abnahmen bleiben verbindlich.

## Entwicklung von v1.5.0

[SP-V-1.5.0](generated/ShardPacer.html#sp-v-1-5-0) umfasst 287 Anforderungen und 217 Paketabnahmen. Die [neuen Fälle ab AK-208](generated/ShardPacer.html#ak-208) betreffen Diagnosen, Runner-Prüfungen und gezieltes erneutes Einreichen. Die Isolation bleibt unverändert.

Der [Plan SP-1.5.0](generated/ShardPacer-Implementierungsplan-v1.5.0.html) umfasst fünf Schritte mit 15 WRC-Teilen. Die [native Planquelle](spec/implementation-plans/SP-IPLAN-5SPGK0XRVR8ZFB4EB3RYT557EF.md) bindet die Anforderungen und Abnahmen. Die Freigabe erfordert alle sechs Pläne und den Vergleich mit v1.4.0.

## Entwicklung von v1.4.0

[SP-V-1.4.0](generated/ShardPacer.html#sp-v-1-4-0) umfasst 277 Anforderungen und 207 Paketabnahmen. Die [neuen Fälle ab AK-189](generated/ShardPacer.html#ak-189) prüfen Pytest-Reihenfolge, Gradle-Auswahl, Bereinigung, Builddiagnosen und Lernfortschritt. Änderungen an Planung und Vorbereitung erfordern Vergleichsläufe bei gleicher Arbeit.

Der [Plan SP-1.4.0](generated/ShardPacer-Implementierungsplan-v1.4.0.html) umfasst 13 Schritte mit je drei WRC-Teilen. Die [native Planquelle](spec/implementation-plans/SP-IPLAN-5P7YEGPPT18B0AEHZ62T3RGM8Q.md) ordnet die Regeln den Schritten zu. Die Freigabe erfordert alle fünf Pläne und den Vergleich mit v1.3.0.

## Entwicklung von v1.3.0

[SP-V-1.3.0](generated/ShardPacer.html#sp-v-1-3-0) umfasst 258 Anforderungen und 188 Paketabnahmen. Die [neuen Fälle ab AK-174](generated/ShardPacer.html#ak-174) prüfen native Statusangaben, konkrete Fehlerursachen, Build-Eingaben und gemeinsame JVM-Aufrufe. Die vier Pläne müssen vor Freigabe vollständig umgesetzt sein. Die Referenz für den Versionsvergleich ist v1.2.1.

Der [Plan SP-1.3.0](generated/ShardPacer-Implementierungsplan-v1.3.0.html) umfasst 13 Schritte und 39 WRC-Teile. Die [native Planquelle](spec/implementation-plans/SP-IPLAN-6DKAQAWWV597HAT50TYADZG717.md) enthält die Abhängigkeiten und den geprüften Fortschritt.

## Veröffentlichung von v1.2.1

Der Entwurf v1.2.0 blieb bei der Kontrolle der Startzeit offen. v1.2.1 übernimmt den Funktionsumfang und ergänzt die Rückgabe des Slots nach einer Profilprüfung. Der öffentliche Tag v1.2.0 und sein Entwurf bleiben unverändert.

[SP-V-1.2.1](generated/ShardPacer.html#sp-v-1-2-1) führt 243 Anforderungen und 173 Abnahmen zusammen. Die [17 neuen Abnahmefälle](generated/ShardPacer.html#ak-157) prüfen unveränderte Repositories, die Eignung der Werkzeuge, die Lernphase und getrennte Zeitmessungen. Die zusätzlichen Einstellungen liegen außerhalb des Repositories unter Test.

Der [Plan SP-1.2.0 für v1.2.1](generated/ShardPacer-Implementierungsplan-v1.2.0.html) umfasst 13 Schritte mit 39 WRC-Teilen. Die [native Planquelle](spec/implementation-plans/SP-IPLAN-4E71X8X5VM8248F0H1Y0PP08MK.md) bindet 17 neue und sieben bestehende Anforderungen. Die beiden älteren Pläne bleiben für den bisherigen Umfang gültig.

## Release v1.1.0

Der Umfang von [SP-V-1.1.0](generated/ShardPacer.html#sp-v-1-1-0) enthält 226 Anforderungen, sechs Fachbereiche und 156 Abnahmen. Die [Schritte 16 bis 21](generated/ShardPacer-Implementierungsplan.html#schritt-16) führen nach dem veröffentlichten v1.0.8 zum gemeinsamen Release v1.1.0. V2 und V3 bezeichnen die beiden Ausbaustufen im Plan. Es gibt keinen Tag nach 16.C. Für [AK-100](generated/ShardPacer.html#ak-100) vergleicht 16.R auf Linux die Ergebnisse beider Adapter mit direkten Cargo- und Pytest-Aufrufen. Die Paketprüfung für v1.1.0 folgt erst nach Abschluss aller Adapter.

## Release v1.0.8

[SP-V-1.0.8](generated/ShardPacer.html#sp-v-1-0-8) umfasst 213 Anforderungen, sechs Fachbereiche und 148 Produktabnahmen. Die fünf Pytest-Korrekturen betreffen Zeitmessung, ungültige Dauerangaben, DNS im isolierten Prozess, virtuelle Umgebungen und stabile Hashwerte innerhalb eines Batches. Der [Nachtrag zu 107-16.C](generated/ShardPacer-Implementierungsplan-v1.0.7.html#schritt-107-16) beschreibt die Übergabe 108.C. Die vollständige Paketprüfung verwendet v1.0.7 als Vergleichsstand. Die einmalige Entscheidung des Auftraggebers ist in den [Release-Regeln](../AGENTS.md) dokumentiert.

## Grundlage v1.0.7

Die 13 [Beschlüsse für v1.0.7](generated/ShardPacer.html#beschluesse-v1-0-7) vom 17. Dezember 2026 entsprechen SP-DEC-12 bis SP-DEC-24. [Der eigene SpecRoad-Plan](spec/implementation-plans/SP-IPLAN-5TZ1TZREZ994PRHDFWN9FCACNS.md) bindet 43 neue und 12 überarbeitete Anforderungen. Die 16 Schritte enthalten je einen funktionsfähigen Stand (W), eine Prüfung der Grenz- und Fehlerfälle (R) und eine Bereinigung mit Wiederholungsprüfung (C). Den aktuellen Stand der 48 Teile zeigt der [Releaseplan](generated/ShardPacer-Implementierungsplan-v1.0.7.html).

Für [v1.0.7](generated/ShardPacer.html#sp-v-1-0-7) gelten 213 Anforderungen. Die 158 unveränderten V1-Anforderungen behalten ihre bisherigen Planbezüge. Bei den zwölf überarbeiteten Regeln setzt auch die Abdeckung im bisherigen Plan die zugehörigen W/R/C-Teile im neuen Plan voraus. Alte Häkchen allein reichen dafür nicht aus.

Für AK-156 prüft der [Release-Worker](../tools/release/README.md) die 156 Abnahmen am unveränderten Paket von v1.1.0. SpecRoad 1.2.0 liefert dafür den kompakten Bericht `release-readiness-v2`. Die gemeinsamen historischen Ausschlüsse bleiben über Verweise für jede Prüfzuordnung nachvollziehbar. Der Worker prüft die Vollständigkeit unter `summary.complete` und die Prüfsummen der kompakten Darstellung. Ein unvollständiger Bericht sperrt die Veröffentlichung.

| Schritte | Inhalt |
|---|---|
| [107-01 und 107-02](generated/ShardPacer-Implementierungsplan-v1.0.7.html#schritt-107-01) | SQLite, WAL, einmalige Testauswahl und kompakte Startdaten |
| [107-03 bis 107-06](generated/ShardPacer-Implementierungsplan-v1.0.7.html#schritt-107-03) | Verzeichnisrechte, stabiler Laufzeitschlüssel, jüngste Messung je Host und Makespan |
| [107-07 bis 107-09](generated/ShardPacer-Implementierungsplan-v1.0.7.html#schritt-107-07) | Geteiltes Manifest, private Zuordnungsdatei und automatische Pytest-Bündel |
| [107-10 und 107-11](generated/ShardPacer-Implementierungsplan-v1.0.7.html#schritt-107-10) | SSH-Kapazität, Warnung und dauerhafte Ablehnungszähler |
| [107-12 bis 107-15](generated/ShardPacer-Implementierungsplan-v1.0.7.html#schritt-107-12) | Englische Ausgabe und README, Einheiten, Navigation und sortierbare Test- und Runnerlisten |
| [107-16](generated/ShardPacer-Implementierungsplan-v1.0.7.html#schritt-107-16) | Paket, Abnahmen und Freigabeprüfung |

AK-125 bis AK-156 ergänzen die 116 V1-Fälle. Die [R-Schritte](generated/ShardPacer-Implementierungsplan-v1.0.7.html#abnahmekriterien) verknüpfen die 32 neuen Fälle und 21 gezielte Wiederholungen aus V1. Diese betreffen AK-01 bis AK-05, AK-08, AK-25, AK-38, AK-51, AK-69, AK-78, AK-81, AK-88, AK-91, AK-96, AK-110 bis AK-112, AK-114, AK-120 und AK-122. Abschließend sind alle 148 Fälle am unveränderten Kandidaten nachzuweisen. Die acht Fälle AK-100 bis AK-107 für spätere Adapter bleiben außerhalb dieses Releases. Die tagbezogene Ausnahme ist in den [Release-Regeln](../AGENTS.md) dokumentiert.

## Aufbau des Projekts

Alle Produktkomponenten einschließlich der Pytest-Anbindung werden in Rust entwickelt. Version 1 führt die eingereichten Python-Tests mit der zum Snapshot gehörenden Python-/Pytest-Umgebung auf Linux aus. Der Rust-Scheduler erhält die Testauswahl, Gruppengrenzen und Ergebnisse über eine gemeinsame Adapterschnittstelle. AK-98 prüft den echten Linux-/Pytest-Pfad, AK-99 die Austauschbarkeit mit einem Testdouble. [Linux-Plattform](generated/ShardPacer.html#sp-02-11) · [Adaptervertrag](generated/ShardPacer.html#sp-03-17) · [Abnahme](generated/ShardPacer.html#ak-99) Version 2 ergänzt den Cargo-Adapter für Rust, seine explizite Auswahl und die Abnahme AK-100 in 16.R. [Rust in Version 2](generated/ShardPacer.html#sp-03-18) · [Cargo-Abnahme](generated/ShardPacer.html#ak-100)

Version 3 umfasst Skriptaufträge mit Gigabyte-Ein- und Ausgaben im Code-Cache, CTest für C/C++, Flutter-Unit- und Widget-Tests und lokale Kotlin-/Java-Tests für Android auf der Linux-JVM. AK-101 bis AK-107 prüfen die vier Erweiterungen. [Version 3](generated/ShardPacer.html#sp-v-03) · [Code-Cache](generated/ShardPacer.html#sp-06-06) · [Android-Abnahme](generated/ShardPacer.html#ak-107)

Ab Version 1 gilt die tatsächliche Batchdauer als Geschwindigkeitsziel. SP-DEC-08 bis SP-DEC-10 legen die Bibliothekswahl, die eigene Greedy-Planung mit lokaler Suche und die Bibliotheken für den Datenpfad und die Bedienung fest. AK-108 bis AK-115 prüfen die zugehörigen Produktpfade. [Geschwindigkeitsziel](generated/ShardPacer.html#sp-18) · [Messgrenzen](generated/ShardPacer.html#sp-18-02) · [Produktabnahme](generated/ShardPacer.html#ak-113) · [Vorabmessungen](../phase0/results/20261209-vorabmessungen/Auswertung.html)

ShardPacer wird standardmäßig mit Optimierungsstufe 3, ThinLTO und 16 Codegen-Einheiten gebaut. Der freiwillige Eigenbau mit FatLTO heißt `release-max` und ist zunächst ungetestet. Der GitHub-Actions-Worker veröffentlicht die erforderlichen Lizenztexte und Hinweise am Release. Ein eigener Quellcode-Anhang entsteht nur bei einer entsprechenden Pflicht. [Release-Profil](generated/ShardPacer.html#sp-18-04) · [Wahlprofil](generated/ShardPacer.html#sp-18-05) · [Lizenzunterlagen](generated/ShardPacer.html#sp-19) · [Abnahmefälle](generated/ShardPacer.html#ak-116)

Ein Batch ist ein einzelner Test- oder ab V3 auch Rechenauftrag mit eigener, live änderbarer Priorität. Seine Codequelle wird bei der Einreichung angegeben. In der Endphase starten freie Runner bereits Tests des nächsten Auftrags. Laufzeiten werden über wiederkehrende Batches erlernt. Jede Codeänderung erzeugt eine eigene Ausführungsidentität. Für die Planung gilt ab v1.0.7 der [stabile Laufzeitschlüssel](generated/ShardPacer.html#sp-17-10) über Commits hinweg. Die neue Historie beginnt einmalig leer. Je Runner und Vergleichsprofil zählt danach ausschließlich die jüngste gültige Laufzeit. [Priorität je Batch](generated/ShardPacer.html#sp-01-02)

287 Anforderungen sind sechs fachlichen Bereichen zugeordnet. Die Kurznummern SP-01 bis SP-15 sowie SP-17 bis SP-19 bezeichnen jeweils eine Kernregel ihres Themas. Weitere eigenständig prüfbare Regeln tragen Nummern wie SP-02.01. Die sechs Bereiche sind native SpecRoad-Fähigkeiten und Dokumentabschnitte. Jede Anforderung verweist über `refines` auf ihren Bereich. Bei einer fachlichen Verfeinerung verweist sie zusätzlich auf die übergeordnete Anforderung.

Das Dokument enthält 59 Abschnitte. Der erzählende Text, Beispiele, Tabellen und Pseudocode bleiben neben den verbindlichen Regeln lesbar. Die 217 geplanten Abnahmefälle sind über 543 Beziehungen vom Typ `verified_by` zugeordnet. Ein Abnahmefall kann mehrere Regeln prüfen. AK-80 prüft den vorgezogenen Start des nächsten Batches. AK-81 prüft die Identität über Batches und bei Codeänderungen. [AK-82](generated/ShardPacer.html#ak-82) prüft, dass ein über die CLI neu aufgenommener Runner einen wartenden Test des laufenden Batches übernimmt. [AK-83 bis AK-86](generated/ShardPacer.html#ak-83) prüfen unveränderte Pytest-Repositories, Standardverteilung, gemeinsame Aufrufe und die optionale Gruppeneingabe. AK-75 bis AK-79 prüfen SSH, SQLite, Disk, Laufzeitdaten und die Planungswerte im Speicher.

[AK-87](generated/ShardPacer.html#ak-87) prüft den JSON-Lines-Austausch mit dem Pytest-Adapter nach einer unterbrochenen Nachricht oder einem verlorenen ACK. [AK-88](generated/ShardPacer.html#ak-88) prüft eine Pytest-Sitzung über mehrere Transportblöcke. [AK-89](generated/ShardPacer.html#ak-89) prüft die Nachforderung bei einer Verlangsamung und die nächste Startfreigabe nach einem Prioritätswechsel. [Messbericht zur Batchlaufzeit](../phase0/results/20261208-batchlaufzeit/Auswertung.html)

Bei unklarer Startzustellung gleicht der Server die ursprüngliche Belegung ab. AK-120 prüft den verlorenen Startbescheid, Wiederanlauf und eine verspätete Nachricht. AK-110 prüft zusätzlich einen Absturz zwischen Dateiablage, SQLite-Commit und Antwort. [Startfreigabe](generated/ShardPacer.html#sp-01-10) · [Dauerhafte Ergebnisübernahme](generated/ShardPacer.html#sp-11-02) · [Abnahme bei Verbindungsverlust](generated/ShardPacer.html#ak-120)

Die Fälle AK-90 bis AK-97 prüfen Endkopien und Pflichtgruppen am Batch-Ende, Statusbestätigungen, fehlgeschlagene Collection, gemeinsame Ausführung der gesamten Auswahl, Runner-Abmeldung, Lernvorrang und Kalibrierabbruch. [Abnahmefälle ab AK-90](generated/ShardPacer.html#ak-90)

Das Fachregister führt die drei Ziele aus der Einleitung auf. Es enthält außerdem sechs Begriffe, den JSON-Lines-Vertrag zwischen den beiden Komponenten und drei Umsetzungsrisiken. Die vier Tabellen werden als SpecRoad-Abfragen gerendert. Von einem Risiko gelangt man zu den zugehörigen Regeln, ihren Abnahmefällen und den verantwortlichen Planschritten. [Fachregister](generated/ShardPacer.html#fachregister) · [Risiko eines verlorenen ACK](generated/ShardPacer.html#sp-r-02) · [Nachrichtenvertrag](generated/ShardPacer.html#sp-s-01)

Wer den Nachrichtenvertrag ändert, kann mit der unten aufgeführten `impact`-Abfrage zu SP-03.16 die betroffenen Verweise einsehen. Der Hinweis `SRV025` kennzeichnet eine Beziehung, deren formale Bestätigung durch einen menschlichen Reviewer noch aussteht.

Der bisherige Implementierungsplan enthält 15 Schritte für Version 1, einen Cargo-Schritt für Version 2 und fünf Schritte für Version 3. Jeder Schritt hat drei W/R/C-Teile. W liefert den ersten funktionsfähigen Stand. R prüft Korrektheit, Grenzfälle und Wiederanlauf. C bereinigt die Umsetzung und wiederholt die W- und R-Abnahmen. Den Fortschritt der 45 V1-Teilaufgaben zeigt der [bisherige Plan](generated/ShardPacer-Implementierungsplan.html). Seit v1.1.0 sind alle 63 Teilschritte dieses Plans umgesetzt. [Nativer Plan](spec/implementation-plans/SP-IPLAN-17MFV9QNPAKVNRVN2HM4K2BPG2.md)

Der bisherige Plan deckt die 170 Anforderungen für Version 1, die zwei zusätzlichen Anforderungen für Version 2 und die elf für Version 3 ab. Jeder der ursprünglichen 124 Abnahmefälle hat genau einen verantwortlichen R-Schritt. Für AK-01 sind drei reale Hosts und eine getrennte Simulation mit fünf Hosts eingeplant. 04.R setzt für den Identitätsnachweis über zwei Aufträge auch 02.C voraus. 11.W sichert Slot und Kopienrecht bereits vor dem ersten SSH-Start. 11.R prüft konkurrierende und wiederholte Zustellungen.

## Entscheidungen und Quellen

Alle fünf als Issues geführten Fragen sind entschieden. SP-DEC-06 legt die Reihenfolge für Pytest und Cargo fest. SP-DEC-07 ordnet die vier zusätzlichen Auftragsarten Version 3 zu. Server und Adapter verwenden [versionierte JSON Lines](generated/ShardPacer.html#sp-03-15). Der Server verwendet [SQLite 3](generated/ShardPacer.html#sp-02-01). Ein gemeinsamer Vergleichstest genügt für den [mittleren Hostfaktor](generated/ShardPacer.html#sp-09-06). Die lokale Planverbesserung hat ein [einstellbares Budget von standardmäßig 10 ms](generated/ShardPacer.html#sp-10-04). Der Monitor zeigt [eine voraussichtliche Endzeit ohne Spanne](generated/ShardPacer.html#sp-13-08). Die Produktabnahmen stehen in 01.R, 05.R, 09.R, 10.R und 12.R.

Die Einstellungen der Buildprofile und die automatisch bereitgestellten Archive eines Git-Tags sind bei Cargo und GitHub dokumentiert. [Cargo-Profile](https://doc.rust-lang.org/cargo/reference/profiles.html) · [CPU-Ziel von rustc](https://doc.rust-lang.org/rustc/codegen-options/index.html#target-cpu) · [GitHub-Releases](https://docs.github.com/en/repositories/releasing-projects-on-github/about-releases)

Die V3-Abnahme für CTest vergleicht Teilmengenauswahl, Fixture-Helfer und Ressourcensperren mit einem nativen Lauf. [CTest-Fixtures](https://cmake.org/cmake/help/latest/prop_test/FIXTURES_REQUIRED.html) · [Reihenfolge mit DEPENDS](https://cmake.org/cmake/help/latest/prop_test/DEPENDS.html) · [RESOURCE_LOCK](https://cmake.org/cmake/help/latest/prop_test/RESOURCE_LOCK.html)

Die Machbarkeitsstudie liefert historischen Kontext. [Studienspezifikation](../phase0/specroad/generated/Machbarkeitsstudie.html) · [Ergebnisbericht](../phase0/ShardPacer_Machbarkeitsstudie_Ergebnisse.md) · [Versuchsaufbau](../phase0/README.md)

## Quellcode im Repository prüfen

Alle Codepfade beginnen am Stamm des Git-Checkouts. Das SpecRoad-Modell bleibt in `specroad/`. Die strikte Prüfung mit `./specroad/pruefen` nutzt SpecRoad 1.2.2, sechs Jobs und den Quellleser des Checkouts. Der Release-Worker verwendet dieselben Quelldateien, auch wenn er das Modell zum Bewerten in ein temporäres Verzeichnis kopiert.

Für einzelne Codeverweise starte den folgenden Befehl im Repository-Stamm. Das Werkzeug stellt SpecRoad die echten Quelldateien über schreibgeschützte Bind-Mounts mit Bubblewrap bereit. Dadurch beziehen sich `capture`, `check` und `refresh` auf denselben Pfad wie die Vollprüfung. Die Zugriffs- und Freigaberegeln der installierten CLI gelten weiterhin.

```sh
tools/validation/code-ref check SP-CODE-2AEDQG16APP0V8RZ2MWSJ3QQVH --format json
```

Für den Einstiegspunkt muss die Antwort `src/main.rs` und `current` enthalten. Modellabfragen und Exporte laufen weiterhin direkt über `specroad`.

## Lesen, prüfen und erneut exportieren

Änderungen an der Spezifikation erfolgen direkt auf dem Git-Branch `dev` im ShardPacer-Repository. Zum Prüfen und Exportieren wird der Befehl `specroad` benötigt. Die folgenden Befehle beginnen im Projektstamm. Die sieben Pläne stammen aus den jeweiligen nativen JSON-Exporten. Die HTML-Erzeugung bricht ab, falls eine Anforderung fehlt oder doppelt vorkommt. Die HTML-Leseansicht übernimmt das gerenderte SpecRoad-Dokument und ergänzt kurze Sprungziele, einen Themenindex sowie Links zwischen Regel, Abnahme und Plan. Der unveränderte native Markdown-Export steht in [generated/ShardPacer.md](generated/ShardPacer.md).

```bash
cd specroad

# Vollprüfung mit dem nativen Quellleser für die referenzierten Rust-Dateien
./pruefen
specroad query --project . --type requirement --select /display_id --select /title --sort /display_id:asc
specroad trace --project . --direction in --depth 1 SP-RISK-1MB89QP3WDF4N4KPRVA5VHHHGM
specroad impact --project . SP-REQ-28ZDYJ3XG3GPJYT35D2TJ3K1QT
specroad plan coverage --project . SP-IPLAN-17MFV9QNPAKVNRVN2HM4K2BPG2
specroad plan coverage --project . SP-IPLAN-5TZ1TZREZ994PRHDFWN9FCACNS
specroad plan coverage --project . SP-IPLAN-4E71X8X5VM8248F0H1Y0PP08MK
specroad plan coverage --project . SP-IPLAN-6DKAQAWWV597HAT50TYADZG717
specroad plan progress --project . SP-IPLAN-17MFV9QNPAKVNRVN2HM4K2BPG2
specroad plan progress --project . SP-IPLAN-5TZ1TZREZ994PRHDFWN9FCACNS
specroad plan progress --project . SP-IPLAN-4E71X8X5VM8248F0H1Y0PP08MK
specroad plan progress --project . SP-IPLAN-6DKAQAWWV597HAT50TYADZG717
specroad plan coverage --project . SP-IPLAN-7XHV4A1XPB8J6AHJSQ1GZHPT2P
specroad plan progress --project . SP-IPLAN-7XHV4A1XPB8J6AHJSQ1GZHPT2P
specroad query --project . --type issue --select /display_id --select /issue_status --sort /display_id:asc

sr_export=$(mktemp -d)
specroad render --project . SP-DOC-7Y83HF8RKFKTQ5B7GM467H5GNF --output-format html --format json > "$sr_export/dokument.json"
specroad render --project . --plan SP-IPLAN-17MFV9QNPAKVNRVN2HM4K2BPG2 --output-format json --output-root "$sr_export" --output plan.json
specroad render --project . --plan SP-IPLAN-5TZ1TZREZ994PRHDFWN9FCACNS --output-format json --output-root "$sr_export" --output plan107.json
specroad render --project . --plan SP-IPLAN-4E71X8X5VM8248F0H1Y0PP08MK --output-format json --output-root "$sr_export" --output plan120.json
specroad render --project . --plan SP-IPLAN-6DKAQAWWV597HAT50TYADZG717 --output-format json --output-root "$sr_export" --output plan130.json
specroad render --project . --plan SP-IPLAN-5P7YEGPPT18B0AEHZ62T3RGM8Q --output-format json --output-root "$sr_export" --output plan140.json
specroad render --project . --plan SP-IPLAN-5SPGK0XRVR8ZFB4EB3RYT557EF --output-format json --output-root "$sr_export" --output plan150.json
specroad render --project . --plan SP-IPLAN-7XHV4A1XPB8J6AHJSQ1GZHPT2P --output-format json --output-root "$sr_export" --output plan160.json
specroad render --project . SP-DOC-7Y83HF8RKFKTQ5B7GM467H5GNF --output-format markdown --format json > "$sr_export/dokument-md.json"
python3 - "$sr_export" <<'PYEXPORT'
import json
from pathlib import Path
import sys

export = Path(sys.argv[1])
for receipt, target in [
    (export / "dokument.json", export / "dokument.html"),
    (export / "dokument-md.json", Path("generated/ShardPacer.md")),
]:
    result = json.loads(receipt.read_bytes())
    if result["status"] != "success":
        raise SystemExit(result["diagnostics"])
    target.write_bytes(result["result"]["rendered"]["utf8"].encode())
PYEXPORT
python3 lesefassung.py "$sr_export/dokument.html" "$sr_export/plan.json" "$sr_export/plan107.json" "$sr_export/plan120.json" "$sr_export/plan130.json" "$sr_export/plan140.json" "$sr_export/plan150.json" "$sr_export/plan160.json"
```

## Historisches Archiv der Fachreviews und der Freigabe des V1-Ausgangsstands

Die archivierten Bewertungen beziehen sich auf ihren jeweiligen Quellenstand. Die überarbeiteten Anforderungen und Abnahmen für v1.0.7 benötigen eigene Nachweise.

Für den bisherigen Stand der drei geplanten Versionen liegen KI-Fachreviews zu allen 429 direkten Zuordnungen zwischen 183 Anforderungen und 124 Abnahmefällen vor. V1 umfasst 409 Zuordnungen, V2 zwei und V3 achtzehn. In Runde 13 wurden AK-100 bis AK-107 und die sechs zuständigen R-Schritte präzisiert. Native Cargo-, CTest- und Skriptläufe sowie eine wiederaufgenommene lokale Datei von 5 GiB plus 37 Byte liefern technische Referenzwerte. Bei Flutter und Android-JVM beruht das Urteil dieser Runde auf dem fachlichen und dokumentarischen Abgleich. Die nativen Vergleichsläufe gehören zu 20.R und 21.R. Die menschliche Beziehungsbestätigung bleibt offen. Der [Prüfstand](../tools/release/README.md) dokumentiert die separaten Produktabnahmen am jeweiligen Linux-Paket. [Reviewabdeckung für V1](generated/ShardPacer.html#reviewabdeckung-v1) · [Reviewabdeckung für V2](generated/ShardPacer.html#reviewabdeckung-v2) · [Reviewabdeckung für V3](generated/ShardPacer.html#reviewabdeckung-v3) · [Referenzbeobachtungen zu Cargo, Skript, Großdatei und CTest](reviews/referenzproben-adapter-grossdateien.json) · [Prüfprogramm](reviews/proben-cargo-skript-ctest.py) · [Referenzbeobachtungen der zwölften Runde](reviews/referenzproben-prognosen-cache-gruppen.json) · [Prüfprogramm der zwölften Runde](reviews/proben-prognosen-cache-gruppen.py) · [Referenzbeobachtungen der elften Runde](reviews/referenzproben-ergebnis-wiederanlauf-endphase.json) · [Prüfprogramm der elften Runde](reviews/proben-ergebnis-wiederanlauf-endphase.py) · [Gegenproben der zehnten Runde](reviews/referenzproben-ssh-isolation-planung-status.json) · [Prüfprogramm der zehnten Runde](reviews/proben-ssh-isolation-planung-status.py) · [Gegenproben der neunten Runde](reviews/referenzproben-cli-kalibrierung-lernen-vorpuffer.json) · [Prüfprogramm der neunten Runde](reviews/proben-cli-kalibrierung-lernen-vorpuffer.py) · [Gegenproben der achten Runde](reviews/referenzproben-pytest-snapshot-planung-release.json) · [Prüfprogramm der achten Runde](reviews/proben-pytest-snapshot-planung-release.py) · [Gegenproben der siebten Runde](reviews/referenzproben-fokus-transport-schreibbereiche-wiederanlauf.json) · [Gegenproben der sechsten Runde](reviews/referenzproben-lernen-vorpuffer-endkopien-eta.json) · [Gegenproben der fünften Runde](reviews/referenzproben-bytecode-kalibrierung-collection-ergebnisse.json) · [Alle Fachreviews](generated/ShardPacer.html#fachreviews) · [Gegenproben der vierten Runde](reviews/referenzproben-fokus-protokoll-planung-monitor.json) · [Pytest- und Freigabeproben der dritten Runde](reviews/referenzproben-v1.json)

| Thema | Begutachtete Abnahmefälle | Verantwortliche R-Schritte |
|---|---|---|
| Dynamischer Nachschub | [AK-60](generated/ShardPacer.html#ak-60), [AK-85](generated/ShardPacer.html#ak-85), [AK-89](generated/ShardPacer.html#ak-89) | 10.R |
| Hostfaktor | [AK-03](generated/ShardPacer.html#ak-03) | 09.R |
| Batch-Endphase und Kopien | [AK-66](generated/ShardPacer.html#ak-66), [AK-68](generated/ShardPacer.html#ak-68), [AK-80](generated/ShardPacer.html#ak-80), [AK-90](generated/ShardPacer.html#ak-90), [AK-91](generated/ShardPacer.html#ak-91) | 10.R, 11.R |
| Pytest-Gruppen und Fixture-Abbau | [AK-25](generated/ShardPacer.html#ak-25), [AK-53](generated/ShardPacer.html#ak-53) | 05.R, 08.R |
| Testidentität und Lernen | [AK-01](generated/ShardPacer.html#ak-01), [AK-81](generated/ShardPacer.html#ak-81) | 04.R, 09.R |
| Messung der Batchdauer | [AK-26](generated/ShardPacer.html#ak-26), [AK-47](generated/ShardPacer.html#ak-47), [AK-113](generated/ShardPacer.html#ak-113) | 08.R, 15.R |
| Hostkalibrierung | [AK-97](generated/ShardPacer.html#ak-97) | 13.R |
| Startfreigaben und dauerhafte Ergebnisse | [AK-110](generated/ShardPacer.html#ak-110), [AK-120](generated/ShardPacer.html#ak-120) | 10.R, 15.R |
| Startfreigabe während der Optimierung | [AK-108](generated/ShardPacer.html#ak-108), [AK-109](generated/ShardPacer.html#ak-109) | 10.R |
| Einmalige Batchannahme | [AK-72](generated/ShardPacer.html#ak-72), [AK-86](generated/ShardPacer.html#ak-86) | 14.R |
| Abbruch und dauerhafter Batchabschluss | [AK-74](generated/ShardPacer.html#ak-74) | 14.R |
| Runner im laufenden Betrieb | [AK-15](generated/ShardPacer.html#ak-15), [AK-82](generated/ShardPacer.html#ak-82), [AK-95](generated/ShardPacer.html#ak-95) | 05.R, 14.R |
| Unveränderte Pytest-Projekte und optionale Gruppen | [AK-83](generated/ShardPacer.html#ak-83), [AK-84](generated/ShardPacer.html#ak-84), [AK-94](generated/ShardPacer.html#ak-94) | 14.R |
| Disk-Cache unter Platzdruck | [AK-34](generated/ShardPacer.html#ak-34), [AK-35](generated/ShardPacer.html#ak-35), [AK-37](generated/ShardPacer.html#ak-37), [AK-39](generated/ShardPacer.html#ak-39) | 06.R, 08.R, 12.R |
| V1-Freigabe und Veröffentlichung | [AK-118](generated/ShardPacer.html#ak-118), [AK-119](generated/ShardPacer.html#ak-119) | 15.R, 15.C |
| Gleichstand und veraltete Startfreigaben | [AK-55](generated/ShardPacer.html#ak-55), [AK-58](generated/ShardPacer.html#ak-58) | 02.R, 10.R |
| Nachrichtengrenzen und abschließender Versuchsstatus | [AK-87](generated/ShardPacer.html#ak-87), [AK-92](generated/ShardPacer.html#ak-92) | 05.R |
| Greedy-Plan und befristete Planverbesserung | [AK-05](generated/ShardPacer.html#ak-05), [AK-111](generated/ShardPacer.html#ak-111) | 10.R |
| Konsistenter Monitor bei Rückstau | [AK-112](generated/ShardPacer.html#ak-112) | 12.R |
| Snapshot-Bytecode und Pytest-Assertion-Rewriting | [AK-40](generated/ShardPacer.html#ak-40), [AK-41](generated/ShardPacer.html#ak-41), [AK-42](generated/ShardPacer.html#ak-42), [AK-43](generated/ShardPacer.html#ak-43), [AK-44](generated/ShardPacer.html#ak-44) | 07.R |
| Live-Slotlimit und Auswahl der kalibrierten Workerzahl | [AK-09](generated/ShardPacer.html#ak-09), [AK-10](generated/ShardPacer.html#ak-10) | 11.R, 13.R |
| Fehlgeschlagene Collection vor der Batchannahme | [AK-93](generated/ShardPacer.html#ak-93) | 14.R |
| Rückstau und widersprüchliche Ergebnislieferungen | [AK-06](generated/ShardPacer.html#ak-06), [AK-18](generated/ShardPacer.html#ak-18), [AK-52](generated/ShardPacer.html#ak-52) | 05.R, 10.R |
| Lernabbruch, Testidentität und Nachmessung über Batches | [AK-02](generated/ShardPacer.html#ak-02), [AK-04](generated/ShardPacer.html#ak-04), [AK-78](generated/ShardPacer.html#ak-78), [AK-96](generated/ShardPacer.html#ak-96) | 09.R |
| SSH-Vorpuffer bei neuer und bestehender Workerbelegung | [AK-30](generated/ShardPacer.html#ak-30), [AK-45](generated/ShardPacer.html#ak-45), [AK-49](generated/ShardPacer.html#ak-49) | 08.R |
| Endkopien je Zielhost und dauerhafter Zeitgewinn | [AK-64](generated/ShardPacer.html#ak-64), [AK-65](generated/ShardPacer.html#ak-65), [AK-67](generated/ShardPacer.html#ak-67) | 11.R |
| Batchbezogene Endzeit bei Überlappung und Nachlauf | [AK-07](generated/ShardPacer.html#ak-07), [AK-08](generated/ShardPacer.html#ak-08), [AK-63](generated/ShardPacer.html#ak-63) | 12.R, 14.R |
| Fokus, Live-Priorität und Wiederaufnahme offener Batches | [AK-54](generated/ShardPacer.html#ak-54), [AK-56](generated/ShardPacer.html#ak-56), [AK-57](generated/ShardPacer.html#ak-57), [AK-61](generated/ShardPacer.html#ak-61) | 10.R, 11.R |
| Transportblöcke, gemeinsame Pytest-Aufrufe und Teilabschlüsse | [AK-22](generated/ShardPacer.html#ak-22), [AK-23](generated/ShardPacer.html#ak-23), [AK-24](generated/ShardPacer.html#ak-24), [AK-88](generated/ShardPacer.html#ak-88) | 08.R |
| Schreibbereiche, Mindestfreiraum und sichere Bereinigung | [AK-11](generated/ShardPacer.html#ak-11), [AK-12](generated/ShardPacer.html#ak-12), [AK-13](generated/ShardPacer.html#ak-13), [AK-14](generated/ShardPacer.html#ak-14), [AK-77](generated/ShardPacer.html#ak-77) | 03.R, 05.R, 06.R, 07.R |
| Große Einreichungen und dauerhafte zentrale Ergebnisse | [AK-17](generated/ShardPacer.html#ak-17), [AK-71](generated/ShardPacer.html#ak-71), [AK-76](generated/ShardPacer.html#ak-76) | 01.R, 05.R, 14.R |
| Pytest-Kompatibilität, Laufumgebung und Adaptergrenze | [AK-20](generated/ShardPacer.html#ak-20), [AK-21](generated/ShardPacer.html#ak-21), [AK-46](generated/ShardPacer.html#ak-46), [AK-48](generated/ShardPacer.html#ak-48), [AK-51](generated/ShardPacer.html#ak-51), [AK-98](generated/ShardPacer.html#ak-98), [AK-99](generated/ShardPacer.html#ak-99) | 04.R, 07.R, 08.R, 10.R, 15.R |
| Snapshotbindung, selektiver Transfer und getrennte Cachemetriken | [AK-32](generated/ShardPacer.html#ak-32), [AK-33](generated/ShardPacer.html#ak-33), [AK-36](generated/ShardPacer.html#ak-36), [AK-38](generated/ShardPacer.html#ak-38), [AK-114](generated/ShardPacer.html#ak-114) | 06.R, 08.R, 12.R |
| Restplanung, konkurrierende Freigaben und Kosten des Startpfads | [AK-50](generated/ShardPacer.html#ak-50), [AK-59](generated/ShardPacer.html#ak-59), [AK-62](generated/ShardPacer.html#ak-62), [AK-79](generated/ShardPacer.html#ak-79) | 10.R |
| Protokollkosten, wirksames Buildprofil und Herkunft der Messbinärdatei | [AK-115](generated/ShardPacer.html#ak-115), [AK-116](generated/ShardPacer.html#ak-116), [AK-117](generated/ShardPacer.html#ak-117) | 14.R, 15.R |
| CLI-Hilfe und Bereinigung | [AK-121](generated/ShardPacer.html#ak-121), [AK-122](generated/ShardPacer.html#ak-122), [AK-123](generated/ShardPacer.html#ak-123), [AK-124](generated/ShardPacer.html#ak-124) | 14.R |
| CLI-Annahme, getrennte Clients und dauerhaftes Batch-Ergebnis | [AK-70](generated/ShardPacer.html#ak-70), [AK-72](generated/ShardPacer.html#ak-72), [AK-74](generated/ShardPacer.html#ak-74) | 14.R |
| Live-Bedienung, Hostreservierung und Kalibrierentscheidung | [AK-73](generated/ShardPacer.html#ak-73), [AK-97](generated/ShardPacer.html#ak-97) | 13.R, 14.R |
| Lernvorrang, Schätzwerte und nachlaufende Kopien | [AK-01](generated/ShardPacer.html#ak-01), [AK-03](generated/ShardPacer.html#ak-03), [AK-68](generated/ShardPacer.html#ak-68), [AK-69](generated/ShardPacer.html#ak-69), [AK-96](generated/ShardPacer.html#ak-96) | 09.R, 11.R |
| Vorpuffer, aktuelle Startberechtigung und tatsächliche Python-Vorbereitung | [AK-28](generated/ShardPacer.html#ak-28), [AK-29](generated/ShardPacer.html#ak-29), [AK-31](generated/ShardPacer.html#ak-31), [AK-45](generated/ShardPacer.html#ak-45) | 08.R, 12.R |
| SSH-Anmeldung, Kanalwiederverwendung und Rückkehr eines Runners | [AK-27](generated/ShardPacer.html#ak-27), [AK-75](generated/ShardPacer.html#ak-75), [AK-109](generated/ShardPacer.html#ak-109) | 03.R, 08.R, 10.R |
| Schreibbereiche, Transportziele und sichere Gruppengrenzen | [AK-16](generated/ShardPacer.html#ak-16), [AK-19](generated/ShardPacer.html#ak-19), [AK-25](generated/ShardPacer.html#ak-25) | 03.R, 08.R |
| Planqualität, Cachekosten und verfügbare Ressourcen | [AK-05](generated/ShardPacer.html#ak-05), [AK-111](generated/ShardPacer.html#ak-111) | 10.R |
| SQLite-Bestätigung, Monitorbedienung und Leistungsvergleich | [AK-110](generated/ShardPacer.html#ak-110), [AK-112](generated/ShardPacer.html#ak-112), [AK-113](generated/ShardPacer.html#ak-113) | 12.R, 15.R |
| Ergebnisbestätigung, Messende und Wiederzustellung | [AK-18](generated/ShardPacer.html#ak-18), [AK-23](generated/ShardPacer.html#ak-23), [AK-47](generated/ShardPacer.html#ak-47), [AK-52](generated/ShardPacer.html#ak-52), [AK-53](generated/ShardPacer.html#ak-53), [AK-92](generated/ShardPacer.html#ak-92) | 05.R, 08.R, 15.R |
| Belegung, Wiederanlauf und Abmeldung | [AK-15](generated/ShardPacer.html#ak-15), [AK-95](generated/ShardPacer.html#ak-95) | 05.R, 14.R |
| Endkopien, Gruppenstart und sichere Neuvergabe | [AK-66](generated/ShardPacer.html#ak-66), [AK-90](generated/ShardPacer.html#ak-90), [AK-91](generated/ShardPacer.html#ak-91), [AK-120](generated/ShardPacer.html#ak-120) | 10.R, 11.R |
| Restplanung, Messqualität und Monitorwerte | [AK-07](generated/ShardPacer.html#ak-07), [AK-08](generated/ShardPacer.html#ak-08), [AK-56](generated/ShardPacer.html#ak-56), [AK-60](generated/ShardPacer.html#ak-60), [AK-63](generated/ShardPacer.html#ak-63), [AK-108](generated/ShardPacer.html#ak-108) | 10.R, 12.R, 14.R |
| Transportgrenzen, Cache-Schutz und Phasenzuordnung | [AK-26](generated/ShardPacer.html#ak-26), [AK-34](generated/ShardPacer.html#ak-34), [AK-39](generated/ShardPacer.html#ak-39), [AK-88](generated/ShardPacer.html#ak-88) | 06.R, 08.R, 12.R |
| Batchidentität, Rangfolge und Freigabe | [AK-54](generated/ShardPacer.html#ak-54), [AK-55](generated/ShardPacer.html#ak-55), [AK-58](generated/ShardPacer.html#ak-58), [AK-89](generated/ShardPacer.html#ak-89) | 02.R, 10.R, 11.R |
| Pytest-Auswahl, Gruppen und Sitzungsgrenzen | [AK-71](generated/ShardPacer.html#ak-71), [AK-84](generated/ShardPacer.html#ak-84), [AK-85](generated/ShardPacer.html#ak-85), [AK-86](generated/ShardPacer.html#ak-86), [AK-94](generated/ShardPacer.html#ak-94) | 10.R, 14.R |
| Cargo-Auswahl und Adapterbindung in V2 | [AK-100](generated/ShardPacer.html#ak-100) | 16.R |
| Skriptprozess, Identität und Ergebnisübernahme in V3 | [AK-101](generated/ShardPacer.html#ak-101), [AK-102](generated/ShardPacer.html#ak-102) | 17.R |
| Große Cache-Objekte und Fortsetzung in V3 | [AK-103](generated/ShardPacer.html#ak-103), [AK-104](generated/ShardPacer.html#ak-104) | 18.R |
| Native Testauswahl mit CTest, Flutter und Android-JVM in V3 | [AK-105](generated/ShardPacer.html#ak-105), [AK-106](generated/ShardPacer.html#ak-106), [AK-107](generated/ShardPacer.html#ak-107) | 19.R, 20.R, 21.R |

Für das Messende verfolgt die Produktabnahme die vollständige Ereigniskette samt späterer Lernbestätigung und Slotfreigabe. In der Machbarkeitsstudie ist dieser Teil von MS-AK-05 weiterhin offen. [Messbefund der Phase 0](../phase0/specroad/generated/Machbarkeitsstudie.html#ms-ak-05)

[Version 1](generated/ShardPacer.html#sp-v-01) verlangt 170 umgesetzte Anforderungen und 116 bestandene Produktabnahmen. Die R-Schritte 01 bis 15 bestimmen den Abnahmeumfang. Sechs ergänzende Verweise auf spätere Adapterprüfungen bleiben als Regressionen nachvollziehbar. Die V1-Produktnachweise und die Laufwahl binden den Konfigurationshash der nativen [Linux-Konfiguration SP-KONF-01](spec/configurations/SP-CFG-0S8PDFD5HR8QVTDPEPWAWKA7SQ.json). Der geprüfte Freigabeumfang verwendet dieselbe Konfiguration. Die Anforderungen sind nativ für V1 eingeplant. Die Plangruppen 01 bis 15 verweisen auf V1 und der Freigabedatensatz bindet den gemeinsamen Implementierungsplan über `planning_coverage`. SpecRoad nimmt andernfalls bei einer direkt für V1 eingeplanten Plangruppe den gesamten Markdown-Plan mit späteren Versionen in die Freigabe auf. Der Worker gleicht den aufgelösten Freigabeumfang und die abgeschlossenen 45 W/R/C-Schritte mit SP-V-01 ab. Der Worker hinterlegt für den tatsächlichen Kandidaten die Auswahl der benötigten Produktläufe als `verification_evaluation` in SP-V-01. Ein Fall kann mehrere Anforderungen belegen. Die direkte SpecRoad-Zuordnung verwendet dann je Anforderung dieselbe Test-ID als Vertrag und Test sowie den Prüfpunkt `overall`. Die 116 Fälle decken 409 direkte Anforderungszuordnungen und 190 Zuordnungen zu den sechs V1-Fachbereichen ab. Ein Produktlauf liefert die Nachweise für alle seine Zuordnungen. Der Test verknüpft seine Produktnachweise über `produces`, damit sie im nativen Freigabeumfang liegen. Jeder ausgewählte Lauf muss auf die Originaldateien desselben Kandidaten gebunden sein.

Für die bisherige V1-Prüfung führt der Worker aus dem Repository-Stamm die folgende Prüfung aus. `EINGABEROLLEN` benennt seine Datei im SpecRoad-Format `verification-files-v1`. Das Feld `root` verweist auf das Verzeichnis der Originaldateien, `roles` weist den logischen Pfaden des Kandidaten die Rolle `input` zu. Die gespeicherte Auswahl in SP-V-01 und die unabhängig gelesenen Kandidatendateien müssen übereinstimmen.

```bash
specroad release readiness SP-REL-1N56DRVHWMC3XPQHPPD3BAF5CK --project specroad --configuration SP-CFG-0S8PDFD5HR8QVTDPEPWAWKA7SQ --evaluation-inputs "$EINGABEROLLEN" --format json
```

Der Worker prüft Exitcode 0 und das Feld `result.ready` im vollständigen Bericht. AK-119 erprobt die Sperre mit 115 passenden Fällen und einem fremden Build, einem fehlenden oder einem fehlgeschlagenen Nachweis. Die 15.C-Abnahme prüft den Ablauf am isolierten Test-Tag. Danach bewertet der separate Veröffentlichungsworker am Produkt-Tag alle 45 abgeschlossenen Schritte und die tatsächlichen Produktläufe einschließlich der Lizenzprüfungen. [Freigabeprobe](generated/ShardPacer.html#ak-119) · [Abschließende Prüfung in 15.C](generated/ShardPacer-Implementierungsplan.html#phase-15-c)
