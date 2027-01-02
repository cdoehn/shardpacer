GENERATED — DO NOT EDIT

model\_root\_sha256: ff7167955decae5a20d67d55491bc8d33586479860bb630ac5f4daf0001747cd

tool\_version: 1\.2\.2

schema\_version: 0\.2\.0

profiles: \[&quot;core@0\.2\.0&quot;, &quot;software\-de@0\.2\.0&quot;\]

project\_id: 8041837c\-66c7\-42ed\-8166\-d69a7769d6ac

document\_id: SP\-DOC\-7Y83HF8RKFKTQ5B7GM467H5GNF

document\_revision: 9

language: de\-DE

text\_direction: auto

<a id="artifact-53502d444f432d37593833484638524b464b5451354237474d3436374835474e46"></a>

# ShardPacer – Spezifikation

text\_direction: auto

<a id="artifact-53502d5345432d3443464a5a474142584a375339393441314e574b4a383053584b"></a>

## Stand und Geltungsbereich

text\_direction: auto

<a id="artifact-53502d424c4f434b2d37413956454843373441564b594739534442454a303243364b44"></a>

**Verbindliche Fassung\.** Maßgeblich ist das native SpecRoad\-Projekt ShardPacer\. HTML und Markdown sind Leseansichten\. Archivierte Fassungen und die Machbarkeitsstudie dokumentieren die Herkunft einzelner Entscheidungen\.

**Stand 17\.12\.2026\.** ShardPacer verteilt in Version 1 Batches mit Python\-Tests nach ihrer live änderbaren Batch\-Priorität auf geeignete Linux\-Runner\. Die verbindliche Implementierungssprache für ShardPacer ist Rust\. Seine Pytest\-Anbindung verwendet die Python\-Laufzeit und Pytest der gebundenen Testumgebung, um die eingereichten Tests auszuführen\. Diese Spezifikation legt Ausführung, Laufzeitmessung, Ergebnisbestätigung und Produktabnahme fest\.

**Erste Version\.** Steuerungshost und Runner verwenden Linux\. Der in Rust implementierte Scheduler verteilt die Tests der zur Ausführung zugelassenen Batches über bestehende SSH\-Verbindungen\. Je Host dienen ein verifizierter Disk\-Code\-Cache und passende Python\-Umgebungen mehreren Workern\. Der Runner kann einen Transportblock in den Prozess\-RAM vorladen\. Jeder Versuch schreibt seine Testdateien in einen isolierten Disk\-Arbeitsbereich ohne Größenbegrenzung durch ShardPacer\. Für den letzten offenen Test auf einem langsamen Host ist höchstens eine zusätzliche Beschleunigungskopie je anderem geeigneten Host zulässig\. \(SP\-02\.08 · SP\-06\.01 · SP\-07 · SP\-12 · SP\-02\.11 · SP\-03\.17\)

Der unterstützte Testaufruf in V1 ist Pytest\. Auch ein gemischtes Repository kann seine vorhandenen Python\-Tests einreichen\. Android\- und macOS\-Integrationstests, Geräte, Emulatoren und eine Testmatrix für mehrere Zielplattformen liegen außerhalb des V1\-Umfangs\. \(SP\-03 · SP\-02\.11\)

Zur ersten Version gehört die vollständige Kommandozeile <code>shardpacer</code> für Bedienung, Verwaltung und CI\-Betrieb\. CLI\-Befehle und Beispiele \(<code>#kommandozeile-cli</code>\) \(SP\-15\)

**Produktversionen\.** Version 1 umfasst Linux und Pytest\. In Version 2 kommt mit Cargo der zweite produktive Testadapter hinzu\. Ein gemischtes Repository kann ab V2 je Batch mit dem gewählten Adapter getestet werden\. Version 3 ergänzt Skriptaufträge mit großen Datensätzen sowie CTest, Flutter\-Unit\- und Widget\-Tests und lokale Kotlin\-/Java\-Tests für Android\. Die Werkzeuge zum Bauen und Ausführen stammen aus der jeweiligen Linux\-Umgebung\. \(SP\-02\.11 · SP\-03\.17 · SP\-03\.18 · SP\-15\.19\)

**Diagnosen ab v1\.5\.1\.** Ein Testname pro Fehlergruppe erleichtert die Zuordnung im Monitor und in der CLI\. Bei fehlender Ausgabe führt der angezeigte Befehl zum gespeicherten Ergebnis\. Hinweise auf fehlende Programme berücksichtigen den Kontext des Python\-Prozessstarts\. Die Isolation bleibt unverändert\.

**Weitere Linux\-Testumgebungen in v1\.6\.0\.** ShardPacer verwendet den Gradle\-Wrapper des eingereichten Java\- oder Kotlin\-Projekts auch ohne Android\. Go\-Pakete und die mit Vitest oder Jest ermittelten Testdateien bleiben bei der Verteilung zusammen\. Die Berichte zeigen auch die Einzelfälle\. Kein Test\-Repository benötigt eine ShardPacer\-Datei\.

**Fehlerdiagnose in v1\.5\.0\.** ShardPacer fasst belegte Fehler zusammen und trennt sie von möglichen Ursachen\. Die Auswertung nennt betroffene Runner und nächste Prüfungen\. Die Vorabprüfung kontrolliert die gewählte Umgebung, ohne Testaufträge anzulegen oder die Isolation zu ändern\. Eine erneute Einreichung fehlgeschlagener Tests erfordert eine ausdrückliche Entscheidung und erhält den ursprünglichen Auftrag\.

**Auswahl, Laufzeitdaten und Buildkosten in v1\.4\.0\.** Bei Pytest bleibt die ermittelte Reihenfolge im gewählten Bündel erhalten\. Ein vollständiger Gradle\-Task kann in einer ausdrücklich gemeinsamen Sitzung ohne Methodenfilter laufen\. Die Abnahmen AK\-189 bis AK\-207 prüfen zusätzlich die Wiederaufnahme der Bereinigung, Ursachen von Buildfehlern, den tatsächlichen Lernfortschritt und die getrennten Zeiten der Vorbereitung\. Für Änderungen an Planung oder Wiederverwendung ist ein Vergleich bei gleicher Arbeit erforderlich\.

**Kompatibilität und Diagnose in v1\.3\.0\.** Maßgeblich sind die im Projekt gewählten Build\-Einstellungen und die Ausgänge des direkten Testaufrufs\. Die neuen Regeln unterscheiden bewusste Auslassungen, Buildabbrüche und nachlaufende Versuche\. Vorbereitete Abhängigkeiten, geprüfte Git\-Metadaten und gespeicherte Einstellungen bleiben optional\. Die JVM\-Ausführung kann mehrere Methoden zusammen starten\. AK\-174 bis AK\-188 prüfen Auswahlen, Einzelergebnisse und Fehlerfälle\. AK\-156 bindet die Übergabe an den geprüften Stand\.

**Kompatibilität ab v1\.2\.1\.** Testadapter verwenden die Konfiguration des eingereichten Repositories\. Angaben zu installierten Werkzeugen, optionalen Build\-Einstellungen und zur Auswahl stehen im externen Profil oder im Auftrag\. In das getestete Repository gehört keine ShardPacer\-Konfiguration\. Der Vergleich mit dem nativen Aufruf berücksichtigt dieselben Testkennungen, Ausgänge und Abwahlen\. Die 17 Ergänzungen sind einzeln über AK\-157 bis AK\-173 prüfbar\.

**Gemeinsames Release v1\.1\.0\.** Unter Linux unterstützt ShardPacer Pytest, Rust mit Cargo, externe Skripte mit großen Ein\- und Ausgaben, C und C\+\+ mit CTest, Flutter\-Unit\- und Widget\-Tests und lokale Kotlin\- und Java\-Tests mit dem Android\-Gradle\-Wrapper\. Die beiden Ausbaustufen V2 und V3 werden gemeinsam veröffentlicht\. Für den Paketnachweis gelten SP\-18\.07 und AK\-156\.

**Korrekturversion v1\.0\.8\.** Der Auftrag verwendet eine gemeinsame Python\-Umgebung und einen stabilen Hash\-Startwert je Batch\. Der Runner stellt die Resolverdatei lesend bereit\. Der Adapter misst die Phasen mit der Systemuhr für monotone Zeit\. Ungültige Zeitangaben entwerten ausschließlich die Messung\. Die vollständige Abnahme richtet sich nach SP\-18\.07 und AK\-156\.

**Grundlage v1\.0\.7\.** Die Änderungen für Linux und Pytest folgen auf v1\.0\.6\. Es gelten die 13 Beschlüsse dieses Releases mit eigenen Abnahmen und einem gesonderten WRC\-Plan\. Den Umsetzungsstand jedes Teilschritts zeigt der WRC\-Plan für v1\.0\.7\. Der frühere V1\-Plan dokumentiert den Ausgangsstand\. Cargo bleibt V2 vorbehalten\.

<a id="artifact-53502d424c4f434b2d314536395450524858475a515a33474847575635364b32484236"></a>

| Artifact | ID | Produktversion | Ziel der Version |
| --- | --- | --- | --- |
| <a id="artifact-53502d52454c2d314e353644525648574d4333585051485050443342414635434b"></a>SP\-REL\-1N56DRVHWMC3XPQHPPD3BAF5CK | \[text\_direction=auto\] SP\-V\-01 | \[text\_direction=auto\] Version 1 | \[text\_direction=auto\] Python\-Tests mit Pytest auf Linux verteilen und den gemeinsamen Adaptervertrag abnehmen\. Für die Freigabe müssen alle 170 V1\-Anforderungen vollständig umgesetzt und die 45 W/R/C\-Teilschritte 01 bis 15 abgeschlossen sein\. Alle 116 von diesen R\-Schritten verantworteten Produktabnahmen \(AK\-01 bis AK\-99 und AK\-108 bis AK\-124\) müssen am selben identifizierten Linux\-Releasekandidaten bestanden sein\. Zu jedem Fall gehören Laufkennung, Ergebnis und zum Kandidaten passende Nachweise\. Das schließt die Release\- und Lizenzprüfungen ein\. Fehlende, veraltete oder fehlgeschlagene Nachweise halten die Freigabe offen\. Der Release\-Worker prüft die gespeicherte SpecRoad\-Freigaberegel vor der Veröffentlichung\. Die Zuordnung erfolgt über die Inhaltsdigests der tatsächlich geprüften Linux\-Artefakte\. Die direkte Testzuordnung bindet jeden Produktnachweis und seine Laufwahl an dieselbe native Linux\-Konfiguration SP\-KONF\-01 wie den Freigabeumfang\. Der Worker liefert SpecRoad die Originaldateien des Zielkandidaten mit ihren Eingaberollen und gleicht sie mit dem gespeicherten Prüfmanifest ab\. Ein gleichnamiger Test von einem anderen Build erfüllt den betreffenden Fall nicht\. Die Veröffentlichungsproben für AK\-118 und AK\-119 laufen an isolierten Test\-Tags\. Das eigentliche Produktrelease wartet auf ihre tatsächlichen Nachweise\. Die V1\-Freigabe verwendet den gemeinsamen Implementierungsplan\. Der Worker gleicht die 45 V1\-Teilschritte und die tatsächlich von SpecRoad aufgelösten Anforderungen und Abnahmefälle mit dem V1\-Soll ab\. Jeder der sechs Fachbereiche verwendet die einschlägigen V1\-Produktabnahmen seiner Anforderungen\. Offene Arbeiten an V2 und V3 dürfen die Freigabe von V1 nicht blockieren\. Auf die Abnahme von 15\.C am isolierten Test\-Tag folgt die Entscheidung am Produkt\-Tag mit dem abgeschlossenen V1\-Plan\. |
| <a id="artifact-53502d52454c2d34515846324133355437345859365956505248594857364b3841"></a>SP\-REL\-4QXF2A35T74XY6YVPRHYHW6K8A | \[text\_direction=auto\] SP\-V\-02 | \[text\_direction=auto\] Version 2 | \[text\_direction=auto\] Python\-Tests weiterhin unterstützen und zusätzlich Rust\-Unit\- und Integrationstests mit Cargo auf Linux verteilen\. |
| <a id="artifact-53502d52454c2d37365a48374435314d574132544559384233334d3634584b395a"></a>SP\-REL\-76ZH7D51MWA2TEY8B33M64XK9Z | \[text\_direction=auto\] SP\-V\-03 | \[text\_direction=auto\] Version 3 | \[text\_direction=auto\] Auf Linux zusätzlich Skriptaufträge mit Ein\- und Ausgaben im Gigabytebereich über den gemeinsamen Disk\-Code\-Cache, C/C\+\+\-Tests mit CTest, Flutter\-Unit\- und Widget\-Tests sowie lokale Kotlin\- und Java\-Tests für Android\-Projekte auf der JVM ausführen\. |
| <a id="artifact-53502d52454c2d32475839354d4b484b563831565644595a334d535a4150433142"></a>SP\-REL\-2GX95MKHKV81VVDYZ3MSZAPC1B | \[language=de\-DE, text\_direction=auto\] SP\-V\-1\.0\.7 | \[language=de\-DE, text\_direction=auto\] v1\.0\.7 | \[language=de\-DE, text\_direction=auto\] Pytest unter Linux mit aktueller Laufzeithistorie, automatischen Bündeln, englischer Bedienung, SSH\-Diagnose und kürzerem SQLite\-Schreibpfad\. Die Abnahme baut auf V1 auf\. Maßgeblich sind der aktuelle WRC\-Plan und die Abnahmen am geprüften Releasekandidaten\. Für den unveränderten Kandidaten zählen die bisherigen 170 Anforderungen einschließlich der zwölf geänderten Regeln und die 43 Ergänzungen\. Die Abnahme umfasst 116 bisherige und 32 neue Fälle\. |
| <a id="artifact-53502d52454c2d3457504a543253505a4a384a56414835515a5730324a35315453"></a>SP\-REL\-4WPJT2SPZJ8JVAH5QZW02J51TS | \[language=de\-DE, text\_direction=auto\] SP\-V\-1\.0\.8 | \[language=de\-DE, text\_direction=auto\] v1\.0\.8 | \[language=de\-DE, text\_direction=auto\] Kompatibilität mit seriellem Pytest unter Linux\. Die vollständige Abnahme umfasst alle 213 Anforderungen, sechs Fachbereiche und 148 Produktfälle der aktualisierten V1\-Fassung\. Im Vergleich zu v1\.0\.7 bleiben gültige Laufzeitdaten erhalten\. |
| <a id="artifact-53502d52454c2d375745324a34304d523638305341455357484641365459544b4a"></a>SP\-REL\-7WE2J40MR680SAESWHFA6TYTKJ | \[language=de\-DE, text\_direction=auto\] SP\-V\-1\.1\.0 | \[language=de\-DE, text\_direction=auto\] v1\.1\.0 | \[language=de\-DE, text\_direction=auto\] Gemeinsame Linux\-Ausgabe für Pytest, Cargo, externe Skripte und große Transfers, CTest, Flutter und lokale Android\-JVM\-Tests\. Für das unveränderte GitHub\-Paket sind 226 Anforderungen, sechs Fachbereiche und 156 Abnahmefälle nachzuweisen\. Referenz ist v1\.0\.8\. |
| <a id="artifact-53502d52454c2d33594d54384537584234393946544d594b585938483158523752"></a>SP\-REL\-3YMT8E7XB499FTMYKXY8H1XR7R | \[language=de\-DE, text\_direction=auto\] SP\-V\-1\.2\.1 | \[language=de\-DE, text\_direction=auto\] v1\.2\.1 | \[language=de\-DE, text\_direction=auto\] Unter Linux unveränderte Repositories zuverlässiger ausführen\. Den Vergleich mit v1\.1\.0 und alle 173 Abnahmen am geprüften Paket für 243 Anforderungen und sechs Fachbereiche nachweisen\. Der unveröffentlichte Kandidat v1\.2\.0 bleibt am ursprünglichen Tag\. Für v1\.2\.1 die Zeitmarken nach Profilprüfungen in AK\-113 und sämtliche Paketabnahmen mit einem neuen Nachweis prüfen\. |
| <a id="artifact-53502d52454c2d3734343546304338454739575352484a54565848375738315a4d"></a>SP\-REL\-7445F0C8EG9WSRHJTVXH7W81ZM | \[language=de\-DE, text\_direction=auto\] SP\-V\-1\.3\.0 | \[language=de\-DE, text\_direction=auto\] v1\.3\.0 | \[language=de\-DE, text\_direction=auto\] Unter Linux unveränderte Repositories zuverlässiger ausführen\. Den Vergleich mit v1\.2\.1 und alle 188 Abnahmen am geprüften Paket für 258 Anforderungen und sechs Fachbereiche nachweisen\. |
| <a id="artifact-53502d52454c2d33534157464b30515758385338393045354b434a325130424b4e"></a>SP\-REL\-3SAWFK0QWX8S890E5KCJ2Q0BKN | \[language=de\-DE, text\_direction=auto\] SP\-V\-1\.4\.0 | \[language=de\-DE, text\_direction=auto\] v1\.4\.0 | \[language=de\-DE, text\_direction=auto\] Unter Linux unveränderte Repositories zuverlässiger ausführen\. Den Vergleich mit v1\.3\.0 und alle 207 Abnahmen am geprüften Paket für 277 Anforderungen und sechs Fachbereiche nachweisen\. |
| <a id="artifact-53502d52454c2d35543542534a38355839384e3538325034514656564552514b4e"></a>SP\-REL\-5T5BSJ85X98N582P4QFVVERQKN | \[language=de\-DE, text\_direction=auto\] SP\-V\-1\.5\.0 | \[language=de\-DE, text\_direction=auto\] v1\.5\.0 | \[language=de\-DE, text\_direction=auto\] Ursachen von Test\- und Umgebungsfehlern zuverlässig unterscheiden, nach Runnern auswerten, Voraussetzungen prüfen und fehlerhafte Auswahlen gezielt wiederholen\. Vergleiche v1\.4\.0 und prüfe alle 217 Paketabnahmen für 287 Anforderungen und sechs Fachbereiche\. |
| <a id="artifact-53502d52454c2d313751373333534d4632383254393635445a56525a394d535044"></a>SP\-REL\-17Q733SMF282T965DZVRZ9MSPD | \[language=de\-DE, text\_direction=auto\] SP\-V\-1\.5\.1 | \[language=de\-DE, text\_direction=auto\] v1\.5\.1 | \[language=de\-DE, text\_direction=auto\] Korrigiere Diagnosehinweise für leere Ausgaben, fehlende Programme und Bibliotheken in Python und unterscheidbare Fehlergruppen\. Prüfe den Nachtrag 151\.C mit allen sechs Plänen, 287 Anforderungen, sechs Fachbereichen und 217 Abnahmen\. Vergleiche v1\.5\.1 mit v1\.5\.0\. |
| <a id="artifact-53502d52454c2d3443585743434636543339575638423043594143395248525447"></a>SP\-REL\-4CXWCCF6T39WV8B0CYAC9RHRTG | \[language=de\-DE, text\_direction=auto\] SP\-V\-1\.6\.0 | \[language=de\-DE, text\_direction=auto\] v1\.6\.0 | \[language=de\-DE, text\_direction=auto\] Java und Kotlin über Gradle ohne Android\-SDK, Go\-Pakete sowie JavaScript und TypeScript mit Vitest und Jest auf Linux testen\. 305 Anforderungen, sechs Fachbereiche, 235 Paketabnahmen und sieben Pläne prüfen\. Vergleiche v1\.5\.1 und übergib v1\.6\.0 auf dev und main\. |

text\_direction: auto

<a id="artifact-53502d5345432d30595333525741424530393143525751375737544552394d3948"></a>

## Beschlüsse für v1\.0\.7

text\_direction: auto

<a id="artifact-53502d5345432d30575733414335364a5438323556324735305a4e4d3457413245"></a>

### 01 · Nur die jüngste gültige Testzeit verwenden

text\_direction: auto

<a id="artifact-53502d424c4f434b2d30473645363633504e593953335343524b433350505648363248"></a>

**SP\-DEC\-12** · SP\-17\.14 · SP\-17\.15 · SP\-09\.06 · SP\-09\.07 · SP\-17\.02 · SP\-17\.03

Für jeden Test auf einem Runner zählt bei vergleichbarer Laufzeitumgebung **ausschließlich die jüngste gültige Laufzeitmessung**\. Sobald eine neue vollständige Messung vorliegt, ersetzt sie den bisherigen Planungswert sofort\.

Ältere Messungen haben für diese Prognose kein Gewicht\. Es gibt weder einen Mittelwert noch eine Glättung\. Eine Schätzung oder eine unvollständige Messung überschreibt die letzte gültige Messung nicht\. Die Aufbewahrung historischer Daten ist eine separate Frage\.

Ein vorzeitig fehlgeschlagener Test bleibt mit Ergebnis, Dauer und Fehlerursache im Laufprotokoll\. Seine verkürzte Dauer darf den letzten erfolgreichen Planungswert nicht ersetzen\. Bei verspäteter Zustellung zählt die Reihenfolge der Messungen auf dem Host\. Eine erneut zugestellte Messung zählt nur einmal\.

**Beispiel**&#10;Ein Test dauerte auf demselben Runner neunmal 1 s und zuletzt 61 s\. Für die nächste Planung gelten **61 s**\. Misst der nächste Lauf 4 s, gelten anschließend **4 s**\.

text\_direction: auto

<a id="artifact-53502d5345432d3650384738525452445238375642314d32565339423641465253"></a>

### 02 · Stabilen SHA\-256\-Schlüssel für die Laufzeithistorie verwenden

text\_direction: auto

<a id="artifact-53502d424c4f434b2d3542475852333752545339585742395459524341333546464d34"></a>

**SP\-DEC\-13** · SP\-17\.10 · SP\-17\.11 · SP\-17\.12 · SP\-17\.13 · SP\-09 · SP\-09\.04 · SP\-09\.08 · SP\-17\.04 · SP\-17\.06

ShardPacer ordnet Laufzeiten über Commits hinweg anhand des vollständigen Testnamens innerhalb derselben Codequelle und desselben Adapters zu\.

```
SHA-256(Repository-ID + Testadapter + vollständige Pytest-Node-ID)
```

Die drei Felder werden in dieser Reihenfolge eindeutig voneinander abgegrenzt\. Die Pytest\-Node\-ID enthält den relativen Dateipfad, gegebenenfalls die Klasse, den Testnamen und die Parameterkennung\.

- Stabile Repository\-ID · <code>specroad</code>
- Testadapter · <code>pytest</code>
- Vollständige Node\-ID · <code>tests/test_parser.py::TestParser::test_import[json]</code>

**Folge für die Planung**&#10;Bei unverändertem Schlüssel bleibt die jüngste vergleichbare Laufzeit auch nach Änderungen am Test\- oder Produktivcode gültig, bis eine neue Messung sie ersetzt\. Commit\-ID und vollständiges Dateimanifest gehen nicht in diesen Schlüssel ein\. Ein geänderter Pfad, Name oder Parameterbezeichner führt zu einem anderen Schlüssel\.

**Ausführung und Ergebniszuordnung**&#10;Der exakte Snapshot bleibt für die Ausführung und den Nachweis des getesteten Codes maßgeblich\. Jeder Batch führt seine Tests erneut aus\. Ein früheres Testergebnis erfüllt keinen neuen Auftrag\.

**Neue Laufzeithistorie ohne Übernahme alter Messdaten**

**Beim Umstieg beginnt die neue Laufzeithistorie leer\.** Es gibt keinen Import und keine nachträgliche Zuordnung von Messungen aus dem alten Verfahren\. Frühere Laufzeiten, Mittelwerte, Hostfaktoren und Lernstände bleiben bei Prognosen, Makespan\-Planung und Bündelung unberücksichtigt\. Auch eine verspätete Lieferung eines alten Versuchs darf diese Historie nicht füllen\. Vorhandene Ergebnisnachweise bleiben unberührt\.

Erst die ab der Umstellung neu gemessenen Laufzeiten werden gemäß 01 und 07 über weitere Batches und Commits hinweg wiederverwendet\. Der leere Start erfolgt genau einmal\. Ein Neustart oder ein späteres Update erhält die neuen Messungen\.

**Vergleichbare Laufzeitumgebung**

Für die Planung unterscheidet der Scheduler Test, Host und Vergleichskennung der Laufzeitumgebung\. Ein anderer Installationspfad, pfadabhängige Startskripte oder bedeutungslose Installationsmetadaten allein lösen keine neue Lernphase aus\. Für die Laufzeit relevante Unterschiede wie andere Interpreter, Plugins oder Abhängigkeiten bleiben unterscheidbar\. Die vollständige Prüfung des tatsächlichen Snapshots und der Ausführungsumgebung bleibt erhalten\.

**Abnahme bei der Umsetzung**

Mit einer gefüllten alten Datenbank starten\. Der erste neue Batch hat vor seinem Start null übernommene Laufzeiten\. Nach einer neuen gültigen Messung findet der nächste Batch diese auch bei einem neuen Commit und gleichwertiger Umgebung unter anderem Pfad wieder\. Ein Neustart behält genau diesen neuen Wert\. Eine tatsächlich inkompatible Umgebung verwendet ihn nicht\.

text\_direction: auto

<a id="artifact-53502d5345432d33335438413356324657393339384152374e4e3057474e374339"></a>

### 03 · Private Verzeichnisse eines Testversuchs mit 0700 anlegen

text\_direction: auto

<a id="artifact-53502d424c4f434b2d31343138325246335957394231394539395359484b4247305138"></a>

**SP\-DEC\-14** · SP\-07\.10

ShardPacer legt auf jedem Runner die privaten Verzeichnisse für temporäre Daten, Home und Cache bereits bei der Erstellung mit **<code>0700</code>** an\. Damit hat nur der Eigentümer Lese\-, Schreib\- und Zugriffsrechte\. Auch die Rechte des umgebenden Versuchsverzeichnisses sind zu prüfen\. Das systemweite <code>/tmp</code> und die Sicherheitsprüfungen von SpecRoad bleiben unverändert\.

**Grund**&#10;In zwei isolierten Vergleichen lehnte SpecRoad bei einem übergeordneten Verzeichnis mit <code>0775</code> das Schreiben von Cache und Statusdatei ab\. Mit <code>0700</code> gelangen beide Schreibvorgänge\.

**Abnahme bei der Umsetzung**

- Ein eigenständiger ShardPacer\-Test ohne SpecRoad\-Abhängigkeit prüft mit <code>umask 0002</code> und <code>umask 0022</code> die im isolierten Prozess sichtbaren Verzeichnisrechte\.
- In privaten Unterverzeichnissen Cache\-Daten und eine neue Statusdatei schreiben und wieder einlesen\. Prüfen, dass zwei gleichzeitig laufende Versuche ihre privaten Dateien gegenseitig nicht sehen können\.
- Die 17 Cache\- und 11 Fortschrittsfälle aus Runde 5 erneut prüfen und dokumentieren, welche Fehler die Änderung tatsächlich behebt\.

text\_direction: auto

<a id="artifact-53502d5345432d355837574d5632543631383454534e323859504e314b43344e57"></a>

### 04 · Den Monitor auf sortierbare Listen ohne Rahmen umstellen

text\_direction: auto

<a id="artifact-53502d424c4f434b2d3538584236453537444739344154563141514b38353233584d37"></a>

**SP\-DEC\-15** · SP\-13\.14 · SP\-13\.15 · SP\-13\.16 · SP\-13\.17 · SP\-13\.18 · SP\-13\.19 · SP\-13\.20 · SP\-13\.21 · SP\-13\.22 · SP\-13\.23 · SP\-13\.07

Tests und Runner erhalten jeweils eine eigene Hauptansicht\. Die Listen stehen im Mittelpunkt\. Alle bisherigen Informationen und Bedienfunktionen bleiben im Monitor erreichbar, bei wenig Platz über die Detailansicht oder durch Scrollen\.

**04\.1 · Hauptansichten und Navigation**

- **Batches** · Aufträge, Fortschritt, Wartegründe und voraussichtliches Ende vergleichen\. Prioritäten im laufenden Betrieb ändern\.
- **Tests** · Alle Tests des gewählten Batches als durchsuchbare, sortierbare Liste anzeigen und einzelne Versuche untersuchen\.
- **Runners** · Alle aktiven Rechner und ihre Ressourcen gleichzeitig vergleichen\.
- **History** · Fokuswechsel mit Zeitpunkt, bisherigem und neuem Batch sowie Auslöser nachvollziehen\.

Ein Klick auf den Titel oder <code>Tab</code> wechselt die Ansicht\. <code>t</code> und <code>r</code> öffnen direkt **Tests** und **Runners**\. Jede Ansicht behält Batch, Filter, Sortierung, Auswahl und Scrollposition\. <code>Enter</code> oder ein Klick auf die Zeile öffnet die Details\. <code>Esc</code> stellt die vorherige Auswahl und den Listenausschnitt wieder her\. Auch bei einer Live\-Umsortierung bleibt derselbe Test über seine Kennung ausgewählt\.

**04\.2 · Tests und Laufzeithistorie**

- **Eine Zeile pro Test\.** Wartende, laufende und abgeschlossene Tests erscheinen gemeinsam\. Gruppierung, erneute Versuche und Endkopien erhöhen die Testzahl nicht\.
- **Spalten\.** <code>Status</code>, <code>Test</code>, <code>Runner</code>, <code>Worker</code>, <code>Total</code> und <code>Elapsed</code> sind die Grundansicht\. Auf breiten Terminals kommen <code>Setup</code>, <code>Call</code>, <code>Teardown</code>, <code>Start</code> und <code>End</code> hinzu\. Wie beim SpecRoad\-Monitor lassen sich Gesamtzeit, Phasen oder beides anzeigen\. <code>Total</code> summiert die abgeschlossenen Pytest\-Phasen\. Verstrichene Zeit, unvollständige Messung und Prognose sind eindeutig gekennzeichnet\.
- **Sortieren über den gesamten Batch\.** Anfangs steht die längste gemessene Gesamtzeit oben\. Spaltenkopf oder Sortiermenü wählen die Spalte, erneute Wahl kehrt die Richtung um\. Ein Pfeil zeigt die Richtung\. Sortierbar sind alle genannten Spalten einschließlich der einzelnen Phasen\. Unbekannte Werte stehen in beiden Richtungen am Ende und erscheinen als <code>—</code>\. Bei Gleichstand entscheiden Name und Testkennung\. Erst nach Filterung und Sortierung werden Seiten gebildet\.
- **Suchen und filtern\.** Den vollständigen Namen einschließlich Parametern durchsuchen\. Nach Teiltext, Status, Runner und Mindestlaufzeit filtern\. Schnellfilter <code>Running</code>, <code>Failed</code> und <code>All</code> sowie Trefferzahl und Gesamtzahl anzeigen\.
- **Lernstand\.** Pro Batch die Gesamtzahl der Tests und die Anzahl mit exakter Historie für den aktuellen Snapshot ausweisen\. Getrennt zeigen, wie viele Tests auf eine vergleichbare Messung aus einem früheren Snapshot zurückgreifen\. In den Testdetails die bereits vermessenen Runner, fehlende Messungen und ungeklärte Zuordnungen unterscheiden\. Die Anzeige zählt nur die neue Messhistorie gemäß 02\. Gemäß 01 und 02 zählt je Runner und vergleichbarer Umgebung die jüngste gültige Messung zum stabilen Laufzeitschlüssel\.
- **Fehler und Details\.** Vollständige Kennung, Gruppe, Versuche, Start\- und Endzeit, Laufzeit, Prognose und Artefakte anzeigen\. Bei Fehlern die betroffene Pytest\-Phase und die Meldung aus dem Adapterbericht nennen\. Sofern vorhanden auch den betroffenen Untertest anzeigen\. Ein Fehler im <code>Teardown</code> bleibt nach erfolgreichem <code>Call</code> erkennbar\.
- **Bündel und Prozessstarts\.** Pro Worker die Position im laufenden Bündel und dessen tatsächliche Größe anzeigen, etwa <code>37 / 254</code>\. Pro Batch die tatsächlichen Pytest\-Starts und die durch automatische Bündelung vermiedenen Starts ausweisen\. Als Vergleich zählt je automatisch gebündeltem, tatsächlich gestartetem Test ein Einzelstart\. Ermittlung, Pflichtgruppen und <code>--single-session</code> getrennt halten\. Erneute Starts in der tatsächlichen Zahl mitzählen\.

**04\.3 · Runner und Datenbank**

Die Tabelle zeigt <code>Host</code>, <code>Status</code>, <code>Busy</code>, <code>Free</code>, <code>Limit</code>, <code>CPU</code>, <code>Available RAM</code>, <code>Free disk</code>, <code>Reserve</code> und die Aktualität der Daten\. Alle Messwerte sind sortierbar\. Der Steuerungsserver ist gekennzeichnet\. Entfernte Rechner lassen sich bei Bedarf einblenden\.

- Pro Runner die Laufzeiten der aktiven Tests und die Zeit seit dem letzten bestätigten Ergebnis getrennt anzeigen\. Die Details enthalten auch Kalibrierung, Cache, Vorpuffer, ausstehende Bestätigungen und konkrete Sperrgründe\.
- Pro Runner die letzte SSH\-Kapazitätsprüfung mit Messzeitpunkt, beobachteten Sitzungen je Verbindung, Richtwert und Status anzeigen\. Warnungen in Gold mit Text und Symbol kennzeichnen\. In den Details die in SQLite gespeicherten Ablehnungen im Betrieb und bei Prüfungen getrennt mit Anzahl und Zeit der letzten Ablehnung ausweisen\. Maßgeblich sind Entscheidungen 11 und 12\.
- Für Controller und Runner die Größe der SQLite\-Hauptdatei, die Größe des Schreibprotokolls \(WAL\) und die beim letzten regulären Checkpoint noch offenen Einträge getrennt ausweisen\. Messzeitpunkt und Zeit seit der letzten erfolgreichen Übernahme anzeigen\. Bei fehlender Messung steht <code>Unknown</code>\.
- Die Zähler aus den ohnehin stattfindenden passiven Checkpoints verwenden\. Der Monitor löst weder zusätzliche Schreibvorgänge noch erzwungene Checkpoints aus\. WAL\-Warnungen richten sich nach anhaltend fehlendem Fortschritt oder knappem Speicherplatz\. Eine große WAL\-Datei allein löst keine Warnung aus\.

**04\.4 · Aufbau ohne Rahmen**

1. **Kopfzeile\.** Links stehen **ShardPacer** und die vier Reiter\. Der aktive Reiter erscheint fett und blau unterstrichen\. Rechts stehen Uhrzeit und Datenfrische\. Darunter folgen der fokussierte Batch mit Kennung, Priorität und Restdauer sowie die kompakte Belegung der Hosts\.
2. **Tabelle\.** Außenrahmen, Kästen, Konturen und Ersatzlinien entfallen\. Feste Spaltenüberschriften auf leicht abgesetztem Hintergrund, bündige Spalten und sparsame Abstände gliedern die volle Breite\. Links ein Zeichen Abstand, zwischen Spalten mindestens zwei\. Zahlen sind rechtsbündig\. Bei Platzmangel zuerst optionale Spalten ausblenden\.
3. **Auswahl\.** Ein blauer Hintergrund über die ganze Zeile, der Zeiger <code>›</code> und ein fetter Name markieren die Auswahl\. Die Statusfarbe bleibt sichtbar\. Auch auf der ausgewählten Zeile bleiben Fehler rot und mit <code>×</code> markiert\.
4. **Befehlszeile\.** Eine Leerzeile oder ein Hintergrundwechsel trennt die Bereiche\. Unten stehen die aktuell verfügbaren Befehle mit farbigen Tasten und zurückhaltenden Beschriftungen\. Das Sortiermenü nutzt vorübergehend diesen Platz und markiert die Auswahl mit demselben Hintergrund und Zeiger wie die Liste\. Eingaben und Fehler bleiben sichtbar\.
5. **Details\.** Ein kurzer Pfad wie <code>Tests › test_import</code>, Überschriften, Abstand und eine gemeinsame Wertespalte ersetzen Innenrahmen\.

**04\.5 · Farben und Lesbarkeit**

Die Grundfläche ist dunkelblaugrau <code>#101824</code> oder fast weiß <code>#F8FAFD</code>\. Die Farbrollen gelten auch für Menüs, Suche, Überschriften, Tastenhilfe und Meldungen\.

- Fehler, offline, blockiert · Korallrot <code>#FF8585</code> · <code>#AB2137</code> · × Failed, Ursache und betroffener Wert
- Erfolg, bereit, bestätigt · Grün <code>#65DFA1</code> · <code>#14663D</code> · ✓ Passed, freier Runner, erfolgreiche Aktion
- Läuft, überträgt, wird geprüft · Cyan <code>#57D9EE</code> · <code>#006374</code> · ▶ Running, laufende Uhr, aktiver Fortschritt
- Zukünftig, geplant, geschätzt · Violett <code>#C4A2FF</code> · <code>#6938AA</code> · ◷ Scheduled, Startprognose, voraussichtliches Ende
- Warnung, knapp, verzögert · Gold <code>#FFCB68</code> · <code>#885000</code> · \! Low, veralteter Messwert, Wiederholung
- Abgebrochen, manuell pausiert · Orange <code>#FFA571</code> · <code>#9C4300</code> · ■ Cancelled, Pause mit Grund
- Navigation und Bedienung · Hellblau <code>#94C5FF</code> · <code>#174E96</code> · Aktiver Reiter, Tasten, Suchbegriff, Sortierpfeil
- Auswahl in Listen und Menüs · Hintergrund <code>#183453</code> · <code>#E1EEFF</code> · › Markierte Zeile mit fettem Namen und unveränderten Statusfarben
- Lesetext und wichtige Zahlen · Hellgrau <code>#E5EDF7</code> · <code>#182536</code> · Testnamen, Hostnamen, gemessene Werte
- Nebensache, inaktiv, übersprungen · Grau <code>#A7B5C9</code> · <code>#4F6075</code> · Einheiten, Zeitstempel, Hinweise und nicht verfügbare Befehle

Status immer durch Text und Symbol ergänzen\. Blinkende Elemente entfallen\. Passende Varianten für 16 und 256 Farben vorsehen\. Bei <code>--no-color</code>, <code>NO_COLOR</code> oder fehlender Farbunterstützung tragen Überschriften, Auswahlzeiger, Statuswort und Sortierpfeil die Orientierung\.

**04\.6 · Sprache und Einheiten**

Für alle Ansichten, Menüs und Meldungen gilt **Entscheidung 05 „Sprache und Einheiten“**\.

Der Monitor kennzeichnet eine unterschrittene Reserve auch dann, wenn die gerundeten Werte gleich aussehen\. Normale Belegung erscheint neutral, knappe Reserve gold und ein blockierter Start rot\. Hohe Auslastung allein gilt nicht als Fehler\.

**04\.7 · Live\-Aktualisierung und vollständige Bedienung**

Alle **500 ms** aktualisieren\. Beim ersten Öffnen eines großen Bestands darf die Anzeige in besonderen Fällen kurz länger brauchen\. Der laufende Takt bleibt bei 500 ms\. Nur Änderungen im sichtbaren Ausschnitt zeichnen\. Filter und Sortierung für denselben Datenstand wiederverwenden\. Flackern, Fokusverlust und eine vollständige Datenbankabfrage pro Bild vermeiden\.

Die folgende Prüfliste sichert den Funktionsumfang von v1\.0\.6\.

- Kopfzeile und Belegung · Name, fokussierter Batch samt Kennung, Datenstand beziehungsweise Versionszähler, Wartezeit ohne Fokus, jeder Host mit belegten und maximalen Plätzen, Status und Grund\.
- Batches · Kennung, Priorität, erledigte und gesamte Tests, laufende Versuche, belegte Plätze, offene und abgeschlossene Aufträge, nachlaufende Plätze, voraussichtliches Ende in Ortszeit und Restdauer oder konkreter Wartegrund\. Priorität live ändern, Eingabe bestätigen oder abbrechen, Rückmeldung und Fehler sehen\.
- Batches · Wartegründe · Fehlende Vergleichsdaten, unbekannte Laufzeit, höhere Priorität, Mindestfreiraum, kein bereiter Runner, ausstehender Snapshot, Zuteilung, Gruppenabbau, Pflichtartefakte, ungeklärte Platzfreigabe und ausstehende Prognose\. Auch neue oder unbekannte Gründe lesbar anzeigen\.
- History · Fokuswechsel mit Uhrzeit, bisheriger und neuer Batch\-ID sowie Auslöser\.
- Tests · Aktuelle Position und Gesamtzahl, vollständiger Selektor, alle bereits gemessenen Runner, noch ungeklärte Vergleichsidentität und fehlende Messungen unterscheidbar\.
- Tests · Details · Jeder Versuch mit Host, Worker oder ausstehendem Platz, Zweck, Zustand, Versuch\-ID oder Vorbereitung\. Weitere Versuche, Hinweis auf <code>batch attempts</code>, Gewinner\-ID und bei Endkopien Ursprung, verbliebene Originalzeit und Zeit auf dem Ziel\.
- Tests · Zeiten · Gemessen, unvollständig mit Untergrenze oder geschätzt\. Zu Schätzungen Referenzhost, Referenzdauer, Hostfaktor, Zahl der Vergleichstests und Untergrenze\. Genaue Rohwerte bleiben abrufbar\.
- Runners · Ressourcen · Mindestfreiraum, Paketgrenze, Vorpufferbudget, freie Disk, verfügbarer RAM, Arbeitsdaten\. Fehlende Messung, ausstehende Beobachtung oder Fehlergrund erkennbar\.
- Runners · Cache und Übertragung · Code\-Cache\-Größe, Treffer und Fehltreffer, übertragene und eingesparte SSH\-Daten, Verdrängungen, gebundene Snapshots, Bytecode\-Größe, Treffer, Fehltreffer und Neukompilierungen\. Vorpuffer frei, vollständig oder in Übertragung mit Größe und Batch\-ID\. Ergebnisse ohne Pflichtbestätigung mit Anzahl und Größe sowie optionale Ablage\.
- Datenbank auf dem Steuerungsserver und jedem Runner · Datenbank\- und WAL\-Größe getrennt, aktiv, pausiert oder inaktiv, Warteschlange, mittlere und maximale Schreibdauer, Sperren, Wiederholungen und Wartezeit\.
- Menüs und Tastatur · Wechsel zwischen Ansichten, Direktwahl, Pfeiltasten, seitenweises Blättern, Detail\-Scrolling, kontextabhängige Hilfe, Bestätigung, Fehler und Beenden\. Leere Listen und fehlende Daten ausdrücklich behandeln\.

**04\.8 · Abnahme bei der Umsetzung**

- Den alten und den neuen Monitor mit denselben gespeicherten Zuständen vergleichen\. Jeden Eintrag der Prüfliste in einer Ansicht oder ihren Details nachweisen\. Auf schmalen Terminals bleiben abgeschnittene Angaben per Scrollen oder <code>Enter</code> vollständig lesbar\.
- Mit mindestens 30\.000 Tests bei 80 × 24 und 140 × 40 Zeichen prüfen\. Bei 80 × 24 sind mindestens 16 einzeilige Einträge gleichzeitig lesbar\. Helle und dunkle Hintergründe, 16 und 256 Farben und den Betrieb ohne Farbe einbeziehen\.
- Einen frisch fehlgeschlagenen Test filtern, den längsten Test von der letzten Seite nach oben sortieren und den knappsten freien Plattenplatz finden\. Auswahl, Sortierung und Scrollposition bei Live\-Änderungen sowie nach <code>Enter</code> und <code>Esc</code> prüfen\.
- Normale, ausgewählte, fehlgeschlagene und geplante Zeilen, technische Fehler, Wartegründe, Teilmessungen, Endkopien und Leerzustände prüfen\. Die Palette ist rechnerisch auf Kontrast geprüft\. Die Lesbarkeit auf realen Terminals ist bei der Umsetzung zu bestätigen\.
- Unter deutscher Systemsprache die englischen Texte in allen Ansichten prüfen und mit CLI\-Hilfe und README abgleichen\. Die Batchdauer unter gleichen Bedingungen mit geöffnetem und geschlossenem Monitor vergleichen\.

text\_direction: auto

<a id="artifact-53502d5345432d345a414450424a4a4b51385352394630334a4845424151544b4a"></a>

### 05 · Sprache und Einheiten

text\_direction: auto

<a id="artifact-53502d424c4f434b2d37504857514b3936563939543256424d5a374138345836534634"></a>

**SP\-DEC\-16** · SP\-15\.26 · SP\-15\.27 · SP\-13\.13 · SP\-13\.08

- Der **Monitor**, die **gesamte CLI\-Hilfe** mit allen Befehlen, Unterbefehlen und Optionen sowie die **README** sind vollständig auf Englisch und verwenden einheitliche Begriffe\. Das gilt auch bei deutscher Systemsprache für Menüs, Details, Tastenhilfe, Filter, eigene Laufzeitmeldungen, Warnungen, Fehler und leere Ansichten\. Originalausgaben, fremde Fehlermeldungen, Testnamen, Pfade und Kennungen bleiben unverändert\. Die maschinenlesbaren Protokolle und JSON\-Schlüssel bleiben kompatibel\.
- Für **Speichergrößen** wählt ShardPacer automatisch die passende Einheit\. Plattenplatz und Reserve erscheinen dezimal in B, kB, MB, GB oder TB, etwa <code>3.31 GB</code> oder <code>10 GB</code>\. RAM und Vorpuffer erscheinen binär in B, KiB, MiB, GiB oder TiB, etwa <code>7.56 GiB</code>\. Für Datenbank, Cache, Übertragung und Artefakte gilt je Größenart ein einheitliches Einheitensystem\.
- **Zeitdauern** erscheinen automatisch in ns, µs, ms, s, min, h oder Tagen \(<code>d</code>\), etwa <code>932 ns</code>, <code>3.31 ms</code> und <code>1.42 min</code>\. Bei 1\.000 ns, 1\.000 µs, 1\.000 ms, 60 s, 60 min und 24 h wechselt die Anzeige zur nächsten Einheit\. Das gilt auch, wenn die Rundung die Schwelle erreicht\. So wird aus <code>59.999 s</code> ohne Doppelrundung <code>1 min</code>\. Start, Ende und ETA stehen in Ortszeit mit englischem Datums\- und Zeitformat\.
- Die Anzeige verwendet **höchstens zwei Nachkommastellen**, einen Dezimalpunkt, keine überflüssigen Endnullen und ein Leerzeichen vor der Einheit\. Die Präzisionsregel gilt auch für Prozentwerte und Hostfaktoren\. Nullwerte erscheinen als <code>0 s</code> oder <code>0 B</code>\. Fehlende Werte bleiben von null unterscheidbar\.
- Für **Berechnungen, Sortierung und Grenzwertprüfungen** verwendet ShardPacer immer die exakten Rohwerte in Bytes und Nanosekunden\. Nur die Anzeige rundet\. Die Rohwerte bleiben in den Details und in JSON verfügbar\.

text\_direction: auto

<a id="artifact-53502d5345432d35323230574341533552383848564b50374b304e474642334150"></a>

### 06 · Wiederholtes Laden der vollständigen Testliste beseitigen

text\_direction: auto

<a id="artifact-53502d424c4f434b2d354b47534a433331313238333656374633384e54313842535747"></a>

**SP\-DEC\-17** · SP\-10\.10

Bei der Zuteilung einer Ausführungseinheit liest und dekodiert der Controller nur die dafür benötigten Batchdaten und die ausgewählten Tests\. Die vollständige Testliste bleibt dauerhaft in SQLite gespeichert\. Wo der Controller sie vollständig benötigt, kann er sie einmalig laden und im RAM wiederverwenden\. Vor jeder Startfreigabe prüft er weiterhin die aktuelle Priorität, den Fokus, den Abbruchstatus und die Verfügbarkeit des Workers\.

**Grund\.** Im fünften Dauerlauf umfasste die Testliste 4\.087\.882 Bytes für 30\.899 Tests\. Ein vollständiges Dekodieren pro Einzelzuteilung würde rechnerisch 126,31 GB verarbeiten\. Wie viel davon die Festplatte liest, hängt vom Cache ab\.

**Abnahme bei der Umsetzung**

- Bei einem Batch mit mindestens 30\.000 Tests nachweisen, dass die Zuteilung einzelner Tests die vollständige Auswahl weder aus SQLite abruft noch erneut aus JSON dekodiert\.
- Bei identischem Testbestand vor und nach der Änderung die Zuteilungszeiten und die gesamte Batchdauer vergleichen\. Die Wirkung einer live geänderten Priorität, eines Abbruchs und eines Controller\-Neustarts prüfen\.

text\_direction: auto

<a id="artifact-53502d5345432d3233463638484136325138384356325438334d4534474d48334e"></a>

### 07 · Ab der ersten gültigen Messung in die Makespan\-Planung aufnehmen

text\_direction: auto

<a id="artifact-53502d424c4f434b2d34324558563530465950385954394e57564446464e4b44303436"></a>

**SP\-DEC\-18** · SP\-10\.11 · SP\-09\.09 · SP\-09\.03

**Eine einzige gültige Laufzeit auf einem Host genügt\.** Sobald sie für einen Test vorliegt, berücksichtigt der Scheduler diesen Test bei der Makespan\-Planung\. Fehlende Messungen auf weiteren Hosts und ein noch laufender Lernprozess dürfen die Aufnahme weder verzögern noch rückgängig machen\. Das gilt auch, wenn ein neuer Runner hinzukommt\.

**Laufzeiten je Host**

- ShardPacer ermittelt und speichert die Laufzeit jedes Tests auf allen geeigneten Runner\-Hosts getrennt\. Für jede Kombination aus Test, Host und vergleichbarer Umgebung zählt gemäß den Entscheidungen 01 und 02 ausschließlich die jüngste gültige Messung\.
- Ein neuer Messwert ersetzt sofort den Planungswert auf genau diesem Host\. Die Werte der anderen Hosts bleiben erhalten\. Ältere Laufzeiten desselben Tests gehen weder direkt noch über Mittelwerte in die Prognose ein\.
- Fehlt auf einem Zielhost ein eigener Messwert, kann der Scheduler eine vorhandene Messung mit einem verfügbaren Hostfaktor umrechnen\. Die Schätzung bleibt als solche gekennzeichnet\. Fehlt auch der Hostfaktor, verwendet der Scheduler vorläufig die jüngste gültige vergleichbare Laufzeit eines anderen Hosts unverändert als Schätzung\. Die eigene Messung auf dem Zielhost bleibt offen\.

Vollständig unbekannte Tests dürfen bekannte lange Tests nicht allein wegen ihrer fehlenden Messwerte hinter die gesamte Lernwarteschlange verdrängen\. Der Scheduler berücksichtigt planbare Arbeit bereits bei der ersten Zuteilung\. Die Batch\-Priorität bleibt maßgeblich\.

**Lernen im regulären Betrieb**

Bei weiteren Batches bevorzugt ShardPacer geeignete Runner, auf denen der Messwert noch fehlt\. So vervollständigt sich die Laufzeithistorie während der regulären Ausführung\. Allein zum Lernen wird ein Test innerhalb desselben Batches kein zusätzliches Mal gestartet\.

**Abnahme bei der Umsetzung**

Bei vier geeigneten Hosts genügt die erste Messung von 60 s auf Host A für die Aufnahme in den Makespan\-Plan\. Misst Host B später 40 s und Host A anschließend 55 s, plant ShardPacer mit 55 s auf A und 40 s auf B\. Die offenen Messungen auf C und D werden über weitere Batches nachgeholt\. Der Test bleibt durchgehend in der Makespan\-Planung\.

text\_direction: auto

<a id="artifact-53502d5345432d32444259394846384154394a54564d4432563250475352443639"></a>

### 08 · Tests mit bekannter Laufzeit standardmäßig automatisch bündeln

text\_direction: auto

<a id="artifact-53502d424c4f434b2d3444583059394a584244384733564d374251564b4b52574b4833"></a>

**SP\-DEC\-19** · SP\-15\.24 · SP\-10\.12 · SP\-10\.13 · SP\-03\.23 · SP\-03\.24

Die Makespan\-Planung verteilt die unabhängigen Tests zunächst einzeln auf die Worker\. Sobald für einen Test auf mindestens einem Host eine gültige Laufzeit vorliegt, kommt er gemäß Entscheidung 07 für die automatische Bündelung infrage\. Das gilt auch während des Lernens auf weiteren Hosts und bei mehreren gleichzeitig verfügbaren Workern\.

**Größenwahl unmittelbar vor dem Start**

Die Obergrenze beträgt standardmäßig **1\.000 Tests pro Bündel**\. Jede ganzzahlige Größe von einem Test bis zur eingestellten Obergrenze ist zulässig\. Der Richtwert für die prognostizierte reine Testlaufzeit beträgt standardmäßig **30 Sekunden pro Bündel**\. Beide Werte sind unabhängig voneinander einstellbar\. Eine Obergrenze von **1** schaltet die automatische Bündelung ab\. Ausdrücklich vorgegebene gemeinsame Aufrufe bleiben erhalten\.

1. Der Scheduler addiert in der geplanten Reihenfolge die prognostizierten Laufzeiten der nächsten gemeinsam ausführbaren Tests dieses Workers\. Maßgeblich sind die Werte für den Zielhost gemäß Entscheidung 07\. Vorbereitung, Python\-Start, Testermittlung und Übertragung zählen nicht zur Summe\.
2. Er nimmt so viele aufeinanderfolgende Tests auf, wie innerhalb der eingestellten Testzahl und des Zeitrichtwerts Platz haben\. Der Worker wartet nie auf weitere Tests, um ein Bündel zu füllen\.
3. Passt kein zweiter Test ins Bündel oder überschreitet bereits der erste den Zeitrichtwert, startet der erste einzeln\. Tests ohne gültige Messung laufen standardmäßig einzeln\. Die Diensteinstellung <code>bundle_unmeasured_parameters</code> aus SP\-10\.14 erlaubt ab v1\.2\.1 Erstlaufbündel für Parameter derselben Funktion\. Der Zeitrichtwert steuert nur die Bündelbildung\. Eine längere tatsächliche Laufzeit löst keinen Abbruch aus\.

**Während der Ausführung** zählt die tatsächlich aufgelaufene reine Testzeit\. Sobald der Richtwert erreicht oder überschritten ist, endet das automatische Bündel an der nächsten sicheren Testgrenze\. Der Scheduler plant den noch nicht begonnenen Rest erneut ein\. Laufende Tests und zwingend gemeinsame Gruppen dürfen fertig werden\.

Für die Abschlussprognose fallen gemeinsame Kosten für Python\-Start, Vorbereitung und Testermittlung nur einmal je tatsächlichem Aufruf an\. Die einzeln gemessenen Testzeiten bleiben davon getrennt\.

**Ausführung**

Ein Worker führt die Tests eines Bündels in einem gemeinsamen Pytest\-Aufruf aus\. Ein Bündel gehört zu genau einem Batch, einem Snapshot und einer passenden Laufzeitumgebung\. Es kann mehrere Transportblöcke umfassen\. Ausdrücklich vorgegebene Gruppen und <code>--single-session</code> behalten ihren gemeinsamen Aufruf unabhängig von den Grenzen der automatischen Bündelung\.

Gewöhnliche Pytest\-Tests gelten grundsätzlich als gemeinsam ausführbar\. Allein das Vorhandensein von Fixtures, Plugins, Parametrisierungen oder einer <code>conftest.py</code> schließt sie nicht aus\. Innerhalb des Bündels gelten die regulären Pytest\-Regeln\. Bekannte Unverträglichkeiten und ausdrücklich verlangte Einzelprozessisolation haben Vorrang\. Status, Laufzeit, Ergebnis, Artefakte und Bestätigung bleiben jedem Test einzeln zugeordnet\.

An sicheren Testgrenzen prüft der Scheduler die aktuelle Priorität und die Freigabe des nächsten Tests\. Noch nicht begonnene Tests dürfen nach eindeutiger Rücknahme der bisherigen Zuteilung umverteilt werden\. Bereits bestätigte Ergebnisse bleiben erhalten\.

**Beispiele für die Abnahme**

Bei ausreichend vielen passenden Tests auf einem Worker gilt folgende Auswahl\.

- Bei 30 s Zielzeit und höchstens 1\.000 Tests ergeben 10 s pro Test ein Bündel mit 3 Tests und 30 s Gesamtzeit\.
- Bei 30 s Zielzeit und höchstens 1\.000 Tests ergeben 100 ms pro Test ein Bündel mit 300 Tests und 30 s Gesamtzeit\.
- Bei 30 s Zielzeit und höchstens 1\.000 Tests ergeben 20 ms pro Test ein Bündel mit 1\.000 Tests und 20 s Gesamtzeit\.
- Bei 30 s Zielzeit und höchstens 175 Tests ergeben 100 ms pro Test ein Bündel mit 175 Tests und 17,5 s Gesamtzeit\.
- Bei 60 s Zielzeit und höchstens 1\.000 Tests ergeben 100 ms pro Test ein Bündel mit 600 Tests und 60 s Gesamtzeit\.
- Bei 30 s Zielzeit und höchstens 1 Tests ergeben 20 ms pro Test ein Bündel mit 1 Tests und 0,02 s Gesamtzeit\.

Bei einem geplanten Bündel aus sechs Tests zu je 5 s dauern die ersten beiden tatsächlich 18 s und 14 s\. Nach dem zweiten Test werden an der sicheren Grenze die vier offenen Tests neu eingeplant\. Die ersten beiden Ergebnisse bleiben erhalten\.

text\_direction: auto

<a id="artifact-53502d5345432d3650374547575954523339354b534a4439575057564a52373643"></a>

### 09 · Große Artefaktzuordnungen über eine Datei übergeben

text\_direction: auto

<a id="artifact-53502d424c4f434b2d3134334234534a344e4539325042545036415930344346385438"></a>

**SP\-DEC\-20** · SP\-07\.11

Der Runner legt die Zuordnung der Testnamen zu den Artefaktverzeichnissen als private JSON\-Datei je Aufruf an und bindet sie schreibgeschützt in die Testumgebung ein\. Der Pytest\-Adapter erhält nur den Pfad\. Die Zuordnung wird vor dem Start geprüft und bleibt während des Aufrufs unverändert\. Die bestehende Übergabe der Testauswahl per Datei dient als Vorlage\.

**Grund und Abnahme**

Mit je 1\.000 kurzen Testnamen aus Runde 5 scheiterten neun von neun isolierten Bubblewrap\-Starts bei Übergabe der gesamten Zuordnung als einzelnes Argument mit <code>E2BIG</code>\. Über die Datei gelangen alle neun Starts\. Bei der Umsetzung mit echtem Pytest, langen parametrisierten Namen und 1\.000 getrennten Artefaktverzeichnissen die vollständige Zuordnung und Bereinigung prüfen\.

text\_direction: auto

<a id="artifact-53502d5345432d374e423243474859385239504641463448593130343053383841"></a>

### 10 · Unveränderliches Dateimanifest im Speicher teilen

text\_direction: auto

<a id="artifact-53502d424c4f434b2d3739464a51485148393339374538523834593031354636414a43"></a>

**SP\-DEC\-21** · SP\-06\.09

Controller und Runner halten innerhalb ihres jeweiligen Prozesses das geprüfte Manifest eines Snapshots gemeinsam im Speicher, beispielsweise über Rust <code>Arc</code>\. Einzelne Tests, Startfreigaben und deren Kopien referenzieren es\. Den gemeinsamen Teil der Identitätsberechnung einmal vorbereiten und für die einzelnen Tests wiederverwenden\. Der exakte Snapshotnachweis bleibt erhalten\.

**Abnahme bei der Umsetzung**

Bündel mit 1, 100 und 1\.000 Tests auf demselben großen Snapshot vergleichen\. Die vollständige Dateiliste wird pro Prozess und verwendetem Snapshot einmal bereitgestellt\. Mit der Zahl der Tests wachsen die individuellen Daten und Referenzen\. Spitzenverbrauch und Startzeit messen sowie Identitäten und Nachweise mit der bisherigen Berechnung vergleichen\.

text\_direction: auto

<a id="artifact-53502d5345432d3332324b353942345731384e5a394e435631364b31484a30564e"></a>

### 11 · SSH\-Sitzungskapazität automatisch prüfen und warnen

text\_direction: auto

<a id="artifact-53502d424c4f434b2d3639363031515936303038414841364552534654313044474d54"></a>

**SP\-DEC\-22** · SP\-02\.18 · SP\-02\.19 · SP\-02\.20

ShardPacer prüft für jeden per SSH angebundenen Runner, wie viele Sitzungen sich gleichzeitig über dieselbe authentifizierte Verbindung nutzen lassen\. Der Richtwert für die Prüfung beträgt **2 × konfiguriertes Worker\-Limit \+ 4 Sitzungen**\. Die vier zusätzlichen Sitzungen sind Reserve für Steuerung, Übertragung und Bestätigung\. Der Wert dient der Diagnose\. Die Workerzahl bleibt davon unabhängig\.

**Auslöser und Ablauf**

- Die Prüfung läuft beim Serverstart je registriertem aktivem Runner, beim Hinzufügen eines Runners, bei jeder Erhöhung seines Worker\-Limits und auf ausdrücklichen Aufruf von <code>shardpacer runner check HOST</code>\. Automatische Prüfungen laufen im Hintergrund\. Manuelle Prüfungen geben das Ergebnis im CLI aus\.
- Die Prüfung braucht kein sudo und keine Leserechte an der SSH\-Serverkonfiguration\. ShardPacer verwendet den registrierten Zugang mit unveränderter Hostschlüsselprüfung\. Er öffnet auf einer eigenen, kurzlebigen Verbindung schrittweise parallele Sitzungen bis zum Richtwert\. Die Steuersitzung zählt mit\. Über <code>SSH_CONNECTION</code> erkennt er, ob die Sitzungen dieselbe Verbindung nutzen\. Eine Ausweichverbindung erhöht die gemessene Kapazität der ursprünglichen Verbindung nicht\.
- Sobald der Richtwert erreicht ist, eine weitere Sitzung abgelehnt wird oder die Prüfung nicht mehr eindeutig möglich ist, endet die Messung\. Die Prüfung ist zeitlich begrenzt\. Alle Prüfsitzungen werden auch bei Abbruch und Fehler geschlossen\. Pro Runner läuft höchstens eine Prüfung gleichzeitig\. Bei geänderten Einstellungen zählt nur ein dazu passendes Ergebnis\.
- Serverstart, reguläre Zuteilungen und laufende Tests warten nicht auf die Prüfung\. ShardPacer verändert weder die SSH\-Konfiguration noch die Workerzahl\. Eine Kapazitätswarnung sperrt keinen sonst einsatzbereiten Runner\. Eine fehlgeschlagene Authentifizierung oder ein falscher Hostschlüssel bleibt ein eigenständiger Fehler\.

**Anzeige und Warnung**

- Richtwert erreicht · <code>OK</code> und die nachgewiesene Untergrenze, etwa <code>At least 36</code>\.
- Vor Erreichen des Richtwerts bestätigt abgewiesen · <code>Warning</code> mit Runner, beobachteter Kapazität, Worker\-Limit, Richtwert und Empfehlung für <code>MaxSessions</code>\.
- Prüfung nicht möglich oder Ursache unklar · <code>Unknown</code> mit Grund\. Ein Timeout allein belegt kein zu niedriges Sitzungslimit\.

Die Warnung erscheint auf Englisch im Serverprotokoll, in der Monitoransicht **Runners** und bei <code>runner check</code>\. Sie beschreibt die beobachtete Kapazität\. Der genaue konfigurierte Wert kann unbekannt bleiben\. Für die bisherigen Runner ist <code>MaxSessions 64</code> eine Empfehlung\. Bei höherem Bedarf muss die Empfehlung mindestens den Richtwert abdecken\. Eine erfolgreiche Folgeprüfung hebt die Kapazitätswarnung auf\. Die gespeicherten Zähler bleiben erhalten\.

**Beispiel für 16 Worker**

```
WARNING  runner-a  SSH session capacity below recommendation
Observed on one connection   10 sessions
Recommended minimum          36 sessions
Configured workers           16
Additional connections may slow down test starts.
Suggested SSH server setting: MaxSessions 64
```

text\_direction: auto

<a id="artifact-53502d5345432d34573245445052315958384b36564e36435752484a3839324159"></a>

### 12 · Abgewiesene SSH\-Sitzungen in SQLite protokollieren

text\_direction: auto

<a id="artifact-53502d424c4f434b2d314d424b5637424a503439505854445233564644394d38355053"></a>

**SP\-DEC\-23** · SP\-02\.21 · SP\-02\.22 · SP\-02\.23 · SP\-15\.25

Der Controller zählt **jede bestätigte Ablehnung einer SSH\-Sitzungsanfrage** im normalen Betrieb und bei der Kapazitätsprüfung\. Eine erfolgreiche Ausweichanmeldung ändert nichts an der vorausgegangenen Ablehnung\. Dieselbe Ablehnung zählt über mehrere Fehlermeldungen oder eine wiederholte Übermittlung hinweg genau einmal\. Eine neue, tatsächlich erneut abgewiesene Anfrage zählt erneut\. Eine zusätzliche Verbindung allein, ein Anmeldefehler, ein Timeout oder ein Verbindungsabbruch gilt nicht als bestätigte Sitzungsablehnung\.

- In der SQLite\-Datenbank des Controllers je Runner und Herkunft \(<code>runtime</code> oder <code>probe</code>\) Anzahl sowie Zeitpunkt der ersten und letzten Ablehnung in UTC speichern\. Reguläre Ablehnungen nach Batch\-ID aufschlüsseln, soweit eindeutig zuordenbar\. Fälle ohne eindeutigen Batch bleiben beim Runner gesondert sichtbar\. Prüfungen sind keinem Batch zugeordnet\. Die Betriebsstatistik enthält ausschließlich <code>runtime</code>\.
- Mehrere Ereignisse über den vorhandenen Schreibthread zusammengefasst speichern\. Zähleraktualisierungen bei Wiederholung gegen Doppelzählung sichern\. Bei Schreibproblemen ausstehende Änderungen für den erneuten Versuch vorhalten und den Rückstand sichtbar machen\. Beim geordneten Beenden ausstehende Zähler sichern\. Bereits gespeicherte Werte überstehen Neustarts\.
- Für die Zählung genügen zusammengefasste Datensätze\. Keine vollständigen SSH\-Protokolle, Netzwerkadressen oder Zugangsdaten dafür speichern\. Keine gesonderte synchrone Transaktion pro Ablehnung\. Die dauerhafte Ergebnisbestätigung und die Startfreigabe eines Tests hängen nicht vom Statistikschreiben ab\.
- Die Runner\-Details und <code>runner check</code> zeigen die Zähler getrennt an\. Wiederholte Warnungen im Protokoll zusammenfassen\. Die Anzahl der Ablehnungen bleibt dabei vollständig\. Auch bei erfolgreicher Startprüfung zählen spätere Ablehnungen unter Last\.

**Gemeinsame Abnahme für 11 und 12**

- Bei 16 Workern und zehn nutzbaren Sitzungen auf einer Verbindung erscheint eine Warnung mit Richtwert 36\. Der erste bestätigte Fehlschlag während der Prüfung erhöht nur den Prüfungszähler\. Bei 36 gleichzeitig nutzbaren Sitzungen lautet die Anzeige mindestens 36\. Ein nicht erreichbarer Prüfendpunkt liefert <code>Unknown</code>\.
- Die vier Auslöser einzeln prüfen\. Eine verzögerte Prüfung darf weder den Serverstart noch einen regulären Teststart aufhalten\. Anschließend dürfen keine Prüfsitzungen übrig sein\.
- Im regulären Betrieb sieben bestätigte Ablehnungen mit sieben erfolgreichen Ausweichanmeldungen erzeugen\. Nach erneuter Übermittlung derselben Zählwerte und Neustart bleiben genau sieben Betriebsablehnungen und die gesondert gezählte Prüfablehnung erhalten\. Einen anderen Runner und einen zweiten Batch auf korrekte Trennung prüfen\.
- Bei vorübergehender Schreibsperre die Zählwerte nach Freigabe genau einmal nachtragen\. Prüfen, dass ein reiner Verbindungsfehler beide Zähler unverändert lässt\.

text\_direction: auto

<a id="artifact-53502d5345432d333036314b463741365839515342455a39434339305735504753"></a>

### 13 · SQLite\-Schreibvorgänge verkürzen und das WAL im Leerlauf verkleinern

text\_direction: auto

<a id="artifact-53502d424c4f434b2d3150563538434230333938395256343531304232333438533146"></a>

**SP\-DEC\-24** · SP\-02\.14 · SP\-02\.15 · SP\-02\.16 · SP\-11\.10 · SP\-02\.17

Die folgenden drei Änderungen werden getrennt geprüft\. Die dauerhafte Ergebnisbestätigung, die Aufbewahrung der Ergebnisse und die Entscheidung 02 zum einmaligen Start mit leerer Laufzeithistorie bleiben erhalten\.

**13\.1 · Kompakte Startdaten bei Pytest\-Meldungen**

In <code>src/controller/failfast.rs</code> verwendet <code>Store::boundary</code> innerhalb seiner Schreibtransaktion für die Zuordnung einer neuen Meldung den vorhandenen kompakten Startdatensatz <code>attempts.start</code>\. Die Verknüpfung über <code>runner_parts</code> mit <code>leader</code> und <code>attempt</code> sowie die Prüfung von Versuchsschlüssel und Selektor bleiben bestehen\. Das vollständige Manifest wird an dieser Stelle nicht rekonstruiert\. Für Identitätsprüfung, Export und die vorgelagerte Abfrage der Originalausführung einer Beschleunigungskopie bleibt der vollständige Nachweis erhalten\.

**13\.2 · Korrigierte SQLite\-Version mitliefern**

ShardPacer liefert mit <code>rusqlite</code> eine korrigierte, eingebundene SQLite\-Version **ab 3\.51\.3** aus\. Vor der Freigabe die tatsächlich verlinkte Version nachweisen, Lizenzunterlagen aktualisieren und die Kompatibilität an einer privaten Kopie einer vorhandenen Datenbank prüfen\. Das Update erfolgt vor Auslieferung der automatischen WAL\-Pflege\. SQLite beschreibt den behobenen WAL\-Fehler unter https://www\.sqlite\.org/wal\.html\#the\_wal\_reset\_bug\.

**13\.3 · Einmalige WAL\-Pflege im Leerlauf**

- Beim ersten Eintritt in den Leerlauf nach dem Serverstart und nach jeder Arbeitsphase prüft der Controller die Größe des SQLite\-Schreibprotokolls \(WAL\)\. **Mehr als 8 MiB** lösen höchstens einen Verkleinerungsversuch je Leerlaufphase aus\. Der Wert ist keine Größenbegrenzung für den laufenden Betrieb\.
- Den vorhandenen Schreibthread und dieselbe Schreibverbindung außerhalb einer Transaktion nutzen\. Vorher mit der bestehenden Leerlaufprüfung sicherstellen, dass keine offenen Batches, aktiven Belegungen, Ermittlungen, Kalibrierungen, ausstehenden Ergebnislieferungen oder wartenden Schreibaufträge vorliegen\. Neue Arbeit hat vor Beginn der Wartung Vorrang\.
- Für <code>PRAGMA wal_checkpoint(TRUNCATE)</code> die Wartezeit auf Sperren auf null setzen und auf jedem Rückweg die normale Sperrbehandlung wiederherstellen\. Bei <code>BUSY</code> erst im nächsten Leerlauf erneut versuchen\. Andere Fehler mit Ursache melden\. Ergebnis, Dauer und Größe vor und nach dem Versuch erfassen\. Das Erfassen der Messwerte darf keine weitere Wartungsschleife auslösen\.
- Lesezugriffe kurz halten und bei regulären Checkpoints den Rückstand erfassen\. Der Monitor liest den verfügbaren Stand\. Er löst keinen Checkpoint aus\. Die Wartung verkleinert das Schreibprotokoll, ohne Verlaufsdaten zu löschen\. Kein automatisches <code>VACUUM</code>, kein manuelles Löschen der WAL\-Datei und kein periodischer Wartungstimer\.
- Ein einziger Schreiber, <code>synchronous=FULL</code>, bis zu 32 bereits bereitliegende Ergebnislieferungen je Sammeltransaktion und die getrennte Speicherung des bestätigten Zeitpunkts bleiben erhalten\. Auf zusätzliche Ergebnisse zum Füllen einer Gruppe wird nicht gewartet\.

**Abnahme bei der Umsetzung**

1. Vollständige und kompakte Abfrage für Einzeltests, Pflichtgruppen, Parameter, Lernversuche und Endkopien vergleichen\. Prioritätswechsel, Abbruch, Fail\-fast, falsche Zuordnung, Wiederzustellung und Neustart müssen dieselben Entscheidungen und Nachweise liefern\. AK\-110 beibehalten\. Die kompakte Variante muss bei großem Manifest schneller sein\. Vergleiche für gleiche Batches und P99\-Startlatenz gemäß SP\-18\.02 dürfen außerhalb der zuvor gemessenen Wiederholstreuung keine Verschlechterung zeigen\.
2. Bestehende Datenbank nach dem Bibliothekswechsel öffnen, schreiben, neu starten und auf Integrität sowie Erhalt aller bestätigten Ergebnisse prüfen\.
3. Bei laufendem Batch und bei höchstens 8 MiB WAL keine Wartung starten\. Mit aktivem Leser den einmaligen Abbruch bei Sperre und die wiederhergestellte Sperrbehandlung prüfen\. Nach Freigabe im nächsten Leerlauf ohne weitere Schreibvorgänge 0 B WAL nachweisen\. Die Verzögerung einer während der Wartung neu eintreffenden Anfrage messen\.

text\_direction: auto

<a id="artifact-53502d5345432d3252334b39583630414e53414b5738415647344b594a4a455656"></a>

## Geschwindigkeit von der Einreichung bis zum letzten Ergebnis

text\_direction: auto

<a id="artifact-53502d424c4f434b2d30574a454550474a4e52364a37434d584b43524e314644573135"></a>

Entscheidend ist die verstrichene Zeit vom Eingang des Auftrags bis zur dauerhaften Bestätigung des letzten Pflichtresultats mit seinen Artefakten\. Bei gleicher Korrektheit darf der Dienst mehr RAM nutzen, wenn dadurch der Batch früher fertig wird\. Er misst auch, wie schnell er einen bekannten freien Slot mit bereits startbarer Arbeit versorgt\. Beide Zeiten bestimmen, ob sich eine Änderung im Betrieb lohnt\. \(SP\-18 · SP\-18\.01 · SP\-18\.02\)

Der Rust\-Scheduler erstellt den ersten Plan selbst mit hostbewusstem Greedy\. Während eine Hintergrundrunde einzelne ungestartete Aufgaben verschiebt oder tauscht, können Worker sofort aus dem gültigen Plan starten\. Vorbereitete Warteschlangen, Laufzeitschätzungen im RAM und der eigene SQLite\-Schreibthread halten die Wege zur Startfreigabe kurz\. Die Suche nach aktiven Plätzen und offenen Wiederaufnahmen überspringt abgeschlossene Vorgänge\. \(SP\-10\.02 · SP\-10\.04 · SP\-10\.08 · SP\-10\.09 · SP\-17\.05 · SP\-02\.12\)

Der Monitor erhält seine Ansicht vom laufenden Linux\-Dienst über einen lokalen Unix\-Socket\. Änderungen erscheinen beim mitlesenden Client im 500\-ms\-Takt\. Ohne Abruf ruht die laufende Aufbereitung\. Nach einer Pause aktualisiert der Dienst einen veralteten Stand sofort beim nächsten Abruf\. Die Kommandozeile, das Zeichnen im Terminal und die Entwicklungswerkzeuge liegen außerhalb der Zuteilung\. Die Dateiprüfung läuft direkt im SSH\-Datenstrom\. \(SP\-02\.13 · SP\-13\.09 · SP\-13\.10 · SP\-13\.11 · SP\-04\.08 · SP\-18\.03\)

Die Vorabmessungen aus Phase 0 vom 9\. Dezember 2026 begründen diese Auswahl\. Sie trennen modellierte Planqualität, tatsächliche Batchdauer, SQLite\-Schreibpfad, Monitor\-Statuskanal und Dateitransfer\. Die Abnahme verwendet den implementierten Dienst und seine echten Adapter\.

text\_direction: auto

<a id="artifact-53502d5345432d3730434639334243383331534746425a314e424d47424a4e4e36"></a>

## Release\-Build und Lizenzunterlagen

text\_direction: auto

<a id="artifact-53502d424c4f434b2d36473942414b365631434a38374732355735515134524a303534"></a>

**Vorgabe für Linux\.** Der reguläre Build von ShardPacer verwendet <code>cargo build --locked --release</code>\. Optimierungsstufe 3 richtet den Build auf Ausführungsgeschwindigkeit aus\. ThinLTO optimiert über Crate\-Grenzen hinweg\. 16 Codegen\-Einheiten erlauben parallele Compilerarbeit innerhalb einer Crate\. Das Profil ist der gewählte Kompromiss zwischen Laufzeit und Bauzeit\. Gemessen werden die tatsächliche Batchdauer und die Startlatenz des ausgelieferten Programms\. \(SP\-18\.04 · SP\-18\.02\)

```
[profile.release]
opt-level = 3
lto = "thin"
codegen-units = 16
incremental = false

[profile.release-max]
inherits = "release"
lto = "fat"
codegen-units = 1
```

**Freiwilliger stärker optimierter Eigenbau\.** Mit <code>cargo build --locked --profile release-max</code> kann der Nutzer FatLTO und eine Codegen\-Einheit je Crate wählen\. Das kann die Bauzeit verlängern\. Dieses Profil ist zunächst ungetestet\. Ein Laufzeitgewinn am Produkt ist offen\. Beide Profile verwenden die portable CPU\-Basis ihres Linux\-Ziels\. Wer für einen bestimmten Rechner ausdrücklich target\-cpu=native wählt, bindet diesen Eigenbau an dessen CPU\-Merkmale\. Die Einstellungen gelten den ShardPacer\-Binärdateien\. Ein eingereichtes Test\- oder Buildprojekt behält seine eigenen Compileroptionen\. \(SP\-18\.05 · SP\-18\.06\)

**Veröffentlichung auf GitHub\.** Ein Release\-Worker in GitHub Actions bereitet für den jeweiligen Git\-Tag die auszuliefernden Pakete und die zugehörigen Lizenzunterlagen als Release\-Anhänge vor\. Er berücksichtigt die tatsächlich enthaltenen Komponenten, Versionen, Features und gewählten Lizenzvarianten\. Lizenzvolltexte sowie erforderliche Urheber\- und NOTICE\-Hinweise sind für die Empfänger mit der Version abrufbar\. Ein gesonderter Quellcode\-Anhang entsteht genau dann, wenn für einen enthaltenen Bestandteil eine Pflicht zur Bereitstellung von Quellen besteht\. Er enthält den von dieser Pflicht erfassten Stand, einschließlich erforderlicher lokaler Änderungen und Bauanweisungen\. GitHub erzeugt für jeden Tag eigene ZIP\- und Tar\-Downloads des Repositorys\. Der Worker gleicht die ausgelieferten Pakete mit ihrer versionsgebundenen Lizenzzuordnung ab\. Bei ungeklärtem Umfang oder fehlenden Pflichtdateien bleibt der Entwurf unveröffentlicht\. \(SP\-19\)

text\_direction: auto

<a id="artifact-53502d5345432d34394b524a413047575a4e463356444d47515034523730454543"></a>

## Version 3 · Rechenaufträge und Testadapter auf Linux

text\_direction: auto

<a id="artifact-53502d424c4f434b2d3142325a4b4e364a563553524e35485950324638574a47363836"></a>

Ein Skriptauftrag beschreibt einen ausführbaren Prozess mit Code, Eingaben und erwarteten Ausgaben\. Ein unverändertes Skript kann seine vorhandenen Kommandozeilenargumente verwenden\. Zum Beispiel nimmt <code>shardpacer batch submit --repo solver --snapshot HEAD --env solver-linux --adapter script --job-from auftrag.json</code> diese externe Auftragsdatei entgegen\. \(SP\-15\.20 · SP\-03\.19\)

```
{
  "version": 1,
  "argv": ["{code}/run.sh", "--mesh", "{inputs}/mesh.dat", "--out", "{results}/model.bin"],
  "inputs": {"mesh.dat": {"file": "data/mesh.dat"}},
  "required_results": ["model.bin"]
}
```

Der Client löst relative Quelldateien neben der Auftragsdatei auf, bei stdin relativ zum Aufrufverzeichnis\. Als Alternative zu <code>{&quot;file&quot;:&quot;data/mesh.dat&quot;}</code> akzeptiert ein Eingabename <code>{&quot;sha256&quot;:&quot;&lt;64 Hexziffern&gt;&quot;}</code> für einen zugänglichen, bestätigten Inhalt\. Der Adapter übergibt die Argumente einzeln\. Code und Eingaben sind schreibgeschützt, im privaten Arbeitsverzeichnis darf das Skript Zwischendaten erzeugen\. Das Ergebnisverzeichnis enthält die einzusammelnden Dateien\. Der Prozess meldet seinen Ausgang mit dem Exitcode\. Bei fachlichem Fehlschlag liefert <code>batch wait</code> den Wert 1\. <code>attempt show</code> erhält den ursprünglichen Prozess\-Exitcode und nennt fehlende Pflichtausgaben\. Über <code>attempt artifacts</code> und <code>artifact get</code> kann der Aufrufer bestätigte Ergebnisse auflisten und als Dateien abrufen\. \(SP\-07\.09 · SP\-11\.08 · SP\-17\.08\)

Beim ersten Lauf gelangen fehlende Eingabebytes in den bestehenden Disk\-Code\-Cache des Runners\. Nach dem Lauf veröffentlicht er die abgeschlossenen Ergebnisdateien dort als geprüfte Objekte\. Der Steuerungshost bestätigt einen erfolgreichen Auftrag erst nach dauerhafter Übernahme aller Pflichtausgaben\. Ein späterer Auftrag kann dieselben Bytes als Eingabe referenzieren\. Ein Cache\-Treffer spart die Datenübertragung\. Der neue Auftrag wird ausgeführt und erhält sein eigenes Ergebnis\. Für große Dateien gelten derselbe Pfad und dieselbe Bestätigung\. \(SP\-04\.06 · SP\-04\.07 · SP\-06\.06 · SP\-11\.08\)

Für C/C\+\+ wählt <code>--adapter ctest</code> registrierte CTest\-Tests, für Flutter wählt <code>--adapter flutter</code> Unit\- und Widget\-Tests\. <code>--adapter android-jvm</code> führt lokale Kotlin\- und Java\-Tests für die gewählten Kombinationen aus Android\-Modul und Buildvariante auf der Linux\-JVM aus\. Die Auswahl erfolgt mit <code>test list</code> und <code>batch submit</code>\. Bei CTest erhält der Adapter die native Fixture\-Ausführung, Reihenfolge und Ressourcensperren auch bei einer Teilmenge\. Jedes Werkzeug nutzt die passende Linux\-Umgebung\. Pytest bleibt der Standardadapter\. \(SP\-03\.20 · SP\-03\.21 · SP\-03\.22 · SP\-03\.34\)

text\_direction: auto

<a id="artifact-53502d5345432d344b3434475432483845585937563937484e5343543944333252"></a>

## Allgemeine Anforderungen

text\_direction: auto

<a id="artifact-53502d5345432d31513034354241574b41484e445338424a5052454e46414d5a4b"></a>

### Ziel

text\_direction: auto

<a id="artifact-53502d424c4f434b2d36444b514258345441395837425654594731373443374a4a574b"></a>

ShardPacer ist ein eigenständiger Scheduler für verteilte Aufgaben\. Ein **Batch** ist ein einzelner Auftrag für einen bestimmten Codestand und eine Laufzeitumgebung\. Bei Testaufträgen umfasst er die eingereichte Sammlung von Tests\. Ab Version 3 kann er auch einen beschriebenen Rechenprozess mit seinen Eingaben und Pflichtausgaben enthalten\. **Jeder Batch hat eine eigene, während des Betriebs änderbare Priorität\.** Der zentrale Server verteilt die Tests des vorrangigen Batches so, dass sein letztes erforderliches Ergebnis möglichst früh dauerhaft vorliegt\. In seiner Endphase beginnen bereits frei werdende geeignete Worker mit dem nächsten Batch\. Bereits laufende Versuche eines zuvor aktiven Batches dürfen beim Fokuswechsel geordnet auslaufen\. Der einzige Produktadapter in Version 1 unterstützt **Pytest ab Version 9\.0\.0** \(unterstützte Hauptversion 9\.x\)\. ShardPacer erhält Produktcode, Testcode und die auszuführende Testauswahl und führt die Python\-Tests auf geeigneten Hosts aus\. **Rust übernimmt das Scheduling und die gesamte Verteilung; pytest\-xdist ist keine Abhängigkeit\.** Der Scheduler plant die Einheiten des gewählten Adapters\. Version 2 nutzt diesen Vertrag für Rust\-Tests, Version 3 auch für die zusätzlichen Testwerkzeuge und Skriptprozesse\. \(SP\-01 · SP\-01\.09 · SP\-02 · SP\-03 · SP\-03\.05\)

ShardPacer verfolgt drei aufeinander aufbauende Ziele:

1. **Ein Testauftrag hat Vorrang\.** Der offene, zugelassene Batch mit der höchsten Priorität erhält Vorrang vor anderen Batches\. Eine höher priorisierte Ermittlung für eine Einreichung kann den nächsten freien Slot erhalten\. Bei Gleichstand behält der führende Batch den Fokus, andernfalls entscheidet die ursprüngliche Eingangsfolge\. Am Ende des führenden Auftrags können freie Ressourcen schon Tests des nächsten Auftrags ausführen\. \(SP\-01 · SP\-01\.03 · SP\-01\.09 · SP\-Z\-01\)
2. **Laufzeiten über mehrere Batches lernen\.** Für einen eingereichten Test nutzt der Scheduler dessen ohnehin erforderliche Ausführung zur Messung\. Bei einem späteren Auftreten mit derselben Testidentität bevorzugt er einen geeigneten Runner, auf dem noch ein vergleichbarer Messwert fehlt und der Lernvorrang offen ist\. Die Abdeckung wächst mit den Aufträgen, in denen der Test tatsächlich vorkommt\. \(SP\-09 · SP\-09\.02 · SP\-17\.06 · SP\-Z\-02\)
3. **Früheste dauerhafte Fertigstellung\.** Bei jeder Zuteilung berücksichtigt der Scheduler die verbleibende Arbeit, gemessene Hostlaufzeiten und freie Kapazitäten\. Er gleicht die Restlast geeigneter Worker aus\. Begrenzte Ergebnisübertragungen und Rückstaukontrolle schützen Server und Runner bei vielen gleichzeitigen Abschlüssen\. \(SP\-10 · SP\-Z\-03\)

Das Ziel „alle ausgelastet und möglichst gleichzeitig fertig“ bezieht sich auf die **nützliche Arbeit der beteiligten geeigneten Worker und Hosts am aktiven Testaufruf**\. Es verbindet einen möglichst kleinen spätesten Abschluss \(Makespan\) mit geringer vermeidbarer Leerlaufzeit und ausgewogenen prognostizierten Restlasten\. Es ist keine Garantie exakt identischer Endzeiten: Unteilbare Tests, Laufzeitunsicherheit, Eignung, Abhängigkeiten und Ressourcenlimits bleiben maßgeblich\. Künstliches Warten oder nutzlose Zusatzarbeit nur für eine gleichzeitige Endanzeige ist unzulässig\. \(SP\-01\.08 · SP\-10 · SP\-10\.06 · SP\-13\.05\)

<a id="artifact-53502d424c4f434b2d33563237374435435231515a4a594b4543543631533637314e57"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3357485a5456544430574d37345359353330413547414a515145"></a>

#### SP\-REQ\-3WHZTVTD0WM74SY530A5GAJQQE — Ein Testaufruf im Fokus

normative\_force: Muss

Der Server bestimmt einen vorrangigen offenen Batch\. Er erhält den ersten Zugriff auf geeignete freie Ressourcen\. In seiner Endphase sind auf freien Ressourcen neue Starts nachfolgender Batches gemäß SP\-01\.09 zulässig\. Ohne zugelassenen offenen Batch bleibt der Fokus leer\. Eine anstehende Testermittlung mit höherer Einreichpriorität erhält nach SP\-01\.03 den nächsten geeigneten freien Slot\.

artifact\_type: requirement

revision: 65

text\_direction: auto

<a id="artifact-53502d5345432d37594152314244314d4730353331314b57315247583154563659"></a>

### Priorität und Ausführung eines Batches

text\_direction: auto

<a id="artifact-53502d424c4f434b2d373644484253514a514641364158435138464d48565442363757"></a>

**Entscheidung vom 06\.12\.2026\.** Der Server vergibt den Fokus an den vorrangigen Batch anhand seiner aktuellen Priorität\. In dessen Endphase ist die vorgezogene Ausführung des nächsten Batches zulässig\. Ob Aufträge denselben Codestand oder dasselbe Repository verwenden, hat auf ihre Reihenfolge keinen Einfluss\. \(SP\-01 · SP\-01\.02 · SP\-01\.03\)

1. **Ein Testauftrag\.** Bei der Annahme erhält die eingereichte Sammlung von Tests eine eigene <code>batch_id</code>\. Der Auftrag bindet Testauswahl, optionale Testgruppen, Codequelle, aufgelösten Snapshot und Umgebung\. Zwei eigenständige Aufrufe mit identischen Eingaben bleiben getrennt\. \(SP\-01\.01 · SP\-17\)
2. **Priorität je Batch\.** Bei der Annahme speichert der Server <code>batch_priority</code> für genau diesen Batch\. Der Wert ist eine ganze Zahl, standardmäßig **0**\. Größere Werte haben Vorrang\. Auch Aufträge mit identischen Tests können unterschiedliche Prioritäten haben\. \(SP\-01\.02\)
3. **Auswahl des aktiven Batches\.** Der Server vergleicht alle zugelassenen offenen Batches anhand ihrer aktuellen Priorität\. Hat der bereits aktive Batch die höchste Priorität, bleibt er im Fokus\. Unter den übrigen gleichrangigen Spitzenkandidaten gewinnt der mit der ältesten ursprünglichen Eingangsfolge\. Ein zurückgestellter Batch behält seine Eingangsfolge\. Gibt es keinen zugelassenen offenen Batch, bleibt der Fokus leer\. \(SP\-01 · SP\-01\.03\)
4. **Priorität live ändern\.** Ein Bediener kann die Priorität eines offenen Batches anhand seiner Batch\-ID erhöhen oder senken\. Der Server speichert den bestätigten Wert, bewertet den Fokus sofort neu und aktualisiert Warteschlange und Prognosen\. Ab dem Wechsel haben neue Tests des nun vorrangigen Batches den ersten Zugriff auf freie geeignete Worker\. Laufende Tests brauchen dafür keinen Neustart\. \(SP\-01\.04\)
5. **Begonnene Arbeit geordnet behandeln:** Ein Prioritätswechsel allein bricht laufende Tests nicht ab und setzt keine Ergebnisse zurück\. Begonnene Versuche laufen unter den bisherigen Fehler\-, Abbruch\-, Ergebnis\- und Bereinigungsregeln aus\. Bereits begonnene, nachgewiesen nicht unterbrechbare Fixture\-/Session\-Gruppen dürfen nur bis zu ihrer sicheren Gruppengrenze weiterlaufen; diese Grenze und ihre Auswirkung auf den Wechsel werden angezeigt\. Andere noch nicht begonnene Tests eines bereits übertragenen Blocks bleiben zurückgestellt\. Laufende Versuche unterschiedlicher Batches bleiben einzeln zugeordnet\. Neue Startfreigaben folgen der aktuellen Rangfolge und der Regel für die Endphase\. \(SP\-01\.05 · SP\-04\.05\)
6. **Restarbeit erhalten:** Abgeschlossene Ergebnisse und Messungen des zurückgestellten Batches bleiben gültig, soweit ihre bisherigen Bindungen gelten\. Noch offene Tests, Lernbedarf und bereits begonnene Versuche bleiben eindeutig zugeordnet\. Wenn dieser Batch erneut eine Startfreigabe erhält, werden nur seine noch erforderlichen Versuche geplant; erfolgreiche logische Tests werden nicht allein wegen des Fokuswechsels wiederholt\. \(SP\-01\.06\)
7. **Alte Reservierungen und Prefetch binden den Fokus nicht:** Noch nicht begonnene Zuteilungen und Vorladeaufträge tragen eine Plan\-/Fokusgeneration\. Nach einem Wechsel dürfen veraltete Aufträge keinen neuen Teststart auslösen\. Nicht benötigte Vorpuffer werden sicher freigegeben oder nachvollziehbar zurückgestellt, ohne den aktiven Batch zu behindern; verifizierte Code\-Cache\-Inhalte dürfen bestehen bleiben\. Für eine bereits versandte Freigabe mit unbekanntem Ausgang klärt der Server zuerst die Belegung gemäß SP\-01\.10\. Vor einer neuen Startfreigabe werden Rangfolge, gegebenenfalls Endphase aller vorrangigen Batches, Planstand, Eignung und reale freie Kapazität erneut geprüft\. \(SP\-01\.07\)
8. **Versuchsarten je freiem Slot\.** Der Scheduler prüft je zugelassenem Batch in Rangfolge geeignete Pflichtarbeit einschließlich Lernversuchen im gemeinsamen Plan und danach eine mögliche Beschleunigungskopie des letzten Tests\. Den nächsten Batch berücksichtigt er auf diesem Slot, sobald alle vorrangigen offenen Batches in der Endphase liegen und den Slot dafür nicht sinnvoll einsetzen können\. Bereits gestartete Versuche zählen bis zur tatsächlichen Freigabe als belegt\. \(SP\-09\.01 · SP\-12 · SP\-01\.09\)
9. **Freie Ressourcen am Batch\-Ende\.** Die Endphase beginnt, wenn alle noch benötigten selbstständig zuteilbaren Einheiten laufen oder ihre Pflichtdaten auf die dauerhafte Übernahme warten\. Spätere Mitglieder eines tatsächlich gestarteten unteilbaren Verbunds sind gebunden\. Eine reine Reservierung oder Vorladung zählt weiterhin als wartende Arbeit\. Ein freier, bereinigter Slot startet sofort geeignete Tests des nächsten Batches nach der aktuellen Rangfolge, wenn er den vorrangigen Batch nicht weiter beschleunigen kann\. Das gilt auch bei mehreren noch laufenden Tests und während der letzten Ergebnisübertragung\. Jede Zuteilung prüft die tatsächlichen Slot\-, RAM\-, Disk\- und Transfergrenzen\. Vor der Endphase bleibt ein blockierter vorrangiger Auftrag im Fokus\. Wird wieder Pflichtarbeit dieses Auftrags startbar, hat sie bei der nächsten Freigabe Vorrang\. Bereits gestartete Tests des Nachfolgers laufen bis zur sicheren Grenze\. Jeder Batch erreicht seinen eigenen dauerhaften Endzustand\. \(SP\-01\.08 · SP\-01\.09 · SP\-10\.05 · SP\-12\.01\)
10. **Nachvollziehbarkeit\.** CLI, API und Monitor zeigen Batch\-ID, aktuelle Priorität, vorrangigen Batch, bereits mitlaufende Nachfolger, Wartegründe und Fokuswechsel mit Auslöser\. Änderungen über CLI und Monitor gelten für die angegebene Batch\-ID\. Bei mehreren bestätigten Änderungen gilt der zuletzt gespeicherte Wert\. Auslaufende Versuche bleiben dem Auftrag zugeordnet, der sie gestartet hat\. \(SP\-01\.04 · SP\-13\.04\)

**Beispiel\.** Jeder dieser Aufträge hat seine eigene Priorität\. Eine Live\-Erhöhung von B über A gibt B den ersten Zugriff auf neue Zuteilungen\. Bei der bestehenden Rangfolge A vor B gilt folgender Ablauf\. Die letzten beiden Tests des vorrangigen Batches A laufen auf H1 und H2\. H3 hat seine Ergebnisse übertragen, aufgeräumt und einen freien Slot\. Auf H3 startet ein Test des nächsten Batches B, während A weiterläuft\. Ist später nur noch ein Test von A offen und kann eine zulässige Kopie auf einem frei werdenden Host A früher fertigstellen, bekommt diese Kopie dort Vorrang\.

<a id="artifact-53502d424c4f434b2d314d3839574e3436573853504b515932433135514a525259524d"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d305844544856483134525034304742375645364d4a5657393531"></a>

#### SP\-REQ\-0XDTHVH14RP40GB7VE6MJVW951 — Getrennte Testaufrufe

normative\_force: Muss

Jeder eigenständig angenommene Testauftrag erhält eine eigene Batch\-ID und bindet seine Testauswahl, Codequelle, aufgelösten Snapshot und Umgebung\. Auch Aufträge mit identischen Eingaben bleiben getrennt\.

artifact\_type: requirement

revision: 63

<a id="artifact-53502d424c4f434b2d35434854345354564b3042444851303031584a4443444d4a4334"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3632373646544248583746575745544139534d355741514a5646"></a>

#### SP\-REQ\-6276FTBHX7FWWETA9SM5WAQJVF — Eigene Priorität je Batch

normative\_force: Muss

Der Server speichert für jeden Batch eine eigene ganzzahlige Priorität\. Sie wird bei der Einreichung gesetzt und beträgt ohne Angabe 0\. Ein größerer Wert hat Vorrang\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d324d465a4e4a33585954345652345a4e46543632413746324856"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3644343148383152303150524b39585138353146365847425957"></a>

#### SP\-REQ\-6D41H81R01PRK9XQ851F6XGBYW — Gleichstand und Eingangsfolge

normative\_force: Muss

Unter allen zugelassenen offenen Batches erhält derjenige mit der höchsten aktuellen Priorität den Fokus\. Bei gleicher höchster Priorität bleibt der aktive Batch im Fokus\. Gehört er nicht zu diesen Batches oder ist keiner aktiv, entscheidet deren älteste ursprüngliche Eingangsfolge\. Muss die Testauswahl vor der Annahme eines Auftrags ermittelt werden, konkurriert die Ermittlung mit der angegebenen Anfangspriorität um den nächsten geeigneten freien Slot\. Bei Gleichstand behält der aktive Batch Vorrang\. Ein bereits gestarteter Versuch läuft weiter\.

artifact\_type: requirement

revision: 65

<a id="artifact-53502d424c4f434b2d3557374730334d46514d37335742393248524e58363950594e51"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d344e474a383552375a36473332334256323334543141344d544d"></a>

#### SP\-REQ\-4NGJ85R7Z6G323BV234T1A4MTM — Priorität im Betrieb ändern

normative\_force: Muss

Bei laufendem Server lassen sich Prioritäten einzelner offener Batches anhand ihrer Batch\-ID erhöhen und senken\. Die bestätigte Änderung ist dauerhaft, gilt nur für diesen Batch und löst sofort eine Neubewertung aus\. Ab dem Fokuswechsel erhält der nun vorrangige Batch zuerst Zugriff auf neue Zuteilungen\.

artifact\_type: requirement

revision: 66

<a id="artifact-53502d424c4f434b2d325343353650574e415736514e364e574354363059434d585336"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3452413953504238574b5a46383131473045525358504347444a"></a>

#### SP\-REQ\-4RA9SPB8WKZF811G0ERSXPCGDJ — Begonnene Arbeit beim Fokuswechsel

normative\_force: Muss

Begonnene Versuche laufen unter ihrer ursprünglichen Batch\-ID bis zur sicheren Grenze weiter\. Ihre Slots zählen bis zur Freigabe als belegt\.

artifact\_type: requirement

revision: 63

<a id="artifact-53502d424c4f434b2d324e4652514b515848574a514b5250505a544857475a46535047"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d355842363438374d52475838344d423031315638395243394857"></a>

#### SP\-REQ\-5XB6487MRGX84MB011V89RC9HW — Unterbrochenen Batch fortsetzen

normative\_force: Muss

Ein zurückgestellter Batch behält seine bestätigten Ergebnisse, Messungen und ursprüngliche Eingangsfolge\. Bei erneuter Startfreigabe plant der Server nur seine noch erforderliche Arbeit\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d365a41514e515a42485254515251563338364b4e4e314243455a"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d373638454830573144433042543239543537313539383241594b"></a>

#### SP\-REQ\-768EH0W1DC0BT29T5715982AYK — Alte Startfreigaben verwerfen

normative\_force: Muss

Unmittelbar vor jedem unabhängig startbaren Test und vor Beginn einer zwingend gemeinsam auszuführenden Gruppe erteilt der Server die Startfreigabe nach Prüfung von Batch\-Rangfolge, Slot sowie aktueller Fokus\- und Plangeneration\. Das gilt auch in einer fortgeführten Session\. Die Gruppenfreigabe gilt bis zur sicheren Grenze des begonnenen Verbunds\. Nur die aktuell zulässige Zuteilung berechtigt zum Start\. Veraltete Reservierungen und bereits gepufferte Pakete verleihen kein Startrecht\.

artifact\_type: requirement

revision: 65

<a id="artifact-53502d424c4f434b2d363545393545414a325352504753465032473330474b30384134"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3453324138503656585a33433430334247393256314b51344358"></a>

#### SP\-REQ\-4S2A8P6VXZ3C403BG92V1KQ4CX — Blockierten Fokus beibehalten

normative\_force: Muss

Vor seiner Endphase behält ein blockierter vorrangiger Batch seinen Platz\. Eine vorübergehende Blockade allein gibt nachfolgende Batches nicht zur Ausführung frei\. Der Wartegrund ist sichtbar\.

artifact\_type: requirement

revision: 65

<a id="artifact-53502d424c4f434b2d344246314e475a4434433057565734324342454746454b473037"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d365a504d4a5a434d594d39334a395a513531334247354a393453"></a>

#### SP\-REQ\-6ZPMJZCMYM93J9ZQ513BG5J94S — Freie Ressourcen am Batch\-Ende an den nächsten Batch vergeben

normative\_force: Muss

Die Endphase des vorrangigen Batches beginnt, wenn jede noch benötigte, selbstständig zuteilbare Ausführungseinheit bereits läuft oder ihre Pflichtdaten zur dauerhaften Übernahme vorliegen\. Ein tatsächlich gestarteter unteilbarer Verbund bindet auch seine späteren Mitglieder\. Bloß reservierte oder vorgeladene Einheiten bleiben wartend\. Pro freiem, geeignetem Slot hat sinnvolle Arbeit für den vorrangigen Batch einschließlich einer zulässigen schnelleren Endkopie Vorrang\. Andernfalls startet dort der nächste offene Batch nach Rangfolge schon vor dem Abschluss des Vorgängers\. Bei drei oder mehr offenen Batches gilt die Prüfung für jeden in der Rangfolge davor liegenden offenen Batch\. Ein nachfolgender Batch erhält den Slot erst, wenn alle diese Batches ihre Endphase erreicht haben und auf diesem Slot keine geeignete vorrangige Arbeit haben\.

artifact\_type: requirement

revision: 63

<a id="artifact-53502d424c4f434b2d3544584339524b47384444514542454a314159484a304d355132"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d324d454450394a3032314d5a4d5446415338384543484730564e"></a>

#### SP\-REQ\-2MEDP9J021MZMTFAS88ECHG0VN — Ungewissen Start nach Verbindungsverlust abgleichen

normative\_force: Muss

Jede erteilte Startfreigabe bindet Versuch, Zielhost und Belegungs\-ID\. Der Runner nimmt sie vor dem Prozessstart dauerhaft höchstens einmal an\. Eine Wiederzustellung meldet den bekannten Stand\. Bei unklarer Zustellung bleibt die Einheit bis zum Abgleich gebunden\. Nach einem Serverneustart ermittelt der Dienst die möglichen Zielbelegungen aus dauerhaftem Zustand oder einem Runner\-Abgleich, bevor er dieselbe Arbeit neu freigibt\. Ein anderes Ziel darf dieselbe Arbeit erst übernehmen, wenn die alte Freigabe nachweislich unwirksam ist\. Ist der frühere Versuch beendet, sein Ausgang aber unklar, setzt ein neuer Versuch die vom Adapter erklärte Wiederholbarkeit voraus\. Eine tatsächlich parallele Ausführung benötigt zusätzlich die Freigabe und das Kopienrecht nach SP\-12\. Eine unbestätigte Startmeldung allein eröffnet keine Endphase\. Die Startübergabe ist von der Annahme bis zur dauerhaften Übernahme gegen konkurrierenden Entzug geschützt\. Bei sicherem Nichtstart entzieht der Runner sämtliche Startrechte derselben Belegung atomar vor der Bereinigung\. Der Entzug schließt einen nachträglichen Start aus\. Erst die bestätigte Bereinigung gibt den Slot frei\. Nach einer Unterbrechung kann der Abgleich wiederholt werden\. Ein Zeitablauf allein beweist keinen Nichtstart\.

artifact\_type: requirement

revision: 58

<a id="artifact-53502d424c4f434b2d3251374835514253384138314a353133335045484d4d56533643"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3743323245354b503539394d59484856464b54424e46354b5133"></a>

#### SP\-REQ\-7C22E5KP599MYHHVFKTBNF5KQ3 — Batchdauer als Geschwindigkeitsziel

normative\_force: Muss

Ab Version 1 und für jeden weiteren Adapter optimiert ShardPacer bei gleicher fachlicher Korrektheit zuerst die tatsächliche Batchdauer bis zur dauerhaften Bestätigung des letzten Pflichtresultats samt Pflichtartefakten\. Er darf dafür zusätzlichen Arbeitsspeicher innerhalb der geltenden Host\- und Pufferbudgets einsetzen\. Slotlimits, Datenintegrität, Wiederanlauf und Ergebnisbestätigung gelten auch unter Last\.

artifact\_type: requirement

revision: 57

<a id="artifact-53502d424c4f434b2d3658314a58444d354b314845414b445a5631484659534753484d"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d32594d53473236385047304d4e484e365033325a45444b434d45"></a>

#### SP\-REQ\-2YMSG268PG0MNHN6P32ZEDKCME — Bei Gleichstand die leicht einbindbare Open\-Source\-Bibliothek wählen

normative\_force: Muss

Bei gleicher Korrektheit und praktisch gleich guter Geschwindigkeit erhält eine leicht einbindbare Open\-Source\-Bibliothek Vorrang vor eigener Implementierung\. Verursacht sie Arbeit pro Test, entscheiden gepaarte Wiederholungen mit identischen Kurztest\-Batches, Last\- und Cachebedingungen\. Für reale Batchdauer und p99\-Startlatenz wird die Wiederholstreuung vor dem Variantenvergleich bestimmt\. Je Kennzahl gilt als Toleranz der Median der absoluten Differenzen aus mindestens fünf Paaren identischer Referenzläufe\. Bei mindestens fünf gepaarten Variantenläufen in wechselnder Reihenfolge darf der Median der Differenzen \(Kandidat minus Referenz\) für keine der beiden Kennzahlen diese Toleranz überschreiten\. Geltende Zeitbudgets bleiben zusätzlich einzuhalten\.

artifact\_type: requirement

revision: 57

<a id="artifact-53502d424c4f434b2d32574d56423041445933594b50574d37434850444439514e3552"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3538544358345345474b46514258535734305432505343514b33"></a>

#### SP\-REQ\-58TCX4SEGKFQBXSW40T2PSCQK3 — Startlatenz und Batchdauer gemeinsam messen

normative\_force: Muss

Der Server misst auf seiner monotonen Uhr vom Eingang des Batchaufrufs bis zur dauerhaften Bestätigung seines letzten Pflichtresultats einschließlich aller Pflichtartefakte\. Die Startlatenz beginnt, sobald dem Server sowohl ein bereinigter freier Slot als auch für ihn startbare Arbeit bekannt sind, und endet beim Absenden der Startfreigabe\. Die Abnahme weist pro Lauf den Median und die empirischen Quantile p95 und p99 der Freigaben aus\. Für diese Quantile gilt der aufgerundete Rang p × N in der aufsteigend sortierten Stichprobe mit N Freigaben\. Die Batchdauer berücksichtigt regulär abgeschlossene Aufträge einschließlich fachlicher Fehler\. Jedes Intervall benötigt beide Zeitpunkte aus derselben monotonen Uhrdomäne des Servers\. Bei einem Wechsel dieser Domäne oder fehlendem Endpunkt wird die Messung mit Grund separat gezählt\. Abgebrochene und endgültig infrastrukturell gescheiterte Batches werden separat ausgewiesen\. Bei regulärem Abschluss im laufenden Server steht der erfasste Endzeitpunkt beim erfolgreichen Abschluss von \`batch wait\` zur Verfügung\. Scheitert die Erfassung etwa durch einen Prozessausfall, darf der Server weder eine Ersatzzeit erzeugen noch den bereits festgeschriebenen Ausgang verwerfen\. Bei einer Profilprüfung ist der betroffene Slot erst mit der Rückgabe durch den Worker wieder frei\. Bei aktiviertem Profiling erfasst der Server die Rückgabe des Slots für den betroffenen Batch mit Host, Worker und demselben monotonen Zeitpunkt, den der Scheduler für die Verfügbarkeit verwendet\. Die Profilprüfung zählt als Vorbereitung und erzeugt keinen Testversuch\.

artifact\_type: requirement

revision: 61

<a id="artifact-53502d424c4f434b2d364430574b4e3436583756334439324d42443459394e53474344"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3734514e42435639314e534730314e4450563254363844583537"></a>

#### SP\-REQ\-74QNBCV91NSG01NDPV2T68DX57 — Leistungs\- und Eigenschaftstests als Entwicklungsabhängigkeiten führen

normative\_force: Muss

Criterion dient reproduzierbaren Rust\-Laufzeitvergleichen, Proptest prüft Scheduler\-Eigenschaften wie einmalige Startfreigabe je Versuch und Einhaltung der Host\-Slotlimits über Ereignisfolgen\. Beide sind ausschließlich Entwicklungsabhängigkeiten\. Der ausgelieferte Dienst und seine regulären Testaufträge benötigen sie zur Laufzeit nicht\.

artifact\_type: requirement

revision: 58

<a id="artifact-53502d424c4f434b2d3737484559415952465357583757513951414d37575a36394733"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d373642355256414b5731523531464d503739454e565044354238"></a>

#### SP\-REQ\-76B5RVAKW1R51FMP79ENVPD5B8 — Ausgewogenes Compilerprofil als Release\-Vorgabe verwenden

normative\_force: Muss

Der Standardbuild der ShardPacer\-Rust\-Programme verwendet ab Version 1 cargo build \-\-locked \-\-release\. Im Cargo\-Workspace gelten opt\-level = 3, lto = &quot;thin&quot;, codegen\-units = 16 und incremental = false\. Der Release\-Worker liefert dieses Profil aus\. Die Leistungsabnahme erfasst die Batchdauer und die Startlatenz am so gebauten Produkt\. Der Release\-Worker prüft die wirksamen Compileroptionen und vergleicht den Inhaltsdigest der fertigen Binärdatei mit dem des ausgepackten Releaseprogramms und dem des für die Leistungsabnahme verwendeten Programms\.

artifact\_type: requirement

revision: 57

<a id="artifact-53502d424c4f434b2d324346484a384445545739364d43524733414b51444a4b373744"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d31534a313033533348525a5a4b41485159324a52505151435942"></a>

#### SP\-REQ\-1SJ103S3HRZZKAHQY2JRPQQCYB — Stärkere Compileroptimierung für den Eigenbau anbieten

normative\_force: Muss

Der Nutzer kann ShardPacer mit cargo build \-\-locked \-\-profile release\-max bauen\. Das Profil erbt release und setzt lto = &quot;fat&quot; und codegen\-units = 1\. Die Bauanleitung kennzeichnet es zunächst als ungetestet und den möglichen Laufzeitgewinn als ungemessen\. Der normale Release\-Worker verwendet weiterhin das Standardprofil\.

artifact\_type: requirement

revision: 57

<a id="artifact-53502d424c4f434b2d32505146535250364b4e454b445045355154394e5859524a4635"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3559484656385436335958484b4b4d534848354d4a3930375356"></a>

#### SP\-REQ\-5YHFV8T63YXHKKMSHH5MJ907SV — Portable CPU\-Basis für ShardPacer\-Binärdateien wahren

normative\_force: Muss

Beide Buildprofile verwenden je unterstütztem Linux\-Ziel die dokumentierte, für die Zielhosts gemeinsame CPU\-Basis\. Die CPU des Build\-Workers bestimmt die vorausgesetzten Befehlssatzerweiterungen nicht\. Insbesondere setzen die Profile target\-cpu=native nicht automatisch\. ShardPacer reicht seine eigenen Compileroptionen nicht an die Test\- und Buildaufträge der Nutzer weiter\.

artifact\_type: requirement

revision: 58

<a id="artifact-53502d424c4f434b2d3239344e505a3653474848565353565441334e31595037503130"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3332584e585651504d42464a3438593139474a4637364a424430"></a>

#### SP\-REQ\-32XNXVQPMBFJ48Y19GJF76JBD0 — Lizenzunterlagen und erforderliche Quellen mit jedem GitHub\-Release veröffentlichen

normative\_force: Muss

Zu jedem ShardPacer\-Release veröffentlicht ein GitHub\-Actions\-Worker am selben Release die vollständigen erforderlichen Lizenztexte sowie die vorgeschriebenen Urheber\-, Attributions\-, Änderungs\- und NOTICE\-Hinweise\. Maßgeblich sind die tatsächlich ausgelieferten Artefakte samt direkten, indirekten und eingebetteten Bestandteilen sowie die jeweils angewendete Lizenz\. Verlangt diese die Beilage im Paket, enthält auch das Paket die betreffenden Unterlagen\. Genau dann, wenn die Verteilung zur Bereitstellung von Quellcode verpflichtet, lädt der Worker zusätzlich den vollständig vorgeschriebenen, zu den ausgelieferten Binärdateien passenden Quellstand samt erforderlichen Änderungen und Bau\- oder Installationsdateien als Release\-Anhang hoch\. Der Worker prüft das vollständige Paket im Release\-Entwurf\. Mit der Freigabe sind alle Anhänge für die Empfänger am selben Release\-Tag abrufbar\.

artifact\_type: requirement

revision: 57

<a id="artifact-53502d424c4f434b2d3046534e564747425839394639565a47564650545841434b3538"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3341563147424e483641383837384342564e3433384e34563542"></a>

#### SP\-REQ\-3AV1GBNH6A8878CBVN438N4V5B — Releaseumfang auf dem geprüften Paket nachweisen

normative\_force: Muss

Für v1\.0\.7 und v1\.0\.8 werden alle bisherigen V1\-Abnahmen in ihrer aktuellen Fassung, die neuen Abnahmen, die W/R/C\-Schritte dieses Plans sowie die einschlägigen Leistungs\-, Integritäts\-, SpecRoad\- und Lizenznachweise am zugehörigen Stand geprüft\. Historische Nachweise ersetzen keine Produktabnahme für die neue Fassung\. Die Abnahme von v1\.0\.8 umfasst die fünf Korrekturen des Pytest\-Adapters und der Ausführungsumgebung\. Die Referenz für den Vergleich bei leerer und gelernter Historie ist v1\.0\.7\. Für v1\.1\.0 umfasst die Paketabnahme alle 156 Fälle einschließlich AK\-100 bis AK\-107\. Maßgeblich sind der gemeinsame Stand beider vollständig umgesetzten Pläne, der Versionsvergleich mit v1\.0\.8 bei leerer und gelernter Historie und die Nachweise für den konkreten Linux\-Build\. Das Ziel der Veröffentlichung für v1\.1\.0 ist das öffentliche Originalrepository cdoehn/shardpacer mit der GitHub\-ID 1478152172\. Die Übergabe prüft vor dem Tag die Identität und Sichtbarkeit des Repositorys\. Der Workflow erstellt den Entwurf nur nach einem Tag\-Push für v1\.1\.0 am geprüften Commit\. Die Veröffentlichung bleibt der überprüften lokalen Übergabe vorbehalten\. Für v1\.2\.1 gilt das gleiche öffentliche Ziel\. Der Tag v1\.2\.1 muss auf den vollständig geprüften dev\-Commit zeigen\. Der Workflow erstellt und bearbeitet ausschließlich den zu diesem Tag gehörenden Entwurf\. Der öffentliche Tag v1\.2\.0 und sein unveröffentlichter Entwurf bleiben unverändert\. Alle drei Pläne, der Vergleich mit v1\.1\.0 und sämtliche 173 Paketabnahmen einschließlich AK\-113 und AK\-157 bis AK\-173 sind verbindlich\. Für v1\.3\.0 gilt das gleiche öffentliche Ziel\. Der Tag v1\.3\.0 und sein Entwurf gehören ausschließlich zum geprüften Commit von dev\. Alle vier Pläne, der Vergleich mit v1\.2\.1 und alle 188 Paketabnahmen einschließlich AK\-113 und AK\-174 bis AK\-188 sind verbindlich\. Nachweise früherer Tags bleiben getrennt\. Für v1\.4\.0 gilt das gleiche öffentliche Ziel\. Der Tag v1\.4\.0 und sein Entwurf gehören ausschließlich zum geprüften Commit von dev\. Alle fünf Pläne, der Vergleich mit v1\.3\.0 und alle 207 Paketabnahmen einschließlich AK\-113 und AK\-189 bis AK\-207 sind verbindlich\. Nachweise früherer Tags bleiben getrennt\. Für v1\.5\.0 gelten dasselbe öffentliche Ziel und der geprüfte Commit von dev\. Alle sechs Pläne, der Vergleich mit v1\.4\.0 und alle 217 Paketabnahmen einschließlich AK\-113 und AK\-208 bis AK\-217 sind verbindlich\. Nachweise anderer Tags bleiben getrennt\. Für v1\.5\.1 gilt der Offplan\-Nachtrag 151\.C zu 150\-05\.C mit allen sechs Plänen, strikter Prüfung des geprüften dev\-Commits, Ubuntu\-CI, Vergleich mit v1\.5\.0 und allen 217 Paketabnahmen einschließlich AK\-113 und den verschärften Diagnosefällen\. Vorherige Tags, Freigaben und Nachweise bleiben getrennt\. Eine ausdrücklich erteilte formale Ausnahme muss dem geprüften Commit und dem genauen Freigabeumfang zugeordnet sein\. Die technische Prüfung bleibt verbindlich\. Für v1\.6\.0 gelten alle sieben Pläne, der Vergleich mit v1\.5\.1, die Ubuntu\-CI und alle 235 Paketabnahmen einschließlich AK\-113 und AK\-218 bis AK\-235\. Der Tag und der Entwurf gehören ausschließlich zum geprüften Commit von dev\. Erst nach bestandenen Prüfungen darf main per Fast\-Forward zu diesem Commit geführt werden\. Vor Veröffentlichung müssen dev, main und Tag auf demselben geprüften Commit stehen\. Bei abweichendem Stand wird ohne Überschreiben angehalten\. Nach Veröffentlichung sind Anhänge und signiertes APT\-Angebot zu bestätigen\.

artifact\_type: requirement

revision: 22

text\_direction: auto

<a id="artifact-53502d5345432d344258414253344b514d5435365157453353393736415a303548"></a>

### Ausführungsmodell der ersten Version

text\_direction: auto

<a id="artifact-53502d424c4f434b2d313256303734305341593459364657305350584e354348453659"></a>

Für die erste Version gelten vier Entscheidungen\.

1. **Wiederkehrende Einrichtung vermeiden\.** Worker lesen denselben verifizierten Disk\-Snapshot\. Sie verwenden passende Python\-Umgebungen und bestehende SSH\-Verbindungen erneut\. Ein belegter Slot kann kompatible Tests desselben Batches und Snapshots aus mehreren Transportblöcken in einem Pytest\-Aufruf bearbeiten\. Jeder Test behält seine Startfreigabe, Versuchsdaten und Einzelbestätigung\. \(SP\-03\.08 · SP\-06\)
2. **Nach erwarteter Dauer verteilen\.** Der Rust\-Scheduler plant bekannte Laufzeiten vor und berücksichtigt vermiedene Prozessstarts, Importe und Collection\. Bei veränderter Geschwindigkeit kann ein geeigneter Slot noch unbegonnene Arbeit nachfordern\. Maßgeblich ist die Zeit bis zur dauerhaften Bestätigung des letzten Pflichtresultats\. \(SP\-10\.02 · SP\-10\.06 · SP\-10\.07\)
3. **Übertragung begrenzen\.** Rust lädt je Host höchstens einen kommenden Block als Bytes und Manifest vor\. Der Runner übernimmt die Lieferung nach Zuteilung\. Bei einem neuen Aufruf bereitet er Snapshot und Python\-Umgebung vor\. Eine passende laufende Sitzung verwendet nach bestätigter Übernahme ihren geprüften Zustand weiter\. Ergebnisse und Pflichtartefakte werden mit begrenzter Parallelität übertragen und je Versuch dauerhaft bestätigt\. \(SP\-02\.04 · SP\-05\)
4. **Am Batch\-Ende auf anderen Hosts mitrechnen\.** Läuft nur noch der letzte benötigte Test auf einem langsamen Host, darf jeder andere geeignete, voraussichtlich früher fertige Host höchstens eine zusätzliche Kopie dieses Tests übernehmen\. Beschleunigungskopien für den letzten offenen Test \(<code>#beschleunigungskopien-für-den-letzten-offenen-test</code>\) \(SP\-12\)

**Automatische Bündel\.** Ab einer vergleichbaren Messung gruppiert ShardPacer unabhängige Tests auf dem geplanten Worker\. Der Standard beträgt 30 s reine Testzeit und höchstens 1\.000 Tests\. Neue Tests laufen bis zur ersten Messung einzeln, sofern keine zwingende gemeinsame Ausführung gilt\. Transportpakete und Pytest\-Aufrufe haben getrennte Grenzen\. Siehe SP\-10\.12, SP\-10\.13 und SP\-03\.24\.

text\_direction: auto

<a id="artifact-53502d5345432d35353436444d4844434a4a4535354439563051524a464833344b"></a>

## Steuerungsserver und Bedienung

text\_direction: auto

<a id="artifact-53502d5345432d34574a3058593556465142445935515a345a4842474d4d4e5447"></a>

### Server und Runner

text\_direction: auto

<a id="artifact-53502d424c4f434b2d3242434a334447313143505444355a58425030585a444435374e"></a>

- Der zentrale Steuerungsserver verwendet **SQLite 3** auf dem Steuerungshost\. Dort speichert er Versuche, Ergebnisse, Artefaktzuordnungen, Bestätigungszustände und Laufzeitmessungen dauerhaft\. \(SP\-02\.01\)
- Der Server nimmt jeden Batch direkt an, speichert dessen Priorität und bestimmt die Rangfolge für Zuteilungen einschließlich des vorgezogenen Starts in der Endphase\. Er berücksichtigt die belegten Slots aller Aufträge und speichert Ergebnisse und Messwerte dauerhaft\. \(SP\-01 · SP\-01\.02 · SP\-02\)
- Ein geeigneter Linux\-Rechner kann unabhängig vom Hardwaremodell als Runner registriert werden\. Sein SSH\-Ziel muss erreichbar sein und das Zielkonto den öffentlichen Schlüssel des Steuerungsservers zulassen\. Der Server initiiert jede Verbindung per SSH\-Public\-Key\-Authentifizierung ohne interaktive Eingabe und prüft den registrierten Hostschlüssel\. Passwort\- und interaktive Anmeldung sind ausgeschlossen\. \(SP\-02\.02 · SP\-02\.03 · SP\-02\.11\)
- Ein während des Betriebs neu registrierter Runner kann sofort am laufenden Batch mitarbeiten\. Nach erfolgreicher SSH\-Anmeldung und Hostschlüsselprüfung berücksichtigt der Scheduler seine freien, geeigneten Slots bei der nächsten Zuteilung\. Bestehende Versuche laufen weiter\. \(SP\-02\.09\)

Bei bestätigtem <code>runner remove</code> geht der bisherige Host in den Zustand <code>draining</code>\. Seine laufende Sitzung darf einen begonnenen Verbund zu Ende führen\. Neue unabhängige Starts bleiben gesperrt\. Der Host behält die Rechte zur Nachlieferung und Bereinigung unter seinen bisherigen Kennungen, auch bei Wiederverbindung\. <code>runner show</code> meldet den Übergang zu <code>abgemeldet</code> nach der letzten geprüften Freigabe\. Ein wiederholtes Abmelden bestätigt den aktuellen Zustand\. \(SP\-02\.10 · SP\-15\.03\)

- Der Server verwendet authentifizierte SSH\-Verbindungen je Runner wieder\. Während Tests laufen, darf er pro Host **einen** kommenden Testblock in einen eigenen, begrenzten Prozess\-RAM\-Puffer übertragen\. Erst mit der Zuteilung an einen freien, bereinigten Worker oder der bestätigten Übernahme durch eine passende Session an sicherer Grenze darf der Runner den Vorpuffer verwenden\. \(SP\-02\.04 · SP\-05\) Für aufeinanderfolgende Startblöcke darf der Server je Runner höchstens einen freien Startkanal derselben authentifizierten Verbindung bereithalten\. Voraussetzung sind die bestätigte Unterstützung durch den Runner und der vollständige, erfolgreiche Abschluss des vorherigen Blockdialogs\. Parallele Starts warten nicht auf diesen Kanal\. Nach einem Fehler oder Verbindungswechsel wird er verworfen\. Ein unklarer Start wird nicht blind erneut gesendet\.
- Bei freiem, bereinigtem und zugeteiltem Worker schreibt der Runner temporäre Arbeitsdateien direkt aus dem SSH\-Datenstrom an ihre Zielpfade im isolierten Disk\-Arbeitsbereich\. Fehlende unveränderliche Objekte veröffentlicht er nach der Inhaltsprüfung im gemeinsamen Disk\-Code\-Cache\. \(SP\-04\.01 · SP\-05\.01\)
- Pro Runner\-Host ist die Anzahl gleichzeitig nutzbarer Worker\-Slots konfigurierbar\. Das Limit gilt gemeinsam für alle Batches und umfasst zusätzliche Lern\- und Beschleunigungsversuche\. Bestätigte Änderungen wirken live\. Während einer reservierten Kalibrierreihe meldet <code>runner set-slots</code> den Konflikt mit der aktiven Kalibrier\-ID\. Beim Absenken laufen bestehende Aufgaben regulär aus, während neue Starts warten, bis unter dem neuen Limit wieder Kapazität frei ist\. \(SP\-02\.05 · SP\-02\.06\)
- Der Server\-Host kann über SSH, etwa über localhost, als gewöhnlicher Runner registriert werden\. Er verwendet denselben Ausführungscode und dieselben Regeln für Kapazität, Messung und Bereinigung\. \(SP\-02\.07\)
- **Rust ist die verbindliche Implementierungssprache für den gesamten ShardPacer\-Produktcode\.** Das umfasst die Testadapter und den ShardPacer\-Code, der die Pytest\-Hooks anbindet\. Der Runner stellt den Rust\-Adapter bereit\. Python, Pytest und die vom eingereichten Repository benötigten Plugins und Fixtures gehören zur Testumgebung\. \(SP\-02\.08\)

**Datenbankbetrieb\.** Auf jedem Runner gibt es je Zustandsverzeichnis ebenfalls genau einen SQLite\-Schreiber\. Parallele Agenten und Supervisoren übergeben Änderungen über eine begrenzte Warteschlange\. Der Schreiber fasst bereits wartende, unabhängige Ergebnisse ohne Sammelpause zusammen\. Eine SQLite\-Schreibsperre führt zu Wiederholungen mit wachsendem Abstand bis 64 ms\. Ab einer Sekunde Wartezeit setzt der betroffene Runner neue Starts aus\. Nach Aufhebung der Sperre arbeitet er selbstständig weiter\. Andere Runner bleiben einsetzbar\. Ein fehlgeschlagener Commit darf keine positive Quittung auslösen\. Der Runner sichert ein fertig ermitteltes Ergebnis vor der Übergabe an den Schreiber atomar im privaten Versuchsverzeichnis\. Nach Schreiber\- oder Serverausfall stellt er dasselbe Ergebnis wieder zu\. Eine vorübergehende Datenbanksperre allein löst keinen weiteren Teststart aus\. Nach dem passenden ACK dürfen überflüssige Arbeitsdaten entfallen\. Identitätsbindung, Schutz vor Doppelstart und die Zuordnung noch offener optionaler Dateien bleiben erhalten\.

Pro Datenbank liegt das vollständige Manifest nur einmal je Inhalt vor\. Testnachweise und Laufzeitumgebungen werden gemeinsam genutzt\. Kurze numerische Verweise verbinden sie mit den Arbeitsdaten\. Die vollständige Startfreigabe bleibt einschließlich Parameter und Manifest rekonstruierbar\. Beim Versionswechsel bleibt die Zuordnung aller vorhandenen Daten erhalten\. Die Datenbank übernimmt ältere Datensätze transaktional\. Ein erneutes Öffnen darf keine Datensätze duplizieren\. Vollständige Einzelmessungen werden verlustfrei als ganzzahlige Nanosekunden gespeichert, soweit der Wertebereich dies zulässt\. Schätzungen und Teilmessungen behalten ihre Zusatzinformationen\. Die Planung nutzt je vergleichbarer Reihe ausschließlich die jüngste gültige Messung nach SP\-17\.14\. Die Einzeldaten bleiben für Historie und gezieltes Bereinigen zugänglich\.

SQLite verwendet frei gewordene Seiten erneut\. Passive WAL\-Checkpoints laufen auch bei aktiven Lesern\. clean database \-\-all umfasst die Steuerung und alle registrierten Runner\. \-\-runner HOST wählt ausschließlich diesen Runner\. Die Vorschau verändert keine Daten\. Erst \-\-apply beauftragt das Freigeben ungenutzter SQLite\-Seiten im Leerlauf\. Vor VACUUM müssen der temporäre Platzbedarf und mindestens 10 GB Reserve gedeckt sein\. Aktive Pflichten, Testergebnisse, Quittungen und Laufzeithistorie bleiben erhalten\.

**SSH\-Diagnose\.** Beim Start, Registrieren, Erhöhen des Limits und bei <code>runner check HOST</code> gilt ein Richtwert von zwei Sitzungen je Worker plus vier Reserve\. Das ist eine Diagnose ohne Eingriff in die Serverkonfiguration\. SP\-02\.18 bis SP\-02\.23 regeln Prüfung, Warnung und dauerhafte Zählung\.

<a id="artifact-53502d424c4f434b2d364852334731443553523138464b43384636344359544a514731"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3630474344485241545141475a50315335365150414a41534146"></a>

#### SP\-REQ\-60GCDHRATQAGZP1S56QPAJASAF — Ein zentraler Steuerungsserver

normative\_force: Muss

Ein einziger Steuerungsserver nimmt Testaufträge direkt als Batches entgegen und verwaltet eine gemeinsame Warteschlange aller zugelassenen Batches\.

artifact\_type: requirement

revision: 65

<a id="artifact-53502d424c4f434b2d32305250313336504156453839465157453752564b35444d5130"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d374e30593348585046524a425754463050335a3638375a5a4647"></a>

#### SP\-REQ\-7N0Y3HXPFRJBWTF0P3Z687ZZFG — Dauerhafte Steuerungsdaten in SQLite 3

normative\_force: Muss

Der Steuerungsserver speichert Versuche, Ergebnisse, Artefaktzuordnungen, Bestätigungszustände und Laufzeitmessungen dauerhaft in SQLite 3 auf dem Steuerungshost\. Beim Versionswechsel bleibt die Zuordnung aller vorhandenen Daten erhalten\. Die Datenbank übernimmt ältere Datensätze transaktional\. Ein erneutes Öffnen darf keine Datensätze duplizieren\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d36303341343034445731474e57545853324d3650354239504730"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d355a504b43345850515a303339364d485737303247423450584d"></a>

#### SP\-REQ\-5ZPKC4XPQZ0396MHW702GB4PXM — Unbeaufsichtigte SSH\-Anmeldung

normative\_force: Muss

Der Server kann sich an jedem geeigneten, als Runner registrierten Rechner per SSH\-Public\-Key\-Authentifizierung ohne interaktive Eingabe anmelden, wenn das SSH\-Ziel erreichbar ist und das Zielkonto den öffentlichen Schlüssel des Servers zulässt\. Passwort\- und interaktive Anmeldung sind ausgeschlossen\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d355036534b354e39395948573945444853334d39303351473639"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d36413234473442445a3842475642475735324a324b4238303939"></a>

#### SP\-REQ\-6A24G4BDZ8BGVBGW52J2KB8099 — Registrierten SSH\-Hostschlüssel prüfen

normative\_force: Muss

Der Server prüft den SSH\-Hostschlüssel eines Runners gegen den registrierten Schlüssel, bevor er ihm Arbeit überträgt\.

artifact\_type: requirement

revision: 65

<a id="artifact-53502d424c4f434b2d374d3843334657364e505a353946375653353858304731325459"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3653385759455a5039473548323648355648595a583847344651"></a>

#### SP\-REQ\-6S8WYEZP9G5H26H5VHYZX8G4FQ — SSH\-Verbindungen wiederverwenden

normative\_force: Muss

Der Server verwendet die authentifizierte SSH\-Verbindung eines Runners für weitere Übertragungen wieder\. Muss die Verbindung neu aufgebaut werden, gelten erneut die registrierte Hostidentität und die unbeaufsichtigte Anmeldung nach SP\-02\.02 und SP\-02\.03\. Für aufeinanderfolgende Startblöcke darf der Server je Runner höchstens einen freien Startkanal derselben authentifizierten Verbindung bereithalten\. Voraussetzung sind die bestätigte Unterstützung durch den Runner und der vollständige, erfolgreiche Abschluss des vorherigen Blockdialogs\. Parallele Starts warten nicht auf diesen Kanal\. Nach einem Fehler oder Verbindungswechsel wird er verworfen\. Ein unklarer Start wird nicht blind erneut gesendet\.

artifact\_type: requirement

revision: 65

<a id="artifact-53502d424c4f434b2d32473047414b543448474142524e4e4a324d5a4a43364a5a3357"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d31594e4d51304339364447574b3051414435324235433358414a"></a>

#### SP\-REQ\-1YNMQ0C96DGWK0QAD52B5C3XAJ — Gemeinsames Slotlimit eines Hosts

normative\_force: Muss

Das wirksame Worker\-Limit eines Hosts gilt für alle gleichzeitig belegten Slots\. Reguläre, Lern\- und Beschleunigungsversuche zählen mit\. Während einer exklusiven Kalibrierreihe ist das Kandidatenlimit gemäß SP\-14\.04 wirksam\.

artifact\_type: requirement

revision: 63

<a id="artifact-53502d424c4f434b2d335946464857524443474d525a5236595a473734324532303037"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d35514d3453565941414642425945515742575738364454353550"></a>

#### SP\-REQ\-5QM4SVYAAFBBYEQWBWW86DT55P — Slotlimit im Betrieb senken

normative\_force: Muss

Ein bestätigtes neues Slotlimit gilt sofort für neue Starts\. Während einer Hostkalibrierung gilt die Reservierung gemäß SP\-14\.04\. Beim Absenken laufen bestehende Versuche aus\. Neue Starts warten, bis wieder Kapazität unter dem Limit frei ist\.

artifact\_type: requirement

revision: 63

<a id="artifact-53502d424c4f434b2d3432575a44505834444e5a44534439475a4d5944574648485442"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3159374d443458513452344533314b48354858375451544a4453"></a>

#### SP\-REQ\-1Y7MD4XQ4R4E31KH5HX7TQTJDS — Steuerungshost als Runner

normative\_force: Muss

Der Steuerungshost kann über SSH als gewöhnlicher Runner mit denselben Regeln für Kapazität, Ausführung und Bereinigung registriert werden\.

artifact\_type: requirement

revision: 63

<a id="artifact-53502d424c4f434b2d36344b43345051464a43415a5759304a42363051314248423858"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3130534b394541374535503641455945464b4859524151365a59"></a>

#### SP\-REQ\-10SK9EA7E5P6AEYEFKHYRAQ6ZY — Produktkomponenten in Rust

normative\_force: Muss

Der gesamte ShardPacer\-Produktcode ist in Rust implementiert\. Das umfasst Server, Scheduler, Dispatcher, SSH\-Transport, Runner\-Steuerung, CLI, Monitor und sämtliche von ShardPacer bereitgestellten Testadapter einschließlich der Pytest\-Hook\-Anbindung\. Die Verteilungsentscheidung liegt beim Rust\-Scheduler\. Zur Ausführung eingereichter Python\-Tests verwendet der Runner den Interpreter und Pytest der gebundenen Testumgebung\.

artifact\_type: requirement

revision: 63

<a id="artifact-53502d424c4f434b2d35335250364847464e3038484e41344356375441373844483750"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3338344d48565032514634473944414a4233354e335848335a56"></a>

#### SP\-REQ\-384MHVP2QF4G9DAJB35N3XH3ZV — Runner während eines laufenden Batches hinzufügen

normative\_force: Muss

Während ein Batch läuft, kann der Bediener einen weiteren Runner mit runner add registrieren\. Sobald SSH\-Anmeldung und Hostschlüsselprüfung erfolgreich sind, berücksichtigt der Scheduler die freien, geeigneten Slots des Runners bei der nächsten Zuteilung nach der geltenden Batch\-Rangfolge\. Hat nur dieser Runner einen freien, geeigneten Slot für einen startbereiten Test des vorrangigen Batches, startet der Test dort unter derselben Batch\-ID\. Dafür sind weder ein Neustart des Steuerungsservers noch eine erneute Einreichung nötig\. Bereits laufende Versuche laufen unter ihrer bisherigen Versuchs\-ID weiter\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d3151353656335152334559424459583831423956353836445346"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3452585235544156323844324431413658585a44574a4646464b"></a>

#### SP\-REQ\-4RXR5TAV28D2D1A6XXZDWJFFFK — Runner geordnet aus der Verteilung nehmen

normative\_force: Muss

Mit der bestätigten Abmeldung speichert der Server den Zustand draining und beendet die Vergabe weiterer Freigaben\. Reine Vormerkungen fallen sofort weg\. Bereits versandte Freigaben bleiben bis zum nachgewiesenen Entzug oder zur Klärung ihrer Annahme der bisherigen Belegung zugeordnet\. Auch eine offene Session erhält keine weitere Freigabe für einen unabhängigen Test\. Ein begonnener unteilbarer Verbund erreicht seine sichere Grenze\. Ergebnisse, Einzelbestätigungen und Bereinigung werden unter den bisherigen Kennungen auch nach Wiederverbindung abgeschlossen\. Erst nach Freigabe aller Belegungen endet die Abmeldung\.

artifact\_type: requirement

revision: 60

<a id="artifact-53502d424c4f434b2d3757434a314353574358474a30524434334d5346454752594b52"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3245374737524a39433943464d4644354151534e305a37365433"></a>

#### SP\-REQ\-2E7G7RJ9C9CFMFD5AQSN0Z76T3 — Linux als Plattform für Steuerung und Runner

normative\_force: Muss

Version 1 unterstützt Linux als Betriebssystem für den Steuerungsserver und die Runner\. Jeder produktive Testaufruf wird auf einem geeigneten Linux\-Runner ausgeführt\.

artifact\_type: requirement

revision: 58

<a id="artifact-53502d424c4f434b2d37304b384246373142445359484e42304d594643335636565057"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3237474e4650424b47484a4e37323238383144524446514a514d"></a>

#### SP\-REQ\-27GNFPBKGHJN722881DRDFQJQM — Ergebnisse auf eigenem SQLite\-Schreibthread dauerhaft bestätigen

normative\_force: Muss

Ein eigener Schreibthread des Steuerungsservers verwendet rusqlite mit einer dauerhaften SQLite\-Verbindung und wiederverwendeten vorbereiteten Anweisungen\. Ergebnisübernahme und dauerhafter Commit laufen abseits der Zuteilung\. Der Server bestätigt jeden Versuch erst nach dauerhafter Übernahme aller zu seinem Ausgang gehörenden Pflichtartefakte und erfolgreichem Commit seiner Zuordnung\. Ein Schreibfehler lässt die Lieferung unbestätigt\. Auf jedem Runner gibt es je Zustandsverzeichnis ebenfalls genau einen SQLite\-Schreiber\. Parallele Agenten und Supervisoren übergeben Änderungen über eine begrenzte Warteschlange\. Der Schreiber fasst bereits wartende, unabhängige Ergebnisse ohne Sammelpause zusammen\. Eine SQLite\-Schreibsperre führt zu Wiederholungen mit wachsendem Abstand bis 64 ms\. Ab einer Sekunde Wartezeit setzt der betroffene Runner neue Starts aus\. Nach Aufhebung der Sperre arbeitet er selbstständig weiter\. Andere Runner bleiben einsetzbar\. Ein fehlgeschlagener Commit darf keine positive Quittung auslösen\.

artifact\_type: requirement

revision: 60

<a id="artifact-53502d424c4f434b2d37564146334a374b5a39433538484857444535395146504d3856"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3158334250573854474b4835544e343539444b38335835414b46"></a>

#### SP\-REQ\-1X3BPW8TGKH5TN459DK83X5AKF — Steuerung unabhängig vom Terminal als Benutzerdienst betreiben

normative\_force: Muss

Der Steuerungsserver läuft auf Linux dauerhaft unter einem Benutzerkonto ohne Root\-Rechte\. Das Öffnen, Schließen oder Trennen eines Clients oder Monitors lässt laufende Aufträge und den weiter erreichbaren Dienst unberührt\.

artifact\_type: requirement

revision: 57

<a id="artifact-53502d424c4f434b2d365654454256434156333941515337335754474e513257504246"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d303732305a33584d5839394b37423752474e4a364d4336574854"></a>

#### SP\-REQ\-0720Z3XMX99K7B7RGNJ6MC6WHT — Korrigiertes SQLite mitliefern

normative\_force: Muss

Controller und Runner liefern über rusqlite eine eingebundene SQLite\-Version ab 3\.51\.3 mit\. Der freizugebende Build weist die geladene Version, kompatible Bestandsdaten und aktuelle Lizenzunterlagen nach\.

artifact\_type: requirement

revision: 18

<a id="artifact-53502d424c4f434b2d3458523735474252463038474342594e304d4345593134415a31"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3238445257474d5334413832375251504b52444d343941473459"></a>

#### SP\-REQ\-28DRWGMS4A827RQPKRDM49AG4Y — WAL einmal im Leerlauf verkleinern

normative\_force: Muss

Nur beim ersten Leerlauf nach Start oder Arbeit und bei mehr als 8 MiB WAL versucht der vorhandene Controller\-Schreiber außerhalb einer Transaktion einmal wal\_checkpoint\(TRUNCATE\)\. Offene Batches, Belegungen, Ermittlung, Kalibrierung, Lieferungen oder wartende Schreibaufträge verhindern den Versuch\.

artifact\_type: requirement

revision: 18

<a id="artifact-53502d424c4f434b2d3542543850384433434638323856434533583037593257393436"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d354d315742323833514238344142425932314e36325952425647"></a>

#### SP\-REQ\-5M1WB283QB84ABBY21N62YRBVG — Wartung bei belegter Datenbank verschieben

normative\_force: Muss

Der Wartungsversuch wartet nicht auf Sperren und stellt die normale Sperrbehandlung auf jedem Rückweg wieder her\. Bei BUSY wartet er bis zur nächsten Leerlaufphase\. Größe vorher und nachher, Dauer, Ergebnis und Fehler sind beobachtbar\. Eine Messung stößt keine weitere Wartung an\.

artifact\_type: requirement

revision: 18

<a id="artifact-53502d424c4f434b2d3543454a4647574d4334383051383452323354585657414a574e"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3636594b443346414e48394359535253423237424e3153575243"></a>

#### SP\-REQ\-66YKD3FANH9CYSRSB27BN1SWRC — Pytest\-Grenzen mit kompakten Startdaten prüfen

normative\_force: Muss

Store::boundary ordnet eine Meldung in der Schreibtransaktion über leader und attempt mit attempts\.start zu\. Schlüssel und Selektor werden geprüft\. Identitätsprüfung, Export und die vorgelagerte Originalabfrage bei Endkopien behalten den vollständigen Nachweis\.

artifact\_type: requirement

revision: 19

<a id="artifact-53502d424c4f434b2d3435315130374e4144483931535356324a593152444333355733"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d34463350353646514654385130385a535747364d484652474158"></a>

#### SP\-REQ\-4F3P56FQFT8Q08ZSWG6MHFRGAX — SSH\-Kapazität automatisch prüfen

normative\_force: Muss

Pro aktivem SSH\-Runner prüft der Controller bei Serverstart, Registrierung, höherem Worker\-Limit und runner check HOST die gemeinsame Sitzungskapazität\. Automatische Prüfungen laufen im Hintergrund ohne sudo\. Serverstart und Testzuteilungen warten nicht\. Die manuelle Prüfung meldet den Befund\.

artifact\_type: requirement

revision: 20

<a id="artifact-53502d424c4f434b2d365434485845434b523339463556513242505231505637344659"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d35474747584a3243563139365853574358564550594d42473138"></a>

#### SP\-REQ\-5GGGXJ2CV196XSWCXVEPYMBG18 — Wiederverwendete Sitzungen messen

normative\_force: Muss

Pro Runner läuft höchstens eine zeitlich begrenzte Prüfung auf einer eigenen kurzlebigen Verbindung mit registriertem SSH\-Zugang\. Bis zum Richtwert 2 × Worker\-Limit \+ 4 zählt sie parallele Sitzungen derselben Verbindung anhand von SSH\_CONNECTION einschließlich der Steuersitzung\. Bei Ablehnung, unklarem Ergebnis oder Erreichen des Richtwerts schließt sie alle Prüfsitzungen\. Veraltete Befunde gelten nicht\.

artifact\_type: requirement

revision: 20

<a id="artifact-53502d424c4f434b2d35343650543142435a43395651533835373234523159465a3553"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d305a30575134504d415839583553514a5251354d574547463133"></a>

#### SP\-REQ\-0Z0WQ4PMAX9X5SQJRQ5MWEGF13 — Zu geringe Sitzungskapazität melden

normative\_force: Muss

Bei bestätigter Ablehnung unter dem Richtwert erscheinen englische Warnungen in Serverprotokoll, Runners und runner check mit Host, beobachteter Kapazität, Worker\-Limit, Richtwert und MaxSessions\-Empfehlung\. Erfolg zeigt die Untergrenze und hebt die Warnung auf\. Unklare Befunde erscheinen als Unknown mit Grund\. Die Diagnose ändert weder Systemkonfiguration noch Slotlimit oder Einsatzbereitschaft\.

artifact\_type: requirement

revision: 19

<a id="artifact-53502d424c4f434b2d3233333935543730435638574542535045383630334a5042504a"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d36383037465730324335394e4556415750455038574452464736"></a>

#### SP\-REQ\-6807FW02C59NEVAWPEP8WDRFG6 — Bestätigte Sitzungsablehnungen einmal zählen

normative\_force: Muss

Jede bestätigte Ablehnung zählt genau einmal, auch bei erfolgreicher Ausweichanmeldung\. Eine neu abgewiesene Anfrage zählt erneut\. Mehrfachmeldungen, Verbindungswechsel allein, Authentifizierungsfehler, Timeout und Verbindungsabbruch erzeugen keine zusätzliche Ablehnung\.

artifact\_type: requirement

revision: 18

<a id="artifact-53502d424c4f434b2d3751414e303732464141393046395a3231425450593137524535"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3443344a33325643353939465a52574b5a453759564b41363548"></a>

#### SP\-REQ\-4C4J32VC599FZRWKZE7YVKA65H — SSH\-Zähler dauerhaft und getrennt speichern

normative\_force: Muss

Der Controller speichert in SQLite Anzahl, erste und letzte Ablehnung in UTC je Runner und Herkunft runtime oder probe\. Betriebsfälle erhalten, soweit eindeutig, die Batch\-ID\. Nicht zuordenbare Betriebsfälle bleiben getrennt\. Prüfungen sind keinem Batch zugeordnet und gehen nicht in die Betriebszahlen ein\.

artifact\_type: requirement

revision: 18

<a id="artifact-53502d424c4f434b2d3230594b30434756354639585139505636563941314647353058"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d364e5a364b4a4452364439335356584b5243474237335036524e"></a>

#### SP\-REQ\-6NZ6KJDR6D93SVXKRCGB73P6RN — SSH\-Zähler ohne Verzögerung nachführen

normative\_force: Muss

Der vorhandene Schreibthread sichert zusammengefasste Zähler wiederholbar ohne Doppelzählung, synchrone Einzeltransaktion oder Abhängigkeit der Starts und ACKs\. Bei Schreibproblemen bleiben Änderungen zur Wiederholung vorgemerkt und der Rückstand sichtbar\. Geordnetes Beenden sichert offene Werte\. Gespeicherte Werte überstehen Neustarts\. Netzwerkadressen, Schlüssel und Rohprotokolle gehören nicht in die Statistik\.

artifact\_type: requirement

revision: 18

<a id="artifact-53502d424c4f434b2d36415247423642544e53384e5042504d3435503247374d353631"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3553324b473439314258384b54394a56375154503539514b4436"></a>

#### SP\-REQ\-5S2KG491BX8KT9JV7QTP59QKD6 — Benötigte Buildwerkzeuge vor der Verteilung prüfen

normative\_force: Muss

Der Runner prüft vor der Zuteilung die im Buildprofil benötigten Werkzeuge und deren Zusammenspiel\. Bei nativen C\- und C\+\+\-Builds umfasst das die angeforderte Compiler\- und Assemblerkette und ausdrücklich verlangte Zusatzwerkzeuge wie gcov\. Das Ergebnis gilt nur für dasselbe Werkzeugprofil\. Unbenötigte Programme sind keine Voraussetzung\.

artifact\_type: requirement

revision: 9

<a id="artifact-53502d424c4f434b2d33545946315348343434383933524147444e5735344b57513343"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3557564141574a35523639413038435735384a33595a50384159"></a>

#### SP\-REQ\-5WVAAWJ5R69A08CW58J3YZP8AY — Geeignete Runner bei Profilkonflikten auswählen

normative\_force: Muss

Bei einer vor dem Start festgestellten Unverträglichkeit prüft der Controller die weiteren zugelassenen Runner desselben Auftrags\. Er wählt einen passenden Runner unter Wahrung von Priorität und Slotlimit\. Ohne passenden Runner nennt er die ermittelten Gründe\. Ein bereits gestarteter Test, ein Testfehler oder eine unklare Startbestätigung löst keinen solchen Wechsel aus\.

artifact\_type: requirement

revision: 9

<a id="artifact-53502d424c4f434b2d35354b563243375a325639443456344631485630323444375158"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3339454e4b394a5a5244394d5a38355238303853394842304b53"></a>

#### SP\-REQ\-39ENK9JZRD9MZ85R808S9HB0KS — Wirksame Isolation auf Wunsch prüfen

normative\_force: Muss

Eine ausdrücklich angeforderte Runner\-Prüfung führt eine harmlose Funktionsprobe in der regulären Testumgebung aus\. Sie trennt die Eignung für normale Tests von der Fähigkeit, weitere isolierte Prozesse zu starten\. Eine optionale Einschränkung sperrt keinen sonst geeigneten Runner\. Die bestehenden Schutzregeln bleiben unverändert\.

artifact\_type: requirement

revision: 5

text\_direction: auto

<a id="artifact-53502d5345432d34475a473747424e4b574852374d453453434142344d444d304b"></a>

### Kommandozeile \(CLI\)

text\_direction: auto

<a id="artifact-53502d424c4f434b2d304a37365354395a455a5337365639414d5257364752484b4854"></a>

Alle Bedien\- und Verwaltungsaufgaben müssen mit <code>shardpacer</code> aus einer Shell oder einem CI\-Job ohne interaktives Terminal ausführbar sein\. Auf dem Steuerungshost startet <code>shardpacer server start</code> den zentralen Dienst\. Clientbefehle verwenden das konfigurierte Serverziel oder die globale Option <code>--server ZIEL</code>\. Mehrere Clients greifen auf dieselbe Warteschlange, dieselben Batch\-Prioritäten und Ergebnisse zu\. Mit <code>shardpacer monitor</code> lässt sich zusätzlich die Live\-TUI öffnen\. \(SP\-02 · SP\-15 · SP\-15\.01\)

Für Inhalt, Gliederung und Farbgestaltung der Hilfe auf allen Befehlsebenen gilt <code>https://github.com/cdoehn/specroad/releases/tag/v0.2.1</code>\. \(SP\-15\.12\)

text\_direction: auto

<a id="artifact-53502d5345432d35333934384d33574556453636315034484741544736505a4d44"></a>

#### Befehle

<a id="artifact-53502d424c4f434b2d35323430365243525a344537534a5a48454d4e384d524751594a"></a>

| Aufgabe | Befehle nach shardpacer | Verhalten |
| --- | --- | --- |
| \[text\_direction=auto\] Steuerungsdienst betreiben | \[text\_direction=auto\] server start, server status, server stop | \[text\_direction=auto\] Dienst starten, Erreichbarkeit prüfen und geordnet beenden\. Angenommene Aufrufe und bestätigte Ergebnisse bleiben beim Wiederanlauf zugeordnet\. \(SP\-15\.01\) |
| \[text\_direction=auto\] Batch\-Priorität ändern | \[text\_direction=auto\] batch set\-priority BATCH WERT | \[text\_direction=auto\] Den ganzzahligen Wert eines offenen Batches live ändern\. Der Server bestätigt die Speicherung und bewertet den Fokus sofort neu\. \(SP\-01\.04 · SP\-15\.02\) |
| \[text\_direction=auto\] Runner verwalten | \[text\_direction=auto\] runner add HOST \-\-ssh ZIEL \-\-slots N, runner list, runner show HOST, runner check HOST \[\-\-isolation\] \[\-\-program NAME\] \[\-\-library SONAME\] \[\-\-python UMGEBUNG\], runner set\-slots HOST N, runner set\-performance HOST \[\-\-worker WORKER\] \[\-\-profile KLASSE\], runner remove HOST | \[text\_direction=auto\] SSH\-Ziel und Slots registrieren, Verbindung und Hostschlüssel vom Steuerungshost aus prüfen, Belegung und Sperrgründe anzeigen\. Ein neu aufgenommener, geprüfter Runner kann bereits Tests des laufenden Batches übernehmen\. Bestätigte Slotänderungen wirken live\. Bei reservierter Kalibrierung zeigt die CLI den Konflikt\. Die Abmeldung bestätigt draining und sperrt auch Folgefreigaben in offenen Sessions\. Laufende Versuche, ausstehende Bestätigungen und Bereinigung werden geordnet abgeschlossen\. Eine Leistungsklasse kann für den Host oder einen einzelnen Worker gesetzt und durch Weglassen von \-\-profile zurückgesetzt werden\. \(SP\-17\.04 · SP\-02\.06 · SP\-02\.09 · SP\-02\.10 · SP\-15\.03\) Die gesonderte Prüfung im leeren Testarbeitsbereich trennt die normale Isolation von der optionalen Möglichkeit eines weiteren Benutzernamensraums\. Die Eignung des Runners bleibt unverändert\. \(SP\-02\.26\) Bei Angabe einer Prüfoption erfolgt ausschließlich die Vorprüfung\. Programm\- und Bibliotheksnamen sind wiederholbar\. Der Runner meldet für jeden Eintrag einen eigenen Befund\. Er führt keine angegebenen Programme aus und lädt keine angegebenen Bibliotheken\. \(SP\-15\.32\) |
| \[text\_direction=auto\] Tests auswählen und einreichen | \[text\_direction=auto\] test list \-\-repo REPO \-\-snapshot STAND \-\-env UMGEBUNG, batch submit \-\-repo REPO \-\-snapshot STAND \-\-env UMGEBUNG \[\-\-priority WERT\] AUSWAHL \[GRUPPEN\] \[\-\-single\-session\] | \[text\_direction=auto\] Der gewählte Adapter ermittelt die Testkennungen des angegebenen Stands\. Bei Pytest sind das die Node\-IDs\. Bei der Annahme bindet der Server den Batch an Codequelle, aufgelösten Snapshot, Umgebung, Auswahl und optionale Testgruppen\. Mit \-\-priority setzt der Aufrufer die Anfangspriorität \(Standard 0\)\. \(SP\-01\.02 · SP\-03\.04 · SP\-15\.04 · SP\-15\.17 · SP\-15\.18\) Mit \-\-single\-session läuft eine Pytest\-Auswahl in einem Pytest\-Prozess oder die lokale Android\-JVM\-Auswahl eines Builds in einem Gradle\-Aufruf\. \(SP\-10\.16\) |
| \[text\_direction=auto\] Erfolgreiche Einstellungen speichern und anzeigen | \[text\_direction=auto\] batch save\-profile BATCH NAME, batch profile NAME | \[text\_direction=auto\] Der Controller speichert Einstellungen eines abgeschlossenen Batches mit Exitcode 0 unter einem freien Namen\. Die Anzeige nennt unter anderem den Adapter, den Umgebungsverweis und die Git\-Optionen\. \(SP\-15\.28\) |
| \[text\_direction=auto\] Gespeicherte Einstellungen verwenden | \[text\_direction=auto\] test list \-\-repo REPO \-\-snapshot STAND \-\-profile NAME, batch submit \-\-repo REPO \-\-snapshot STAND \-\-profile NAME \[\-\-priority WERT\] AUSWAHL \[GRUPPEN\] | \[text\_direction=auto\] Das benannte Profil ersetzt \-\-env, \-\-adapter und die Git\-Optionen\. Die Werkzeugprüfung gilt für den aktuellen Stand\. Testauswahl, Priorität und Freigaben für Parallelkopien gelten pro Auftrag\. \(SP\-15\.28\) Die gemeinsame Sitzung bleibt bei Pytest und Android JVM im Profil erhalten\. \(SP\-10\.16\) |
| \[text\_direction=auto\] Warteschlange und Batches bedienen | \[text\_direction=auto\] status, batch list \[\-\-repo REPO\], batch show BATCH, batch tests BATCH, batch wait BATCH, batch cancel BATCH | \[text\_direction=auto\] Priorität je Batch, Fokus, Wartegründe, Fortschritt, ETA und Einzelteststatus abfragen\. Auf Abschluss warten oder einen ausgewählten Batch ausdrücklich abbrechen\. \(SP\-15\.09 · SP\-15\.11\) |
| \[text\_direction=auto\] Live\-Monitor öffnen | \[text\_direction=auto\] monitor | \[text\_direction=auto\] Öffnet die interaktive TUI\. Skripte lesen Fokus, Wartegründe und Belegung mit shardpacer \-\-json status\. \(SP\-15\.12\) |
| \[text\_direction=auto\] Ergebnisse, Versuche und Artefakte abrufen | \[text\_direction=auto\] batch results BATCH \[\-\-test TEST\], batch attempts BATCH \[\-\-test TEST\], batch diagnose BATCH, batch rerun\-failed BATCH \-\-repo REPO \[\-\-submit \-\-request\-id KENNUNG\], attempt show VERSUCH, attempt logs VERSUCH, attempt artifacts VERSUCH, artifact get ARTEFAKT \-\-output DATEI | \[text\_direction=auto\] Logisches Testergebnis und einzelne Versuche mit Host, Zweck, Phasenzeiten und Bestätigungsstand anzeigen\. Artefakte anhand der aufgelisteten Kennung herunterladen\. \(SP\-15\.14\) Die Diagnose ordnet bestätigte Fehlschläge und Infrastrukturereignisse nach Fehlerbild und Runner zu\. Sie zeigt den Stand, betroffene Versuche und die nächste Prüfung\. \(SP\-15\.33\) Die Vorschau benennt die nachgewiesenen Fehlschläge und mögliche Sperren\. Nur die ausdrückliche Bestätigung erzeugt bei identischem Quellstand und erhaltener Ausführungseinheit einen eigenen Auftrag\. \(SP\-15\.34\) |
| \[text\_direction=auto\] Laufzeiten abfragen | \[text\_direction=auto\] timing list \-\-repo REPO \[\-\-test TEST\] \[\-\-runner HOST\], timing remeasure \-\-repo REPO \-\-test\-id TEST\-ID \-\-runner HOST \-\-env UMGEBUNG \[\-\-worker WORKER\] | \[text\_direction=auto\] Laufzeithistorie und Lernabdeckung anzeigen\. Die Nachmessung öffnet einmalig den Lernvorrang für einen später eingereichten Erstlauf\. Mit \-\-worker wird die Nachmessung auf den angegebenen Worker begrenzt\. Messungen, Schätzungen und Teilmessungen tragen ihren jeweiligen Qualitätszustand\. \(SP\-15\.14 · SP\-09\.08\) |
| \[text\_direction=auto\] Workerzahl kalibrieren | \[text\_direction=auto\] calibration run HOST \-\-repo REPO \-\-snapshot STAND \-\-env UMGEBUNG \-\-tests\-from DATEI \-\-workers LISTE, calibration list, calibration show ID, calibration cancel ID | \[text\_direction=auto\] Kalibrierung für denselben Testsatz mit den angegebenen Workerzahlen, etwa 4,6,8, starten\. Unter der zurückgegebenen Kalibrier\-ID lässt sich die Reihe geordnet abbrechen\. Unter derselben ID sind die Dauern je Kandidat und der gespeicherte Grenzwert abrufbar\. \(SP\-15\.16 · SP\-14\.05\) |
| \[text\_direction=auto\] Einstellungen verwalten | \[text\_direction=auto\] config list, config get SCHLÜSSEL, config set SCHLÜSSEL WERT | \[text\_direction=auto\] Gültige Einstellungen und wirksame Werte ausgeben\. Dienstweite Werte gelten am angegebenen Server\. Runnerspezifische Werte werden mit \-\-runner HOST adressiert\. Die Priorität eines Auftrags wird über seine Batch\-ID geändert\. Der Server prüft Wert und Geltungsbereich und bestätigt die Änderung\. \(SP\-15\.15\) |
| \[text\_direction=auto\] Laufzeitdaten bereinigen | \[text\_direction=auto\] clean timings \-\-batch BATCH \-\-apply | \[text\_direction=auto\] Entfernt Lernwerte des Batches\. Gespeicherte Testergebnisse bleiben abrufbar\. \(SP\-17\.09 · SP\-15\.21\) |
| \[text\_direction=auto\] Testdaten bereinigen | \[text\_direction=auto\] clean tests \-\-test\-id TEST\-ID \-\-apply | \[text\_direction=auto\] Entfernt gespeicherte Testdetails dieser Identität über Batches hinweg\. \-\-all wählt alle bereinigbaren Testdaten\. \(SP\-11\.09 · SP\-15\.21\) |
| \[text\_direction=auto\] Cache bereinigen | \[text\_direction=auto\] clean cache \-\-runner HOST | \[text\_direction=auto\] Zeigt freigebbare Cache\-Daten dieses Hosts\. \-\-apply führt die Bereinigung aus\. \(SP\-06\.08 · SP\-15\.21\) |
| \[text\_direction=auto\] Gesamtbestand und Fortschritt | \[text\_direction=auto\] clean reset \-\-all, clean status ID | \[text\_direction=auto\] Zeigt den Gesamtbestand bzw\. den Fortschritt eines angenommenen Auftrags je Speicherort\. \(SP\-15\.22 · SP\-15\.23\) |
| \[text\_direction=auto\] SQLite\-Speicher freigeben | \[text\_direction=auto\] clean database \-\-all \[\-\-apply \[\-\-request\-id ID\]\], clean database \-\-runner HOST \[\-\-apply \[\-\-request\-id ID\]\] | \[text\_direction=auto\] Gibt ungenutzte Seiten im Leerlauf zurück\. Ohne \-\-apply erscheint eine Vorschau\. Bei Ausführung kann dieselbe \-\-request\-id für eine Wiederholung verwendet werden\. \(SP\-15\.21\) |

<a id="artifact-53502d424c4f434b2d33524844504a444b325430364e484537384631584a443142534e"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d36595931364436303933384238584b50464a3833464635565645"></a>

##### SP\-REQ\-6YY16D60938B8XKPFJ83FF5VVE — Steuerungsdienst per CLI betreiben

normative\_force: Muss

Die CLI kann den zentralen Dienst starten, seinen Zustand abfragen und ihn geordnet stoppen\. Nach dem Wiederanlauf bleiben angenommene Aufrufe und bestätigte Ergebnisse abrufbar\.

artifact\_type: requirement

revision: 63

<a id="artifact-53502d424c4f434b2d34484a57334a5a44513031304138364a4a304e4d31364e574751"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d315a46414b525433343642584353474b44504a3034375048425a"></a>

##### SP\-REQ\-1ZFAKRT346BXCSGKDPJ047PHBZ — Batch\-Priorität per CLI bedienen

normative\_force: Muss

Mit batch submit \-\-priority WERT lässt sich die Anfangspriorität angeben\. batch set\-priority BATCH WERT ändert die Priorität eines offenen Batches anhand seiner ID\. batch show BATCH und die JSON\-Ausgabe liefern den zuletzt bestätigten Wert im Feld batch\_priority\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d3552373337595453304341524435415757454e50563151365045"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d323447315a5132453042464e4a48585958364d56515841334753"></a>

##### SP\-REQ\-24G1ZQ2E0BFNJHXYX6MVQXA3GS — Runner per CLI verwalten

normative\_force: Muss

Die CLI kann Runner mit SSH\-Ziel und Slots registrieren, anzeigen, prüfen, umkonfigurieren und abmelden\. Bei der Abmeldung enden neue Zuteilungen\. Laufende Arbeit wird geordnet abgeschlossen\. Die bestätigte Abmeldung und ihre sichere Fertigstellung folgen SP\-02\.10\.

artifact\_type: requirement

revision: 63

<a id="artifact-53502d424c4f434b2d3141425a375142334e305034485839374e563858475837565245"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3438393138374537414e53575a544d534237465058473934485a"></a>

##### SP\-REQ\-489187E7ANSWZTMSB7FPXG94HZ — Ergebnisse und Versuchshistorie abrufen

normative\_force: Muss

Die CLI kann Ergebnisse, einzelne Versuche, Logs, Pflichtartefakte und Laufzeitwerte nach ihrer Zuordnung am zentralen Server abrufen\. Eine Abfrage erhält den tatsächlich gespeicherten Zustand\. Über timing remeasure kann der Bediener die einmalige Nachmessung nach SP\-09\.08 vormerken\.

artifact\_type: requirement

revision: 66

<a id="artifact-53502d424c4f434b2d3537463831595846475345583845474b504d5a35393352595134"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3654484e30354e363943443059334b355a3956583154585a4552"></a>

##### SP\-REQ\-6THN05N69CD0Y3K5Z9VX1TXZER — Konfiguration per CLI verwalten

normative\_force: Muss

Die CLI zeigt gültige Einstellungen und wirksame Werte und wendet zulässige Änderungen mit dem dokumentierten Konfigurationsbefehl an\. Bei einer Änderung des Vorpufferbudgets oder beim Ausschalten des Vorladens gilt die Betriebsregel aus SP\-05\.02\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d36363456514a5a385a34455646485458525a4e355a563851334e"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d333043483330453646584253433437503454434b4b4a30595054"></a>

##### SP\-REQ\-30CH30E6FXBSC47P4TCKKJ0YPT — Kalibrierung per CLI bedienen

normative\_force: Muss

Die CLI startet eine Kalibrierreihe für Host, Snapshot, Umgebung, Testliste und Workerzahlen, zeigt ihre Ergebnisse und das wirksame Limit an und kann die Reihe über calibration cancel ID geordnet abbrechen\.

artifact\_type: requirement

revision: 66

<a id="artifact-53502d424c4f434b2d3147365830444a463741363957474e58353547304a5046434343"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d335738484a41434838354359454536323233594a323645573230"></a>

##### SP\-REQ\-3W8HJACH85CYEE6223YJ26EW20 — Optionale Testgruppen beim Einreichen angeben

normative\_force: Muss

Der Aufrufer kann jeder Pytest\-Auswahl bei batch submit optional Gruppen aus vollständigen Pytest\-Node\-IDs mitgeben\. Die Gruppenvorgaben gelten nur für diesen Batch\. Die CLI unterstützt die wiederholbare Option \-\-group und für große Listen \-\-groups\-from DATEI\. Beide Formen sind ohne Datei im getesteten Repository nutzbar\.

artifact\_type: requirement

revision: 63

<a id="artifact-53502d424c4f434b2d374a5432564831564e305653593851303532525234444850515a"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3742484d3232505a43533346435151345454314e374d31394838"></a>

##### SP\-REQ\-7BHM22PZCS3FCQQ4TT1N7M19H8 — Gesamte Testauswahl als einen Pytest\-Aufruf einreichen

normative\_force: Muss

Bei jeder Auswahlform kann der Aufrufer mit \-\-single\-session alle ausgewählten Tests zu einer verbindlichen Ausführungseinheit zusammenfassen\. Ein geeigneter Runner führt sie in der regulären Collection\-Reihenfolge in einem Pytest\-Aufruf mit gemeinsamem Fixture\-Zustand aus\. Die Vorgabe gehört zu den ursprünglichen Daten der Request\-ID\. Jeder Test behält seine eigenen Ergebnisse und Zeiten\.

artifact\_type: requirement

revision: 59

<a id="artifact-53502d424c4f434b2d363335594a575243454b314e3457435046424444464332463359"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d30585751535945415139583735384b5254593758503152535659"></a>

##### SP\-REQ\-0XWQSYEAQ9X758KRTY7XP1RSVY — Testadapter beim Einreichen auswählen \(V2\)

normative\_force: Muss

In Version 2 können test list und batch submit mit \-\-adapter cargo die Rust\-Tests des gewählten Stands adressieren\. Ohne Adapteroption gilt weiterhin Pytest\. Der Server bindet die gewählte Adapterkennung an den Batch und seine Request\-ID, auch wenn dieselbe Codequelle Python\- und Rust\-Tests enthält\.

artifact\_type: requirement

revision: 58

<a id="artifact-53502d424c4f434b2d31564d325130324a564341393043585245315a33583746573756"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3156544b503950564654484453575653474d53423933514e4459"></a>

##### SP\-REQ\-1VTKP9PVFTHDSWVSGMSB93QNDY — Skriptauftrag mit externer Beschreibung einreichen \(V3\)

normative\_force: Muss

Die CLI nimmt mit batch submit \-\-adapter script \-\-job\-from DATEI oder \-\-job\-from \- eine versionierte JSON\-Beschreibung zusätzlich zu Codequelle, Snapshot und Umgebung an\. Version 1 des Formats beschreibt je Einreichung einen Prozess durch argv, eine Zuordnung von Eingabenamen zu lokalen Quelldateien oder geprüften SHA\-256\-Objektreferenzen und eine Liste erforderlicher Ergebnisdateien oder Verzeichnisse\. Die optionalen Freigaben repeat\_safe und parallel\_safe haben den Standardwert false\. Unbekannte Formatversionen, unzugängliche Eingaben und unzulässige Pfade liefern eine Diagnose vor der Annahme\. Der Auftrag erfordert keine ShardPacer\-Datei im Repository\.

artifact\_type: requirement

revision: 58

<a id="artifact-53502d424c4f434b2d34474159564134365358383042385639424b4834434831574453"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d354d594131513236573038334754375131474d414d574e445142"></a>

##### SP\-REQ\-5MYA1Q26W083GT7Q1GMAMWNDQB — Umfang einer Bereinigung auswählen

normative\_force: Muss

clean timings und clean tests akzeptieren \-\-batch BATCH, \-\-test\-id TEST\-ID, \-\-repo REPO, \-\-runner HOST und \-\-before ZEIT\. Die Test\-ID bezeichnet die genaue Identität einschließlich Codestand\. batch tests und timing list zeigen diese ID an\. Filter wirken als Schnittmenge\. Bei Laufzeiten und Testergebnissen bezeichnet HOST den ausführenden Runner\. clean cache akzeptiert \-\-repo, \-\-runner für den Speicherort und \-\-before\. ZEIT ist ein UTC\-Zeitpunkt nach RFC 3339\. Es zählen Beobachtung, bestätigter Abschluss bzw\. letzte Nutzung strikt vor ZEIT\. Anstelle der Filter wählt \-\-all den gesamten Bestand dieser Datenart\. Fehlende Auswahl, unzulässige Kombinationen und ungültige Werte liefern Exitcode 2\. Ohne \-\-apply zeigen die Befehle Umfang, Treffer, geschützte Objekte und unerreichbare Speicherorte als Vorschau\. Die globale JSON\-Ausgabe unterstützt dieselben Angaben\. clean database \-\-all umfasst die Steuerung und alle registrierten Runner\. \-\-runner HOST wählt ausschließlich diesen Runner\. Die Vorschau verändert keine Daten\. Erst \-\-apply beauftragt das Freigeben ungenutzter SQLite\-Seiten im Leerlauf\. Vor VACUUM müssen der temporäre Platzbedarf und mindestens 10 GB Reserve gedeckt sein\. Aktive Pflichten, Testergebnisse, Quittungen und Laufzeithistorie bleiben erhalten\.

artifact\_type: requirement

revision: 45

<a id="artifact-53502d424c4f434b2d32575741473441544d573854315359595251545738514e43444b"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d33523652484e413351543837334159593758325344544a375243"></a>

##### SP\-REQ\-3R6RHNA3QT873AYY7X2SDTJ7RC — Verteilte Bereinigung nachvollziehen

normative\_force: Muss

Der Steuerungsdienst bindet jeden angenommenen \-\-apply\-Auftrag dauerhaft an eine Auftrags\-ID, seine Auswahl und den bei Annahme vorhandenen Bestand\. Eine optionale \-\-request\-id bestätigt bei identischer Wiederholung denselben Auftrag, abweichende Parameter ergeben Exitcode 2\. Ohne Standortfilter erfasst die Auswahl die verwalteten Kopien auf dem Steuerungshost und auf allen erfassten Runnern mit Restbestand\. Spätere Daten bleiben erhalten\. clean status ID meldet je Speicherort ausstehende, entfernte, geschützte oder fehlgeschlagene Arbeit\. Die Annahme mit Exitcode 0 ist vom Abschluss unterscheidbar\. Nach Neustart oder Wiederkehr desselben geprüften Runners werden offene Arbeiten idempotent fortgesetzt und Schutzbedingungen unmittelbar vor dem Entfernen erneut geprüft\. Ausstehende und fehlgeschlagene Speicherorte verhindern die Meldung eines erfolgreichen Gesamtabschlusses\.

artifact\_type: requirement

revision: 44

<a id="artifact-53502d424c4f434b2d36375a4142423031424639325853533031305045415648344543"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d363741394a475839434e383758395852364739414a4744503332"></a>

##### SP\-REQ\-67A9JGX9CN87X9XR6G9AJGDP32 — Gesamten verwalteten Bestand zurücksetzen

normative\_force: Muss

clean reset verlangt \-\-all als einzige Bereichsauswahl und zeigt damit den verwalteten Gesamtbestand\. Mit \-\-apply setzt der Dienst ihn auf dem Steuerungshost und allen erfassten Runnern mit Restbestand zurück\. Dazu gehören Testergebnisse, Laufzeiten, Artefakte, Caches, Arbeits\- und Versandverzeichnisse, Dienstprotokolle, Kalibrierungen, Einstellungen und Hostregistrierungen\. Ein offener Batch, eine Belegung, eine ausstehende Ergebnisbestätigung, eine Kalibrierung oder eine laufende Bereinigung verhindert die Annahme\. Bis alle Standorte quittiert haben, bleiben neue Arbeit gesperrt und die nötigen Adress\- und Auftragsdaten verfügbar\. Nach Abschluss beginnt eine neue Instanzgeneration\. Alte Lieferungen können keine Daten zurückbringen\. Eine minimale Abschlussquittung ermöglicht Status und sichere Wiederholung nach Antwortverlust\. Installierte Programme, Benutzer\-Repositories, externe Umgebungen und persönliche SSH\-Dateien bleiben erhalten\.

artifact\_type: requirement

revision: 44

text\_direction: auto

<a id="artifact-53502d5345432d344d4750324252505843444853464444353442575435415a4d33"></a>

#### Einreichen und im Skript auf den Abschluss warten

text\_direction: auto

<a id="artifact-53502d424c4f434b2d364233354e4a5841415736354139503554335a414e564750454a"></a>

Für Testadapter erwartet <code>batch submit</code> eine von drei Auswahlformen\. Für Pytest sind sequenzielle Ersatzversuche standardmäßig erlaubt\. Mit <code>--no-retry</code> gilt ein Ausschluss für den Batch, mit <code>--no-retry-test NODEID</code> für einzelne ausgewählte Tests\. Der Skriptadapter verwendet ab V3 <code>--job-from</code>\. <code>--all</code> wählt die vollständige Testsuite des Snapshots\. Mit dem wiederholbaren <code>--test KENNUNG</code> lassen sich einzelne Tests angeben\. <code>--tests-from DATEI</code> liest eine UTF\-8\-Liste mit einer unveränderten Auswahlkennung des Adapters pro Zeile\. Bei Pytest ist das die vollständige Node\-ID\. <code>--tests-from -</code> liest dasselbe Format von der Standardeingabe\. Die Textausgabe von <code>test list</code> liefert dieses Zeilenformat\. So lassen sich auch Aufrufe mit Zehntausenden Tests ohne einzelne Shell\-Argumente pro Test einreichen\. Der Server gibt den Batch erst frei, wenn Auswahl und optionale Gruppenvorgaben vollständig übermittelt und geprüft sind\. Ergibt die vollständig eingelesene oder per Collection aufgelöste Auswahl null Tests, weist der Server den Aufruf mit Exitcode 2 ab\. Es entsteht kein startbarer Batch\. \(SP\-15\.04 · SP\-15\.05\)

**Adapterwahl ab Version 2\.** Für ein Cargo\-Projekt wählen <code>shardpacer test list --adapter cargo</code> und <code>shardpacer batch submit --adapter cargo</code> den Rust\-Adapter mit den üblichen Angaben zu Codequelle, Snapshot und Umgebung\. Der Aufrufer kann die gelisteten Auswahlkennungen weiterreichen\. Paket, Testziel und vollständiger Testname unterscheiden gleichnamige Tests\. Für die Vorbereitung und Laufzeitmessungen zählt die passende Kombination aus Codestand, Toolchain, Zielarchitektur und Buildkonfiguration\. Ohne Adapteroption gilt auch in V2 Pytest\. \(SP\-03\.18 · SP\-15\.19 · SP\-17\.06\)

Ab V3 wählen test list und batch submit zusätzlich ctest, flutter oder android\-jvm\. Ein Skriptauftrag verwendet batch submit \-\-adapter script \-\-job\-from mit einer externen Prozessbeschreibung\. \(SP\-03\.20 · SP\-03\.21 · SP\-03\.22 · SP\-15\.20\)

Bei <code>--all</code> erhält die Ermittlung eine <code>collection_id</code>\. Die Ermittlung konkurriert mit der angegebenen Anfangspriorität um einen geeigneten freien Slot\. Bei Gleichstand behält der aktive Batch Vorrang\. Ein eigenständiges <code>test list</code> nutzt freie Restkapazität\. Scheitert ein Modul oder Plugin vor der Batchannahme, liefert <code>submit</code> für die abgewiesene Auswahl Exitcode 2 und die Collection\-Diagnose\. Auch bereits gefundene Tests werden verworfen\. Ein angegebener Request\-Schlüssel bleibt für einen korrigierten Auftrag frei\. Eine bereits gebundene identische Einreichung liefert weiterhin den zuvor angenommenen Batch\. \(SP\-03\.16 · SP\-15\.05 · SP\-15\.06\)

**Optionale Testgruppen\.** Bei Pytest kann zu jeder der drei Auswahlformen <code>--group NODE-ID [NODE-ID ...]</code> wiederholt werden\. Jede Option bildet eine Gruppe\. Jede Node\-ID ist ein eigenes Argument\. Für viele Gruppen liest <code>--groups-from DATEI</code> ein UTF\-8\-JSON\-Array aus nichtleeren Arrays vollständiger Node\-IDs\. Die Datei darf außerhalb des Checkouts liegen\. Ihre Inhalte und direkt angegebene Gruppen ergänzen sich\. Ohne Gruppenoptionen und ohne <code>--single-session</code> gilt die normale Verteilung\. \(SP\-15\.17 · SP\-03\.14\)

**Gesamte Auswahl zusammen ausführen\.** <code>--single-session</code> bindet die gewählte Sammlung an einen regulären Pytest\-Aufruf\. Das gilt für <code>--all</code>, <code>--test</code> und <code>--tests-from</code>, auch über mehrere Transportlieferungen\. Zusätzliche Gruppenangaben werden wie üblich validiert\. Der Schalter ist Teil des Auftragsvergleichs für die Request\-ID\. Zwei Tests mit gemeinsam genutzten Daten in einem externen Dienst können so zusammen laufen\. <code>shardpacer batch submit --repo demo --snapshot HEAD --env pytests --all --single-session</code>\. \(SP\-15\.18 · SP\-03\.13\)

**Beispiel\.** <code>shardpacer batch submit --repo demo --snapshot HEAD --env pytests --all --group tests/test_flow.py::test_a tests/test_flow.py::test_b</code> wählt die ganze Suite\. A und B laufen in einem Pytest\-Aufruf\. Ein unabhängiger Test C bleibt frei verteilbar\. \(SP\-03\.13 · SP\-15\.17\)

Ein Gruppenmitglied muss bereits zur gewählten Auswahl gehören\. Überschneidungen werden zu einer Gruppe vereinigt, jeder ausgewählte Test wird dabei einmal als logischer Test eingeplant\. Für die Request\-ID vergleicht der Server die so zusammengefassten Benutzervorgaben sowie den Wert von \-\-single\-session\. Gleichwertige Gruppen vergleicht er unabhängig von der Schreibweise, dem Dateipfad und der Reihenfolge der Gruppenangaben\. Die Ausführungsreihenfolge bestimmt die reguläre Pytest\-Collection der Auswahl\. Ungültige Angaben werden mit Exitcode 2 vor der Annahme abgewiesen\. \(SP\-15\.05 · SP\-15\.06 · SP\-15\.07 · SP\-15\.17\)

Nach dauerhaft bestätigter Annahme gibt <code>batch submit</code> im Textmodus allein die Batch\-ID aus\. Mit <code>--json</code> steht sie im Feld <code>batch_id</code>\. Der Client kehrt zurück und der Batch läuft unabhängig weiter\. Ein Skript kann bei der Einreichung <code>--request-id SCHLÜSSEL</code> mitgeben\. Der Server bindet den Schlüssel je angegebener Codequelle atomar an den vollständig angenommenen Auftrag und dessen Batch\-ID\. Auch bei zwei gleichzeitigen identischen Einreichungen entsteht genau ein Batch\. Bei einer Wiederholung vergleicht der Server die eingereichten Auftragsdaten einschließlich Snapshot\-Angabe, Umgebung, Auswahl, zusammengefasster Gruppenvorgaben, Wert von \-\-single\-session und ursprünglicher Einreichpriorität \(Standard 0\)\. Eine identische Wiederholung behält den inzwischen live eingestellten Wert bei\. Für einen passenden Auftrag liefert er die bestehende Batch\-ID mit dem ursprünglich aufgelösten Snapshot und der gebundenen Auswahl\. Das gilt auch, wenn der angegebene Branch inzwischen einen anderen Stand hat\. Abweichende Auftragsdaten meldet er mit Exitcode 2 als Konflikt\. Neue, eigenständige Aufrufe dürfen dieselben Tests enthalten\. \(SP\-15\.06 · SP\-15\.07 · SP\-15\.08\)

<code>batch wait</code> liefert den dauerhaft gespeicherten Endzustand\. Beim regulären Abschluss speichert der Server mit dem letzten erforderlichen verwertbaren Ergebnis und seinen Pflichtartefakten im selben Transaktionsschritt den Ausgang nach Adapterregeln \(Exitcode 0 oder 1\)\. Mit einer wirksamen Pytest\-Fehlergrenze \(\-x oder \-\-maxfail=N\) stoppt die Startvergabe batchweit am Grenzwert\. Bereits laufende Tests beenden ihren Teardown\. batch tests zeigt die übrigen als „nicht ausgeführt“ samt Grund\. batch wait liefert nach Übernahme der ausstehenden Pflichtdaten Exitcode 1\. Bei einem bestätigten <code>batch cancel</code> speichert er den Abbruch \(4\)\. Ein ausdrückliches <code>pytest.exit</code> bei ausstehenden Tests beendet den Batch ebenfalls mit 4\. <code>batch show</code> zeigt Pytests eigenen Exitcode und den Grund\. Ist ein noch erforderliches Ergebnis nach einem nachgewiesenen Infrastrukturfehler endgültig unerreichbar und erlaubt der Adapter keine sichere Fortsetzung, speichert er den Infrastrukturfehler samt Grund \(3\)\. Vorübergehender Verlust der Verbindung, fehlender Fokus, belegte Slots oder ausstehende Bestätigung halten den Batch offen\. Ein Verbindungsfehler des wartenden Clients kann lokal Exitcode 3 liefern und verändert den Batchzustand nicht\. \(SP\-15\.09 · SP\-15\.10 · SP\-15\.13\) Läuft im Steuerungsserver nach dem Festschreiben des Endzustands noch die Erfassung des zugehörigen Commit\-Zeitpunkts, wartet <code>batch wait</code> auf das Ende dieser Erfassung\. Dies gilt auch für einen erst in diesem Zeitfenster eintreffenden Aufruf\. Der Endzustand selbst bleibt unverändert\. Eine abgebrochene Erfassung hält spätere Aufrufe nach einem Neustart nicht auf\.

Der Server ordnet konkurrierende Abschluss\-, Abbruch\- und Fehlerereignisse eindeutig\. Der erste dauerhaft festgeschriebene Endzustand bleibt auch nach Neustart verbindlich\. Mit diesem Übergang endet die Freigabe neuer Starts\. Bereits begonnene Versuche laufen bis zur sicheren Grenze\. Der Server bestätigt ihre Pflichtdaten weiterhin je Versuch und führt späte Meldungen in der Historie\. Ausstehende und nie gestartete Tests bleiben als solche erkennbar\. Ihr fehlendes Ergebnis verzögert weder einen bestätigten Abbruch noch einen endgültigen Infrastrukturfehler\. Wer nur das lokale Warten unterbricht, kann sich mit derselben Batch\-ID erneut verbinden\. \(SP\-11\.06 · SP\-15\.09 · SP\-15\.10 · SP\-15\.11\)

Beispiel für einen Codestand im Repository <code>specroad</code> und eine Testliste in <code>tests.txt</code>\.

```
batch_id=$(shardpacer batch submit --repo specroad --snapshot ff304e1e --env apply1 --priority 5 --tests-from tests.txt)
shardpacer batch set-priority "$batch_id" 10
shardpacer batch wait "$batch_id"
shardpacer --json batch results "$batch_id"
```

<a id="artifact-53502d424c4f434b2d304d4a4a44314d514441353148325133445a5642305159444530"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d314248434253314a4843443957363544513351414654424d4545"></a>

##### SP\-REQ\-1BHCBS1JHCD9W65DQ3QAFTBMEE — Testauswahl vollständig und skalierbar übergeben

normative\_force: Muss

Bei Testadaptern akzeptiert batch submit die vollständige Collection, wiederholbare einzelne Auswahlkennungen oder eine UTF\-8\-Liste aus Datei oder Standardeingabe\. Für Pytest sind dies vollständige Node\-IDs\. Ein Skriptauftrag ab V3 verwendet die Auftragsbeschreibung nach SP\-15\.20\. Zwei getrennte Aufrufe mit je 30\.000 Node\-IDs behalten ihre jeweilige Auswahl\. Ein eigenständiges test list belegt einen geeigneten freien Slot nur, wenn dafür weder ausführbare Batcharbeit noch eine wartende Ermittlung für eine Einreichung ansteht\. Bei Pytest schließt \-\-no\-retry automatische Ersatzversuche für den ganzen Batch aus\. \-\-no\-retry\-test NODEID ist für einzelne ausgewählte Node\-IDs wiederholbar\. Der Server bindet die gewählte Regel an die Einreichung\. Das getestete Repository benötigt dafür keine Anpassung\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d3032324d47465a483736534e50425456574a4752564535474b35"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d374e564e533835393641424a504e4b5853594157333639584337"></a>

##### SP\-REQ\-7NVNS8596ABJPNKXSYAW369XC7 — Nur vollständige, nichtleere Aufrufe annehmen

normative\_force: Muss

Der Server gibt den Batch erst nach vollständig übermittelter und erfolgreich aufgelöster Auswahl frei\. Eine leere Auswahl, fehlerhafte Gruppenvorgaben und ein Collection\-Fehler der übergebenen Auswahl führen zur atomaren Ablehnung mit Exitcode 2\. Weder ein abgebrochener Upload noch eine teilweise erfolgreiche Collection hinterlassen einen startbaren Teilbatch\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d3754414654334e363453353544374d45465238564a4841564733"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d374a48584e355847425653444d574e343851313147385a353843"></a>

##### SP\-REQ\-7JHXN5XGBVSDMWN48Q11G8Z58C — Einreichung mit Request\-ID wiederholen

normative\_force: Muss

Eine Request\-ID bindet je angegebener Codequelle atomar genau einen vollständigen Auftrag samt Batch\-ID, Auswahl, zusammengefassten Benutzervorgaben für Testgruppen, Einzelaufruf\-Option, ursprünglicher Einreichpriorität und ursprünglich aufgelöstem Snapshot\. Auch nach Live\-Prioritätsänderung oder Branch\-Wechsel erhält eine identische Wiederholung dieselbe Batch\-ID und die gespeicherte Auswahl\.

artifact\_type: requirement

revision: 65

<a id="artifact-53502d424c4f434b2d3359424831434754444433544d38565254544e4251353454334b"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d34454430423339354335425741414b35594e33394e354a334248"></a>

##### SP\-REQ\-4ED0B395C5BWAAK5YN39N5J3BH — Abweichenden Auftrag unter gleicher Request\-ID ablehnen

normative\_force: Muss

Unterscheiden sich ursprüngliche Auftragsdaten einschließlich Testgruppen, Einzelaufruf\-Option oder Einreichpriorität bei Wiederverwendung einer gebundenen Request\-ID, weist der Server die Einreichung mit Exitcode 2 ab\. Der bereits angenommene Auftrag bleibt erhalten\.

artifact\_type: requirement

revision: 65

<a id="artifact-53502d424c4f434b2d3551584848355830454d4b365a35444750463947334d4d354354"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3658375231425438364234473037355a37565753503641465242"></a>

##### SP\-REQ\-6X7R1BT86B4G075Z7VWSP6AFRB — Batch\-ID nach dauerhafter Annahme ausgeben

normative\_force: Muss

Nach dauerhafter Annahme gibt batch submit im Textmodus allein die Batch\-ID und in der JSON\-Ausgabe das Feld batch\_id zurück\. Der angenommene Batch läuft unabhängig vom Client weiter\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d344b514637545a484e4a364d31574436374d45484e4836395a34"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3152334a5a48475633484e364746514e30343748465a48485338"></a>

##### SP\-REQ\-1R3JZHGV3HN6GFQN047HFZHHS8 — Ersten dauerhaften Batch\-Endzustand erhalten

normative\_force: Muss

Bei konkurrierendem regulärem Abschluss, bestätigtem Abbruch oder endgültigem Infrastrukturfehler entscheidet der erste dauerhaft festgeschriebene Endzustand\. Beim regulären Abschluss wird der Ausgang mit dem letzten Pflichtresultat im selben Transaktionsschritt festgeschrieben\. Der Endübergang beendet die Vergabe neuer Freigaben\. Zuvor versandte Freigaben und verspätete Versuchsdaten werden unter der ursprünglichen Belegung abgeglichen\. Der gespeicherte Endzustand bleibt verbindlich\. An der batchweiten Pytest\-Fehlergrenze führt der Server ungestartete Tests mit dem Zustand „nicht ausgeführt“ und dem Grund „Pytest\-Fehlergrenze“\. Sie erhalten weder ein Testergebnis noch eine Laufzeitprobe\. Sobald die Ergebnisse aller tatsächlich gestarteten Tests samt Pflichtartefakten dauerhaft vorliegen, endet der Batch regulär mit Exitcode 1\. Fehlerzähler, Startsperre und Abschluss überstehen eine Wiederzustellung und den Serverneustart\. Beendet das Repository die Pytest\-Sitzung ausdrücklich, während ausgewählte Tests ausstehen, speichert der Server einen Batch\-Abbruch mit Exitcode 4\. Das gilt auch bei Pytest\-Originalcode 0\. batch show gibt den ursprünglichen Pytest\-Code und den Grund aus\. Sind mit dem letzten vollständigen Einzelresultat alle ausgewählten Tests abgeschlossen, gilt der reguläre Ausgang\. Läuft im Steuerungsserver nach dem Festschreiben des Endzustands noch die Erfassung des zugehörigen Commit\-Zeitpunkts, wartet \`batch wait\` auf das Ende dieser Erfassung\. Dies gilt auch für einen erst in diesem Zeitfenster eintreffenden Aufruf\. Der Endzustand selbst bleibt unverändert\. Eine abgebrochene Erfassung hält spätere Aufrufe nach einem Neustart nicht auf\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d3444503045344635414a5050303651315737544b5a4b53423759"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d32354a3652523652355130475337464238305431544254434153"></a>

##### SP\-REQ\-25J6RR6R5Q0GS7FB80T1TBTCAS — Unterbrochenes Warten wiederaufnehmen

normative\_force: Muss

Vorübergehender Verbindungsverlust, fehlender Fokus, belegte Slots und ausstehende Bestätigung halten den Batch offen\. Ein Client kann das Warten mit derselben Batch\-ID fortsetzen und erhält den gespeicherten Zustand\. Meldet der wartende Client wegen Verbindungsverlusts lokal Exitcode 3, bleibt der gespeicherte Batchzustand erhalten\. Ein anderer Client kann unter derselben Batch\-ID weiterwarten und später den tatsächlichen Batch\-Ausgang erhalten\.

artifact\_type: requirement

revision: 63

<a id="artifact-53502d424c4f434b2d364e3632484733424359434b34454b414e4b5641354a48585351"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d37445333304a573158453146345a4243394d563945415338504b"></a>

##### SP\-REQ\-7DS30JW1XE1F4ZBC9MV9EAS8PK — Neue Starts nach Batch\-Ende sperren

normative\_force: Muss

Ein bestätigter Endzustand beendet neue Startfreigaben\. Bereits begonnene Versuche laufen bis zur sicheren Grenze und liefern ihre Pflichtdaten weiter\. Nie gestartete Tests bleiben als solche erkennbar\. Bei einem ausdrücklichen Pytest\-Ende weist batch tests nie gestartete Tests mit dem Grund pytest\_exit aus\. Sie erhalten weder ein logisches Ergebnis noch eine Laufzeitprobe\.

artifact\_type: requirement

revision: 62

text\_direction: auto

<a id="artifact-53502d5345432d334e3639533546464751325948414b324b4a385a353356353339"></a>

#### Ausgabe und Exitcodes

text\_direction: auto

<a id="artifact-53502d424c4f434b2d343753574353594158445754474d34314b564137305657374632"></a>

<code>shardpacer --help</code> und die Hilfe jeder Befehlsgruppe und jedes Unterbefehls beschreiben Syntax, Optionen und Beispiele\. <code>shardpacer --version</code> nennt die Clientversion\. Steuerbefehle und Datenabfragen bieten mit der globalen Option <code>--json</code> eine dokumentierte, maschinenlesbare Antwort mit stabilen Feldnamen und IDs\. Nutzdaten gehen an die Standardausgabe, Diagnosen an die Standardfehlerausgabe\. Eine heruntergeladene Artefaktdatei enthält die Originalbytes\. \(SP\-15\.12\)

Ab v1\.0\.7 sind sämtliche Hilfetexte, die Monitoroberfläche und die README auf Englisch\. Anzeigeformate nach SP\-15\.27 ändern weder die Rohwerte noch bestehende JSON\-Schlüssel\.

<a id="artifact-53502d424c4f434b2d354d46355137525733455333434631355a3639324a4443504741"></a>

| Exitcode | Bedeutung |
| --- | --- |
| \[text\_direction=auto\] 0 | \[text\_direction=auto\] Befehl erfolgreich\. Bei submit ist der Batch angenommen, bei wait ist er nach den Regeln des Adapters erfolgreich abgeschlossen\. \(SP\-15\.13\) |
| \[text\_direction=auto\] 1 | \[text\_direction=auto\] batch wait meldet einen regulär abgeschlossenen Batch mit Testfehlern oder ab V3 mit fachlichem Skriptfehler\. Den ursprünglichen Prozess\-Exitcode liefert attempt show\. Das Abrufen dieser Ergebnisse mit batch results ist eine erfolgreiche Abfrage\. \(SP\-15\.13\) |
| \[text\_direction=auto\] 2 | \[text\_direction=auto\] Ungültiger Aufruf oder abgewiesene Eingabe, etwa eine unbekannte ID, ein unzulässiger Konfigurationswert oder ein Schlüsselkonflikt\. \(SP\-15\.13\) |
| \[text\_direction=auto\] 3 | \[text\_direction=auto\] Der Befehl scheitert an einem Verbindungs\-, Server\- oder Infrastrukturfehler, oder batch wait meldet einen endgültigen Infrastrukturfehler des Batches\. \(SP\-15\.13\) |
| \[text\_direction=auto\] 4 | \[text\_direction=auto\] batch wait meldet einen vom Server bestätigten Batch\-Abbruch\. \(SP\-15\.13\) |

<a id="artifact-53502d424c4f434b2d34474648315a43574253545447525a364b515043525739425944"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3752543153464238504a323839435a3330475a4d434d59533237"></a>

##### SP\-REQ\-7RT1SFB8PJ289CZ30GZMCMYS27 — Hilfe und maschinenlesbare Ausgabe

normative\_force: Muss

Die CLI beschreibt Syntax, Optionen und Beispiele pro Befehlsgruppe und Unterbefehl\. Die dokumentierte JSON\-Ausgabe ist für Skripte maschinenlesbar und getrennt von Diagnosen\. Der Rust\-Client verwendet clap für Optionen, Unterbefehle und Hilfe\. Er wertet die Argumente einmal je CLI\-Aufruf aus\. Die Zuteilung einzelner Tests führt keinen CLI\-Parser aus\. Die Hilfe ist auf jeder Ebene mit \-h oder \-\-help auch ohne Dienst erreichbar\. Für Inhalt und Gestaltung gilt die im CLI\-Kapitel verlinkte Vorlage\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d304131414a354a4553584847384358545a37334a325a56505739"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d364b413530524433304b57384e4b48413447433654574e503830"></a>

##### SP\-REQ\-6KA50RD30KW8NKHA4GC6TWNP80 — Exitcodes unterscheiden

normative\_force: Muss

Die CLI unterscheidet Erfolg \(0\), fachliche Fehlschläge bei batch wait \(1\), einschließlich fehlender Pflichtausgaben eines regulär beendeten V3\-Skripts, ungültige oder abgewiesene Eingaben \(2\), Infrastruktur\- oder Verbindungsfehler \(3\) und bestätigten Batch\-Abbruch \(4\)\. Der Abruf vorhandener Ergebnisse kann auch bei Testfehlern erfolgreich sein\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d34505646474e3454445454513050463745313636474547434452"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3456513354465253535a503639593845305a425143324e315235"></a>

#### SP\-REQ\-4VQ3TFRSSZP69Y8E0ZBQC2N1R5 — Vollständig skriptbare Kommandozeile

normative\_force: Muss

Alle Bedien\- und Verwaltungsaufgaben stehen über shardpacer in Shell und CI ohne interaktives Terminal zur Verfügung\. Clientbefehle verwenden das konfigurierte oder ausdrücklich angegebene Serverziel\.

artifact\_type: requirement

revision: 65

<a id="artifact-53502d424c4f434b2d3245473544485252575239573238475744473139565746325344"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d32573233594e3559443738584e5232424d5332314b4b4754384d"></a>

#### SP\-REQ\-2W23YN5YD78XNR2BMS21KKGT8M — Zahl und Zeit für automatische Bündel einstellen

normative\_force: Muss

Die maximale Testzahl und der Zeitrichtwert sind unabhängig einstellbar\. Standard sind 1\.000 Tests und 30 Sekunden\. Jede ganze Obergrenze von 1 bis 1\.000 ist zulässig\. Der Wert 1 schaltet nur automatische Bündel aus\. Die Einstellungen heißen bundle\_max\_tests und bundle\_target\_seconds\. Der Zeitrichtwert muss positiv sein\.

artifact\_type: requirement

revision: 18

<a id="artifact-53502d424c4f434b2d31353936595251504b3639574d5341353039345645574358424d"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3441335a56425743304339565741533948433553583452453250"></a>

#### SP\-REQ\-4A3ZVBWC0C9VWAS9HC5SX4RE2P — Sitzungsstatistik getrennt anzeigen

normative\_force: Muss

Runner\-Details und runner check zeigen Prüf\- und Betriebsablehnungen getrennt mit Anzahl und letzter Ablehnung\. Das Serverprotokoll fasst wiederholte Warnungen zusammen\. Auch nach erfolgreicher Prüfung zählt jede im Betrieb abgewiesene Sitzung\.

artifact\_type: requirement

revision: 18

<a id="artifact-53502d424c4f434b2d30464a394d3841384e353853443944524d41304b363548593335"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d32465338565a5a504853384b595354565233594e54335a374554"></a>

#### SP\-REQ\-2FS8VZZPHS8KYSTVR3YNT3Z7ET — Bedienoberflächen vollständig auf Englisch ausgeben

normative\_force: Muss

Monitor, CLI\-Hilfe bis zur letzten Option und README verwenden auch unter deutscher Systemsprache einheitliches Englisch\. Eigene Meldungen, Fehler, Menüs und Leerzustände sind eingeschlossen\. Externe Meldungen, Testnamen, Pfade, IDs und maschinenlesbare Verträge bleiben unverändert\.

artifact\_type: requirement

revision: 18

<a id="artifact-53502d424c4f434b2d33315043473958594157394247565644473457594743324a5659"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d37334a334b4b574b5139384d32414338344a5944533152305436"></a>

#### SP\-REQ\-73J3KKWKQ98M2AC84JYDS1R0T6 — Größen und Zeiten passend formatieren

normative\_force: Muss

Platte und Reserve erscheinen dezimal von B über kB bis TB, RAM und Vorpuffer binär von B bis TiB\. Dauer wechselt automatisch zwischen ns, µs, ms, s, min, h und d\. Höchstens zwei Nachkommastellen, Dezimalpunkt und ein Leerzeichen gelten auch an Rundungsgrenzen\. Start, Ende und ETA erscheinen in englischer Ortszeit\.

artifact\_type: requirement

revision: 18

<a id="artifact-53502d424c4f434b2d30454153325a425a594b384348384b44514e3132575030325234"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d323148354e415a484a5238364b53445a4d45504758394734374d"></a>

#### SP\-REQ\-21H5NAZHJR86KSDZMEPGX9G47M — Erfolgreiche Profile außerhalb des Repositories wiederverwenden

normative\_force: Muss

Auf ausdrücklichen Wunsch kann der Nutzer die reproduzierbaren Einstellungen eines erfolgreichen Auftrags als benanntes externes Profil sichern und bei späterer Ermittlung oder Einreichung gezielt verwenden\. Die Auswahl ist sichtbar und wird erneut validiert\. Geheimnisse, Auftragsidentitäten, alte Ergebnisse und Zugangsdaten werden nicht übernommen\. Ein Profil wird niemals unbemerkt überschrieben\. batch save\-profile BATCH NAME sichert nach dauerhaftem Exitcode 0 die Adapterwahl, den Verweis auf die Umgebung, die Git\-Ansicht und die Optionen für eine gemeinsame Sitzung und den batchweiten Verzicht auf Ersatzversuche in SQLite auf dem Controller\. batch profile NAME zeigt diese Einstellungen\. test list und batch submit übernehmen sie mit \-\-profile NAME anstelle von \-\-env, \-\-adapter und Git\-Optionen\. Die normale Werkzeugprüfung bleibt Pflicht\. Repository, Snapshot und bei der Einreichung Testauswahl, Gruppen, Priorität, Einzelregeln, Freigaben für Parallelkopien und Skriptinhalte gehören zum neuen Auftrag\. Testnamen und Parameter werden nicht im Profil gespeichert\. Die Textausgabe meldet das Profil auf stderr, die JSON\-Antwort enthält es unter profile\.

artifact\_type: requirement

revision: 7

<a id="artifact-53502d424c4f434b2d344736514b50564e3156384b5754595a3144564b4d4b43324438"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d31514230424a46465245385a574252503137394433413637464d"></a>

#### SP\-REQ\-1QB0BJFFRE8ZWBRP179D3A67FM — Ergebnisverweise beim Löschen indizieren

normative\_force: Muss

Der Controller stellt beim regulären Öffnen neuer und bestehender Datenbanken einen SQLite\-Index winners\_attempt auf winners\(attempt\_id\) idempotent bereit\. Das Prüfen der abhängigen Gewinner beim Entfernen eines Ergebnisses muss mit aktiven Fremdschlüsseln über den Index möglich sein\.

artifact\_type: requirement

revision: 6

<a id="artifact-53502d424c4f434b2d31334737565343444e3538564d424a31314d4832503850364251"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3446514e414d47305244385042534238304645525a574b595035"></a>

#### SP\-REQ\-4FQNAMG0RD8PBSB80FERZWKYP5 — Große Rücksetzungen sicher fortsetzen

normative\_force: Muss

Ein vollständiger Reset entfernt Gewinner und Ergebnisse mit aktiven Fremdschlüsseln innerhalb der geschützten Controller\-Transaktion\. Nach Unterbrechung hinter den Runner\-Bestätigungen setzt der Dienst denselben Auftrag ohne erneute Fernlöschung fort, auch wenn lokale Hostschlüsseldateien der Instanz bereits fehlen\. Laufende Arbeit bleibt geschützt\. Solange der Reset offen ist, unterbleibt beim Dienststart die allgemeine SSH\-Kapazitätsprüfung\. Ausstehende Standortbestätigungen verarbeitet der Bereinigungsauftrag selbst\.

artifact\_type: requirement

revision: 7

<a id="artifact-53502d424c4f434b2d345357534e523638543138393239585a54563356544157304d50"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d34505642574b4554474238535042585a444734514b5244505238"></a>

#### SP\-REQ\-4PVBWKETGB8SPBXZDG4QKRDPR8 — Diagnosewege in der englischen Hilfe zeigen

normative\_force: Muss

Die englische Hilfe erklärt reason bei batch results und verweist auf diagnosis bei batch attempts\. Sie erläutert zusammengefasste Hinweise bei batch show und batch wait sowie die leere CTest\-Auswahl bei test list\. Hilfe und README geben dazu ausführbare Befehlsbeispiele\.

artifact\_type: requirement

revision: 6

<a id="artifact-53502d424c4f434b2d30473132585a3544434d38463241523148355836474b48484652"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d353548595033375138543834355442323257564b593348544137"></a>

#### SP\-REQ\-55HYP37Q8T845TB22WVKY3HTA7 — Testumgebung vor dem Auftrag prüfen

normative\_force: Muss

Die CLI prüft auf Wunsch auf dem gewählten Runner in isolierter Umgebung angegebene Programme, Bibliotheken und gegebenenfalls das Python\-Umfeld vor einer Batchannahme\. Sie meldet die einzelnen Befunde und fehlende Voraussetzungen ohne Produktivtests, Installationen oder Laufzeitproben\.

artifact\_type: requirement

revision: 6

<a id="artifact-53502d424c4f434b2d303258564848474e515939385252514d32394a57435a574e5654"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d31414a3143333341354a384b5338374e52564d54313739503153"></a>

#### SP\-REQ\-1AJ1C33A5J8KS87NRVMT179P1S — Batchdiagnose über CLI und JSON

normative\_force: Muss

batch diagnose zeigt für die Batchkennung eine englische Zusammenfassung der vorhandenen Einzelbefunde, den gesicherten Stand, getrennte Fehlerarten, die Aussagekraft und Handlungshinweise\. Die lesende Abfrage verändert keine Ergebnisse\. Ausgabe und Hilfe beschreiben die Grenzen des Befunds\. Ab v1\.5\.1 enthält report\.groups\[\]\.example, sofern vorhanden, den sicheren Beispielnamen der Textansicht\. Die Zuordnung zum Einzelfall erfolgt weiterhin über die Kennungen\. Bei fehlender Ausgabe des ersten Versuchs führt der Hinweis zum gespeicherten Ergebnis\.

artifact\_type: requirement

revision: 5

<a id="artifact-53502d424c4f434b2d344a303331515331334638444e4253475739545a315234313145"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d35355a304a4a31384e3239353442415a48303943575854515052"></a>

#### SP\-REQ\-55Z0JJ18N2954BAZH09CWXTQPR — Fehlgeschlagene Fälle gezielt erneut einreichen

normative\_force: Muss

Ein ausdrücklicher CLI\-Aufruf kann die bestätigten fehlgeschlagenen Tests eines beendeten Batches als neuen Auftrag mit eigener Kennung einreichen\. Eine Vorschau zeigt die genaue Auswahl und Einschränkungen\. Snapshot, Umgebung und notwendige Sitzungsgrenzen bleiben gewahrt\. Bei unsicherer Teilbarkeit, fehlenden Nachweisen oder leerer Auswahl erfolgt kein Start\. Automatische Wiederholungen durch Diagnose sind ausgeschlossen\. Die Vorschau wertet gespeicherte Ergebnisse aus\. Erst beim Einreichen wird die Runner\-Umgebung verglichen\. Eine geänderte Umgebung wird gesondert gemeldet, mit einem Hinweis auf die ursprüngliche Umgebung oder einen neuen, regulären Auftrag\.

artifact\_type: requirement

revision: 6

<a id="artifact-53502d424c4f434b2d37563046544759343945394139424d41325a41343054454e3741"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3544384b37534e453254393341383052485a3945313130453459"></a>

#### SP\-REQ\-5D8K7SNE2T93A80RHZ9E110E4Y — Beispiel und Ausnahme in der JVM\-Diagnose

normative\_force: Muss

Bei JVM\-Fehlergruppen nennt batch diagnose in Text und JSON nach Möglichkeit eine sichere Beispielmethode, die Aufgabe und eine aussagekräftige gemeldete Ausnahme oder Prüfkategorie\. Die Auswertung nutzt gespeicherte Befunde beider Gradle\-Adapter\. Sie gibt keine ungeprüften Fehlermeldungen, Parameter oder vertraulichen Werte aus\.

artifact\_type: requirement

revision: 3

text\_direction: auto

<a id="artifact-53502d5345432d323250435a35584735424e47385742453157334d314553584332"></a>

### Manuelle Worker\-Kalibrierung \(separates Feature\)

text\_direction: auto

<a id="artifact-53502d424c4f434b2d3148393646465338384343304a575a445741504d57574a434334"></a>

- ShardPacer bietet eine **eigenständige, explizit startbare Kalibrierfunktion** für einen ausgewählten Host\. Sie ist vom regulären Scheduler getrennt; während normaler Batches findet **keine automatische Workerzahl\-Nachregelung** statt\. \(SP\-14\)
- Eingaben sind \(a\) eine **konkrete Testliste** und \(b\) eine **frei konfigurierbare Liste zu erprobender Workerzahlen**, z\. B\. <code>4, 6, 8, 10, 12</code>\. Die Werte müssen auf dem Zielhost zulässig sein\. \(SP\-14\.01\)
- Für **jede** Workerzahl wird **dieselbe vollständige Testliste** auf dem gewählten Host ausgeführt\. Maßzahl ist die tatsächlich gemessene **Wanduhr\-Gesamtdauer des vollständig abgeschlossenen Test\-Batches**, einschließlich der in der Kalibrierung relevanten Phasen\. Es gibt **keine festen Fünf\-/Zehn\-Minuten\-Fenster** und keine anteiligen Schätzungen laufender Tests\. \(SP\-14\.02\)
- Die Konfiguration mit der **kürzesten gültig gemessenen Gesamtdauer** gewinnt\. Bei gleicher gemessener Bestzeit entscheidet die kleinere Workerzahl\. Ohne gültigen Kandidaten bleibt das Dauerlimit bestehen\. ShardPacer zeigt je Workerzahl Dauer und Ergebnis der Kalibrierung an und speichert den gewählten Worker\-Grenzwert für den Host\. Nicht vergleichbare oder fehlgeschlagene Kalibrierläufe werden nicht stillschweigend als gültige Messungen gewertet\. \(SP\-14\.03\)
- Eine Kalibrierung verändert nicht während regulärer Testläufe selbsttätig die Workerzahl\. Falls zu einem späteren Zeitpunkt eine erneute Kalibrierung gewünscht ist, wird sie wiederum ausdrücklich gestartet\. \(SP\-14\)
- Für jede verglichene Workerzahl verwendet die Kalibrierung dieselbe Testliste, dieselbe Python\-Umgebung und vergleichbare Disk\- und Cachebedingungen\. \(SP\-14\.01\)

Die Reservierung stoppt neue reguläre Starts auf dem ausgewählten Host\. Noch laufende Arbeit, Rückübertragung und Cleanup erhalten Zeit zum Auslaufen\. Während der Reihe kann jeder administrativ und technisch zulässige Kandidat auch oberhalb des bisherigen Dauerlimits geprüft werden\. Der Server zeigt Dauerlimit und temporäres Kandidatenlimit getrennt\. Eine zweite Reihe oder eine gleichzeitige manuelle Limitänderung auf demselben Host wird mit Exitcode 2 und der aktiven Kalibrier\-ID zurückgewiesen\. <code>calibration cancel ID</code> und eine Hostabmeldung beenden die Reihe geordnet\. Nach einem Neustart bleiben Reservierung und bestätigter Ausgang erhalten\. \(SP\-14\.04 · SP\-14\.05 · SP\-02\.10\)

<a id="artifact-53502d424c4f434b2d3754313550434b31424459505737394639424457525057504457"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3132464353395452354345475250513137585348465759344757"></a>

#### SP\-REQ\-12FCS9TR5CEGRPQ17XSHFWY4GW — Kalibrierung ausdrücklich starten

normative\_force: Muss

Die Kalibrierung der Workerzahl eines ausgewählten Hosts wird ausdrücklich gestartet\. Reguläre Batches verändern die Workerzahl nicht selbsttätig\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d3432353333475a5952585a59523447323442455a4e4131313838"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3757474d3735455132533550325354384430355837335a504d34"></a>

#### SP\-REQ\-7WGM75EQ2S5P2ST8D05X73ZPM4 — Vergleichbare Kalibrierläufe

normative\_force: Muss

Jede zulässige Workerzahl der übergebenen Kandidatenliste wird auf demselben Host mit derselben vollständigen Testliste, Python\-Umgebung und vergleichbaren Disk\- und Cachebedingungen geprüft\.

artifact\_type: requirement

revision: 63

<a id="artifact-53502d424c4f434b2d343035533034345a504747325856413550504a5a4e5954395858"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d325157415439515a3135533231533753323058364b3950424847"></a>

#### SP\-REQ\-2QWAT9QZ15S21S7S20X6K9PBHG — Vollständige Wanduhrdauer messen

normative\_force: Muss

Maßzahl je Workerzahl ist die tatsächlich gemessene Gesamtdauer des abgeschlossenen Kalibrierbatches\. Zeitfenster und anteilige Hochrechnungen ersetzen diese Messung nicht\. Verglichen wird die ungerundete Dauer der vollständigen Auswahl bis zur dauerhaften Bestätigung des letzten Pflichtresultats samt Artefakten\. Ein früheres Ende der Testprozesse allein entscheidet die Rangfolge der Kandidaten nicht\.

artifact\_type: requirement

revision: 65

<a id="artifact-53502d424c4f434b2d315a415a314b375338323439455338395952463043574a325743"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d325738394153474d4d4e5144515154454d3644305044514b3547"></a>

#### SP\-REQ\-2W89ASGMMNQDQQTEM6D0PDQK5G — Schnellste gültige Workerzahl übernehmen

normative\_force: Muss

ShardPacer zeigt die gültigen Laufzeiten und Ergebnisse je Kandidat und speichert für den Host die Workerzahl mit der kürzesten gültigen Gesamtdauer\. Fehlgeschlagene oder unvergleichbare Läufe zählen nicht als gültige Messungen\. Bei exakt gleicher kürzester gemessener Dauer gewinnt die kleinere Workerzahl\. Fehlt jeder gültige Kandidat, endet die Reihe mit Diagnose und bisherigem Dauerlimit\.

artifact\_type: requirement

revision: 65

<a id="artifact-53502d424c4f434b2d373445525031344e373346323159474153443854384333504b34"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3734544241464e354d5632334a385a4d3630505a4b5834365157"></a>

#### SP\-REQ\-74TBAFN5MV23J8ZM60PZKX46QW — Zielhost für eine Kalibrierreihe reservieren

normative\_force: Muss

Je Host kann genau eine Kalibrierreihe reserviert sein\. Bis zur Freigabe weist die CLI eine zweite Reihe und eine manuelle Änderung des Dauerlimits auf diesem Host mit Exitcode 2 und der aktiven Kalibrier\-ID zurück\. Neue reguläre Starts und Nachforderungen auf diesem Host warten\. Begonnene Ausführungseinheiten, Transfers und Cleanup laufen bis zur Freigabe aus\. Erst danach gilt je Kalibrierkandidat dessen zulässige Workerzahl als vorübergehendes Slotlimit\. Alle übrigen Hosts bedienen weiterhin ihre Batches\.

artifact\_type: requirement

revision: 61

<a id="artifact-53502d424c4f434b2d314d38545250574b52535a434445425450353241525a57434459"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d36433642453050414536345139334e35344d4859445644533442"></a>

#### SP\-REQ\-6C6BE0PAE64Q93N54MHYDVDS4B — Dauerlimit erst nach erfolgreicher Kalibrierung ändern

normative\_force: Muss

Bis zur erfolgreichen Auswertung bleibt das gespeicherte Dauerlimit des Hosts erhalten\. Der Server übernimmt das Ergebnis einmalig und atomar\. Bei Abbruch oder einer endgültig ungültigen Reihe verwirft er das Kandidatenlimit, lässt begonnene Arbeit geordnet auslaufen und stellt das vorherige Dauerlimit wieder wirksam\. Der Wiederanlauf erhält die Zuordnung zur Kalibrier\-ID\.

artifact\_type: requirement

revision: 60

text\_direction: auto

<a id="artifact-53502d5345432d31394b5641355930453353505942534a36455243415732384430"></a>

## Testausführung und Isolation

text\_direction: auto

<a id="artifact-53502d5345432d323543565a5a534644485a50365458444a3838375a4759395a36"></a>

### Pytest\-Unterstützung und Ausführungsarchitektur \(verbindlich\)

text\_direction: auto

<a id="artifact-53502d424c4f434b2d3435334b5253314859524b4e534548334543303656474d524b4b"></a>

Der Adapter liefert stabile Aufgabenidentitäten, übernimmt Vorbereitung, Ausführung und Abbau und meldet Ergebnisse mit Phasenzeiten\. Je Aufgabe gibt er zulässige Runner, sichere Wiederholbarkeit und Zulässigkeit paralleler Ausführungen an\. Diese Angaben steuern Lernversuche, die Beschleunigung des letzten offenen Tests und erforderliche Wiederholungen nach bestätigten Infrastrukturfehlern\. \(SP\-03\.06 · SP\-03\.11\)

**Grenze zwischen Planung und Testwerkzeug\.** Der Scheduler plant mit den Einheiten und Eigenschaften des Adapters\. Auswahlkennungen bleiben für ihn undurchsichtig\. Der in Rust implementierte Pytest\-Adapter interpretiert Node\-IDs, Fixture\-Lebensdauern und Pytest\-spezifische Ausgänge\. Er erfasst die Ereignisse der tatsächlichen Pytest\-Sitzung\. Der Runner darf für ihn Python\-Umgebungen und Bytecode bereitstellen\. Er übergibt die für Gruppen, sichere Wiederholung und Einzelbestätigung benötigten Informationen in gemeinsamer Form\. Ein späterer Adapter für ein lokal auf Linux ausführbares Werkzeug kann sein Testprogramm selbst vorbereiten und denselben Vertrag verwenden\. Die V1\-Abnahme prüft diese Grenze mit einem Testdouble\. V2 nutzt sie für den produktiven Cargo\-Adapter\. V3 nutzt den Vertrag für Skriptprozesse, CTest, Flutter\-Unit\- und Widget\-Tests und lokale Android\-JVM\-Tests\. \(SP\-03\.17 · SP\-03\.11 · SP\-03\.15\)

**Unveränderter Checkout\.** Ein regulär auf einem geeigneten Runner ausführbares Pytest\-Repository kann unmittelbar aus seinem Snapshot eingereicht werden\. Für die erste Version gelten Python ab 3\.10 und Pytest ab 9\.0\.0 bis ausschließlich 10\.0\.0\. Vorhandene Konfiguration, Plugins, Fixtures und normale Laufzeitvoraussetzungen wie eine benötigte Datenbank gelten wie beim direkten Pytest\-Aufruf\. Der Adapter wird durch die Runner\-Umgebung bereitgestellt\. Testautoren müssen weder ShardPacer\-Dateien einchecken noch Tests markieren, umschreiben oder zu Gruppen erklären\. \(SP\-03 · SP\-03\.12\)

**Python\-Umgebung des Batches\.** Bei einer virtuellen Umgebung stehen deren Programme unter <code>PATH</code> an erster Stelle\. Kindprozesse erben <code>VIRTUAL_ENV</code>\. Die isolierte Umgebung stellt eine von <code>/etc/resolv.conf</code> referenzierte systemd\-Resolver\-Datei schreibgeschützt bereit\. Die Dienst\-Sockets des Hosts bleiben privat\. Ein zufälliger, von null verschiedener <code>PYTHONHASHSEED</code> bleibt von der Ermittlung bis zum letzten Versuch desselben Auftrags gleich\. Die Kandidaten einer Kalibrierreihe verwenden einen gemeinsamen Wert\. Damit wird hashabhängige Iteration reproduzierbar\. Verzeichnisreihenfolgen und dynamisch erzeugte Namen können weiterhin wechseln\. Die Identitätsprüfung bleibt verbindlich\. \(SP\-03\.01, SP\-03\.04, SP\-07\.01\)

**Nachrichten zwischen Server und Adapter\.** Server und Rust\-Adapter lesen und schreiben die Steuer\- und Ergebnismeldungen mit Serde und serde\_json als versionierte JSON Lines über SSH\. Start, Versuchsabschluss und dauerhafte Einzelbestätigung beziehen sich auf dieselbe Batch\-, Test\- und Versuchs\-ID\. Testausgaben und Artefaktinhalte werden getrennt von den Protokollzeilen übertragen\. \(SP\-03\.15\)

**Diagnose vor der Annahme\.** Der Nachrichtentyp <code>collection_error</code> enthält <code>version</code>, <code>type</code>, <code>collection_id</code>, <code>snapshot_id</code>, <code>origin</code> \(Modulpfad oder Plugin\) und <code>diagnostic</code> \(Pytest\-Diagnose\)\. Test\- und Versuchs\-ID entfallen für diese Nachricht\. Die CLI kann die Diagnose damit unmittelbar der fehlgeschlagenen Einreichung zuordnen\. \(SP\-03\.15 · SP\-03\.16\)

1. **Unterstützte Versionen:** Die erste ShardPacer\-Pytest\-Integration unterstützt **<code>pytest &gt;=9.0.0,&lt;10.0.0</code>**, Mindestversion **9\.0\.0**\. Stand 02\.12\.2026 ist **9\.2\.0** eine veröffentlichte Version und die **Referenzversion für Entwicklung und Integrationstests**; die untere Grenze 9\.0\.0 und die zugelassene 9\.x\-Reihe sind vor der Implementierungsabnahme gegen reale Testsuiten zu verifizieren\. Pytest 9\.x benötigt Python **3\.10 oder neuer**\. Ältere Pytest\-Hauptversionen werden durch diese Erstfassung ausdrücklich nicht zugesichert\. Eine spätere Erweiterung des Versionsbereichs bedarf eines Kompatibilitätstests und einer Spezifikationsänderung\. \(SP\-03\)
2. **Umgebung prüfen und wiederverwenden\.** Der Runner prüft vor dem Start Interpreter, ABI, Plattform, Pytest, Abhängigkeiten und benötigte Plugins\. Ein Fingerprint einschließlich Paketversionen und Inhaltsprüfsummen bezeichnet die isolierte Umgebung\. Der geprüfte Umgebungsfingerprint bestimmt, ob eine intakte Umgebung weiterverwendet wird\. Geänderter Testcode erhält einen neuen Snapshot und kann dieselbe Umgebung nutzen\. Fehlt die passende Umgebung, baut der Runner sie isoliert auf und veröffentlicht sie nach erfolgreicher Prüfung\. Parallel genutzte Umgebungen sind gegen Löschung gesperrt\. Der Versuch speichert den tatsächlich verwendeten Fingerprint\. Eine nicht erfüllbare Anforderung liefert eine verständliche Diagnose\. \(SP\-03\.01 · SP\-03\.02\)
3. **Eingaben:** ShardPacer erhält einen definierten Stand des **Produktcodes**, den dazugehörigen **Testcode**, relevante Konfigurationen \(<code>pyproject.toml</code>, <code>pytest.ini</code>, <code>conftest.py</code> usw\.\), einen Abhängigkeits\-/Umgebungsverweis und eine Testauswahl \(einzelne Tests oder mehrere Tests\)\. Der Code\-Stand wird für einen Batch eindeutig versioniert bzw\. per Inhalts\-Hash identifiziert\. \(SP\-03\.03\)
4. **Testermittlung und Identität\.** Pytest liefert pro ausgewähltem Test eine Node\-ID für genau diese Ausführung\. Für den batchübergreifenden Vergleich liefert der Adapter zusätzlich die stabile Codequelle, den repositoryrelativen Testpfad, den logischen Sammlungs\- und Funktionspfad sowie die typisierten Parameter mit tatsächlichem Wert oder nachweislich stabiler inhaltsgebundener Kennung\. Der Server bindet diese Merkmale an den vollständigen Produkt\- und Testcodestand\. \(SP\-03\.03 · SP\-03\.04 · SP\-17\.06\)
5. **Keine zweite Verteilungsinstanz:** **pytest\-xdist wird nicht für Scheduling oder Verteilung verwendet und ist keine benötigte Laufzeitabhängigkeit** von ShardPacer\. Der Rust\-Scheduler entscheidet selbst, welcher Host/Worker welche Tests und Testgruppen erhält, einschließlich Lernen, spekulativer Versuche, Kapazitätsgrenzen und Replanungen\. Der Pytest\-Aufruf erfolgt auf dem Zielhost lokal, z\. B\. über <code>python -m pytest</code> mit gezielt ausgewählten Node\-IDs\. Pytest führt weiterhin Testfunktionen, Fixtures, Parametrisierung, Setup, Call und Teardown aus\. Eine zwingend xdist\-spezifische Ausführungssemantik, die der Adapter nicht erhalten kann, meldet er konkret\. ShardPacer verlangt dafür keine Änderung am Checkout\. \(SP\-02\.08 · SP\-03\.05\)
6. **Strukturierte Rückmeldungen\.** Der Adapter meldet je Test und Versuch Node\-ID, Ausgang, Fehlerdetails, Setup\-/Call\-/Teardown\-Phasen, Laufzeiten und Log\-/Artefaktreferenzen\. Subtests, Skip, XFail, XPass sowie Setup\-, Teardown\- und Collection\-Fehler sind jeweils zuordenbar\. Der Server erhält die Einzelresultate auch bei einer gemeinsamen Session oder einer teilweise bearbeiteten Gruppe\. Solange ein für den Testausgang erforderlicher Teardown aussteht, bleibt die Meldung vorläufig\. Der Adapter ordnet auch einen Fehler beim gemeinsamen Fixture\-Abbau den betroffenen Ergebnissen gemäß der Referenzausführung zu\. \(SP\-03\.06 · SP\-03\.07\)
7. **Kompatible Sessions\.** Der Adapter kennzeichnet, welche Tests eine frische Pytest\-Session gemeinsam nutzen können, welche Fixture\-Verbünde zusammen ausgeführt werden müssen und welche Tests einen eigenen Prozess benötigen\. ShardPacer verwendet Gruppen für die nachweislich kompatiblen Tests\. Voraussetzung sind die korrekte Lebensdauer der Fixtures sowie ein überprüfbar sauberer Zustand an jeder zulässigen Testgrenze\. Unabhängig verteilbare Tests ohne Gruppenvorgabe dürfen einzeln starten\. Für vorgegebene oder fachlich notwendige Gruppen gelten die nachstehenden Regeln zum gemeinsamen Aufruf\. Erfordert die Fixture\-Semantik einen unteilbaren Verbund, muss dieser als Ganzes sicher isolierbar sein\. Andernfalls meldet der Adapter die fehlende Eignung auf diesem Runner vor dem Start\. Eine unteilbare Gruppe darf nur an ihrer sicheren Grenze unterbrochen werden\. Ein Transportblock kann mehrere getrennte Sessions enthalten\. Umgekehrt kann ein Slot im selben Pytest\-Aufruf kompatible Arbeit desselben Batches, Snapshots und Umgebungsfingerprints aus einem Folgeblock übernehmen\. Vor jedem unabhängigen Test bzw\. zu Beginn eines zwingend gemeinsamen Verbunds holt er die aktuelle Serverfreigabe ein\. Wiederholte Aufrufe von <code>pytest.main()</code> in einem langlebigen Prozess sind kein Ausführungsmodus\. \(SP\-03\.07 · SP\-03\.08 · SP\-03\.09\)
8. **Plugin\-Auswahl\.** Ein geprüftes Testprofil lädt alle benötigten Plugins und Fixtures explizit und kann Autoload abschalten\. Fehlt ein solcher Nachweis, gelten die Plugin\-Einstellungen des Snapshots\. Die Assertion\-Introspektion bleibt Teil des Ergebnisvertrags\. \(SP\-03\.10\)

**Gemeinsamer Aufruf\.** Explizite Gruppen und zwingende Fixture\- oder Sitzungsverbünde werden bei Überschneidung vereinigt\. Die Gruppe belegt einen Slot bis zum sicheren Gruppenende\. Ihre Mitglieder teilen einen Pytest\-Prozess, ihre reguläre Reihenfolge und den für die Session benötigten Zustand\. Lernläufe, Kopien und Wiederholungen dürfen kein gruppengebundenes Mitglied einzeln starten\. Unbeteiligte Tests bleiben nach Batch\-Rangfolge verteilbar\. Ist die gemeinsame Ausführung auf einem Runner nachweislich unvereinbar mit der nötigen Umgebung oder Isolation, meldet der Adapter dort den Grund vor dem Start\. \(SP\-03\.09 · SP\-03\.11 · SP\-03\.13\)

**Teilbarkeit im Normalfall\.** Der Scheduler darf gewöhnliche Tests von Anfang an einzeln auf geeignete Runner verteilen\. Fehlende Gruppenangaben oder ein bisher unbekanntes Repository begründen keine serielle Ausführung\. Ein konkreter Grund für einen Verbund ist etwa ein dem Adapter bekannter veränderlicher Zustand, den mehrere Tests in derselben Session benötigen\. Eine Session\-Fixture allein belegt diese Abhängigkeit noch nicht\. Bleibt bei einem solchen konkreten Befund die Grenze des Verbunds offen, führt der Adapter die ursprüngliche Auswahl als einen regulären Aufruf aus und meldet den Grund\. \(SP\-03\.14\)

Eine für Pytest unsichtbare fachliche Abhängigkeit kann zum Beispiel bestehen, wenn ein Test Datensätze in einer externen Datenbank erzeugt und ein zweiter Test diese voraussetzt\. Für diesen Batch kann der Aufrufer die gesamte Auswahl mit <code>--single-session</code> binden\. Ohne Vorgabe bleibt die Standardverteilung einzelner Tests mit dem beschriebenen Rückfall bei einem konkreten Befund bestehen\. \(SP\-03\.12 · SP\-03\.14 · SP\-15\.18\)

**Dokumentationsgrundlage \(Stand 02\.12\.2026\):** Pytest\-Versionshistorie \(<code>https://docs.pytest.org/en/stable/changelog.html</code>\), Python\-Kompatibilität \(<code>https://docs.pytest.org/en/stable/backwards-compatibility.html</code>\), Pytest\-Aufruf und Hinweis zu <code>pytest.main</code> \(<code>https://docs.pytest.org/en/stable/how-to/usage.html</code>\), Fixture\-Lebenszyklen \(<code>https://docs.pytest.org/en/stable/how-to/fixtures.html</code>\)\. Die Festlegung der Mindestversion ist eine **ShardPacer\-Produktentscheidung**, keine technische Mindestanforderung für das Ausführen einzelner Tests mit Pytest allgemein\.

<a id="artifact-53502d424c4f434b2d3232444131545134393934324b595244514e524e534d52334a51"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3542534a524d354d365431424351365154354e50383336353134"></a>

#### SP\-REQ\-5BSJRM5M6T1BCQ6QT5NP836514 — Unterstützte Pytest\-Versionen

normative\_force: Muss

In Version 1 liefert ShardPacer ausschließlich den Pytest\-Adapter aus\. Er führt Python\-Tests mit Pytest ab 9\.0\.0 bis ausschließlich 10\.0\.0 unter einer kompatiblen Python\-Umgebung ab 3\.10 aus\. Die Integration wird an der unteren Grenze und der vorgesehenen Referenzversion geprüft\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d334854475a56455959574e56474633543554484e585647304350"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d35335030464359594859305a4d56595659413044484758434e52"></a>

#### SP\-REQ\-53P0FCYYHY0ZMVYVYA0DHGXCNR — Python\-Umgebung an Fingerprint binden

normative\_force: Muss

Vor dem Start prüft der Runner Interpreter, ABI, Plattform, Pytest, erforderliche Plugins und Abhängigkeiten anhand des Umgebungsfingerprints\. Der Versuch enthält den tatsächlich verwendeten Fingerprint\. Bei einer registrierten virtuellen Python\-Umgebung setzt der Runner für Ermittlung und Ausführung VIRTUAL\_ENV auf ihr Stammverzeichnis und stellt ihr bin\-Verzeichnis dem isolierten PATH voran\. Kindprozesse erben diese Werte\. Maßgeblich ist die Umgebung des registrierten Starters, auch wenn dieser auf den Basisinterpreter verweist\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d3234505a4a543145453039563044464b4d314d32355651465654"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d355739343152423059514d414433323130543053593145544731"></a>

#### SP\-REQ\-5W941RB0YQMAD3210T0SY1ETG1 — Geprüfte Umgebungen wiederverwenden

normative\_force: Muss

Der Runner verwendet eine passende geprüfte Umgebung erneut\. Bei einem Miss baut er die Umgebung isoliert auf und veröffentlicht sie erst nach erfolgreicher Prüfung\. Während der Nutzung bleibt sie geschützt\. Ob der Runner die Umgebung wiederverwenden kann, entscheidet ihr geprüfter Umgebungsfingerprint\. Ändert sich allein der eingereichte Quellcode, kann die intakte Umgebung zum nächsten Snapshot weiterverwendet werden\. Bei einem defekten Snapshot\-Bytecode\-Eintrag lädt der Runner die geprüfte Quelle\. Dabei gilt das Schreibprofil des Versuchs\.

artifact\_type: requirement

revision: 62

<a id="artifact-53502d424c4f434b2d35304743465052503747465751514641534b3736514a36455943"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d374a524a414a5a444b3357443734574630453753534150524332"></a>

#### SP\-REQ\-7JRJAJZDK3WD74WF0E7SSAPRC2 — Snapshot und Testauswahl binden

normative\_force: Muss

Ein Batch bindet Produktcode, Testcode, relevante Konfiguration, Adapter, Umgebung und Auswahl an den aufgelösten Stand\.

artifact\_type: requirement

revision: 63

<a id="artifact-53502d424c4f434b2d31563851475259525a5653583734455a464241515844435a434e"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d343347454b4e5450444a363546354e33524a4d4d51563444364a"></a>

#### SP\-REQ\-43GEKNTPDJ65F5N3RJMMQV4D6J — Parametrisierte Tests eindeutig zuordnen

normative\_force: Muss

Der Adapter liefert Pytest\-Node\-ID und logische Testidentität einschließlich Parametern\. Unterschiedliche Anzeigenamen dürfen nur bei eindeutig geprüftem Parameterbezug zusammengeführt werden\. Vor der Pytest\-Ermittlung wählt ShardPacer für jeden neuen Batch einen zufälligen PYTHONHASHSEED von 1 bis 4294967295\. Er bindet ihn an den Auftrag\. Alle Runner verwenden ihn bei Ausführung, erneuter Ermittlung, Wiederholung, Kopie und Wiederanlauf\. Die Kandidaten einer Worker\-Kalibrierreihe teilen denselben Startwert\. Die Prüfung von Node\-ID und Parametern bleibt vollständig erhalten\.

artifact\_type: requirement

revision: 65

<a id="artifact-53502d424c4f434b2d325037413238354d304b3630365458394e3450454339534a314e"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d344d4d593437485337353148484e514352304b4d4d5648474148"></a>

#### SP\-REQ\-4MMY47HS751HHNQCR0KMMVHGAH — Pytest ohne xdist verteilen

normative\_force: Muss

Die ShardPacer\-Verteilung läuft ohne pytest\-xdist als Laufzeitabhängigkeit\. Auf dem Zielhost führt Pytest die ausgewählten Tests und Fixtures aus\. Benötigt die Auswahl eine zwingend xdist\-spezifische Ausführungssemantik, die der Adapter nicht erhalten kann, nennt die Diagnose die betroffene Voraussetzung\. Das Testrepository bleibt unverändert\.

artifact\_type: requirement

revision: 63

<a id="artifact-53502d424c4f434b2d303842334e374a4337583933514232503351514e485430324e4d"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d373851364741414a533346303354354a4430564a3044304b4554"></a>

#### SP\-REQ\-78Q6GAAJS3F03T5JD0VJ0D0KET — Pytest\-Ausgänge einzeln melden

normative\_force: Muss

Der Adapter meldet pro Test und Versuch den Ausgang samt Subtests, Fehlerdetails, Phasenzeiten sowie Log\- und Artefaktverweisen\. Skip, XFail, XPass und Fehler bei Collection, Setup und Teardown bleiben unterscheidbar\. Eine Collection\-Diagnose vor Annahme wird gemäß SP\-03\.16 korreliert\. Ist in der wirksamen Pytest\-Konfiguration \-x oder \-\-maxfail=N mit N &gt; 0 gesetzt, gilt die Fehlergrenze für den gesamten Batch\. Der Adapter meldet die von Pytest gezählten Fehler bereits während der Sitzung\. Ab Erreichen der Grenze erteilt der Server keine neuen Teststarts dieses Batches\. Bereits begonnene Tests und ihre notwendigen Teardowns laufen aus\. Beendet das Repository die Pytest\-Sitzung ausdrücklich, meldet der Adapter den ursprünglichen Pytest\-Exitcode und den angegebenen Grund\. Jeder bereits abgeschlossene Test behält sein Ergebnis\. Für einen dabei unterbrochenen Test meldet er den Abbruch mit den vorhandenen Phasen, Ausgaben und Pflichtnachweisen\. Bei gemeinsam ausgeführten Tests ordnet der Adapter auch binäre Standardausgaben und Standardfehler bei ausgeschalteter Pytest\-Ausgabenerfassung dem jeweiligen Versuch zu\.

artifact\_type: requirement

revision: 63

<a id="artifact-53502d424c4f434b2d37535252525436513257524e434a4236303850504e4a4e394847"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3142304e4d304330374e5246574e36474b4e4632455842425937"></a>

#### SP\-REQ\-1B0NM0C07NRFWN6GKNF2EXBBY7 — Ergebnis bis zum Fixture\-Abbau vorläufig halten

normative\_force: Muss

Solange ein für den Testausgang erforderlicher Teardown aussteht, bleibt die Meldung vorläufig\. Der Adapter ordnet einen Fehler im gemeinsamen Abbau den betroffenen Tests wie in der Referenzausführung zu\.

artifact\_type: requirement

revision: 62

<a id="artifact-53502d424c4f434b2d343430315735594e5847574d413553515833304a374d43483034"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d373338363950524133414a5458484832333035525336474b304e"></a>

#### SP\-REQ\-73869PRA3AJTXHH2305RS6GK0N — Gemeinsame Session freigeben

normative\_force: Muss

Der Adapter unterstützt auf einem belegten Slot eine frische Pytest\-Session, die einen einzelnen Batch, Snapshot und Umgebungsfingerprint bindet\. Begünstigt die Fortführung den erwarteten Batchabschluss, führt er weitere freigegebene, nachweislich kompatible Tests über Transportblockgrenzen hinweg im selben Pytest\-Aufruf aus\. Er erhält die reguläre Fixture\-Lebensdauer, isolierte Versuchsschreibdaten, Einzelergebnisse und den geprüften sauberen Zustand an jeder zulässigen Testgrenze\. Ein unabhängig verteilbarer Test ohne Kompatibilitätsfreigabe läuft im eigenen Prozess\. Vorgegebene oder fachlich notwendige Gruppen behalten ihren gemeinsamen Aufruf\.

artifact\_type: requirement

revision: 65

<a id="artifact-53502d424c4f434b2d343541564337445451354d5846474e4d5043434657425156324a"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d34394b584d524b4144515735393439355258304e5a30445a3844"></a>

#### SP\-REQ\-49KXMRKADQW59495RX0NZ0DZ8D — Unteilbare Fixture\-Verbünde

normative\_force: Muss

Ein zwingend gemeinsamer Fixture\-Verbund läuft nur als sicher isolierbare Einheit und darf nur an seiner sicheren Grenze unterbrochen werden\. Bei fehlender Eignung meldet der Adapter den Grund vor dem Start\.

artifact\_type: requirement

revision: 63

<a id="artifact-53502d424c4f434b2d3141394d41345a4d57584154485a543244444b454b3146483954"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d35523958414b3852573545454a503339583144435839594e4430"></a>

#### SP\-REQ\-5R9XAK8RW5EEJP39X1DCX9YND0 — Plugin\-Auswahl je Snapshot

normative\_force: Muss

Ein geprüftes Profil darf benötigte Plugins ausdrücklich laden und Autoload abschalten\. Bei ungeprüfter Verträglichkeit gelten die Plugin\-Einstellungen des Snapshots einschließlich der Assertion\-Ausgabe\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d353744415730333059454d4459395446314e314b345432474338"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d344132475a5a3435344d32474a5033354e57534d4743515a514d"></a>

#### SP\-REQ\-4A2GZZ454M2GJP35NWSMGCQZQM — Eignung und sichere Wiederholung melden

normative\_force: Muss

Der Adapter meldet je Aufgabe, welche Runner zulässig sind und ob eine erneute oder parallele Ausführung sicher ist\. Diese Freigabe gilt bei Lernen, Kopien und Infrastrukturwiederholungen\. Der Pytest\-Adapter erlaubt einen sequenziellen Ersatzversuch standardmäßig\. Die Einreichung kann ihn für den gesamten Batch oder für ausgewählte Pytest\-Node\-IDs ausschließen\. Parallelkopien benötigen eine eigenständige Freigabe\. Bei batch submit gibt \-\-allow\-copy\-test NODE\-ID einen einzelnen ausgewählten Test frei\. Die Option ist wiederholbar\. \-\-allow\-copies gibt alle unabhängig ausführbaren Tests des Batches frei\. Ohne diese Angabe erteilt Pytest keine Parallelfreigabe\. Verpflichtende Gruppen und gemeinsame Pflichtsitzungen bleiben gebunden\.

artifact\_type: requirement

revision: 65

<a id="artifact-53502d424c4f434b2d323835504d4546353959364a48474b4a4a4a5a314a4346304159"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d304239584a37564d5634513559504b57593639443154375a4d31"></a>

#### SP\-REQ\-0B9XJ7VMV4Q5YPKWY69D1T7ZM1 — Unveränderte Pytest\-Repositories ausführen

normative\_force: Muss

Kann Pytest die gewählte Testauswahl im unterstützten Versionsbereich mit ihren regulären Abhängigkeiten und Ressourcen auf einem geeigneten Runner ausführen, muss ShardPacer sie aus demselben unveränderten Checkout ausführen können\. ShardPacer verwendet den angegebenen Snapshot, die vorhandene Pytest\-Konfiguration, Fixtures und benötigten Plugins\. Eigene Dateien, Marker, Hooks, Änderungen am Testcode oder Gruppenangaben für ShardPacer sind dafür nicht erforderlich\. Der Adapter übernimmt die wirksame Pytest\-Fehlergrenze aus der regulären Konfiguration des eingereichten Aufrufs\. Die Grenze bleibt bei Aufteilung auf mehrere Runner und Sitzungen wirksam\. Ein ausdrückliches pytest\.exit aus dem unveränderten Repository bleibt bei getrennter Ausführung und in einer gemeinsamen Sitzung als solches erkennbar\.

artifact\_type: requirement

revision: 62

<a id="artifact-53502d424c4f434b2d30515652363548483636533141424846455939453534304b4331"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d33504e45425830334a46534733564b5a3258304a4b413648314d"></a>

#### SP\-REQ\-3PNEBX03JFSG3VKZ2X0JKA6H1M — Eine Testgruppe in einem Pytest\-Aufruf ausführen

normative\_force: Muss

Die Mitglieder einer beim Einreichen vorgegebenen oder vom Adapter als zwingend erkannten Gruppe laufen auf demselben Runner im selben Pytest\-Prozess und in derselben Session\. Der Adapter erhält die reguläre Pytest\-Reihenfolge, die Fixture\-Lebensdauer und den gemeinsamen Sitzungszustand\. Jeder Test behält seine eigenen Ergebnisse und Zeiten\.

artifact\_type: requirement

revision: 63

<a id="artifact-53502d424c4f434b2d374a35385939343048385234584734504d50475a353232573953"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d313646564b454257384a584554524d5a4b5058523048504d4652"></a>

#### SP\-REQ\-16FVKEBW8JXETRMZKPXR0HPMFR — Pytest\-Tests standardmäßig einzeln verteilen

normative\_force: Muss

Der Scheduler behandelt jeden ausgewählten Test standardmäßig als einzeln verteilbar\. Das gilt auch bei Gruppen für andere Tests desselben Batches\. Eine Gruppenangabe für diesen Test oder die Wahl von \-\-single\-session für die gesamte Auswahl bindet ihn an seine Gruppe\. Ein gesonderter Unabhängigkeitsnachweis ist für die Einzelverteilung nicht erforderlich\. Erkennt der Adapter eine zwingende gemeinsame Ausführung, hält er den betroffenen Verbund zusammen\. Ohne ausdrückliche Gruppenvorgabe läuft die gesamte Auswahl gemeinsam, wenn dieser konkrete Befund keine engere Abgrenzung zulässt\. Der Adapter meldet den Grund\.

artifact\_type: requirement

revision: 62

<a id="artifact-53502d424c4f434b2d3137505a4643523750504441584e50594b5335484b5156315831"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d30433734384d4b4e375a394151463354584241584a3256514b5a"></a>

#### SP\-REQ\-0C748MKN7Z9AQF3TXBAXJ2VQKZ — Versionierte Nachrichten zwischen Server und Pytest\-Adapter

normative\_force: Muss

Der Rust\-Server und der Testadapter übertragen UTF\-8\-kodierte JSON Lines über den bestätigten SSH\-Kanal\. In V1 ist der Endpunkt auf dem Runner der Pytest\-Adapter\. Jede vollständige Nachricht besteht aus einem JSON\-Objekt und einem abschließenden LF und trägt Version \(anfangs \`version: 1\`\) und Typ\. Start, Versuchsabschluss und dessen ACK tragen Batch\-, Test\- und Versuchs\-ID\. Startnachrichten binden außerdem Zielhost und Belegungs\-ID für den Abgleich wiederholter Freigaben\. Eine Collection\-Diagnose vor der Annahme verwendet ihre Collection\-ID und den Snapshot gemäß SP\-03\.16\. Eine unvollständige Zeile löst keine Zustandsänderung aus\. Eine unbekannte Version wird vor Verarbeitung gemeldet\. Der Steuerungsserver und der Pytest\-Adapter verarbeiten die kleinen Steuer\- und Ergebnisnachrichten an beiden Endpunkten in Rust mit Serde und serde\_json\. Binäre Nutzdaten und große Artefakte gehen getrennt als SSH\-Bytestrom\. Beim Abruf einer Gruppe bilden die einzelnen Testabschlüsse oder Auslassungen eine Folge vollständiger Nachrichten in deklarierter Reihenfolge\. Eine Schlussnachricht bestätigt die Zahl der Mitglieder\. Übernahme und ACK eines vollständigen Mitglieds können erfolgen, während die Pflichtbytes eines anderen Mitglieds noch ausstehen\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d3133335a515043393847395a385346305839323932424d57524b"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d32385a44594a3358473347504a595433354432544a334b315154"></a>

#### SP\-REQ\-28ZDYJ3XG3GPJYT35D2TJ3K1QT — Fehler bei der Ermittlung der Testauswahl melden

normative\_force: Muss

Scheitert die Collection vor der Batchannahme, meldet der Adapter einen eigenen Fehler zur Collection\-ID und zum aufgelösten Snapshot mit betroffenem Modul oder Plugin und der Pytest\-Diagnose\. Eine schon teilweise ermittelte Auswahl wird vollständig abgewiesen\. Es entstehen weder Teststarts noch ein angenommener Batch\.

artifact\_type: requirement

revision: 59

<a id="artifact-53502d424c4f434b2d373734504141583834424451363331335038414e31474d443939"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d35393535415053435a42384435564a5159525742365436414d4d"></a>

#### SP\-REQ\-5955APSCZB8D5VJQYRWB6T6AMM — Testwerkzeuge über einen gemeinsamen Adaptervertrag anbinden

normative\_force: Muss

Der Rust\-Scheduler verwendet für Zuteilungen die vom Adapter gelieferten Testidentitäten, Ausführungseinheiten, Gruppengrenzen, Eignung und Angaben zur sicheren Wiederholung oder parallelen Ausführung\. Auswahlkennungen behandelt er als undurchsichtige Werte\. Der Adapter übernimmt Vorbereitung, Ermittlung der Tests und Ausführung und meldet Ausgang, Zeiten und Artefaktverweise in der gemeinsamen Form\. Ein weiterer lokal auf Linux ausführbarer Testadapter lässt sich anbinden, ohne die fachliche Logik für Batchpriorität, Slotvergabe, Laufzeitlernen oder dauerhafte Einzelbestätigung zu ändern\.

artifact\_type: requirement

revision: 67

<a id="artifact-53502d424c4f434b2d34434e4248525632424548574132565746574453315a4b5a4441"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3158573753353030374331535042574d565a5130394841343432"></a>

#### SP\-REQ\-1XW7S5007C1SPBWMVZQ09HA442 — Rust\-Tests mit Cargo auf Linux ausführen \(V2\)

normative\_force: Muss

Version 2 führt zusätzlich Rust\-Unit\- und Integrationstests aus gewöhnlichen Cargo\-Projekten mit dem Standard\-Testharness auf Linux aus\. Der Cargo\-Adapter bereitet die Testprogramme für den eingereichten Snapshot und die gewählte Buildkonfiguration vor, ermittelt Tests je Paket und Testziel und kann sie einzeln auswählen\. Er meldet Ergebnisse und Pflichtartefakte über den bestehenden Adaptervertrag\. Vorhandene Cargo\-Projekte benötigen dafür keine ShardPacer\-Datei\.

artifact\_type: requirement

revision: 59

<a id="artifact-53502d424c4f434b2d363238573359425937345833533338565a5857394e564b464338"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d335858313656463539514d434641395233474638584253394553"></a>

#### SP\-REQ\-3XX16VF59QMCFA9R3GF8XBS9ES — Skriptprozess in der deklarierten Linux\-Umgebung ausführen \(V3\)

normative\_force: Muss

Der Skriptadapter startet den angegebenen Prozess mit seiner Argumentliste in der zum Auftrag passenden Linux\-Umgebung\. Das Profil bindet die erforderlichen Versionen von Interpreter, Programmen und Bibliotheken einschließlich ihrer Laufzeitkonfiguration\. Der Runner prüft das Profil vor dem Start\. Fehlt auf allen geeigneten Runnern die Umgebung, bleibt der Auftrag mit erkennbarem Wartegrund offen\. Ein Prozess bildet eine unteilbare Einheit\. Ein neuer Start nach unklarem Ausgang setzt die erklärte Wiederholbarkeit voraus, eine parallele Endkopie zusätzlich die erklärte Sicherheit gleichzeitiger Ausführung\.

artifact\_type: requirement

revision: 58

<a id="artifact-53502d424c4f434b2d35315942383758314d4b4e3138565957304e43415a5658434842"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d363636503350513050475838425751473559514d545054313456"></a>

#### SP\-REQ\-666P3PQ0PGX8BWQG5YQMTPT14V — Registrierte C/C\+\+\-Tests mit CTest ausführen \(V3\)

normative\_force: Muss

Mit \-\-adapter ctest listet test list die von CTest registrierten Tests eines gewöhnlichen CMake\-Projekts auf Linux auf\. batch submit führt die gewählte Teilmenge aus\. Der Adapter bindet Snapshot, Toolchain und Buildkonfiguration, erhält registrierte Fixture\- und Ordnungsabhängigkeiten und ordnet jedem ausgewählten CTest\-Test den nativen Ausgang zu\. Erforderliche Fixture\-Aufbauten und \-Abbauten laufen wie im direkten CTest\-Aufruf der Teilmenge\. Ein reines DEPENDS ordnet bereits ausgewählte Tests und erweitert die Auswahl nicht\. Tests mit derselben Ressourcensperre laufen innerhalb dieser Auswahl zeitlich getrennt\. Kann der Adapter eine solche Grenze bei der Verteilung nicht erhalten, führt er die betroffene Auswahl in einem gemeinsamen nativen CTest\-Aufruf aus\. Ein als ein Test registriertes Programm bleibt eine Einheit\. Das Projekt benötigt dafür keine ShardPacer\-Datei\. Ein fehlgeschlagener Fixture\-Helfer lässt den Batch scheitern\. Die nativen Einzelausgänge bleiben erhalten, auch wenn erst der Abbau fehlschlägt\. Deaktivierte oder von CTest absichtlich übersprungene Tests behalten ihren nativen Status und liefern keine gemessene Laufzeit\.

artifact\_type: requirement

revision: 58

<a id="artifact-53502d424c4f434b2d32534a533046334a4437544d4550333738393339374344474445"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3044503044384b59425141384b585439535331385853344b4242"></a>

#### SP\-REQ\-0DP0D8KYBQA8KXT9SS18XS4KBB — Flutter\-Unit\- und Widget\-Tests auf Linux ausführen \(V3\)

normative\_force: Muss

Mit \-\-adapter flutter listet test list die lokal mit flutter test ausführbare Unit\- und Widget\-Auswahl eines gewöhnlichen Flutter\-Projekts auf\. batch submit führt die gewählte Teilmenge mit dem gebundenen Flutter\-SDK auf dem Linux\-Host aus\. Auswahl und Kennungen unterscheiden mindestens die Testdateien\. Gemeinsam auszuführende Fälle bleiben zusammen\. Der Adapter meldet die Ausgänge in der gewählten, gelisteten Granularität und erhält die nativen Einzelmeldungen\. Das Projekt benötigt dafür keine ShardPacer\-Datei\. Gerätegebundene Integrationstests liegen außerhalb dieses Adapters\.

artifact\_type: requirement

revision: 57

<a id="artifact-53502d424c4f434b2d3252475943545946435037394334344446413244383232333330"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d35455a42574151334b4e455946434745564a375a564134333053"></a>

#### SP\-REQ\-5EZBWAQ3KNEYFCGEVJ7ZVA430S — Lokale Kotlin\- und Java\-Tests für Android auf der JVM ausführen \(V3\)

normative\_force: Muss

Mit \-\-adapter android\-jvm listet test list lokale Kotlin\- und Java\-Tests eines gewöhnlichen Android\-Gradle\-Projekts für die gewählten Kombinationen aus Modul und Buildvariante auf\. batch submit führt die Auswahl über dessen lokalen Unit\-Test\-Task auf der Linux\-JVM aus\. Der Adapter bindet Gradle\-Wrapper, geeignetes JDK und die vom Projekt benötigten Android\-SDK\-Komponenten\. Modul und Variante unterscheiden gleichnamige Auswahlen\. Die Ausgänge sind dem Auswahlumfang zugeordnet\. Das Projekt benötigt dafür keine ShardPacer\-Datei\. Instrumentierte Tests, Geräte und Emulatoren gehören nicht zu diesem Adapter\.

artifact\_type: requirement

revision: 57

<a id="artifact-53502d424c4f434b2d344d4831584b38333244384836394e50324246393137524b5153"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d353843534a564a4643513833413839393952314a34304238524b"></a>

#### SP\-REQ\-58CSJVJFCQ83A8999R1J40B8RK — Ein Pytest\-Aufruf je automatischem Bündel

normative\_force: Muss

Ein automatisch gebildetes Bündel läuft auf einem Worker in einer gemeinsamen Pytest\-Sitzung, bei Bedarf über mehrere Transportblöcke\. Der Dienst führt Status, Zeit, Ergebnis, Artefakte und Bestätigung für jeden Test getrennt\. Gemeinsame Start\-, Vorbereitungs\- und Collection\-Kosten zählen einmal je wirklichem Aufruf\.

artifact\_type: requirement

revision: 19

<a id="artifact-53502d424c4f434b2d32304e52414d504d37443942535337594132444a5a3642565439"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d35485430485257443736385a424247444d585744324d51304b41"></a>

#### SP\-REQ\-5HT0HRWD768ZBBGDMXWD2MQ0KA — Bündel an sicheren Grenzen neu planen

normative\_force: Muss

Beim Erreichen des Zeitrichtwerts durch die tatsächliche reine Testzeit endet ein automatisches Bündel an der nächsten sicheren Testgrenze\. Vor jedem Folgetest gelten aktuelle Priorität und Startfreigabe\. Erst nach eindeutiger Rücknahme wird der offene Rest neu verplant\. Laufende Tests, zwingende Gruppen und bestätigte Ergebnisse bleiben geschützt\.

artifact\_type: requirement

revision: 20

<a id="artifact-53502d424c4f434b2d3553364656523432454e3853445257474a42504a515636355336"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d304432334a3856334750394431415742594e47484b3545504335"></a>

#### SP\-REQ\-0D23J8V3GP9D1AWBYNGHK5EPC5 — Gradle\-Konfiguration respektieren

normative\_force: Muss

Für lokale JVM\-Tests übernimmt der Adapter bei Ermittlung und Ausführung die Konfigurationscache\-Einstellung des Gradle\-Projekts\. Der Projekt\-Wrapper arbeitet in einer isolierten Sitzung\. Pflicht zur frischen Testausführung, Offline\-Modus und Verbot automatischer SDK\-Installationen bleiben wirksam\.

artifact\_type: requirement

revision: 8

<a id="artifact-53502d424c4f434b2d31585831573453303833395931415752454e35455836425a4d38"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3359563741443944413438304e42574a3347383539344a365050"></a>

#### SP\-REQ\-3YV7AD9DA480NBWJ3G8594J6PP — SDK\-Unterversion exakt binden

normative\_force: Muss

Das Android\-Profil akzeptiert die bisherige positive ganzzahlige Plattform und eine genaue numerische Plattform mit Unterversion\. Beide Aufrufe verwenden ausschließlich die registrierte Plattform mit dem passenden android\.jar\. Ein Wechsel der Unterversion oder des Inhalts macht die Bindung ungültig\.

artifact\_type: requirement

revision: 8

<a id="artifact-53502d424c4f434b2d344442443336535757483835513837423858573733423754474b"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d32375a5654524a444a4e3944335641534332524a503347345654"></a>

#### SP\-REQ\-27ZVTRJDJN9D3VASC2RJP3G4VT — Ein installiertes Android\-NDK bereitstellen

normative\_force: Muss

Ein Android\-Profil darf genau eine lokale NDK\-Revision angeben\. Der Adapter prüft Revision und Ort innerhalb des freigegebenen SDK, stellt diese Revision für beide Aufrufe nur lesend bereit und bindet sie an den Build\. Ohne Angabe bleibt der bisherige Betrieb ohne NDK möglich\.

artifact\_type: requirement

revision: 8

<a id="artifact-53502d424c4f434b2d34525a46484654385933394a4d424d3933485835393232375633"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d344e51544a43344b4442394a30524b313150504a393851514a4a"></a>

#### SP\-REQ\-4NQTJC4KDB9J0RK11PPJ98QQJJ — CMake\-Konfiguration aus dem Profil verwenden

normative\_force: Muss

CTest unterstützt im externen Profil geprüfte boolesche CMake\-Definitionen und die namentliche Auswahl eines vorhandenen Configure\-Presets des Snapshots\. Die effektiven Optionen sind bei Ermittlung und Ausführung identisch gebunden\. Die vorgegebenen Quell\- und Bauverzeichnisse sowie die Werkzeuggrenzen bleiben wirksam\. Ungültige oder widersprüchliche Angaben werden vor dem Teststart erklärt\.

artifact\_type: requirement

revision: 9

<a id="artifact-53502d424c4f434b2d34424a58564b585a594a38334842483144573735593833475138"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d33544e39464752535357394642525654364650314634434e424d"></a>

#### SP\-REQ\-3TN9FGRSSW9FBRVT6FP1F4CNBM — Flutter\-Dateien ohne VM\-Fälle ausweisen

normative\_force: Muss

Bei einem regulär abgeschlossenen Flutter\-Maschinenprotokoll ohne sichtbaren Test und mit dem passenden nativen Leerbefund kennzeichnet der Adapter die Datei als ohne ausführbaren VM\-Fall\. Das gilt auch für plattformgebundene Dateien\. Andere Dateien laufen weiter\. Eine solche Datei erzeugt weder einen bestandenen Test noch eine Lernzeit\. Der Dateistatus lautet skipped\. Enthält die eingereichte Dateiauswahl ausschließlich solche Leerbefunde, meldet batch wait ausdrücklich die leere VM\-Auswahl mit Exitcode 2 gemäß SP\-15\.13\. Ein sichtbarer, vom Test selbst übersprungener Fall zählt als vorhandener Fall\.

artifact\_type: requirement

revision: 9

<a id="artifact-53502d424c4f434b2d3531355435314131594e38394439564147454350524a594b4339"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d37433252435a3745313938413741434d58354235544836394747"></a>

#### SP\-REQ\-7C2RCZ7E198A7ACMX5B5TH69GG — Pytest\-Konfiguration über Teilaufrufe erhalten

normative\_force: Muss

Die Ermittlung bindet das tatsächliche Pytest\-Stammverzeichnis und die gewählte Konfigurationsdatei relativ zum Snapshot, auch das Fehlen einer Datei\. Alle Teilaufrufe verwenden dieselbe Konfiguration\. Ein Wechsel der Arbeitskopie ändert die Bedeutung der Pfade nicht\. Nicht reproduzierbare Konfigurationen führen vor der Ausführung zur Diagnose\.

artifact\_type: requirement

revision: 8

<a id="artifact-53502d424c4f434b2d374e393951345054384439574d54364d38323254503843335351"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d343457344d374347485239584642323948573438383937574d50"></a>

#### SP\-REQ\-44W4M7CGHR9XFB29HW48897WMP — Cargo\-Beispiele und Formatierungswerkzeuge berücksichtigen

normative\_force: Muss

Beim Vorbereiten des Cargo\-Testprofils baut der Adapter die von der normalen Testvorbereitung benötigten Beispiele mit\. Nur reguläre Unit\- und Integrationstests mit dem unterstützten Harness werden zur Auswahl\. Die zur gewählten Toolchain gehörenden installierten Programme rustfmt und cargo\-fmt sind in der isolierten Umgebung lesend verfügbar\. Projekte ohne Bedarf an Formatierern setzen deren Installation nicht voraus\.

artifact\_type: requirement

revision: 8

<a id="artifact-53502d424c4f434b2d34445a38474833394a50394b41385a4b38564e3346584e324b45"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3059454d425751564247385a48423136395238504b5632534743"></a>

#### SP\-REQ\-0YEMBWQVBG8ZHB169R8PKV2SGC — Kontrollierte Git\-Revisionsdaten für Builds

normative\_force: Muss

Auf ausdrückliche Anforderung erhält der isolierte Build eine nur lesbare lokale Git\-Ansicht für die verifizierte Snapshot\-Revision\. Mindestens die Auflösung von HEAD als vollständige und kurze Commit\-ID ist möglich\. Der Modus ist Teil der Buildbindung\. Lokale Einstellungen, Zugangsdaten, Remotes, Hooks und fremde Objekte werden nicht übernommen\. Ein Arbeitsstand ohne nachweisbare Zuordnung erhält keine erfundene Revision\. Bei test list und batch submit aktiviert \-\-git\-revision die Ansicht für Cargo, CTest, Flutter und lokale Android\-JVM\-Builds\. Ohne diese Option bleibt die Ansicht aus\. Mit ihr muss ein Git\-Commit auflösbar sein\. WORKTREE und ein Verzeichnis ohne nachgewiesenen Commit werden für diesen Modus abgewiesen\. Die Kurzform ist ein Präfix der vollständigen Commit\-ID\. Die Ansicht umfasst keine Historie\.

artifact\_type: requirement

revision: 9

<a id="artifact-53502d424c4f434b2d3753544754415051535738314753353953414558563748353457"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d343332344141594442323859443933454d374e54435a4d4e5233"></a>

#### SP\-REQ\-4324AAYDB28YD93EM7NTCZMNR3 — Native Pytest\-Ausgänge in der Ergebnisbilanz unterscheiden

normative\_force: Muss

Testliste, Ergebnisabfrage und Monitor unterscheiden erfolgreich ausgeführte, übersprungene, erwartungsgemäß fehlgeschlagene, unerwartet erfolgreiche und fehlgeschlagene Tests\. Der native Grund und die wirksame Fehlerwertung bleiben erhalten\. Ein Skip oder ein erwarteter Fehlschlag liefert keine erfolgreiche Lernzeit\.

artifact\_type: requirement

revision: 9

<a id="artifact-53502d424c4f434b2d373859524d4a3731303038414e544a48354333574a5254453242"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3232415644523451454a38355453475443374b465659564d4534"></a>

#### SP\-REQ\-22AVDR4QEJ85TSGTC7KFVYVME4 — Mehrere Android\-Module gemeinsam einreichen

normative\_force: Muss

Ein Profil kann mehrere explizite Modul\-Varianten\-Paare desselben Android\-Gradle\-Builds angeben\. Die Ermittlung liefert die gemeinsame Auswahl mit dem vollständigen Task als Bestandteil jeder ID\. Eine Teilmenge startet nur die betroffenen Tasks\. Bei unvollständiger Ermittlung wird kein Teilbestand als vollständiger Auftrag angenommen\. Einzelmodulprofile bleiben gültig\. Das externe Profil android\-jvm\.json in Version 1 enthält entweder module und variant oder die nicht leere Liste modules mit je einem expliziten Paar aus module und variant\. Alle Paare teilen sich den Wrapper und die registrierte Werkzeugumgebung\. Die Reihenfolge der Paare ändert die Identität eines Tasks nicht\. Doppelte Tasks oder eine Mischung beider Schreibweisen sind ungültig\.

artifact\_type: requirement

revision: 8

<a id="artifact-53502d424c4f434b2d37433035474146334e46395a513843454339354343434546364b"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d35583854424a5646474b39355842394b35475337304236563433"></a>

#### SP\-REQ\-5X8TBJVFGK95XB9K5GS70B6V43 — Große Pytest\-Auswahlen innerhalb einer Datei filtern

normative\_force: Muss

Für geeignete große Teilmengen derselben Datei kann der Adapter die Datei einmal an Pytest übergeben und im Rust\-Hook auf die freigegebenen vollständigen IDs einschränken\. Er erhält die vorgesehene Reihenfolge, Parameter, Gruppengrenzen und Plugin\-Abwahlen\. Bei ungeeigneter Auswahl verwendet er von Anfang an die reguläre Übergabe\. Nach einem Start gibt es keinen stillen zweiten Lauf\. Ab 128 bereits zugelassenen, vollständigen Pytest\-IDs aus derselben regulären \.py\-Datei darf eine bestehende Sitzung die Datei mit einer schreibgeschützten geordneten Auswahl verwenden\. Ermittlung, Zulassung und Bildung der Sitzungen bleiben unverändert\. Die finale Auswahl wird vor der ersten Ausführung gegen die freigegebenen IDs, Parameter und Artefaktziele geprüft\.

artifact\_type: requirement

revision: 8

<a id="artifact-53502d424c4f434b2d33574d34545a4431525a383348525446514539584650575a3444"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d30334653455943343247393036564441545954434a5647544d31"></a>

#### SP\-REQ\-03FSEYC42G906VDATYTCJVGTM1 — Bewusste Auslassungen in CTest und Android anzeigen

normative\_force: Muss

Testliste, Ergebnis, Zusammenfassungen und Monitor zeigen von CTest deaktivierte oder absichtlich übersprungene Fälle und von JUnit übersprungene Android\-Methoden als skipped\. Das native Detail bleibt unterscheidbar\. Sie ändern den erfolgreichen Batchausgang nicht und liefern keine gemessene Lernzeit\. Echte Startfehler, fehlerhafte Fixtures und widersprüchliche Ergebnisse bleiben Fehler\.

artifact\_type: requirement

revision: 8

<a id="artifact-53502d424c4f434b2d37533954524737484138384444424a3150385a474e4a43473038"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d304742514b5457333654394241534e5041333051504445315247"></a>

#### SP\-REQ\-0GBQKTW36T9BASNPA30QPDE1RG — Leere CTest\-Ermittlung erklären

normative\_force: Muss

Registriert ein erfolgreich konfigurierter Build keine Tests, nennt die Diagnose die leere CTest\-Registrierung, das Configure\-Preset und boolesche CMake\-Definitionen als Prüfpunkte\. Das Programm aktiviert keine Option selbstständig\. Fehler beim Konfigurieren, ein ungültiges Testergebnis und eine leere Benutzerauswahl bleiben unterscheidbar\. Eine leere, erfolgreich ermittelte Liste behält bei test list den Exitcode 0\. Die Textausgabe zeigt den Hinweis auf stderr und lässt stdout leer\. Im JSON steht er in diagnosis neben den leeren selectors\. batch submit \-\-all meldet den Grund mit Exitcode 2 und legt keinen Batch an\.

artifact\_type: requirement

revision: 8

<a id="artifact-53502d424c4f434b2d3153374836594353515039324b544442354b425a435333303256"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3634504b5a5a5738514639393156324743523935384537484331"></a>

#### SP\-REQ\-64PKZZW8QF991V2GCR958E7HC1 — Build\- und Compilerfehler hervorheben

normative\_force: Muss

Bei einem gescheiterten Build erhält der Nutzer die erste belegte Compilerdiagnose mit vorhandener Datei, Zeile und Fehlerursache vor nachfolgenden Meldungen über fehlende Testberichte\. Die Kurzfassung ist begrenzt und bereinigt\. Bei erfolgreichem Build mit fehlendem Bericht wird ausschließlich die fehlende Ausgabe als Ursache gewertet\.

artifact\_type: requirement

revision: 8

<a id="artifact-53502d424c4f434b2d33575a4a305046304847395145534b4346503153394b56584734"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d345a4d4343444b37504d385843394533454d3934475039454734"></a>

#### SP\-REQ\-4ZMCCDK7PM8XC9E3EM94GP9EG4 — Gedrosselte Abhängigkeitsabrufe erkennen

normative\_force: Muss

Ein belegter HTTP\-Status 429 beim Auflösen einer Abhängigkeit führt zu einer Diagnose mit Status, sofern bekannt der betroffenen Komponente und einem Hinweis auf einen vorbereiteten lokalen Cache\. Ein bloßer Zahlentreffer genügt nicht\. Die Diagnose löst keinen weiteren Abruf oder Teststart aus\.

artifact\_type: requirement

revision: 7

<a id="artifact-53502d424c4f434b2d354a5052564a415a584838475856354857304b564e3751424e36"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d36384458395948444d4539534e56304e4553594634353342564a"></a>

#### SP\-REQ\-68DX9YHDME9SNV0NESYF453BVJ — Android\-Komponenten präzise abgleichen

normative\_force: Muss

Belegte Abweichungen von Android\-Plattform, Build Tools oder NDK benennen das betroffene Profilfeld, die konfigurierte und die verlangte Version, soweit jeweils bekannt\. Der Hinweis unterscheidet fehlende und abweichende Komponenten\. Es gibt keine automatische Installation und keinen stillen Versionswechsel\.

artifact\_type: requirement

revision: 8

<a id="artifact-53502d424c4f434b2d363447345354364e3243393531534b4332434d565a4547345634"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d344e444643374552304338304842464142594d52343841374644"></a>

#### SP\-REQ\-4NDFC7ER0C80HBFABYMR48A7FD — Fehlende optionale Rust\-Werkzeuge nennen

normative\_force: Muss

Erfordert der konkrete Build oder Test ein fehlendes optionales Werkzeug der Rust\-Toolchain, nennt ShardPacer das belegte Programm und die passende Abhilfe für die gewählte Toolchain\. Optionale Programme sind keine allgemeine Startvoraussetzung\.

artifact\_type: requirement

revision: 8

<a id="artifact-53502d424c4f434b2d303347334a4a31534d51385441395a30364d4833484544533734"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3337584744445954523538304242564645424658534446335632"></a>

#### SP\-REQ\-37XGDDYTR580BBVFEBFXSDF3V2 — Wiederkehrende Pytest\-Fehler als Sitzungshinweis nutzen

normative\_force: Muss

Bei mindestens zwei unterschiedlichen fehlgeschlagenen Tests derselben Datei mit gleichem belegtem Fehlermuster in getrennten Pytest\-Sitzungen empfiehlt ShardPacer versuchsweise \-\-single\-session\. Der Hinweis ist eine Vermutung\. Ausgänge und Auswahl bleiben erhalten\. Ein bereits gemeinsamer Aufruf, Mehrfachlieferungen und Infrastrukturfehler erzeugen keinen solchen Hinweis\. Ab v1\.5\.0 hat ein konkreter Hinweis auf die Umgebung nach SP\-03\.53 Vorrang\. Beim selben Fehler unterbleibt dann der Sitzungshinweis\.

artifact\_type: requirement

revision: 7

<a id="artifact-53502d424c4f434b2d304d544352474a3356503958525246505430374156333332474a"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3053573239575958384338523138514543303652585847315351"></a>

#### SP\-REQ\-0SW29WYX8C8R18QEC06RXXG1SQ — Tatsächliche JUnit\-Ausgabe je Gradle\-Task lesen

normative\_force: Muss

Für Ermittlung und Ausführung lokaler Android\-JVM\-Tests verwendet ShardPacer das wirksame JUnit\-XML\-Ausgabeverzeichnis jedes gewählten Gradle\-Tasks, einschließlich umgelegter Build\-Verzeichnisse\. Es werden nur frische, eindeutig zugeordnete Berichte im isolierten Arbeitsbereich ausgewertet\. Das Repository bleibt unverändert\.

artifact\_type: requirement

revision: 7

<a id="artifact-53502d424c4f434b2d31374d3247523735394438394852584b36564153423932393943"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d32384741364252365146393657395936583831505a4e304b5051"></a>

#### SP\-REQ\-28GA6BR6QF96W9Y6X81PZN0KPQ — Verifiziertes Commit\-Objekt optional bereitstellen

normative\_force: Muss

Eine ausdrückliche Erweiterung der Git\-Ansicht aus SP\-03\.32 stellt das zur bestätigten Snapshot\-Revision gehörende Commit\-Objekt nur lesend bereit\. Ein Branchname darf nur aus einer nachgewiesenen eindeutigen Zuordnung zur Revision stammen\. Modus und Metadaten sind an den Build gebunden\. Ohne Erweiterung bleibt das bisherige Verhalten erhalten\. Keine Historie, fremden Objekte, lokalen Einstellungen, Remotes, Hooks oder Zugangsdaten übernehmen\. Bei test list und batch submit aktiviert \-\-git\-commit\-object die Erweiterung zusätzlich zu \-\-git\-revision\. Der Name stammt ausschließlich von genau einem lokalen Branch mit derselben Commit\-ID zum Zeitpunkt der Snapshot\-Erfassung\. Fehlt er oder ist die Zuordnung mehrdeutig, bleibt HEAD abgelöst\. Die im Objekt enthaltenen Angaben wie Autor, Nachricht und Eltern\-IDs sind bei dieser Wahl lesbar, die Elternobjekte selbst bleiben ausgeschlossen\.

artifact\_type: requirement

revision: 7

<a id="artifact-53502d424c4f434b2d334531423953364439573841354154484e305258514d4530424e"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d30585241334532453946384344564b474d4d3746443352415758"></a>

#### SP\-REQ\-0XRA3E2E9F8CDVKGMM7FD3RAWX — Vorbereitete Maven\-Testbibliotheken gezielt einbinden

normative\_force: Muss

Das externe Android\-Profil kann separat vom Gradle\-Cache einen vorbereiteten lokalen Maven\-Bestand für JVM\-Testbibliotheken auswählen\. Der Adapter prüft und bindet seinen Inhalt für Ermittlung und Ausführung, schützt die Vorlage vor Änderungen und stellt keine persönlichen Maven\-Einstellungen bereit\. Fehlende Artefakte werden nachvollziehbar gemeldet\. Die bisherigen Netzwerkgrenzen bleiben erhalten\. Das optionale Feld maven\_repository in android\-jvm\.json benennt den absoluten Pfad zum vorbereiteten Paketverzeichnis\. Jede Ausführung und Ermittlung erhält dafür eine eigene beschreibbare Ansicht unter dem lokalen Maven\-Verzeichnis des isolierten Java\-Benutzers\. Ein Fingerabdruck über relative Dateinamen und Inhalte bindet den Bestand an den Build\. Nur gradle\_user\_home schaltet den Gradle\-Offline\-Modus ein\.

artifact\_type: requirement

revision: 7

<a id="artifact-53502d424c4f434b2d30454e524231335145383933345356445250354e453635343543"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d33373353475036575156385736524657595253454845475a3851"></a>

#### SP\-REQ\-373SGP6WQV8W6RFWYRSEHEGZ8Q — Reihenfolge im automatischen Pytest\-Aufruf

normative\_force: Muss

Nach der Auswahl des passenden Präfixes ordnet ShardPacer nur die Mitglieder des automatischen Pytest\-Bündels nach ihrer bei der Ermittlung festgestellten Reihenfolge\. Vorschau, führender Versuch, Transport, Startfreigaben und verbleibende Arbeit verwenden dieselbe Reihenfolge und eindeutige Testzuordnung\. Eignung, Bündelgrenzen, explizite Gruppen, Einzelstarts und gemeinsame Sitzungen bleiben erhalten\.

artifact\_type: requirement

revision: 6

<a id="artifact-53502d424c4f434b2d324a33594743525a30573856343856424b354442584136323036"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3038524b595431464e4438385141374659355244475431435341"></a>

#### SP\-REQ\-08RKYT1FND88QA7FY5RDGT1CSA — Vollständig ermittelte Gradle\-Aufgabe ungefiltert starten

normative\_force: Muss

Nur für android\-jvm mit \-\-all und \-\-single\-session entfällt bei nachweislich unveränderter Vollauswahl je Task der Methodenfilter\. Dafür müssen alle ermittelten eindeutigen Selektoren einschließlich Task mit der tatsächlichen Übergabe übereinstimmen\. \-\-rerun bleibt erhalten\. Bei expliziter Auswahl, Teilmenge, fehlendem Nachweis oder automatischem Bündel wird präzise gefiltert\. Ein Fehler löst keinen ungefilterten Wiederholungsversuch aus\.

artifact\_type: requirement

revision: 6

<a id="artifact-53502d424c4f434b2d30573858545337564454385143544b594b574754504352434e54"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d353259564e4a3830453239453441373059334b34503331395331"></a>

#### SP\-REQ\-52YVNJ80E29E4A70Y3K4P319S1 — Abweichungen im JUnit\-Bericht erklären

normative\_force: Muss

Unvollständige, zusätzliche oder doppelte Einträge bleiben auch bei Gradle\-Exitcode null ein Infrastrukturfehler\. ShardPacer benennt in der Diagnose je Task Soll\- und Ist\-Anzahl sowie begrenzte Beispiele der betroffenen Namen\. Es gibt keine erfundenen Skips und keine Freigabe unvollständiger Ergebnisse\.

artifact\_type: requirement

revision: 6

<a id="artifact-53502d424c4f434b2d344a32434a4b5336533139515241523944575630373936355930"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d303731575a32533841573837374137374e325952434d5a514744"></a>

#### SP\-REQ\-071WZ2S8AW877A77N2YRCMZQGD — Fehlende Git\-Daten beim Build unterscheiden

normative\_force: Muss

Bei eindeutig fehlender Git\-Revision erklärt die Builddiagnose \-\-git\-revision\. Bei erforderlichem Commit\-Inhalt nennt sie zusätzlich \-\-git\-commit\-object und die Grenzen der bereitgestellten Daten\. Sie erweitert die Freigabe nicht selbst\.

artifact\_type: requirement

revision: 6

<a id="artifact-53502d424c4f434b2d32525a573154484e395a39384d53303858395838533243573536"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d31584a3536324b53375838524a544a4b46335044485351393837"></a>

#### SP\-REQ\-1XJ562KS7X8RJTJKF3PDHSQ987 — Auslösende Compilerwarnung bei Fehlerbehandlung anzeigen

normative\_force: Muss

Führt die Behandlung von Warnungen als Fehler zum Buildabbruch, hebt ShardPacer die erste zugehörige Warnung mit belegter Aufgabe und verfügbarem Quellort vor allgemeinen SDK\-Meldungen hervor\. Die Buildoptionen und das vollständige Protokoll bleiben erhalten\.

artifact\_type: requirement

revision: 6

<a id="artifact-53502d424c4f434b2d374644375834444e424a3850424244355a48475035364e56564b"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3356543443504a4133513850314245425443545a3932384d4b41"></a>

#### SP\-REQ\-3VT4CPJA3Q8P1BEBTCTZ928MKA — Speicher\- und Berechtigungsfehler unterscheiden

normative\_force: Muss

Eine Diagnose trennt fehlenden Platz beim Schreiben von erschöpften Linux\-Namensräumen, Berechtigungsfehlern und unklaren Ursachen\. ENOSPC allein belegt keinen vollen Datenträger\. Ein fehlgeschlagener Test behält seinen Ausgang\. Ein belegter Infrastrukturfehler bleibt als solcher sichtbar\.

artifact\_type: requirement

revision: 6

<a id="artifact-53502d424c4f434b2d31455848303736564e4238363454305345463637364b325a374e"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3135394353323648504a39325742534e4a534a4b4d504e383253"></a>

#### SP\-REQ\-159CS26HPJ92WBSNJSJKMPN82S — Fehlende Programme und Bibliotheken benennen

normative\_force: Muss

Die Diagnose erkennt eindeutige Hinweise auf fehlende ausführbare Programme, dynamische Bibliotheken und Python\-Module\. Sie zeigt ausschließlich unbedenkliche Namen und gibt bei mehrdeutigen, abgeschnittenen oder vertraulichen Angaben keine ungesicherte Komponente aus\. Ein in Python gemeldeter fehlender Dateiname allein belegt kein fehlendes Programm\. Bei subprocess muss der gespeicherte pytest\-Bericht den Prozessstart und den passenden Programmnamen eindeutig belegen\. Ein Ladefehler von ctypes darf den sicheren Bibliotheksnamen nennen\.

artifact\_type: requirement

revision: 5

<a id="artifact-53502d424c4f434b2d3157594e4e3141345959384e5956534134485159313752464635"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d374353444a424a324346385948545831443059374d5836523959"></a>

#### SP\-REQ\-7CSDJBJ2CF8YHTX1D0Y7MX6R9Y — Belegte Ursachen vor Vermutungen anzeigen

normative\_force: Muss

ShardPacer nennt eine zur beobachteten Ursache passende nächste Prüfung\. Hinweise auf fehlende Werkzeuge, unzulässige Zugriffe, eine gescheiterte Sandbox oder Kapazitätsgrenzen haben Vorrang vor der Vermutung einer Sitzungsabhängigkeit\. Unbestätigte Ursachen bleiben als solche kenntlich\. Aus der Diagnose folgt keine automatische Änderung oder Wiederholung\. Wenn stdout und stderr fehlen oder jeweils null Bytes enthalten, nennt die Textausgabe von attempt logs auf dem Diagnosekanal den Befehl shardpacer \-\-json attempt show mit der Versuchskennung\. Die JSON\-Ausgabe der Logabfrage bleibt unverändert\. Bei einem Hinweis auf Isolation empfiehlt die Batchdiagnose die Prüfung runner check HOST \-\-isolation mit einem betroffenen Runner, soweit dieser sicher benannt werden kann\.

artifact\_type: requirement

revision: 5

<a id="artifact-53502d424c4f434b2d3633574e33395654444d3848445253504b503457304e44473845"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d32364736454d4a454e36383545524b4554593843365843354a4d"></a>

#### SP\-REQ\-26G6EMJEN685ERKETY8C6XC5JM — Gradle\-Projekte ohne Android ausführen

normative\_force: Muss

Mit \-\-adapter gradle\-jvm ermittelt und startet ShardPacer die ausgewählten lokalen JUnit\-Tests unveränderter Java\- und Kotlin\-Projekte auf Linux über deren Gradle\-Wrapper\. Ein Runner\-Profil benennt das JDK und die Testaufgaben\. Ohne explizite Aufgabe gilt :test\. Android\-SDK und Android\-Plugin sind keine Voraussetzung\.

artifact\_type: requirement

revision: 3

<a id="artifact-53502d424c4f434b2d36444a594a4253395942384256564341454e4850324557375250"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d315a3253485342324a463851353850473734335650464442374d"></a>

#### SP\-REQ\-1Z2SHSB2JF8Q58PG743VPFDB7M — Gradle\-Aufgaben und Methoden eindeutig binden

normative\_force: Muss

Jeder JVM\-Selektor verbindet den vollständigen Gradle\-Aufgabenpfad mit Klasse und Methode\. Nur zur Ermittlung passende Testaufgaben, Wrapper und JDKs dürfen den Test starten\. Das Android\-Profil bleibt getrennt und prüft weiterhin die geforderten SDK\-Komponenten\.

artifact\_type: requirement

revision: 3

<a id="artifact-53502d424c4f434b2d3548423452545444355239374b385033335a4434435943533033"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3239574a594e5754525839584339533153593632464e37575a36"></a>

#### SP\-REQ\-29WJYNWTRX9XC9S1SY62FN7WZ6 — JVM\-Auswahl mit JUnit\-Berichten abgleichen

normative\_force: Muss

Der Gradle\-JVM\-Adapter ordnet je Aufgabe die frischen JUnit\-XML\-Ergebnisse vollständig und eindeutig der ermittelten Auswahl zu\. Er bewahrt Einzelergebnis, Dauer, Fehler und übersprungene Tests\. Widersprüche oder fehlende Ergebnisse verhindern einen erfolgreichen Abschluss\.

artifact\_type: requirement

revision: 3

<a id="artifact-53502d424c4f434b2d32574339303633434432395959524b5836543359414a57313631"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d305a435054503436433839475a4133514d5a504b505159434535"></a>

#### SP\-REQ\-0ZCPTP46C89GZA3QMZPKPQYCE5 — Gradle\-Sitzungen und Filter bewahren

normative\_force: Muss

Bei \-\-single\-session bleiben alle gewählten Gradle\-JVM\-Aufgaben in einem gemeinsamen Wrapper\-Aufruf\. Nur eine erneut vollständig bestätigte Gesamtauswahl darf ohne Methodenfilter laufen\. Eine explizite Teilmenge wird auch nach Fehlern niemals erweitert\.

artifact\_type: requirement

revision: 4

<a id="artifact-53502d424c4f434b2d35323956354e4139575839314b384e334843394d37365931574d"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d35524a59424842595753393841384d30484b504e334436303350"></a>

#### SP\-REQ\-5RJYBHBYWS98A8M0HKPN3D603P — Go\-Pakete als Einheit planen

normative\_force: Muss

Mit \-\-adapter go ermittelt ShardPacer auf Linux die testbaren Pakete eines gewöhnlichen Go\-Moduls mit go list\. Der vollständige Importpfad identifiziert ein Paket\. Eine Zuteilung umfasst immer das ganze gewählte Paket einschließlich TestMain und dynamischer Untertests\.

artifact\_type: requirement

revision: 3

<a id="artifact-53502d424c4f434b2d363541355133394d56453842485441354451304434545857424d"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d345a4b34525239425951385259544e3350525752544d52434558"></a>

#### SP\-REQ\-4ZK4RR9BYQ8RYTN3PRWRTMRCEX — Go\-Ergebnisse aus echten Läufen erfassen

normative\_force: Muss

Der Go\-Adapter führt go test mit JSON\-Ereignissen und deaktiviertem Testergebniscache aus\. Er bewahrt die gemeldeten Einzel\- und Untertestergebnisse\. Für das Laufzeitlernen zählt die Paketdauer des aktuellen Laufs einmal\. Überlappende Einzelzeiten werden nicht addiert\.

artifact\_type: requirement

revision: 3

<a id="artifact-53502d424c4f434b2d30465158525a31483345394a39544356424e4b35503143443058"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3445355330574e38394d3839464242543536585742504b50525a"></a>

#### SP\-REQ\-4E5S0WN89M89FBBT56XWBPKPRZ — Go\-Buildfehler und unvollständige Läufe erkennen

normative\_force: Muss

Der Go\-Adapter unterscheidet Fehler der Ermittlung, des Builds und der Tests\. Eine fehlende oder widersprüchliche Paketabschlussmeldung, ein unerwartetes Paket oder ein abgebrochener Prozess darf keinen Erfolg oder vollständigen Laufzeitwert erzeugen\.

artifact\_type: requirement

revision: 3

<a id="artifact-53502d424c4f434b2d324e384a31375036594e3846354152544854413136564e314632"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3637335156425a534b5838385041394733424646465758463038"></a>

#### SP\-REQ\-673QVBZSKX88PA9G3BFFFWXF08 — Go\-Werkzeuge und Modulabhängigkeiten binden

normative\_force: Muss

Der Runner prüft die gewählte Go\-Toolchain gegen die ermittelte Umgebung\. Er stellt die vom Repository benötigten Module oder Vendor\-Daten im isolierten Arbeitsbereich bereit\. Geteilte Modul\- und Build\-Caches bleiben vor Änderungen durch die Tests geschützt\.

artifact\_type: requirement

revision: 4

<a id="artifact-53502d424c4f434b2d34384a5647305a53304d385646544a544b45465632464d313444"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d36473041523937454350395a543932334e414143343933443533"></a>

#### SP\-REQ\-6G0AR97ECP9ZT923NAAC493D53 — Node\-Projekte unverändert vorbereiten

normative\_force: Muss

Für Vitest und Jest verwendet der Runner das projektlokale Testwerkzeug, die gewählte Node\.js\-Laufzeit und den zum Projekt passenden Paketmanager npm, pnpm oder Yarn\. Projektvorgaben und Lockdatei bestimmen die reproduzierbare Installation oder eine passende vorbereitete Umgebung\. Mehrdeutige oder fehlende Voraussetzungen werden gemeldet\.

artifact\_type: requirement

revision: 3

<a id="artifact-53502d424c4f434b2d35464348464730375645383651525753384a3851415944315435"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d373844384e315656354339514642314b3038435234434236444b"></a>

#### SP\-REQ\-78D8N1VV5C9QFB1K08CR4CB6DK — Vitest\-Dateien ermitteln und auswählen

normative\_force: Muss

Mit \-\-adapter vitest ermittelt ShardPacer über das lokale Vitest die nach Projektkonfiguration ausführbaren JavaScript\- und TypeScript\-Testdateien\. Ein im Snapshot liegender relativer Dateipfad ist die unteilbare Auswahl\- und Lerneinheit\. Bei nicht eindeutiger Zuordnung scheitert die Auswahl sichtbar\.

artifact\_type: requirement

revision: 3

<a id="artifact-53502d424c4f434b2d36594534415054475634393238525057434132415a4a4430414e"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d35364538464e364d4b593852445330343933583830465257524e"></a>

#### SP\-REQ\-56E8FN6MKY8RDS0493X80FRWRN — Vitest ohne Beobachtungsmodus ausführen

normative\_force: Muss

Jede gewählte Vitest\-Datei läuft vollständig im einmaligen Testmodus mit ihrer Projektkonfiguration und ihren lokalen Hooks\. Die Ausführung darf die wirksame Auswahl nicht unbemerkt über ähnlich benannte Dateien erweitern\.

artifact\_type: requirement

revision: 3

<a id="artifact-53502d424c4f434b2d30395733335633343457394b454236395a364153444439393351"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d31485a33534e41524e483858505642424e5645485959314d4746"></a>

#### SP\-REQ\-1HZ3SNARNH8XPVBBNVEHYY1MGF — Vitest\-Berichte vollständig auswerten

normative\_force: Muss

Der Vitest\-Adapter prüft einen frischen maschinenlesbaren Bericht gegen Dateiauswahl und Prozessstatus\. Er zeigt Einzelbefunde und Überspringungen je Datei an\. Ein fehlerhafter Test oder Hook verhindert Erfolg\. Eine fehlende oder unlesbare Ausgabe wird als unvollständig gemeldet\.

artifact\_type: requirement

revision: 3

<a id="artifact-53502d424c4f434b2d314a34594b4e4441504a3952385646474e394d44425737333937"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d304e3741303850545245385753523341384a363844375a314154"></a>

#### SP\-REQ\-0N7A08PTRE8WSR3A8J68D7Z1AT — Node\-Testumgebungen auseinanderhalten

normative\_force: Muss

Vitest und Jest binden jeweils Adapter, Laufzeit, Paketmanager, Testwerkzeug und die aufgelöste Projektkonfiguration an die Auswahl\. Temporäre Installationen und Ausgaben sind je Belegung getrennt\. Das erneute Einreichen verwendet nur passende Werkzeuge\.

artifact\_type: requirement

revision: 4

<a id="artifact-53502d424c4f434b2d3559524a56574a5a5a4638485339534138355a53584231324258"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d35543145454431394a3039414b414b434d344a45485a58434b57"></a>

#### SP\-REQ\-5T1EED19J09AKAKCM4JEHZXCKW — Jest\-Dateien mit Projektkonfiguration ermitteln

normative\_force: Muss

Mit \-\-adapter jest listet ShardPacer die vom lokalen Jest im gewählten Projekt ermittelten JavaScript\- und TypeScript\-Testdateien auf\. Die Dateiauswahl ist relativ zum Snapshot und getrennt von Vitest\. Ein Mehrprojektlauf darf identische Pfade nicht stillschweigend zusammenfassen\.

artifact\_type: requirement

revision: 2

<a id="artifact-53502d424c4f434b2d34583659595139415652393330424d514b4b394630365a473551"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d31544259363454593351393953563646394b5238573059475356"></a>

#### SP\-REQ\-1TBY64TY3Q99SV6F9KR8W0YGSV — Jest\-Dateien mit exakten Pfaden starten

normative\_force: Muss

Der Adapter führt die ausgewählten Jest\-Dateien ohne Watch\-Modus über die exakte Pfadauswahl aus\. Er respektiert die projektseitigen Vorbereitungs\- und Abschlussfunktionen\. Pro Runner\-Slot bleibt die innere Parallelität begrenzt\.

artifact\_type: requirement

revision: 2

<a id="artifact-53502d424c4f434b2d365152443850413933593844364250544a394d345a5839515647"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3543513052395932424d38544a3932394e4e354736474e575030"></a>

#### SP\-REQ\-5CQ0R9Y2BM8TJ929NN5G6GNWP0 — Jest\-Ausgänge je Datei bestätigen

normative\_force: Muss

ShardPacer gleicht frische Jest\-Ergebnisse mit den erwarteten Dateien und dem Prozessstatus ab\. Er bewahrt die Einzelfälle und die gemeldeten Gründe\. Eine fehlgeschlagene oder abgebrochene Suite darf auch ohne einzelne fehlerhafte Assertion keinen Erfolg melden\.

artifact\_type: requirement

revision: 2

<a id="artifact-53502d424c4f434b2d303044364745474e54363851425338445254484237364d444a56"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d324b4556534e4836543339514d414a4339474345415a54483431"></a>

#### SP\-REQ\-2KEVSNH6T39QMAJC9GCEAZTH41 — Neue Adapter im normalen Batchbetrieb nutzen

normative\_force: Muss

Für gradle\-jvm, go, vitest und jest gelten die gemeinsame CLI, Profile, Batchpriorität, Isolation, Abbruch, Diagnose und dauerhafte Bestätigung für die jeweilige Ausführungseinheit\. Unzulässige Kombinationen von Optionen sind vor der Annahme zu melden\. Bestehende Adapter und gespeicherte Aufträge bleiben lesbar und ausführbar\.

artifact\_type: requirement

revision: 1

text\_direction: auto

<a id="artifact-53502d5345432d335354574d515434325157485a43383138344131564d50465657"></a>

### Vollständige Isolation und Bereinigung der Testumgebung \(verbindlich\)

text\_direction: auto

<a id="artifact-53502d424c4f434b2d33394b58414a354b3837304a363854503231333645535a484148"></a>

**Ziel und Invariante\.** Testprozesse dürfen ausschließlich in ihren isolierten Arbeitsbereich schreiben\. Nach jedem Versuch beseitigt der Runner dessen Schreibdaten und temporäre Ressourcen und prüft die Rücksetzung\. Diese Regel gilt für reguläre Versuche, Lernmessungen, Beschleunigungskopien und manuelle Kalibrierung, auch nach Fehler, Platzmangel, Abbruch oder Wiederanlauf\. Dauerhaft verwaltet der Runner die verifizierten Disk\-Snapshots, freigegebenen Snapshot\-Bytecode und geprüften Python\-Umgebungen\. Sie sind für Testprozesse schreibgeschützt\. \(SP\-07\)

1. **Isolierte, vergängliche Umgebung\.** Jeder Versuch erhält im eigenen Disk\-Arbeitsbereich frische, eindeutig zugeordnete Schreibpfade für Arbeitsverzeichnis, temporäre Daten, Test\-Home, Caches, Artefakte und erzeugte Konfiguration\. Der Adapter bindet auch die temporären Pfade von Python, Pytest und Kindprozessen an diesen Bereich\. Auch absolute Pfade und Unterprozesse unterliegen der Schreibisolation\. Geeignet sind etwa Container\-/Mount\-Namespaces mit schreibgeschützter Basis und kurzlebigem Overlay\. Ausdrücklich gruppierte Tests teilen das gesamte isolierte Arbeitsverzeichnis bis zum Gruppenende\. Bei einem fachlich notwendigen gemeinsamen Aufruf bleiben benötigte Fixture\-, Prozess\- und Dateidaten bis zur sicheren Grenze verfügbar\. Pflichtdaten bleiben je Versuch getrennt\. An der sicheren Gruppengrenze wird auch der gemeinsame Zustand zurückgesetzt\. \(SP\-07 · SP\-07\.02\)
2. **Kein unkontrollierter Schreibzugriff auf den Host\.** Host\-Dateien außerhalb der isolierten Testumgebung dürfen weder überschrieben noch gelöscht werden\. Benötigt ein Test absichtlich Schreibzugriff auf solche dauerhaften Hostpfade, ist dieser Test in dieser Betriebsart **nicht sicher ausführbar**, solange keine nachweislich vollständige Snapshot\-/Rollback\-Isolation bereitsteht\. Bloßes Löschen des Arbeitsverzeichnisses würde den ursprünglichen Hostzustand **nicht** garantieren\. Tests dürfen keine persistenten unkontrollierten Nebenprozesse oder freigegebenen Schreib\-Mounts hinterlassen\. \(SP\-07\.01\)
3. **Abschlussreihenfolge\.** Jede Zuteilung bindet Host und Slot an eine über Wiederanläufe eindeutige Belegungs\-ID\. Bei einem Einzelstart gehört der Belegung ein Versuch, bei einer gemeinsamen Session gehören ihr die tatsächlich gestarteten Versuche an\. Der Runner beendet an der zulässigen Grenze die zugehörigen Restprozesse\. Nach dem dauerhaften Einzel\-ACK entfernt und prüft er die versuchseigenen Schreibdaten\. An der sicheren Gruppengrenze entfernt und prüft er zusätzlich den gemeinsamen Fixture\- und Sitzungszustand einschließlich des erhaltenen Gruppenarbeitsverzeichnisses\. Die Freigabe vergleicht die gemeldete Belegungs\-ID atomar mit der aktuellen\. Erst wenn die Belegung noch übereinstimmt, alle gestarteten Versuche einzeln bestätigt sind und die vollständige Rücksetzung geprüft ist, wird der Slot erneut zuteilbar\. Eine verspätete oder doppelte Freigabe lässt eine spätere Belegung bestehen\. Gemeinsam genutzte, schreibgeschützte Disk\-Objekte und einem anderen Auftrag zugeordnete Vorpuffer behalten ihre Bindung\. \(SP\-07\.02 · SP\-07\.03\)
4. **Dauerhafte Datenhaltung\.** Laufzeitdatenbank, Ergebnisse, Schätzwerte, Eignung, Versuchshistorie und Bereinigungsstatus gehören auf den Server\. Der Runner verwaltet seine verifizierten Basisobjekte, geschützte Daten bis zum Server\-ACK und die für sichere Wiederanlieferung, Start\-Deduplizierung und Bereinigung nötigen Zustandsdaten\. \(SP\-02\.01\)
5. **Wiederanlauf\.** Nach Absturz, Verbindungsverlust oder abgebrochenem Cleanup gleicht der Runner eigene Startaufträge und Versuchsverzeichnisse mit dem Server ab\. Er übernimmt oder beendet identifizierte Restprozesse kontrolliert und stellt unbestätigte Pflichtdaten erneut zu\. Erst wenn Prozesse beendet und erforderliche Daten quittiert sind, darf er verwaiste Bereiche bereinigen\. Aktive Versuche und fremde Dateien sind geschützt\. \(SP\-07\.04\)
6. **Cleanup\-Fehler sind sichtbare Fehler\.** Schlägt die vollständige Rücksetzung fehl, wird dies als eigener Status <code>cleanup_failed</code> protokolliert und im Server und in der TUI angezeigt\. Der betroffene Worker darf keine weiteren Tests starten, bis eine sichere Wiederherstellung und Überprüfung erfolgt ist; bei fehlendem Isolationsnachweis wird der Host beziehungsweise betroffene Slot als nicht verfügbar markiert\. Eine bloß teilweise Bereinigung darf nicht als erfolgreich gelten\. \(SP\-07\.05\)
7. **Freier Platz vor neuen Starts\.** Vor einem neuen Start prüft der Runner den freien Platz auf dem Dateisystem seiner Arbeitsverzeichnisse\. Liegt er unter <code>runner_min_free_disk_space</code>, bereinigt der Runner zur Löschung freigegebene verwaiste oder unvollständig bereinigte Umgebungen, die älteste zuerst\. Nach jeder Löschung prüft er den freien Platz erneut\. Bleibt er unter der Schwelle, pausiert der Runner neue Starts und die TUI zeigt den Grund\. Laufende Versuche können den verfügbaren Platz weiter nutzen\. Aktive Arbeitsbereiche und Daten mit ausstehender Serverbestätigung bleiben geschützt\. Scheitert ein Schreibzugriff beim Bereitstellen oder Ausführen tatsächlich an Platzmangel, meldet der Runner den Dateisystemfehler mit Versuchs\-ID und Phase\. Ein sicherer Neuversuch setzt ausreichend freien Platz voraus\. \(SP\-07\.06 · SP\-07\.07 · SP\-07\.08\)
8. **Messung und Scheduling\.** Die Phasenzeiten unterscheiden Testlauf, Ergebnisübertragung und Cleanup\. Die für einen neuen Versuch verfügbare Kapazität wird erst nach bestätigter Freigabe der vorherigen Umgebung berücksichtigt\. Der Scheduler darf weder einen noch laufenden Test noch einen nicht bereinigten Slot als verfügbar zählen\. \(SP\-07\.03 · SP\-10\.01\)

**Ablauf eines Einzelversuchs \(Implementierungsleitlinie\)\.** Eine gemeinsame Session meldet die Freigabe ihrer Belegung nach den oben genannten Gruppenregeln\.

```
run_attempt(test, host, worker, occupancy_id, grant):
    if not accept_current_grant_once_durably(grant, test, host, worker, occupancy_id):
        return report_existing_or_revoked_occupancy_without_start(grant)
    sandbox = create_isolated_disk_environment(test, worker)
    record_owned_sandbox_for_crash_recovery(sandbox, occupancy_id)
    result = execute_test_capturing_success_failure_or_abort(test, sandbox)
    stop_remaining_test_processes(sandbox)
    if not transfer_result_and_get_durable_server_ack(result):
        mark_pending_transfer_and_retry(sandbox)
        block_worker_release_until_transfer_and_cleanup(worker)
        return  # Versuch und Pflichtdaten bleiben bis zur Bestätigung zugeordnet
    remove_test_generated_files_overlays_mounts_and_workdirs(sandbox)
    if verify_original_host_filesystem_state(sandbox):
        mark_cleanup_succeeded(sandbox)
        report_verified_cleanup(host, worker, occupancy_id)
    else:
        mark_cleanup_failed(sandbox)
        quarantine_worker_until_restored(worker)
```

Der Rücksetzungsanspruch ist **technisch nur für vollständig isolierte Schreibzugriffe garantierbar**\. ShardPacer muss daher den Testzugriff entsprechend beschränken oder eine echte Rollback\-Umgebung einsetzen; ein unisolierter beliebiger Testprozess mit Schreibrechten auf dem Host lässt sich nicht verlässlich allein durch nachträgliches Aufräumen rückgängig machen\. \(SP\-07\.01\)

<a id="artifact-53502d424c4f434b2d375447334643474d4241543856373248463243505a5344325833"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d344a37325a39334246324a464732563230423742395250305630"></a>

#### SP\-REQ\-4J72Z93BF2JFG2V20B7B9RP0V0 — Isolierte Schreibumgebung je Versuch

normative\_force: Muss

Jeder Versuch erhält auf Disk eigene Schreibpfade für Arbeitsverzeichnis, temporäre Daten, Test\-Home, Caches, Artefakte und erzeugte Konfiguration\. Diese Zuordnung gilt auch bei einem System\-Temp im RAM sowie für Kindprozesse\.

artifact\_type: requirement

revision: 65

<a id="artifact-53502d424c4f434b2d363237375057374e31335a30504b32364e5a4d51315a42454745"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d324d595a5a354642485a594d51364b50584a564b534447335456"></a>

#### SP\-REQ\-2MYZZ5FBHZYMQ6KPXJVKSDG3TV — Schreibisolation vor Start nachweisen

normative\_force: Muss

Ein Test mit Zugriff auf dauerhafte Hostpfade darf nur bei nachgewiesener vollständiger Isolation oder sicherer Rücksetzung laufen\. Fehlt der Nachweis, meldet der Runner die fehlende Eignung vor dem Start\. Der Nachweis gilt für die konkrete Ausführungsumgebung und umfasst die vom Versuch gestarteten Kindprozesse\. Die Linux\-Pfade /tmp und /var/tmp sind zwei getrennte, beschreibbare Verzeichnisse im privaten Disk\-Arbeitsbereich\. Keiner ist ein symbolischer Link\. Kein Pfad legt Hostdaten offen\. Für gemeinsam ausgeführte Tests gilt die Lebensdauer des Gruppenarbeitsbereichs\. POSIX Shared Memory unter /dev/shm ist speicherbasiert und auf die Lebensdauer des isolierten Prozessraums begrenzt\. Für die Offline\-Prüfung von Dienstdateien steht ein privates /run/systemd auf Disk bereit\. Beide Pfade bleiben privat\. Verweist /etc/resolv\.conf auf /run/systemd/resolve/stub\-resolv\.conf oder /run/systemd/resolve/resolv\.conf, bindet der Runner ausschließlich diese reguläre Zieldatei schreibgeschützt ein\. Die übrigen Hostdateien und Dienst\-Sockets unter /run/systemd bleiben unsichtbar\. Arbeitsbereiche, Cache, Test\-Home und temporäre Verzeichnisse bleiben auf Disk\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d35324a44543434533246524a5253445641355050504e58424558"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3643324d3858443835344d4e3931445054585854395745484e52"></a>

#### SP\-REQ\-6C2M8XD854MN91DPTXXT9WEHNR — Versuchsschreibdaten zurücksetzen

normative\_force: Muss

Nach dem Einzel\-ACK entfernt und prüft der Runner die ausschließlich dem Versuch zugehörigen Schreibdaten\. Bei einer ausdrücklich eingereichten Gruppe einschließlich \`\-\-single\-session\` bleibt das gesamte gemeinsame Arbeitsverzeichnis bis zum Gruppenende erhalten\. Das gilt auch für Dateien, deren spätere Nutzung beim Einzel\-ACK noch offen ist\. In einer fachlich notwendigen Gruppe schützt der Runner den benötigten gemeinsamen Fixture\- und Sitzungszustand bis zur sicheren Gruppengrenze\. Eine automatische Zusammenlegung setzt nachgewiesene Kompatibilität und eine saubere Grenze für die einzelnen Versuche voraus\. Restprozesse beendet er an der für den Einzelversuch oder die Gruppe zulässigen Grenze und prüft die Bereinigung\.

artifact\_type: requirement

revision: 68

<a id="artifact-53502d424c4f434b2d35315746504d4e46434545514547333053574b4a33315a394a42"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d30433539355739415442314e52363033584e45534a3748484636"></a>

#### SP\-REQ\-0C595W9ATB1NR603XNESJ7HHF6 — Slot erst nach ACK und Cleanup freigeben

normative\_force: Muss

Die Freigabe vergleicht die gemeldete Belegungs\-ID atomar mit der aktuellen\. Alle in dieser Belegung gestarteten Versuche müssen einzeln bestätigt und die Rücksetzung geprüft sein\. Doppelte und verspätete Freigaben lassen spätere Belegungen bestehen\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d32414750434747374d4737433530513246323434333253465a51"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d30575356344e473339375a5a535a4232324b4b38443237324a30"></a>

#### SP\-REQ\-0WSV4NG397ZZSZB22KK8D272J0 — Wiederanlauf des Runners

normative\_force: Muss

Nach einer Unterbrechung gleicht der Runner eigene Starts, Prozesse und Versuchsverzeichnisse mit dem Server ab\. Die Startannahme und eine bestätigte Sperre einer unbenutzten Freigabe überdauern den Neustart\. Nach Wiederverbindung gleicht der Runner die aktuelle Belegung ab, bevor er ausstehende Nachrichten ausführt\. Bei unklarem Prozessausgang zeigt der Server den Wartegrund\. Unbestätigte Pflichtdaten stellt der Runner erneut zu\. Verwaiste Bereiche bereinigt er erst nach Prozessende und Bestätigung\. Der Runner sichert ein fertig ermitteltes Ergebnis vor der Übergabe an den Schreiber atomar im privaten Versuchsverzeichnis\. Nach Schreiber\- oder Serverausfall stellt er dasselbe Ergebnis wieder zu\. Eine vorübergehende Datenbanksperre allein löst keinen weiteren Teststart aus\. Nach dem passenden ACK dürfen überflüssige Arbeitsdaten entfallen\. Identitätsbindung, Schutz vor Doppelstart und die Zuordnung noch offener optionaler Dateien bleiben erhalten\.

artifact\_type: requirement

revision: 63

<a id="artifact-53502d424c4f434b2d374a51335853484d5a304757303858474e4a42334a34484a5a59"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d323330414d3754443453394534563537524b5044594635525a42"></a>

#### SP\-REQ\-230AM7TD4S9E4V57RKPDYF5RZB — Fehlgeschlagene Bereinigung sperrt den Worker

normative\_force: Muss

Bei unvollständiger Rücksetzung meldet der Runner cleanup\_failed an Server und Monitor\. Der betroffene Worker bleibt bis zur geprüften Wiederherstellung für neue Starts gesperrt\.

artifact\_type: requirement

revision: 63

<a id="artifact-53502d424c4f434b2d31365a5453564e424e4657573357455950464d544e57445a5254"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d365839574734354d505a355338384d424d4a4633424633504437"></a>

#### SP\-REQ\-6X9WG45MPZ5S88MBMJF3BF3PD7 — Mindestfreiraum vor neuen Starts prüfen

normative\_force: Muss

Der Runner prüft den freien Platz vor jedem Start gegen die je Host einstellbare Schwelle\. Eine Einstellung von 10 GB muss möglich sein\. Bleibt der Platz nach zulässigem Aufräumen zu knapp, warten neue Starts mit sichtbarem Grund\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d35435a4e394b5a584b594a365832383453385752424b534b4832"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d343852524d38504245394e475a57545441505747503739394559"></a>

#### SP\-REQ\-48RRM8PBE9NGZWTTAPWGP799EY — Aktive Arbeitsbereiche bei Platzmangel schützen

normative\_force: Muss

Beim Freiräumen löscht der Runner nur freigegebene verwaiste oder unvollständig bereinigte Umgebungen, die ältesten zuerst\. Er schützt aktive Bereiche und Daten mit ausstehender Bestätigung\.

artifact\_type: requirement

revision: 63

<a id="artifact-53502d424c4f434b2d3350434d41463133505a414431564b544e4e3951334b4b4a5234"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3742584752534232595141434d37573744454243474643385059"></a>

#### SP\-REQ\-7BXGRSB2YQACM7W7DEBCGFC8PY — Tatsächlichen Platzmangel melden

normative\_force: Muss

Scheitert ein Schreibzugriff an Platzmangel, meldet der Runner den Dateisystemfehler mit Versuchs\-ID und Phase\. Ein sicherer Neuversuch setzt ausreichend freien Platz voraus\. Ein Unterschreiten der Freiraumschwelle während der Ausführung allein beendet den laufenden Versuch nicht\. Als Schreibfehler dieses Versuchs meldet der Runner Platzmangel nur bei einem tatsächlich fehlgeschlagenen Schreibzugriff\.

artifact\_type: requirement

revision: 63

<a id="artifact-53502d424c4f434b2d3335384a385146364e5032453943593147485a37305431565644"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3748334532585156375a31325a474e4b35475932565a31364752"></a>

#### SP\-REQ\-7H3E2XQV7Z12ZGNK5GY2VZ16GR — Eingaben, Arbeitsbereich und Ergebnisse des Skripts trennen \(V3\)

normative\_force: Muss

Jeder Skriptversuch erhält den geprüften Code und seine benannten Eingaben schreibgeschützt sowie ein eigenes beschreibbares Arbeitsverzeichnis und ein leeres beschreibbares Ergebnisverzeichnis\. Der Adapter setzt das Arbeitsverzeichnis als Prozess\-Arbeitsverzeichnis und ersetzt \{code\}, \{inputs\}, \{work\} und \{results\} in den einzelnen Argumenten durch die jeweiligen absoluten Pfade\. Er lässt nur eindeutig benannte Eingaben und deklarierte Ergebnisziele innerhalb der jeweiligen Wurzel zu und prüft beim Einsammeln auch auf außerhalb liegende Linkziele\.

artifact\_type: requirement

revision: 58

<a id="artifact-53502d424c4f434b2d374e54334b445336573938433041414653313139583146415137"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d34544e58325036353941393430425a4545344b34574754573851"></a>

#### SP\-REQ\-4TNX2P659A940BZEE4K4WGTW8Q — Private Versuchsverzeichnisse mit 0700 anlegen

normative\_force: Muss

Auf jedem Runner entstehen das private temporäre Verzeichnis, Home und Cache pro Versuch mit Modus 0700 unabhängig von der umask\. Der Runner prüft das umgebende Versuchsverzeichnis\. Andere Versuche sehen diese Pfade nicht\. Das systemweite /tmp bleibt unverändert\.

artifact\_type: requirement

revision: 19

<a id="artifact-53502d424c4f434b2d335348583246473543573831365646374236414851333531415a"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3750485044544d545251394e4542315043575650425252365154"></a>

#### SP\-REQ\-7PHPDTMTRQ9NEB1PCWVPBRR6QT — Artefaktzuordnung per Datei übertragen

normative\_force: Muss

Der Runner prüft je Aufruf die Zuordnung aller Testnamen zu ihren Artefaktverzeichnissen, stellt sie als private unveränderliche JSON\-Datei schreibgeschützt im isolierten Prozess bereit und übergibt dem Adapter nur den Pfad\. Die Zuordnung wird nach dem Aufruf sicher bereinigt\.

artifact\_type: requirement

revision: 19

text\_direction: auto

<a id="artifact-53502d5345432d334a4442454158384e39484733465a32565a3846524b57334841"></a>

## Übertragung und Caches

text\_direction: auto

<a id="artifact-53502d5345432d325243315951415035594d5a424b30414856344d534745454d5a"></a>

### Blockweise Übertragung von Testgruppen \(verbindlich\)

text\_direction: auto

<a id="artifact-53502d424c4f434b2d3239535157333551424d513143535a4e5338484e4d4d59523437"></a>

**Ziel\.** Der Server bündelt Dateien und Testlisten in übertragbaren Blöcken, um SSH\-, Paketierungs\- und Startzeiten zu verringern\. Status und Messwerte bleiben je Test zuordenbar\. Der Scheduler teilt Arbeit an den zulässigen Ausführungsgrenzen zu\. Eine Pytest\-Gruppe bleibt auch über mehrere Transportstücke eine Ausführungseinheit\. \(SP\-04 · SP\-03\.13\)

1. **Blockbildung\.** Ein Block besitzt Block\-ID, Repository\-/Snapshot\-ID, Adapterkennung, die ausgewählten Einheitenkennungen \(bei Pytest die Node\-IDs\), Umgebungsverweis und ein Manifest mit Dateipfaden, Inhalts\-Hashes und Größen\. Rust bildet Blöcke für denselben Zielhost anhand der erwarteten Laufzeit, Paketgröße, vorhandener Inhalte, Fixture\-Grenzen und noch verteilbarer Arbeit\. Auch bei kleinen Restmengen sollen geeignete Slots sinnvoll ausgelastet werden\. \(SP\-04\)
2. **Produkt\- und Testcode\.** Das Manifest referenziert die unveränderlichen Inhalte im gemeinsamen Disk\-Code\-Cache des Zielhosts\. Über SSH werden nur fehlende Inhaltsobjekte übertragen\. Mehrere Revisionen und Repositories können denselben Host und identische verifizierte Objekte nutzen\. Die Bindung an den konkreten Snapshot und die passende Adapterumgebung gilt für jeden Versuch\. \(SP\-06 · SP\-06\.02 · SP\-06\.03\)
3. **SSH\-Transport und Worker\-Vorbereitung\.** Beim Vorladen empfängt Rust Bytes und Manifest im begrenzten Host\-RAM\-Puffer\. Ein freier, bereinigter Worker oder eine bereits gebundene Session an sicherer Grenze erhält die Zuteilung\. Mit dieser Zuteilung darf der Runner die fehlenden Objekte für den Snapshot prüfen und veröffentlichen\. Die fortlaufende Hashberechnung an den Objektnutzbytes verleiht dem Vorpuffer kein Startrecht\. Bereits geprüfte Snapshot\-Inhalte und die gültige Collection einer passenden Session bleiben nutzbar\. Er entpackt die Arbeitsdateien aus dem Puffer oder direkt aus dem SSH\-Strom in den Disk\-Arbeitsbereich\. Darauf folgt die Python\-/Pytest\-Vorbereitung\. Der Datenstrom wird stückweise mit Flusskontrolle verarbeitet\. Archivpfade und Symlinks dürfen Schreibzugriffe ausschließlich innerhalb des zugewiesenen Bereichs erlauben\. \(SP\-04\.01 · SP\-05\.01\)
4. **Blöcke nach Platzbedarf aufteilen\.** Überschreitet ein teilbarer Block die konfigurierte Paketgröße oder reicht der tatsächlich freie Platz für seine Bereitstellung nicht aus, bildet der Dispatcher kleinere Blöcke unter Beachtung der Fixture\- und Sitzungsgrenzen\. Bereits vorhandene Snapshot\-Objekte werden gemeinsam gelesen und benötigen beim Bereitstellen keinen zusätzlichen Platz\. \(SP\-04\.02\) Die Paketgrenzen beschränken den Transport\. Eine kompatible Sitzung kann nach erneuter Freigabe den nächsten Block auf demselben Slot übernehmen\. \(SP\-03\.08\)
5. **Ausführung und Einzelmessungen:** Ein empfangener Block stellt Dateien und die Liste der geplanten Tests bereit\. Der Rust\-Runner kontrolliert die Ausführung und gibt den im Block enthaltenen Tests weiterhin **einzeln nachweisbare** Status, Zeiten und Ergebnisse\. Wo die Isolation es zulässt, darf eine gemeinsame Pytest\-Session den Python\-Startoverhead reduzieren\. Andernfalls reduziert die Blockübertragung nur den Transport\-/Vorbereitungs\-Overhead, während einzeln verteilbare Tests separat gestartet werden\. Der Server darf Gruppenzeiten nicht mit individuellen Testlaufzeiten verwechseln; Paketierungs\-, SSH\-, Entpack\-, Python\-Start\- und Teardown\-Zeiten bleiben gesondert messbar\. \(SP\-04\.03\)
6. **Inkrementelle Verteilung\.** Blockgrenzen erhalten die Möglichkeit, noch nicht begonnene Ausführungseinheiten bei geänderter Laufzeit, Kapazität oder Batch\-Priorität neu zuzuordnen\. Je Host kann während der Ausführung ein kommender Block im SSH\-Puffer liegen\. Bei Planwechsel wird seine Bindung erneut geprüft\. Bei Teilbearbeitung werden bestätigte Einzelresultate übernommen\. Vor einer erneuten Zuteilung klärt der Server den tatsächlichen Stand jedes noch offenen Versuchs\. Der Runner liefert unbestätigte Abschlüsse mit derselben Versuchs\-ID erneut\. Ist der alte Versuch nachweislich beendet, sein Ergebnis aber unklar, gelten für einen neuen Versuch die Wiederholbarkeitsregeln des Adapters\. \(SP\-04\.04 · SP\-05\.03\)
7. **Nachschub und Transportgrenzen\.** Testzahl und Nutzbytes begrenzen jedes Transportpaket\. Für die Zuteilung bemisst der Scheduler den Nachschub nach erwarteter Restdauer, freien geeigneten Slots und Aufwand für Start, Collection und Nachforderung\. Ein konfigurierter Zeitrichtwert ergänzt diese Berechnung\. Ohne vergleichbare Messdaten bleibt teilbare Arbeit in kleinen Einheiten für weitere Slots nachforderbar\. Pflichtgruppen bleiben ganz\. Der Scheduler zeichnet die Kosten getrennt von den individuellen Testzeiten auf\. \(SP\-04\.02 · SP\-10\.07\)
8. **Keine Veränderung des Sicherheitsvertrags:** In den Blöcken dürfen keine Dateien anderer Batches unkontrolliert verbleiben\. Vor jedem separaten Testversuch beziehungsweise vor jeder als sicher gemeinsam ausgeführten Testgruppe ist eine saubere schreibbare Umgebung sicherzustellen; der Runner setzt die versuchseigenen Schreibpfade nach Einzelbestätigung zurück\. Bei einem ausdrücklich vorgegebenen Gruppenaufruf bleibt das gesamte gemeinsame Arbeitsverzeichnis bis zum Gruppenende erhalten, bei einem fachlich notwendigen Pytest\-Aufruf der benötigte Fixture\- und Sitzungszustand bis zur sicheren Grenze\. Können Gruppen\- und Fixture\-Semantik oder diese Isolation nicht gleichzeitig erfüllt werden, hat **Isolation Vorrang**, auch wenn dies den erhofften Startzeitgewinn reduziert\. \(SP\-03\.08 · SP\-03\.09 · SP\-07\.02\)
9. **Blockgrenzen und Startfreigabe\.** Jeder neu disponierte Block enthält ausschließlich Tests einer Batch\-ID\. Ein Block des Nachfolgers ist in der Endphase zulässig\. Direkt vor jedem unabhängigen Test bzw\. zu Beginn der zwingend gemeinsamen Gruppe prüft der Server Rangfolge, Batch, Slot und Plan\-/Fokusgeneration\. Das gilt an jeder sicheren Startgrenze auch nach einer Nachforderung in der bestehenden Belegung\. Erhält ein anderer Batch Vorrang auf diesem Slot, endet die Sitzung an der sicheren Grenze\. Der andere Batch beginnt nach den ausstehenden Einzelbestätigungen und dem geprüften Cleanup mit eigener Belegung und frischer Sitzung\. Fehlt für die laufende Sitzung zulässiger Nachschub, schließt der Runner sie ebenfalls ab und gibt den Slot nach denselben Regeln frei\. Nach Prioritätswechsel oder erneut startbarer Pflichtarbeit beim Vorgänger erhalten vorgemerkte Tests eine neue Prüfung\. Begonnene, nachgewiesen nicht unterbrechbare Gruppen dürfen bis zur sicheren Grenze auslaufen\. \(SP\-01\.07 · SP\-01\.09 · SP\-04\.05\)

**Datenfluss:**

```
Produktcode + Python-Testcode + Testauswahl
  -> Pytest-Adapter: Collection / Node-IDs
  -> Rust-Scheduler: vorrangigen Batch bestimmen und freie Slots in seiner Endphase dem nächsten Batch zuteilen
  -> dessen Lern-/Makespan-Restplan bei neuer Zuteilung erneut optimieren
  -> Zuordnung je Test mit aktueller Plan-/Fokusgeneration
  -> Rust-Dispatcher: Snapshot-/Hash-Manifest abgleichen; nur fehlende Inhalte übertragen
  -> SSH-Prefetch: je Host höchstens ein kommender Block (fehlende Bytes + Manifest)
  -> freien, bereinigten Slot zuteilen oder an sicherer Grenze in derselben Belegung passenden Nachschub zuweisen
  -> Rust prüft und veröffentlicht fehlende Inhalte im gemeinsamen Disk-Code-Cache
  -> schreibgeschützten Snapshot und isolierte Versuchspfade prüfen und bereitstellen
  -> frische batchgebundene Pytest-Session starten oder die passende Session fortführen
  -> aktuelle Serverfreigabe vor Einzeltest bzw. zwingendem Gruppenstart, dann Setup, Call, Teardown
  -> Ergebnis je Versuch und Pflichtartefakte asynchron zum Server übertragen
  -> dauerhafte Einzelbestätigung und versuchseigene Bereinigung
  -> an sicherer Grenze Nachschub prüfen oder nach allen ACKs und vollständigem Cleanup die Belegung freigeben
```

<a id="artifact-53502d424c4f434b2d3457524e46464644324139304d39504a53374647445457475730"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3751573632544e4d503137345a3431424d5a435839324d345432"></a>

#### SP\-REQ\-7QW62TNMP174Z41BMZCX92M4T2 — Manifest je Transportblock

normative\_force: Muss

Jeder Transportblock bindet Block\-ID, Repository und Snapshot, Adapterkennung, die vom Adapter gelieferten Einheitenkennungen und die Umgebung an ein Manifest mit Dateipfaden, Inhaltsprüfsummen und Größen\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d314d3242445059563032345a3641544a5842523447594b44584e"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d34534e533441414d344139544d564b46363134435134354b3750"></a>

#### SP\-REQ\-4SNS4AAM4A9TMVKF614CQ45K7P — SSH\-Datenstrom sicher bereitstellen

normative\_force: Muss

Der Runner verarbeitet den Transport stückweise mit Flusskontrolle\. Arbeitspfad, Archivpfad und Symlink dürfen beim Entpacken nur Schreibziele im zugewiesenen Bereich erreichen\.

artifact\_type: requirement

revision: 62

<a id="artifact-53502d424c4f434b2d3653515751535939344a41374e434e59335432305a5133564639"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d353048374e5252424258414e31393643414b3236334b314e4e59"></a>

#### SP\-REQ\-50H7NRRBBXAN196CAK263K1NNY — Teilbare Blöcke begrenzen

normative\_force: Muss

Der Dispatcher begrenzt jede Transportlieferung nach konfigurierter Testzahl, Nutzbytes und verfügbarem Platz\. Eine Transportblockgrenze allein beendet keine kompatible Pytest\-Session\. Vorgegebene Gruppen und zwingende Fixture\-Verbünde bleiben auch über mehrere Lieferungen je ein Pytest\-Aufruf\. Ein konfigurierter Richtwert für die Paketlaufzeit ergänzt die Transportgrenzen\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d374441374b5738305458485a473747584d343837463543335748"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3537375a54364e575a58413238325743484158503347584e3559"></a>

#### SP\-REQ\-577ZT6NWZXA282WCHAXP3GXN5Y — Einzelresultate im Block erhalten

normative\_force: Muss

Auch in einem Transportblock bleiben Status, Ergebnis und Zeiten jedes Versuchs einzeln zugeordnet\. Transport\- und Gruppenzeiten werden getrennt von den individuellen Testlaufzeiten gemessen\.

artifact\_type: requirement

revision: 62

<a id="artifact-53502d424c4f434b2d364b4747324238393831545341303951435953365246445a3959"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d324a364b305643424558314a4d4e325139344e3147344632364b"></a>

#### SP\-REQ\-2J6K0VCBEX1JMN2Q94N1G4F26K — Teilbearbeitete Blöcke fortsetzen

normative\_force: Muss

Nach einem Abbruch übernimmt der Server bestätigte Einzelresultate und klärt den tatsächlichen Stand der offenen Versuche vor einer erneuten Zuteilung\. Fehlt nur das ACK zu einem bereits dauerhaft übernommenen Abschluss, bestätigt der Server die identische Wiederanlieferung unter derselben Versuchs\-ID\. Bei noch wirksamer oder ungeklärter alter Startfreigabe bleibt die Einheit gebunden\. Ist der alte Versuch nachweislich beendet, sein Ergebnis aber unbekannt, darf ein regulärer Neuversuch nur bei noch fehlendem logischem Ergebnis und vom Adapter bestätigter Wiederholbarkeit starten\. Für einen offenen Pytest\-Batch gilt die Standardfreigabe auch bei einer bereits gespeicherten Einreichung ohne Wiederholungsoption\. Erst nach bestätigter Rücksetzung der vorherigen Belegung erhält der Ersatzversuch eine eigene Versuchs\-ID\. Eine verpflichtende Gruppe bleibt zusammen und in ihrer deklarierten Reihenfolge\. Müsste eine ausgeschlossene oder bereits abgeschlossene Aufgabe mitstarten, bleibt die Gruppe mit ausgewiesenem Grund ausstehend\.

artifact\_type: requirement

revision: 63

<a id="artifact-53502d424c4f434b2d3656474b56514430524e46445a573832425a5934504e4732384d"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d31523047424e59344731584e324537415457324659534a423844"></a>

#### SP\-REQ\-1R0GBNY4G1XN2E7ATW2FYSJB8D — Startgrenze gruppierter Arbeit

normative\_force: Muss

Ein vor dem Fokuswechsel übertragener Block darf danach nur seine bereits begonnene, nachgewiesen nicht unterbrechbare Gruppe bis zur sicheren Grenze fortsetzen\. Die Verzögerung des Fokuswechsels ist messbar\.

artifact\_type: requirement

revision: 63

<a id="artifact-53502d424c4f434b2d374434574e504b4d574b51544644435a51514a54594437524150"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d314546485430354e3650315150374233354a364b57455a445944"></a>

#### SP\-REQ\-1EFHT05N6P1QP7B35J6KWEZDYD — Gigabyte\-Dateien mit begrenztem Speicher streamen \(V3\)

normative\_force: Muss

ShardPacer überträgt einzelne Eingabe\- und Ergebnisdateien auch oberhalb von 4 GiB in beiden Richtungen\. Bytezahlen und Dateipositionen werden mit mindestens 64 Bit verarbeitet\. Die Dateibytes fließen stückweise über einen Datenkanal der bestätigten SSH\-Verbindung\. JSON\-Lines\-Steuernachrichten enthalten Kennungen, Manifeste und Bestätigungen\. Ein konfigurierbares Pufferbudget und eine begrenzte Zahl gleichzeitiger Transfers begrenzen den belegten Transferspeicher unabhängig von der Dateigröße\. Tatsächlicher Speicherplatz und die konfigurierte Freiraumreserve gelten auch hier\.

artifact\_type: requirement

revision: 58

<a id="artifact-53502d424c4f434b2d335048573230453457454d58504b51344751414e58595158345a"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d374b393535414d45383331373741544a59474439413547383442"></a>

#### SP\-REQ\-7K955AME83177ATJYGD9A5G84B — Unterbrochene Dateiübertragungen verifiziert fortsetzen \(V3\)

normative\_force: Muss

Bei einer Unterbrechung von Eingabe\- oder Ergebnisübertragung setzt ShardPacer an den bereits gespeicherten und durch Prüfsumme bestätigten Teilen desselben Inhalts fort\. Nur fehlende oder beschädigte Teile werden erneut übertragen\. Vor der atomaren Veröffentlichung prüft der Empfänger Gesamtlänge und SHA\-256\. Ein Verbindungsabbruch beim Rücktransport eines beendeten Versuchs löst nur die erneute Datenzustellung mit derselben Versuchs\-ID aus\. Eine verlorene Bestätigung lässt sich erneut abrufen\.

artifact\_type: requirement

revision: 57

<a id="artifact-53502d424c4f434b2d354737584e4651424a5343385a385737374b4e32344433363641"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d333353445852474533455a335843324436594736305846314859"></a>

#### SP\-REQ\-33SDXRGE3EZ3XC2D6YG60XF1HY — SHA\-256 während der Dateiübertragung prüfen

normative\_force: Muss

Server und Runner berechnen SHA\-256 im Rust\-Prozess mit RustCrypto sha2 fortlaufend beim Lesen zum Senden und beim Schreiben empfangener Nutzbytes\. Vor atomarer Veröffentlichung prüft der Empfänger Gesamtlänge und SHA\-256 gegen das Manifest\. Ein ununterbrochener Transfer benötigt keinen weiteren vollständigen Dateidurchlauf allein zum Hashen\. Eine begründete Nachprüfung gespeicherter Teile beim Wiederanlauf bleibt möglich\.

artifact\_type: requirement

revision: 58

<a id="artifact-53502d424c4f434b2d30504343485034335152514d37315246305a36455a42454b4453"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d323258314352474e32565a39385132544b514d3642464143375a"></a>

#### SP\-REQ\-22X1CRGN2VZ98Q2TKQM6BFAC7Z — Nur fehlende Inhaltsobjekte übertragen

normative\_force: Muss

Über SSH werden für einen Snapshot nur fehlende verifizierbare Inhaltsobjekte übertragen\. Identische unveränderliche Objekte dürfen über Revisionen und Repositories gemeinsam genutzt werden\.

artifact\_type: requirement

revision: 65

text\_direction: auto

<a id="artifact-53502d5345432d334a504e535432475743354551585145524453303744544a464b"></a>

### Asynchrones Vorausladen von Testblöcken

text\_direction: auto

<a id="artifact-53502d424c4f434b2d3432543548383454573938325131335a5854593031594e504143"></a>

1. **Ein kommender Block je Host\.** Rust darf während laufender Tests einen Block aus fehlenden Bytes und Manifest in gewöhnlichen Prozess\-RAM übertragen\. Eine Reservierung zählt ab Beginn der Übertragung bis zur Übergabe an einen zugeteilten Worker oder bis zum sicheren Verwerfen\. Alle Slots eines Hosts teilen diese eine Vorlademöglichkeit\. Ein Block, den ein Worker bereits übernommen hat, gilt als in Bearbeitung\. \(SP\-05\)
2. **Zustände und Reihenfolge\.** Es gilt <code>planned → transferring → buffered_in_host_ram → worker_assigned → materializing_workspace → python_preparation → running → result_pending → durable_ack → cleanup → done</code>\. Diese Zustandsfolge beschreibt eine neue Belegung\. Bei einer Nachforderung prüft der Server an der sicheren Grenze die aktuelle Belegungs\-ID und die Bindung der Session\. Die gebundene Session übernimmt die Folgelieferung erst nach Bestätigung durch den Server an der sicheren Grenze\. Für denselben Snapshot verwendet sie ihre weiterhin gültige Collection und Sitzung weiter\. Bis zur zulässigen Übergabe liegen ausschließlich Transportbytes und Manifest im Puffer\. Bei einer neuen Belegung beginnen Snapshot\-Validierung, Entpacken, Veröffentlichung im Code\-Cache und Python\-Vorbereitung erst nach Zuteilung eines freien, bereinigten Workers\. Bei einer bestätigten Folgelieferung werden nur die noch erforderlichen Schritte ausgeführt\. \(SP\-05\.01\)
3. **Rückstau\.** Das hostweite RAM\-Budget begrenzt die Vorladebytes\. Bei belegtem Puffer oder überschrittenem Budget wartet der nächste Vortransport\. Ein freier Worker kann regulär direkt über SSH beliefert werden\. Steuerdaten, laufende Versuche und notwendiger Ergebnisrücktransport haben Vorrang\. \(SP\-05\.02\)
4. **Bindung und Fehler\.** Der Runner prüft Batch, Fokus\-/Plangeneration, Block und Snapshot vor der Verwendung\. Überholte oder unvollständige Puffer werden verworfen\. Ein Verbindungsabbruch und eine erneute Zustellung können keine doppelte Startfreigabe auslösen\. \(SP\-05\.03\)
5. **Messung\.** <code>prefetch_started</code> und <code>prefetch_buffered</code> erfassen Transferzeit, Nutzbytes und Pufferbelegung\. <code>workspace_materialized</code>, <code>python_preparation_started</code>, <code>python_preparation_finished</code> und <code>test_started</code> erfassen bei neuer Belegung die Schritte nach der Zuteilung\. Bei einem bestätigten Folgeblock erfasst die Spur die tatsächlich ausgeführten Schritte der bestehenden Belegung\. Bei einem vor der Übernahme verworfenen Block bleiben Transferzeit, Nutzbytes und Pufferbelegung auswertbar\. Die ETA rechnet mit der verbleibenden Bereitstellungszeit\. \(SP\-05\.04\)

<a id="artifact-53502d424c4f434b2d3634475735344a504330444a5857574d30353130594559375954"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d314d4b514b454e464e42425746515a5436344646503950543054"></a>

#### SP\-REQ\-1MKQKENFNBBWFQZT64FFP9PT0T — Ein SSH\-Vorpuffer je Runner\-Host

normative\_force: Muss

Alle Slots eines Hosts teilen höchstens einen kommenden Block aus Nutzbytes und Manifest im Prozess\-RAM\. Die Reservierung zählt vom Transferbeginn bis zur Übergabe an einen zugeteilten Worker oder zum sicheren Verwerfen\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d36305237435932525944364e364a574145354e46373846305859"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3445334b45463442344d435144334848354d564e474d5036445a"></a>

#### SP\-REQ\-4E3KEF4B4MCQD3HH5MVNGMP6DZ — Bereitstellung erst nach Worker\-Zuteilung

normative\_force: Muss

Prüfung, Veröffentlichung und Entpacken fehlender Inhalte beginnen mit der Zuteilung an einen freien, bereinigten Worker oder mit der vom Server bestätigten Übergabe einer Folgelieferung an die bereits gebundene Session an einer sicheren Grenze\. Der Vorpuffer enthält bis dahin nur Transportbytes und Manifest\. Der erste Aufruf durchläuft die Python\-Vorbereitung\. Eine fortgeführte Session verwendet die für denselben Snapshot geprüften Inhalte und gültigen Collection\-Ergebnisse weiter\. Für neu benötigte Module führt der Adapter die reguläre Pytest\-Collection aus\. Kann er deren Semantik in der laufenden Session nicht erhalten, startet er für diese Auswahl einen frischen Aufruf\. Die Hashberechnung im Nutzdatenstrom gemäß SP\-04\.08 erteilt keine Freigabe zur Materialisierung\. Der Runner prüft die tatsächlichen Objektbytes gegen das gebundene Manifest vor der Veröffentlichung\. Beim reinen Vorladen bleibt der Arbeitsbereich unberührt\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d37483145564a5750543332475841433959305033545654545744"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3656524541544746515a544657503048474d473834574d5a5a34"></a>

#### SP\-REQ\-6VREATGFQZTFWP0HGMG84WMZZ4 — Hostweites RAM\-Budget beim Vorladen

normative\_force: Muss

Bei belegtem Puffer oder überschrittenem Budget wartet der nächste Vortransport\. Ein freier Worker kann direkt über SSH beliefert werden\. Steuerdaten, laufende Versuche und Ergebnisrücktransport haben Vorrang\. Senkt der Betreiber das RAM\-Budget, verwirft der Runner sofort jeden noch nicht übergebenen Block, dessen reservierte Nutzbytes die neue Grenze überschreiten\. Ein passender Block bleibt verwendbar\. Beim Ausschalten des Vorladens verwirft er alle noch nicht übergebenen Blöcke\. Das gilt auch bei angehaltenem Empfang\. Bereits zugeteilte Tests laufen weiter\.

artifact\_type: requirement

revision: 62

<a id="artifact-53502d424c4f434b2d3438574348523347313352454b37343942385a33414141414534"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3539534836325a32594257563034524e54305341484b384e3756"></a>

#### SP\-REQ\-59SH62Z2YBWV04RNT0SAHK8N7V — Vorpuffer vor Verwendung prüfen

normative\_force: Muss

Der Runner prüft Batch, Fokus\- und Plangeneration, Block und Snapshot vor Verwendung eines Puffers\. Überholte oder unvollständige Puffer verwirft er\. Erneute Zustellung löst keinen zweiten Start aus\. Ein bytegleicher Snapshot kann zu mehreren Batches oder Plangenerationen gehören\. Für den Einsatz eines gepufferten Blocks muss die vollständige Bindung zur beim Übergang gültigen Zuteilung passen\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d33523037314d545137354445534344304b3153595031534e3243"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d34355148543344334b59385951394d3348453434443753573845"></a>

#### SP\-REQ\-45QHT3D3KY8YQ9M3HE44D7SW8E — Transport und Vorbereitung getrennt messen

normative\_force: Muss

Der Runner erfasst Vorladebeginn, fertigen Puffer, bereitgestellten Arbeitsbereich, Beginn und Ende der Python\-Vorbereitung sowie Teststart getrennt\. Zur Vorladung gehören Dauer, Nutzbytes und Belegung\.

artifact\_type: requirement

revision: 62

text\_direction: auto

<a id="artifact-53502d5345432d363057345141384252464a46545356545a524a48593153415058"></a>

### Gemeinsamer Disk\-Code\-Cache und isolierte Arbeitsbereiche

text\_direction: auto

<a id="artifact-53502d424c4f434b2d334b41523134345a334a355834433335383537453545454d4343"></a>

ShardPacer setzt für Arbeitsbereiche und Disk\-Code\-Cache keine Größenobergrenze\. Jeder Versuch kann in seinem eigenen Arbeitsbereich den tatsächlich verfügbaren Platz des Dateisystems nutzen\. \(SP\-06\.01\)

Ab Version 3 verwendet ShardPacer denselben Disk\-Code\-Cache für Eingabedateien und fertig geschriebene Ergebnisse\. Ein bereits bestätigtes Objekt kann ein Folgeauftrag direkt als Eingabe angeben\. \(SP\-06\.06 · SP\-04\.06 · SP\-04\.07\)

<a id="artifact-53502d424c4f434b2d3630443742504758475041304a4743505a53354b395050535836"></a>

| Bereich | Inhalt und Lebensdauer |
| --- | --- |
| \[text\_direction=auto\] SSH\-Vorpuffer im Prozess\-RAM | \[text\_direction=auto\] Bytes und Manifest eines kommenden Blocks je Host bis zur Übernahme oder zum Verwerfen\. |
| \[text\_direction=auto\] Persistenter Disk\-Code\-Cache je Host | \[text\_direction=auto\] Verifizierte, unveränderliche Snapshots aus Produktcode, Testcode und Konfiguration sowie gezielt freigegebener Snapshot\-Bytecode\. Alle Worker lesen denselben Snapshot schreibgeschützt\. Der reguläre Betriebssystem\-Dateicache kann häufig gelesene Seiten im RAM halten\. \(SP\-06\) In der für Pytest sichtbaren Ansicht hat jede reguläre Datei einen eigenen Inode mit genau einem Verzeichniseintrag\. Dies gilt auch für identische Inhalte und ausführbare Dateien\. Ein vorhandener Snapshot mit Hardlinks zum Objektspeicher wird bei der nächsten Bereitstellung aus verifizierten Inhalten atomar ersetzt\. Die logische Größe des Code\-Caches umfasst die gespeicherten Inhaltsobjekte und je Snapshot die regulären Dateien der veröffentlichten Ansicht\. Geteilte Datenblöcke können den tatsächlich belegten Platz verringern\. Einsparungen beim SSH\-Transfer werden getrennt gezählt\. |
| \[text\_direction=auto\] Temporärer Worker\-Arbeitsbereich | \[text\_direction=auto\] Frischer, isolierter Schreibbereich auf Disk je Versuch\. Der Runner ordnet Arbeitsverzeichnis, temporäre Dateien, Test\-Home und schreibbare Test\-Caches diesem Bereich zu\. \(SP\-07\) Die Linux\-Pfade /tmp und /var/tmp sind zwei getrennte, beschreibbare Verzeichnisse im privaten Disk\-Arbeitsbereich\. Keiner ist ein symbolischer Link\. Kein Pfad legt Hostdaten offen\. Für gemeinsam ausgeführte Tests gilt die Lebensdauer des Gruppenarbeitsbereichs\. POSIX Shared Memory unter /dev/shm ist speicherbasiert und auf die Lebensdauer des isolierten Prozessraums begrenzt\. Für die Offline\-Prüfung von Dienstdateien steht ein privates /run/systemd auf Disk bereit\. Beide Pfade sind vom Host und von anderen Ausführungen getrennt\. Arbeitsbereiche, Cache, Test\-Home und temporäre Verzeichnisse bleiben auf Disk\. |

text\_direction: auto

<a id="artifact-53502d424c4f434b2d324145563257523446325a324533564e4a3733574144384e4351"></a>

Der Runner bindet jeden Snapshot an Codequelle, Revision und Inhaltsmanifest\. Er veröffentlicht nur vollständig geprüfte Objekte atomar\. Parallele Leser sehen eine vollständige Version\. Ein erneuter Versuch mit unverändertem Stand fordert nur fehlende Objekte über SSH an\. Aktive Referenzen schützen die benötigten Objekte vor Löschung, auch bei konkurrierender Cache\-Pflege und beim Wiederanlauf\. \(SP\-06\.02 · SP\-06\.03 · SP\-06\.04\)

Fehlt auf dem Datenträger Platz für einen neuen Start oder für neue Cache\-Inhalte, entfernt der Runner nachweislich ungenutzte, rekonstruierbare ShardPacer\-Objekte in der Reihenfolge ihrer letzten Nutzung\. Er prüft nach jeder Löschung den freien Platz\. Reicht er für neue Inhalte weiterhin nicht aus, wartet deren Aufnahme\. Die Bereinigung eines Versuchs entfernt seine Schreibdaten und verwaiste Puffer\. Andere aktive Versuche behalten ihre Referenzen\. Die isolierten, geprüften Python\-Umgebungen haben eine eigene Versionsbindung und denselben Schutz während der Nutzung\. \(SP\-03\.02 · SP\-06\.04 · SP\-06\.05\)

Im Monitor erscheinen die Belegung des Disk\-Code\-Caches, der freie Platz auf dem Datenträger, Treffer, Misses, eingesparte Übertragungen, Verdrängungen und gepinnte Snapshots je Host\. Für die RAM\-Budgetierung zählen der Vorpuffer und der tatsächliche beziehungsweise erwartete Speicherbedarf der Prozesse\. Ladezeit und übertragene Bytes fließen in die Prognose der Bereitstellungsdauer ein\. \(SP\-13\.07\)

<a id="artifact-53502d424c4f434b2d314438524b574439304556594b3239544a46314a57505a574843"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d363332383630463053584d53434251584e47524e345a30313850"></a>

#### SP\-REQ\-632860F0SXMSCBQXNGRN4Z018P — Gemeinsamer schreibgeschützter Disk\-Snapshot

normative\_force: Muss

Alle Worker eines Hosts lesen denselben verifizierten Disk\-Snapshot aus Produktcode, Testcode und Konfiguration schreibgeschützt\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d3544345a354b3336345a585a354a453642384d4e505730573935"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d304837425057594d4441383553454741594e444a435641543051"></a>

#### SP\-REQ\-0H7BPWYMDA85SEGAYNDJCVAT0Q — Keine ShardPacer\-Größenobergrenze auf Disk

normative\_force: Muss

ShardPacer setzt weder dem Disk\-Code\-Cache noch einem Arbeitsbereich eine Größenobergrenze\. Ein Versuch kann den tatsächlich verfügbaren Platz seines Dateisystems nutzen\.

artifact\_type: requirement

revision: 62

<a id="artifact-53502d424c4f434b2d324e4534504a4258363259364139304346355752563159503145"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d334458594132485652535648515948413653423354485a413554"></a>

#### SP\-REQ\-3DXYA2HVRSVHQYHA6SB3THZA5T — Snapshots atomar veröffentlichen

normative\_force: Muss

Jeder Snapshot ist an Codequelle, Revision und Inhaltsmanifest gebunden\. Der Runner veröffentlicht nur vollständig geprüfte Objekte atomar, sodass auch konkurrierende Leser eine vollständige Version sehen\. Auch bei identischen Inhaltsobjekten muss der Runner die Bindung an die angeforderte Codequelle, Revision und das vollständige Manifest prüfen\. Bereits geprüfte Objekte mit passendem Inhaltsbezug darf er dafür wiederverwenden\. In der für Pytest sichtbaren Ansicht hat jede reguläre Datei einen eigenen Inode mit genau einem Verzeichniseintrag\. Dies gilt auch für identische Inhalte und ausführbare Dateien\. Ein vorhandener Snapshot mit Hardlinks zum Objektspeicher wird bei der nächsten Bereitstellung aus verifizierten Inhalten atomar ersetzt\.

artifact\_type: requirement

revision: 66

<a id="artifact-53502d424c4f434b2d363733315232534346354556485457334d45325357444b58354d"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d325253344d454e4d44355841423759395a4e324a344853334e52"></a>

#### SP\-REQ\-2RS4MENMD5XAB7Y9ZN2J4HS3NR — Aktive Referenzen vor Löschung schützen

normative\_force: Muss

Für laufende oder reservierte Arbeit benötigte Cache\-Objekte und verwendete Umgebungen bleiben auch bei konkurrierender Pflege und nach Wiederanlauf geschützt\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d3453345741504b3731385a4d5857424a365133564b4833433644"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3739583451533558415658455a4a4e5250323948483546444151"></a>

#### SP\-REQ\-79X4QS5XAVXEZJNRP29HH5FDAQ — Unbenutzte Cache\-Inhalte verdrängen

normative\_force: Muss

Bei Platzmangel entfernt der Runner ausschließlich ungenutzte, rekonstruierbare ShardPacer\-Objekte, die am längsten ungenutzten zuerst\. Er prüft den freien Platz nach jeder Löschung und lässt eine weiterhin unmögliche Aufnahme warten\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d3636444837574a42463434375344584b5238394d453943445137"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d36484a43324835514d4b4a30454e444239575658454142475646"></a>

#### SP\-REQ\-6HJC2H5QMKJ0ENDB9WVXEABGVF — Code\-Cache für Eingaben und abgeschlossene Ausgaben gemeinsam nutzen \(V3\)

normative\_force: Muss

Der vorhandene persistente Disk\-Code\-Cache je Runner speichert neben Code\-Snapshots auch unveränderliche Eingabe\- und abgeschlossene Ergebnisobjekte\. Objekte werden anhand von SHA\-256 und Länge geprüft, atomar veröffentlicht und von allen Workern des Hosts gelesen\. Liegt der identische, geprüfte Inhalt beim berechtigten Empfänger vor, werden nur die Manifestreferenzen übertragen\. Ein gespeichertes Ergebnis kann als Eingabe eines späteren Auftrags dienen\. Aktive Eingaben und die einzige Kopie eines noch unbestätigten Ergebnisses sind vor Verdrängung geschützt\. Für den Abschluss zählt weiterhin die dauerhafte Übernahme auf dem Steuerungshost\.

artifact\_type: requirement

revision: 58

<a id="artifact-53502d424c4f434b2d3157564a363251465431483642525252423945514743374e4342"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3453364b4a4e45474a47414230524446563733464a34574b5153"></a>

#### SP\-REQ\-4S6KJNEGJGAB0RDFV73FJ4WKQS — Geprüftes Code\-Manifest pro unveränderlichem Snapshot wiederverwenden

normative\_force: Muss

Tests und Folgeaufträge für denselben nachweislich unveränderten Snapshot verwenden sein geprüftes Code\-Manifest gemeinsam\. Der Dienst berechnet es nicht für jede Testfreigabe neu\. Bei veränderten Codebytes prüft er den neuen Snapshot und leitet eine neue Testidentität ab\. Ein Cache\-Treffer spart Bereitstellung, jeder neue Batch erhält seine eigene Ausführung und Bestätigung\. Pro Datenbank liegt das vollständige Manifest nur einmal je Inhalt vor\. Testnachweise und Laufzeitumgebungen werden gemeinsam genutzt\. Kurze numerische Verweise verbinden sie mit den Arbeitsdaten\. Die vollständige Startfreigabe bleibt einschließlich Parameter und Manifest rekonstruierbar\.

artifact\_type: requirement

revision: 58

<a id="artifact-53502d424c4f434b2d3742323245564e5954593937363930375a544658444848344531"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d374b3738385a364a3134393154563443324a4653413935353843"></a>

#### SP\-REQ\-7K788Z6J1491TV4C2JFSA9558C — Entbehrliche lokale und entfernte Cache\-Daten freigeben

normative\_force: Muss

clean cache räumt verwaltete Snapshots, Bytecode, erzeugte Umgebungen sowie freigegebene verwaiste Arbeitsverzeichnisse am gewählten Standort auf\. Für spätere Adapter gelten dieselben Regeln für im Cache gehaltene Ein\- und Ausgaben\. Reservierte oder laufende Arbeit, erforderliche Lieferungen und die einzige noch benötigte Kopie eines Inhalts sind geschützt\. Geteilte Inhalte werden erst nach dem letzten aktiven oder von der Auswahl ausgenommenen Verweis entfernt\. Fremde Dateien und extern bereitgestellte Umgebungen bleiben erhalten\.

artifact\_type: requirement

revision: 45

<a id="artifact-53502d424c4f434b2d32385153544a43534b5938374b38335757365854364742395132"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d344a57504d324b4a5a58384654545333454348564e5046364537"></a>

#### SP\-REQ\-4JWPM2KJZX8FTTS3ECHVNPF6E7 — Manifest und gemeinsamen Hashzustand teilen

normative\_force: Muss

Controller und Runner halten das unveränderliche geprüfte Dateimanifest einmal je verwendetem Snapshot im jeweiligen Prozess\. Tests, Freigaben und Kopien referenzieren es\. Der gemeinsame Präfix der Identitätsberechnung wird einmal vorbereitet\. Der vollständige Identitätsnachweis bleibt unverändert\.

artifact\_type: requirement

revision: 19

text\_direction: auto

<a id="artifact-53502d5345432d3336354a3258393248484d54383750574d444230394542465844"></a>

### Gezielte Wiederverwendung von Python\-Bytecode

text\_direction: auto

<a id="artifact-53502d424c4f434b2d33314b3650534e44593737545853334a37564745334e3737455a"></a>

1. **Auswahl\.** Die geprüfte Python\-Umgebung verwendet die regulären Bytecode\-Pfade für Standardbibliothek und installierte Pakete\. Tatsächlich importierte Produkt\- und Testmodule des verifizierten Disk\-Snapshots sind bei passender Quellen\-, Pfad\- und Umgebungsbindung automatisch zur Bytecode\-Wiederverwendung freigegeben\. Diese Freigabe gilt bei jedem Batch\. Der Runner respektiert die Bytecode\-Schreibverbote des Snapshots\. Die optionale Wiederverwendung von Pytests Assertion\-Rewriting\-Bytecode setzt einen nachgewiesenen Treffer bei korrekter Assertion\-Ausgabe voraus\. \(SP\-08 · SP\-08\.01 · SP\-08\.03\)
2. **Bindung\.** Für einen Treffer müssen Quellinhalt, Snapshot, Quellpfadzuordnung, Python\-Implementierung, Cache\-Tag, Optimierungsmodus und relevante Umgebung passen\. Für umgeschriebene Module gehören Pytest\-Version, Rewriting\-Konfiguration und erforderliche Plugins zum Schlüssel\. Bei einem beschädigten Eintrag oder unklarer Zuordnung verwendet Python die Quelle\. Die normale Python\-Validierung bleibt wirksam\. \(SP\-08 · SP\-08\.03\)
3. **Schreibgrenzen\.** Der Worker liest den Snapshot schreibgeschützt\. Soweit die Konfiguration des Snapshots das Schreiben erlaubt, entstehen neue <code>.pyc</code> während der Ausführung zunächst isoliert\. Ausschließlich der Runner darf ein geprüftes Objekt atomar veröffentlichen\. Bei parallelen Importen bleibt die veröffentlichte Version vollständig\. Temporäre oder verworfene Artefakte verschwinden mit dem Versuch\. \(SP\-08\.01 · SP\-08\.02\)
4. **Nachweis\.** Der Monitor unterscheidet Snapshot\-Bytecode\-Belegung, tatsächliche Treffer, Misses und Neukompilierungen von eingesparten SSH\-Übertragungen\. Nach Versions\- oder Pfadwechsel prüft der Adapter die Zuordnung erneut\. Pytest\-Dokumentation zum Assertion\-Rewriting \(<code>https://docs.pytest.org/en/stable/how-to/assert.html#assertion-introspection-details</code>\) \(SP\-08\.03 · SP\-13\.07\)

<a id="artifact-53502d424c4f434b2d314851455154414e37324552364d394a50514a41354157373351"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d355456515244324141543653483237534739585158454b535a41"></a>

#### SP\-REQ\-5TVQRD2AAT6SH27SG9XQXEKSZA — Snapshot\-Bytecode an seinen Ursprung binden

normative\_force: Muss

Ein Treffer für Snapshot\-Bytecode setzt übereinstimmenden Quellinhalt, Snapshot, Pfadzuordnung, Python\-Implementierung, Cache\-Tag, Optimierungsmodus und relevante Umgebung voraus\. Bei unklarer Bindung oder Beschädigung lädt Python die Quelle\.

artifact\_type: requirement

revision: 66

<a id="artifact-53502d424c4f434b2d34355633415a5a4132535a33344b5037385a4e46534d3634305a"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d37303535565459353032415a3054454351333435395356354751"></a>

#### SP\-REQ\-7055VTY502AZ0TECQ3459SV5GQ — Bytecode\-Schreibregeln des Snapshots einhalten

normative\_force: Muss

Der Runner gibt tatsächlich importierte Produkt\- und Testmodule des verifizierten Snapshots bei passender Quellen\-, Pfad\- und Umgebungsbindung automatisch zur Bytecode\-Wiederverwendung frei\. Die Freigabe gilt für jeden Batch\. Der Runner beachtet die Schreibverbote des Snapshots\. Standardbibliothek und installierte Pakete verwenden die normalen Pfade der geprüften Python\-Umgebung\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d354230504b303644455356505847334a3357505a3548464d4739"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3147354d5230303445513843444d564230593231424e4b345144"></a>

#### SP\-REQ\-1G5MR004EQ8CDMVB0Y21BNK4QD — Bytecode atomar veröffentlichen

normative\_force: Muss

Bei erlaubtem Schreiben entstehen neue Bytecode\-Dateien zuerst im isolierten Versuch\. Ausschließlich der Runner darf ein geprüftes Objekt atomar veröffentlichen\. Parallele Leser erhalten vollständige Objekte\.

artifact\_type: requirement

revision: 62

<a id="artifact-53502d424c4f434b2d3159335336564e48474a325244364b4656434637534a31444b42"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3659324b334e464b415838385a31303245584751484d56564851"></a>

#### SP\-REQ\-6Y2K3NFKAX88Z102EXGQHMVVHQ — Assertion\-Rewriting korrekt wiederverwenden

normative\_force: Muss

Bei Wiederverwendung von Assertion\-Rewriting\-Bytecode gehören Pytest\-Version, Rewriting\-Konfiguration und erforderliche Plugins zum Schlüssel\. Die Optimierung setzt einen nachgewiesenen Treffer mit korrekter Assertion\-Ausgabe voraus\.

artifact\_type: requirement

revision: 64

text\_direction: auto

<a id="artifact-53502d5345432d374a37585033535353395a475648444456513348564d57394a4a"></a>

## Lernen und Scheduling

text\_direction: auto

<a id="artifact-53502d5345432d315943534e57454e56454a595043444a3056594b545457423333"></a>

### Lernphase über wiederkehrende Batches

text\_direction: auto

<a id="artifact-53502d424c4f434b2d304b304e373434373342434151564b32335a4652464b59543042"></a>

1. **Die eingereichte Ausführung nutzen\.** Bei der Zuteilung prüft der Scheduler die Messhistorie des stabilen Laufzeitschlüssels\. Ein für den Batch erforderlicher Lauf kann zugleich das Ergebnis und einen neuen Runner\-Messwert liefern\. Ein früheres Ergebnis erfüllt keinen neu eingereichten Auftrag\. Neue Tests können innerhalb des zugelassenen Batches früh starten\. \(SP\-09 · SP\-09\.01 · SP\-09\.02\)
2. **Runner wechseln\.** Unter den freien, geeigneten Runnern bevorzugt der Server für die eingereichte Ausführung einen mit fehlender vergleichbarer Laufzeit und offenem Lernvorrang\. Bereits für gleichzeitige Batches reservierte Test\-Runner\-Kombinationen berücksichtigt er bei der Wahl, damit diese möglichst verschiedene Lücken schließen\. Ist nur ein bereits vermessener Runner frei und geeignet, darf der Test dort starten\. Andere fehlende Kombinationen bleiben für spätere Aufträge offen\. \(SP\-09 · SP\-09\.01 · SP\-17\.04\)
3. **Ein Lauf je Test und Batch zum Lernen\.** Der Server disponiert den für diesen Batch erforderlichen Test unter <code>(batch_id, test_id)</code> einmal als Erstversuch\. Weitere freie Runner erhalten andere zulässige Arbeit\. Die Vervollständigung der Laufzeitdatenbank löst weder parallele noch spätere Wiederholungen desselben Tests innerhalb dieses Batches aus\. Erlaubte Infrastrukturwiederholungen und eine zeitlich vorteilhafte Kopie des letzten Tests haben ihren eigenen Auslöser und Versuchszweck\. \(SP\-09\.02 · SP\-03\.11 · SP\-12\)
4. **Unterschiedliche Tests können parallel laufen\.** Während ein Test einen neuen Runner vermisst, darf ein anderer Test desselben oder eines zur Überlappung zugelassenen Batches auf einem freien geeigneten Worker starten\. Slotlimits, Datenübertragung und Cleanup gelten über alle Versuche\. \(SP\-09\.03 · SP\-01\.09\)
5. **Laufzeiten zuordnen\.** Der eingereichte Versuch liefert genau seinem Batch ein Ergebnis und dem Laufzeitschlüssel eine Hostmessung\. Gleichzeitige Aufträge mit derselben Test\-ID haben eigene Versuche und Bestätigungen\. Ein bereits vorliegendes Ergebnis aus einem anderen Batch beendet den aktuellen Lauf nicht\. \(SP\-09\.04 · SP\-17 · SP\-17\.06\)
6. **Ergebnis einmal übernehmen\.** Das erste vollständig verwertbare, einschließlich seiner Pflichtartefakte dauerhaft gespeicherte Ergebnis erfüllt den logischen Test innerhalb seines Batches\. Falls eine erlaubte Fehlerwiederholung oder Endkopie weitere Daten liefert, bleiben Versuchszweck, Messwert und etwaige Abweichungen einzeln nachvollziehbar\. \(SP\-09\.02 · SP\-11 · SP\-12\.06\)
7. **Ab der ersten gültigen Messung optimieren\.** Bei offenem Lernbedarf auf anderen Hosts bleibt der Test in der Makespan\-Planung\. Ein tatsächlicher Lauf kann den Messwert seines Runners aktualisieren\. Schätzungen und Teilmessungen bleiben als solche erkennbar\. \(SP\-09 · SP\-17\.02\)

Die Wahl eines noch nicht vermessenen oder neu konfigurierten Runners kann den betreffenden Auftrag verlängern\. Sie erzeugt keinen zusätzlichen Teststart zur Datensammlung\. Rangfolge, reale Kapazität und Eignung des Runners gelten auch beim Lernen\. Ein bestätigter Zeitabbruch setzt den Lernvorrang nach SP\-09\.08 aus\. \(SP\-09\.01 · SP\-09\.02\)

**Arbeitsvorrat\.** Hochrechnung und Messung bleiben getrennt\. Steht ein fremder Wert, aber kein Hostfaktor zur Verfügung, ist der unveränderte fremde Wert eine vorläufige Planprognose\. Der Befund eines abgebrochenen Lernlaufs bleibt ohne Faktor eine Untergrenze\. Siehe SP\-09\.07 und SP\-09\.09\.

<a id="artifact-53502d424c4f434b2d343352414e37533854505a453351314231444a45513045345a4a"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d305657585430503644314b5130574b47304450385a573459344d"></a>

#### SP\-REQ\-0VWXT0P6D1KQ0WKG0DP8ZW4Y4M — Lernabdeckung je Test und geeignetem Host

normative\_force: Muss

Der Scheduler führt Laufzeitmessungen desselben nachgewiesenen Laufzeitschlüssels über wiederkehrende Batches zusammen und bevorzugt geeignete Runner mit offenem Lernvorrang und ohne vergleichbaren Messwert für die nächste erforderliche Ausführung\. Schätzungen bleiben von vollständigen Hostmessungen unterscheidbar\.

artifact\_type: requirement

revision: 66

<a id="artifact-53502d424c4f434b2d36324a303631303346593954415358574b4257594a3959414a4a"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3756514a3946543456303536534e475456315348525a4d345343"></a>

#### SP\-REQ\-7VQJ9FT4V056SNGTV1SHRZM4SC — Fehlende Runner\-Messungen bei der Zuteilung bevorzugen

normative\_force: Muss

Bei jedem erforderlichen Erstlauf bevorzugt der Scheduler einen freien geeigneten Runner mit fehlendem vergleichbarem Messwert und offenem Lernvorrang\. Reservierungen zeitgleicher Batches zählen bei der Wahl mit\. Fehlt ein solcher Runner, kann ein regulär geeigneter Host übernehmen\. Für einen kontrolliert abgebrochenen Lernlauf gilt SP\-09\.08\. Ab v1\.2\.1 begrenzt SP\-09\.11 diesen Lernvorrang bei drohender Überlast\.

artifact\_type: requirement

revision: 67

<a id="artifact-53502d424c4f434b2d32583931334a484456593244474641374e5445484d574d375a44"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d31344d353931454554565743305150434633315a5a3534533746"></a>

#### SP\-REQ\-14M591EETVWC0QPCF31ZZ54S7F — Ein Erstlauf je Test und Batch

normative\_force: Darf

Der Server verwendet den erforderlichen Erstlauf zugleich zur Laufzeitmessung\. Zum alleinigen Zweck der Lernabdeckung darf derselbe Test innerhalb eines Batches weder parallel noch nacheinander zusätzlich gestartet werden\. Ein regulär eingereichter weiterer Batch erhält seinen eigenen Lauf\.

artifact\_type: requirement

revision: 63

<a id="artifact-53502d424c4f434b2d315147344a415a435a533545593444514d4b454b444148443538"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3333584b5834344a59504a4a444337445a345151304835484343"></a>

#### SP\-REQ\-33XKX44JYPJJDC7DZ4QQ0H5HCC — Reguläre Arbeit während des Lernens

normative\_force: Muss

Ein Worker kann reguläre Tests und offene Lernziele im selben zulässigen Batch bedienen\. Bei der Auswahl eines Tests mit bekannter Zeit greift der Makespan\-Plan sofort\. Beim erforderlichen Lauf bleibt die Präferenz für noch nicht vermessene geeignete Runner bestehen\. Ab v1\.2\.1 begrenzt SP\-09\.11 diesen Lernvorrang bei drohender Überlast\.

artifact\_type: requirement

revision: 67

<a id="artifact-53502d424c4f434b2d354434504d35424d594e54594735503144544d4b303243503453"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d30414b474e57474843413253564a5357304b4a5735415058304a"></a>

#### SP\-REQ\-0AKGNWGHCA2SVJSW0KJW5APX0J — Messung und Ergebnis dem richtigen Lauf zuordnen

normative\_force: Muss

Jeder gültige Lauf kann die Historie des stabilen Laufzeitschlüssels auf seinem Runner ergänzen\. Das Ergebnis gilt ausschließlich für seinen Batch\. Eine andere Einreichung erhält einen eigenen Erstlauf\.

artifact\_type: requirement

revision: 65

<a id="artifact-53502d424c4f434b2d32414b4a39445157455039513354574e4d384252465445324530"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3241433032565031374a3842315333433033584d42565657334b"></a>

#### SP\-REQ\-2AC02VP17J8B1S3C03XMBVVW3K — Fehlende Hostlaufzeit für die Planung schätzen

normative\_force: Muss

Fehlt ein eigener Wert, verwendet der Scheduler die jüngste vergleichbare Messung eines anderen Hosts und rechnet sie bei verfügbarem Hostfaktor um\. Ohne Faktor übernimmt er sie für die Planung unverändert als Schätzung\. Das schließt kein Lernziel und erzeugt keinen numerischen Befund für einen abgebrochenen Versuch\.

artifact\_type: requirement

revision: 19

<a id="artifact-53502d424c4f434b2d3043503543395a543252395038544e504d454d56524532364430"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d334454324e5247464837384d5039474b51513156504d5a413958"></a>

#### SP\-REQ\-3DT2NRGFH78MP9GKQQ1VPMZA9X — Weitere eindeutige Parameter zum Lernen verwenden

normative\_force: Muss

Der Pytest\-Adapter kann auch strukturierte Parameter mit eindeutig darstellbaren Schlüssel\-Wert\-Paaren typisiert und rekursiv abbilden\. Die Kodierung trennt Typen, Längen und relevante Reihenfolgen\. Für nicht eindeutig darstellbare, zyklische oder zu tief verschachtelte Werte bleibt die Wiederverwendung gesperrt\. Die Ausführung bleibt möglich\. Bei eingebauten Python\-Dictionaries werden die Paare in Einfügereihenfolge erfasst\. Typen werden für Schlüssel und Werte getrennt geprüft\. Geänderte oder nicht eindeutige Parameter dürfen keine Lernzeit übernehmen\. Bei mehr als 16 Verschachtelungsebenen oder mehr als 65\.536 besuchten Werten pro Parameter entfällt die Wiederverwendung\.

artifact\_type: requirement

revision: 8

<a id="artifact-53502d424c4f434b2d3737504b36384654483439424542454d355a3450534748523152"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d365143364532315959483842374232304d335942545a48323947"></a>

#### SP\-REQ\-6QC6E21YYH8B7B20M3YBTZH29G — Lernvorrang bei drohender Überlast begrenzen

normative\_force: Muss

Bei mehreren geeigneten Runnern darf der Scheduler einen noch ungemessenen Runner zurückstellen, wenn seine prognostizierte Fertigstellung einschließlich bereits zugeteilter Arbeit den regulären Batchabschluss deutlich verzögern würde\. Er verwendet die vorhandenen Prognosen und hält den Lernbedarf offen\. Ohne belastbare Unterscheidung oder ohne verfügbare Alternative blockiert dieser Schutz keine Arbeit\. Beim automatischen Lernvorrang gilt als deutliche Verzögerung eine Überschreitung der regulären Restdauer um mehr als zehn Prozent und zugleich mehr als eine Sekunde\. Die bereits eingeplante Arbeit zählt je Slot genau einmal\. Eine bloß vorläufige Übernahme fremder Zeiten ohne Hostfaktor löst den Schutz für diesen Vergleich nicht aus\. Eine ausdrücklich angeforderte Nachmessung behält Vorrang\.

artifact\_type: requirement

revision: 9

<a id="artifact-53502d424c4f434b2d3635514435464d434e52383446534a4b534a5656543235393432"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d37424557464a5851313438473239475642355a465343454a3953"></a>

#### SP\-REQ\-7BEWFJXQ148G29GVB5ZFSCEJ9S — Lerneignung einer Laufzeit erklären

normative\_force: Muss

timing list zeigt measured\_series\_sample verständlich an\. Es erklärt belegte Ausschlussgründe wie undurchsichtige Parameter, übersprungene Fälle oder unvollständige Messungen\. Fehlt der Beleg, bleibt der Grund unbekannt\. Die Auskunft verändert weder Messwerte noch Eignung\.

artifact\_type: requirement

revision: 6

<a id="artifact-53502d424c4f434b2d364839564e473353394539594b56444a473337434e4348585752"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d364e513731565152515938335053315a324a5a344d384d504a47"></a>

#### SP\-REQ\-6NQ71VQRQY83PS1Z2JZ4M8MPJG — Lernversuche und neue Runner\-Zeiten trennen

normative\_force: Muss

Für abgeschlossene Batches unterscheidet ShardPacer markierte Lernversuche und erstmals gewonnene gültige Test\-Runner\-Paare zum Bestätigungszeitpunkt\. Skips, erwartete Fehler und unklare Identität bleiben getrennt\. Jede Übersicht zählt ihre Fälle eindeutig\. Ohne ausreichenden Beleg bleibt der Zuwachs unbekannt\. Die Auswertung löst keine Starts aus\.

artifact\_type: requirement

revision: 6

<a id="artifact-53502d424c4f434b2d353353475a524346334239365952425753453459503245344e32"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d343957524445484a4733383150384b4233465a4530574a423231"></a>

#### SP\-REQ\-49WRDEHJG381P8KB3FZE0WJB21 — Weitere eindeutig vergleichbare Pytest\-Parameter erkennen

normative\_force: Muss

Weitere unveränderliche Parameterformen dürfen nur mit nachgewiesener typisierter, vollständiger und stabiler Kodierung in die Laufzeitidentität eingehen\. Typgrenzen, Umgebung, Mehrdeutigkeits\- und Rekursionsschutz bleiben erhalten\. Namen allein, repr und benutzerdefinierte Zugriffe begründen keine Gleichheit\. Bei Unsicherheit bleibt die Ausführung ohne Übernahme von Lernwerten möglich\.

artifact\_type: requirement

revision: 6

<a id="artifact-53502d424c4f434b2d35464b5731455057434438355739305130504b43593131395657"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d30455636434d4738595739563741444851534b37595a48505754"></a>

#### SP\-REQ\-0EV6CMG8YW9V7ADHQSK7YZHPWT — Lernchancen bei gleichwertiger Belegung prüfen

normative\_force: Muss

Ein Tausch zweier unabhängiger Zuteilungen zur Erweiterung der Lernabdeckung kommt nur bei zwei sofort verfügbaren geeigneten Runnern mit belastbarer Prognose und gleicher oder früherer vorhergesagter Fertigstellung infrage\. Aktivierung erfordert messbar mehr gültige Paare ohne nachgewiesenen Zeitnachteil\. Keine Zusatzläufe, Wartezeiten oder Änderung von Schutzgrenzen\.

artifact\_type: requirement

revision: 6

text\_direction: auto

<a id="artifact-53502d5345432d355457504e4a5930463139353044483654573151445a3745414d"></a>

### Sonderregel: extrem langsame Lernversuche abbrechen und schätzen

text\_direction: auto

<a id="artifact-53502d424c4f434b2d333636594a314a5432414130424251563748515134564a34594a"></a>

Bei einem Lernversuch für Test <code>t</code> auf einem langsamen Host <code>h_slow</code> wird geprüft, ob derselbe Test auf einem nachgewiesenen schnelleren geeigneten Host <code>h_fast</code> bereits vollständig gemessen wurde\. \(SP\-09\.05\)

- Konfigurierbarer Schwellwert <code>learning_excess_timeout</code>: **Standard 30 Minuten**\. \(SP\-09\.05\)
- Erreicht die **verstrichene Laufzeit** des Lernversuchs mindestens <code>gemessene_Laufzeit(t, h_fast) + learning_excess_timeout</code>, prüft der Scheduler, ob das logische Ergebnis in diesem Batch bereits dauerhaft vorliegt oder für diesen Batch ein konkreter, nach Adapterregeln sicherer Ersatzweg verfügbar ist\. Für den Ersatzweg sichert der Scheduler einen konkreten freien Slot mit passender Messung und prüft dort Testidentität und aktuelle Umgebung\. Erst nach Freigabe durch den Adapter darf der Lernversuch kontrolliert abbrechen\. Ist er die einzige sichere Möglichkeit für das noch fehlende Ergebnis, läuft er weiter\. Der Worker wird nach dauerhafter Bestätigung seines Abbruchstatus und geprüftem Cleanup der zugehörigen Belegung frei\. \(SP\-09\.05\)
- Für zwei Runner genügt ein anderer Test mit demselben Laufzeitschlüssel und vollständigen, vergleichbaren Messungen auf beiden Runnern\. Für jeden solchen Test teilt der Scheduler die jüngste gültige Laufzeit auf dem Zielrunner durch die jüngste gültige Laufzeit auf dem Referenzrunner\. Bei positiver jüngster gültiger Referenzlaufzeit ist auch der Quotient null gültig\. Eine jüngste gültige Referenzlaufzeit von null liefert keinen Quotienten\. Jeder definierte Quotient geht genau einmal und gleichgewichtet in den Hostfaktor ein\. Der Hostfaktor ist das arithmetische Mittel dieser Quotienten\. Die Streuung bleibt unberücksichtigt\. Es zählen nur vollständige Messungen\. Bei einer jüngsten gültigen Referenzlaufzeit von null ist der Quotient für diesen Test undefiniert\. \(SP\-09\.06 · SP\-17\.04\)
- Geschätzte Gesamtlaufzeit: <code>estimate(t,h_slow) = max(elapsed(t,h_slow), measured(t,h_fast) * factor(h_slow,h_fast))</code>\. Die Schätzung kann nie kleiner sein als die bereits wirklich verstrichene Zeit\. \(SP\-09\.06 · SP\-17\.03\)
- Der Eintrag wird mit <code>estimated</code> markiert\. Die abgebrochene Ausführung und die gesicherte untere Laufzeitgrenze bleiben separat gespeichert\. Die Schätzung darf nicht als voll vermessen ausgegeben werden\. \(SP\-09\.06 · SP\-17\.02\)
- Fehlt ein gültiges Vergleichspaar, bleibt der kontrolliert abgebrochene Versuch mit der verstrichenen Laufzeit als Untergrenze gespeichert\. Bis eine Schätzung oder eine echte Messung vorliegt, steht in der Historie nur der Eintrag <code>incomplete/censored</code>\. \(SP\-09\.07\)
- Die 30\-Minuten\-Regel gilt ausdrücklich für das zeitaufwendige Vervollständigen der Messdaten\. Sie darf ein bereits benötigtes reguläres Batch\-Ergebnis nicht ohne Ersatzstrategie beseitigen\. \(SP\-09\.07\)

Nach einem bestätigten Zeitabbruch setzt der Scheduler den automatischen Lernvorrang für genau diesen Laufzeitschlüssel, die Leistungsidentität und die vergleichbare Umgebung aus\. Das gilt auch bei fehlendem Hostfaktor und über einen Neustart hinweg\. Reguläre Einsätze sind weiter möglich\. Eine geänderte Identität eröffnet einen neuen Vergleich\. <code>timing remeasure</code> merkt die Nachmessung für den nächsten geeigneten, ohnehin eingereichten Erstlauf vor\. Wiederholte Anforderung vor dessen Start ergibt eine Vormerkung\. Erst der tatsächliche Lernstart verbraucht sie\. \(SP\-09\.08\)

**Beispiel:** Ein Test benötigt auf einem schnellen Host 120 Minuten\. Ein Lernversuch auf dem langsameren Host läuft noch\. Liegt das Ergebnis für den aktuellen Batch bereits dauerhaft vor, wird der Lernversuch bei 150 Minuten \(<code>120 + 30</code>\) abgebrochen\. Ein einziger anderer Test mit 10 Minuten auf dem Referenzrunner und 20 Minuten auf dem Zielrunner ergibt den Faktor 2\. Die Schätzung für den abgebrochenen Versuch beträgt 240 Minuten\.

<a id="artifact-53502d424c4f434b2d3359345054353130444741505a4e483737583953515035435759"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3744315058515148414e5236525945394b395430314452384352"></a>

#### SP\-REQ\-7D1PXQQHANR6RYE9K9T01DR8CR — Zeitgrenze für extrem langsame Lernversuche

normative\_force: Muss

Bei einem Lernversuch mit tatsächlich gemessener schneller Referenz prüft der Scheduler einen Abbruch, sobald die verstrichene Zeit mindestens die Referenzlaufzeit plus learning\_excess\_timeout erreicht\. Der Zuschlag learning\_excess\_timeout wird in ganzen Minuten ab null eingestellt und beträgt standardmäßig 30 Minuten\. Der Abbruch ist nur zulässig, wenn das logische Ergebnis für diesen Batch bereits dauerhaft übernommen wurde oder für ihn ein konkreter, nach den Adapterregeln sicherer Ersatzweg verfügbar ist\. Für einen Ersatz reserviert der Server einen freien Slot auf einem passend vermessenen Runner und bestätigt dort vor dem Abbruch Testidentität und aktuelle Laufzeitumgebung\. Die Wiederholungsregeln des Batches gelten auch hier\. Der Ersatzversuch startet nach dauerhaft bestätigtem Abbruch und geprüfter Bereinigung der ursprünglichen Belegung\. Während der Adapter die Eignung auf dem Runner prüft, zählt der belegte Slot einmal zum Hostlimit, auch wenn zwischenzeitlich eine dringende Einreichung die nächste freie Kapazität beansprucht\. Ist der laufende Versuch die einzige sichere Möglichkeit, das noch fehlende Ergebnis zu erhalten, läuft er weiter\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d36534e4557585a534e4644513035535637503548365859483935"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d334856343436454e36423236374848333158513133445a595941"></a>

#### SP\-REQ\-3HV446EN6B267HH31XQ13DZYYA — Schätzung aus vergleichbaren Hostmessungen

normative\_force: Muss

Für zwei Runner genügt ein anderer Test mit demselben Laufzeitschlüssel und vollständigen, vergleichbaren Messungen auf beiden Runnern\. Für jeden solchen Test teilt der Scheduler die jüngste gültige Laufzeit auf dem Zielrunner durch die jüngste gültige Laufzeit auf dem Referenzrunner\. Bei positiver jüngster gültiger Referenzlaufzeit ist auch der Quotient null gültig\. Eine jüngste gültige Referenzlaufzeit von null liefert keinen Quotienten\. Jeder definierte Quotient geht genau einmal und gleichgewichtet in den Hostfaktor ein\. Der Hostfaktor ist das arithmetische Mittel dieser Quotienten\. Die Streuung bleibt unberücksichtigt\. Die geschätzte Gesamtlaufzeit ist das Maximum aus verstrichener Laufzeit und Referenzlaufzeit mal Hostfaktor\.

artifact\_type: requirement

revision: 67

<a id="artifact-53502d424c4f434b2d33333356475248444d573148354b335332353631314b46443930"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d335a3656484b3446383848524b36314345344836415638365346"></a>

#### SP\-REQ\-3Z6VHK4F88HRK61CE4H6AV86SF — Abbruch ohne belastbaren Hostfaktor

normative\_force: Muss

Ohne definierten Quotienten verbleibt der abgebrochene Lernversuch als incomplete/censored mit seiner beobachteten Untergrenze\. Ein Referenzwert von null erlaubt keine Division\. Der vorläufige Ersatzwert für die Planung nach SP\-09\.09 ändert weder den Befund noch den Hostfaktor\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d3637413557504b304733584233525733484d5453304151444856"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3545524e4e3531355043574259364353564e4a44525859574a4e"></a>

#### SP\-REQ\-5ERNN515PCWBY6CSVNJDRXYWJN — Lernvorrang nach einem Zeitabbruch aussetzen

normative\_force: Muss

Nach dem bestätigten Zeitabbruch eines Lernversuchs speichert der Server für Laufzeitschlüssel, Runner\-Leistungsidentität und Umgebungsfingerprint, dass der automatische Lernvorrang ausgesetzt ist\. Das gilt auch nach Neustart\. Der Host bleibt regulär einsetzbar\. Ein neuer Laufzeitschlüssel, ein anderes Leistungsprofil oder eine inkompatible Umgebung eröffnet einen eigenen Lernzustand\. Eine ausdrücklich angeforderte Nachmessung öffnet den Vorrang für genau einen ohnehin erforderlichen Erstlauf auf diesem Host\. Gibt es mehrere aktive Leistungsklassen, wählt der Bediener die Zielklasse über einen konkreten Worker\.

artifact\_type: requirement

revision: 63

text\_direction: auto

<a id="artifact-53502d5345432d3330363553393131475433355835475141573558465248433033"></a>

### Optimierungsziel ab der ersten Messung

text\_direction: auto

<a id="artifact-53502d424c4f434b2d374636465a5a4a5241413842504b583943334442325044323048"></a>

Nach Auswahl des aktiven Batches anhand der Batch\-Prioritäten behandelt der Scheduler die Zuordnung seiner unabhängigen Tests zu unterschiedlich schnellen Workern als Variante des **Unrelated Parallel Machine Scheduling \(<code>R||Cmax</code>\)**, sobald verwertbare Laufzeitwerte vorliegen\. Die Endphase wird je Slot separat geprüft\. Der Folgebatch erhält einen eigenen Restplan für die ihm verfügbaren Ressourcen\. Für Test <code>t</code> und Worker <code>w</code> bezeichnet <code>p[t,w]</code> die prognostizierte Dauer einschließlich relevanter Aufbau\-, Ausführungs\- und Abbauanteile; <code>x[t,w]</code> ist 1 bei Zuordnung, sonst 0\. \(SP\-10\)

Für den aktiven Batch im vereinfachten Fall ohne zusätzliche Reihenfolge\- oder Kommunikationsabhängigkeiten gilt:

```
minimize T
subject to:
    sum_w x[t,w] = 1                 für jeden noch regulär auszuführenden Test t
    sum_t p[t,w] * x[t,w] <= T       für jeden Worker-Slot w
    x[t,w] = 0                       für ungeeignete Kombinationen
    x[t,w] ∈ {0,1}
```

Mehrere Slots auf demselben Host bleiben durch die Host\-Kapazität begrenzt\. Bereits laufende Versuche einschließlich auslaufender Arbeit zuvor aktiver Batches, Wartezeiten, Datenübertragung, nicht parallelsichere Tests und gegenseitige Leistungsbeeinflussung sind im realen Scheduler zusätzlich zu berücksichtigen\. Die Batch\-Priorität ordnet die offenen Aufträge\. Beginnt ein nachfolgender Batch bereits in der Endphase seines Vorgängers, zählt seine tatsächliche Belegung im gemeinsamen Kapazitätsmodell\. Ergebnisse und Restpläne bleiben batchweise getrennt\. \(SP\-10\.01\)

Der Scheduler minimiert <code>C_max</code>, den Zeitpunkt der dauerhaften serverseitigen Bestätigung des letzten Pflichtresultats einschließlich seiner Pflichtartefakte\. Unter vergleichbar schnellen Plänen bevorzugt er hohe nützliche Auslastung und ausgeglichene Restlasten\. Tatsächliche Warteschlangen, Transfer und Ergebnisbestätigung fließen in die ETA ein\. \(SP\-10\)

<a id="artifact-53502d424c4f434b2d32424b3943525445363647435435335959573958573459505036"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3251335054354b5657434233394d42435a304535474145435732"></a>

#### SP\-REQ\-2Q3PT5KVWCB39MBCZ0E5GAECW2 — Früheste dauerhafte Fertigstellung anstreben

normative\_force: Muss

Der Scheduler optimiert die Restzuteilung des aktiven Batches auf die früheste dauerhafte Bestätigung des letzten Pflichtresultats\. Bei vergleichbar schnellen Plänen bevorzugt er nützliche Auslastung und ausgeglichene Restlasten\.

artifact\_type: requirement

revision: 63

<a id="artifact-53502d424c4f434b2d353538443158593252593851413846514d52323330395246394b"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d315247334834474336463938505258454d365759395145414743"></a>

#### SP\-REQ\-1RG3H4GC6F98PRXEM6WY9QEAGC — Testauswahl bei Einzelzuteilungen wiederverwenden

normative\_force: Muss

Der Controller lädt und dekodiert die persistierte Gesamtauswahl bei Bedarf einmal je Batch und Prozess\. Im Zuteilungspfad liest er nur benötigte Batchdaten und ausgewählte Tests\. Priorität, Fokus, Abbruch, Worker und alte Startfreigaben werden weiterhin aktuell geprüft\.

artifact\_type: requirement

revision: 19

<a id="artifact-53502d424c4f434b2d34325750485952514a3438574454535330395146544b5a54474e"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3552514d37355658505638435a56334243304e50324d5752304e"></a>

#### SP\-REQ\-5RQM75VXPV8CZV3BC0NP2MWR0N — Ab einer Messung auf die früheste Fertigstellung planen

normative\_force: Muss

Eine gültige Laufzeit auf einem geeigneten Host genügt für die Makespan\-Planung\. Weitere offene Messungen, ein neuer Runner und vollständig unbekannte Tests dürfen bekannte Langläufer nicht hinter die gesamte Lernwarteschlange verdrängen\. Die Batch\-Priorität bleibt maßgeblich\.

artifact\_type: requirement

revision: 20

<a id="artifact-53502d424c4f434b2d324341345737364e484738365a39384242444b47533158414339"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3051364a534d594d4654394737525a4a3550575345524e444245"></a>

#### SP\-REQ\-0Q6JSMYMFT9G7RZJ5PWSERNDBE — Bündel aus dem Plan des Workers bilden

normative\_force: Muss

Unabhängige Tests mit mindestens einer gültigen Messung werden zunächst einzeln geplant\. Unmittelbar vor dem Start nimmt der Worker in Planreihenfolge das längste passende Präfix bis zu beiden Grenzen\. Es zählt die prognostizierte reine Testzeit auf dem Zielhost\. Er wartet nicht zum Auffüllen\. Der erste Test startet auch allein, selbst wenn er das Zeitbudget überschreitet\. Das Präfix legt die Mitgliedschaft fest\. Ab v1\.4\.0 gilt innerhalb des fertigen Pytest\-Bündels SP\-03\.46\.

artifact\_type: requirement

revision: 18

<a id="artifact-53502d424c4f434b2d304852445237524636463851445641335936354758324a363754"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d314731474e4b48374a47384d42544657523538515a5839485235"></a>

#### SP\-REQ\-1G1GNKH7JG8MBTFWR58QZX9HR5 — Gemeinsam ausführbare Tests abgrenzen

normative\_force: Muss

Automatisch gebündelt werden nur Tests desselben Batches, Snapshots und einer passenden Umgebung\. Unbekannte Tests laufen standardmäßig einzeln\. Ab v1\.2\.1 gilt für ausdrücklich gewählte Erstlaufbündel die Ausnahme in SP\-10\.14\. Fixtures, Plugins, Parameter oder conftest\.py allein verhindern kein Bündel\. Bekannte Unverträglichkeit, geforderte Einzelisolation, explizite Gruppen und \-\-single\-session haben Vorrang\.

artifact\_type: requirement

revision: 20

<a id="artifact-53502d424c4f434b2d355247444e365a473043383547414b43345046434439345a324b"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3038374147345438504a395234394d453351433243343648435a"></a>

#### SP\-REQ\-087AG4T8PJ9R49ME3QC2C46HCZ — Unvermessene Parameter optional bündeln

normative\_force: Muss

Eine ausdrückliche Option erlaubt bei kurzen parametrisierten Pytest\-Fällen ohne Messung ein Erstlaufbündel derselben Funktion und Datei\. Ohne die Option gilt die Einzelausführung\. Es gelten die eingestellte Anzahl, die tatsächlich verbrauchte Testzeit, Isolation, Priorität und Startprüfung an jeder sicheren Grenze\. Jeder Fall hat sein eigenes Ergebnis, seine eigene Zeit und sein eigenes ACK\. Eine unbekannte Dauer wird nicht als gemessener Wert behandelt\. Die persistente Diensteinstellung bundle\_unmeasured\_parameters ist ab Werk aus\. config set bundle\_unmeasured\_parameters true aktiviert sie für neue Zuteilungen\. Der Scheduler verbindet ausschließlich unabhängige Parameter derselben qualifizierten Funktion der gleichen Datei\. Mehrere freie Slots teilen die offenen Erstläufe untereinander auf\. Eine erneute Einzelausführung nach einem Fehler bleibt einzeln\.

artifact\_type: requirement

revision: 9

<a id="artifact-53502d424c4f434b2d365a4d38343333354e32395038424e3753594750545a37394733"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d30473441443632484b5839314154534a42333841443746335148"></a>

#### SP\-REQ\-0G4AD62HKX91ATSJB38AD7F3QH — Kompatible JVM\-Methoden desselben Tasks bündeln

normative\_force: Muss

Der Server darf kompatible freigegebene Methoden desselben Gradle\-Tasks automatisch in einem Aufruf bündeln\. Er beachtet Auswahl, Priorität, Slotlimit und Bündelgrenzen\. Jede Methode behält ihren Ausgang, ihre eigene JUnit\-Zeit, Artefakte und Bestätigung\. Gemeinsame Startkosten zählen einmal\. Bei unsicherer Zuordnung bleibt die getrennte Ausführung vor dem Start erhalten\. Für einen gemeinsamen automatischen Start müssen die Methoden bereits planbar sein und zu demselben eindeutig gebundenen Task des Builds gehören\. Die Einstellung für unbekannte Pytest\-Parameter gilt ausschließlich für Pytest\. Auch im Einzelaufruf stammt die gemessene Zeit der Methode aus dem zugehörigen JUnit\-Eintrag\. Der erste Ergebnisbericht der Ausführung enthält einmal die gemeinsame Gradle\-Dauer\. Die Prognose berücksichtigt die gemeinsamen Startkosten pro Aufruf\. Die sichere Freigabegrenze bei Gradle liegt vor dem gemeinsamen Prozessstart\. Innerhalb des gestarteten Gradle\-Aufrufs werden die Methoden gemeinsam ausgeführt\. Eine Abbruchanforderung für ein Mitglied wirkt auf den gesamten laufenden Aufruf\. Bereits bestätigte Ergebnisse behalten ihre Gültigkeit\. Ein Prozess\-Exitcode 1 mit vollständigem XML und mindestens einem gemeldeten Testfehler ändert den Erfolg anderer Methoden nicht\. Nach bestätigtem Abbruch des Gradle\-Prozesses ohne verfügbares Ergebnis endet der noch offene Batch gemäß SP\-15\.09 mit Exitcode 4\. Der Server legt keinen automatischen Wiederholungsversuch für diesen Aufruf an\.

artifact\_type: requirement

revision: 9

<a id="artifact-53502d424c4f434b2d31575a4e54533350345339584853463132525844473241314754"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d37585147584341483950383942524e52325234384b484346384d"></a>

#### SP\-REQ\-7XQGXCAH9P89BRNR2R48KHCF8M — Android\-Auswahl auf Wunsch gemeinsam ausführen

normative\_force: Muss

Auf ausdrückliche Wahl läuft die gesamte zulässige lokale Android\-JVM\-Auswahl eines Builds in einem Gradle\-Aufruf auf einem Runner\. Das gilt auch für gefilterte Teilmengen und mehrere passende Tasks\. Der Modus ist sichtbar und erhält einzeln bestätigte Ergebnisse\. Eine unvereinbare Auswahl wird vor dem Start erklärt und abgewiesen\. Keine stille Aufteilung oder automatische Wiederholung\. Mit batch submit \-\-adapter android\-jvm \-\-single\-session wird diese Ausführung explizit gewählt\. Sie bleibt auch in einem benannten Profil erhalten\. Der Controller zeigt die Wahl im Auftragskopf und der Monitor in den Testdetails\. Zähl\- und Zeitgrenzen automatischer Bündel teilen die explizite Auswahl nicht auf\. Die Ermittlung bleibt ein eigener Vorgang\. Jeder angeforderte Gradle\-Task erhält seine eigenen Methodenfilter, ausgenommen die nachgewiesene Vollauswahl nach SP\-03\.47 ab v1\.4\.0\. Auch bei gleichen Namen in mehreren Modulen entscheidet die vollständige Kennung einschließlich Task\. Die Pytest\-Regeln in SP\-15\.18 bleiben unverändert\. Ein bestätigter Abbruch des gemeinsamen Gradle\-Prozesses beendet den noch offenen Auftrag mit Exitcode 4\. Bei einem bereits per batch cancel beendeten Auftrag bleibt der erste dauerhafte Ausgang nach SP\-15\.09 auch bei verspäteten Einzelresultaten erhalten\. Eine unvollständige Zuordnung der Pflichtberichte endet als Infrastrukturfehler mit Exitcode 3\.

artifact\_type: requirement

revision: 8

text\_direction: auto

<a id="artifact-53502d5345432d3041434e435145485247444b4b43314638385957475a4536564a"></a>

### Scheduling mit hostbewusster Zuordnung und Ready\-Queue

text\_direction: auto

<a id="artifact-53502d424c4f434b2d3231393437363135444d41525347585034444a3654365a4d3158"></a>

1. **Fokus und feste Belegung ermitteln\.** Der Rust\-Scheduler berücksichtigt Batch\-Priorität, Eingangsfolge, Host\-Eignung und die aktuelle Kapazität\. Laufende Versuche aller Batches, noch unbestätigte Rücktransfers, Bereinigung und gültige Reservierungen zählen zur belegten Kapazität\. Ab der ersten Messung verplant er bekannte Arbeit gemeinsam mit offenen Lernzielen\. Fehlende Messungen beeinflussen die Runnerwahl beim ohnehin nötigen Erstlauf\. \(SP\-10\.01\)
2. **Greedy zuordnen\.** Die eigene Rust\-Heuristik bevorzugt Aufgaben mit nur einem geeigneten Runner oder einem großen Zeitunterschied zwischen den zwei günstigsten Runnern\. Für jede Einheit vergleicht sie die prognostizierten Abschlusszeiten unter der bereits zugeteilten Last\. Sie wählt die Zuordnung mit günstigem prognostiziertem spätesten Abschluss, einschließlich Bereitstellung, Ausführung und dauerhafter Bestätigung\. In die Vorverteilung gehen Prozessstart, Importe, Collection und die Kosten weiterer Nachforderungen ein\. Bei gleich frühem oder früherem erwartetem Abschluss darf der Scheduler Tests eines Moduls auf demselben Slot vorsehen\. Der Modulpfad allein erzeugt keine Pflichtgruppe\. Cache\-Treffer und fehlende Transferbytes dürfen bei vergleichbarer Laufzeit die Wahl beeinflussen\. Sie überstimmen weder Eignung noch Fokus oder Lernpflicht\. \(SP\-10\.02 · SP\-10\.03\)
3. **Restplan lokal verbessern\.** Der Scheduler wählt wenige geeignete ungestartete Aufgaben und verschiebt oder tauscht sie im Hintergrund\. Auswahl, Vorbereitung, Suche, Prüfung und Übernahme liegen zusammen innerhalb des einstellbaren Zeitbudgets <code>optimizer_time_budget</code> \(Standard 10 ms je Runde\)\. Bei jeder Zuteilung aktualisiert er den Restplan und die Reservierungen\. Längere geeignete Aufgaben können zuerst starten, soweit dies zum Plan und zu den Fixture\-Grenzen passt\. \(SP\-10\.04\)
4. **Freie Slots aus der Ready\-Queue belegen\.** Ein gültiger Plan stellt sofort startbare Aufgaben in einer priorisierten Queue bereit\. Vor jeder Freigabe prüft der Scheduler die aktuelle Freigabe für Batch und Slot einschließlich Rangfolge, Endphase und Plangeneration, Eignung, Slot\- und RAM\-Kapazität sowie bestätigtes Cleanup\. Ein belegter Slot kann an einer sicheren Testgrenze kompatible Folgearbeit anfordern\. Die bestehende Belegungs\-ID bleibt bis zur tatsächlichen Freigabe belegt\. Die Nachforderung durchläuft dieselbe Prüfung der Startrangfolge\. Aufwendigere Planverbesserungen laufen getrennt vom Startpfad\. Ihr Ergebnis darf nur für einen weiterhin aktuellen Zustand übernommen werden\. \(SP\-10\.05\)
5. **Auf Änderungen reagieren\.** Neue Ergebnisse, veränderte Restzeiten, Limits, Fokuswechsel und freie Slots lösen eine inkrementelle Neubewertung aus\. Weicht die gemessene von der erwarteten Geschwindigkeit ab, vergleicht der Scheduler die Vorverteilung mit der Übernahme noch unbegonnener Einheiten durch einen geeigneten nachfordernden Slot\. Ergibt diese einen früheren dauerhaften Batchabschluss, kann der Server eine Vormerkung atomar verschieben\. Wurde die Startfreigabe schon versandt, wartet ihre Neuvergabe auf den Abgleich nach SP\-01\.10\. Ein bereits laufender Versuch bleibt auf seinem Slot\. \(SP\-10\.07\) Bei einem letzten offenen Test prüft der Scheduler die Kopienregel\. Bleiben in der Endphase Ressourcen frei, starten darauf Tests des nächsten Batches\. Bei vielen gleichzeitigen Abschlüssen begrenzen Übertragungsparallelität und Rückstau die tatsächliche Last\. \(SP\-10\.06\)

text\_direction: auto

<a id="artifact-53502d5345432d314137544b3553564441383841334d4b44544e36434139524745"></a>

#### Pseudocode für Planung und Ergebnisübernahme

text\_direction: auto

<a id="artifact-53502d424c4f434b2d37415842475a4450505a5a41503042583439424e595336344134"></a>

```
on_batch_registered_or_priority_changed(event):
    persist_event_for_batch(event.batch_id, event)
    refresh_dispatch()

refresh_dispatch():  # auch bei Abschluss eines Batches oder geänderter Restzeit
    state = apply_pending_events_to_server_RAM_and_keep_unresolved_grants_bound()
    state.active_batch = select_and_publish_focus_by_batch_priority_and_FIFO(state, keep_active_on_tie=true)
    invalidate_obsolete_unstarted_reservations(state)
    account_for_running_attempts_pending_transfers_and_cleanup(state)
    if state.active_batch is none:
        publish_idle_focus_and_outstanding_work()
        return
    refresh_ready_queue_incrementally(state, initial_plan=host_aware_greedy, plan_from_first_measurement=true, prefer_missing_host_on_required_run=true)
    improve_selected_unstarted_moves_and_swaps_in_background(state.generation, deadline_including_selection_and_publish)
    plan_individual_tests_from_latest_valid_times_and_size_refills()
    form_bounded_transport_blocks_per_admitted_batch()
    prefetch_bytes_if_host_buffer_free(max_upcoming_blocks_per_host=1)
    for slot in eligible_slots_or_refill_boundaries_excluding_draining_and_calibration_hosts():
        for batch in open_batches_by_current_priority_and_tie_order(state):
            if bound_session_must_yield_to_admitted_work(slot, batch):
                finish_session_and_release_after_all_ACKs_and_verified_cleanup(slot)
                break  # bestätigte Freigabe löst eine neue Zuteilung aus
            move_unissued_reservations_or_request_fence_for_delivered_grants(batch, slot)
            if grant_once_for_current_occupancy_if_eligible(batch, slot, state.generation, unit=bounded_plan_prefix_or_explicit_group):
                break
            if (slot.is_free_and_clean and try_last_test_copy(batch, slot)) or not all_required_units_started_or_awaiting_durable_data(batch):
                break  # erst in der Endphase die nächste Batch-ID auf diesem Slot prüfen
        update_remaining_plan_and_capacities()
    publish_server_completion_ETA()

try_last_test_copy(batch, slot):
    test = sole_logical_test_still_missing_a_durable_result(batch)
    if test is absent:
        return
    origin = original_attempt_still_executing(batch, test)
    if origin is absent or not comparable_runtime_forecasts_available(test, origin, slot):
        return
    if not independently_parallel_safe_and_eligible(test, slot):
        return
    if slot.host_id == origin.host_id or host_is_running_or_reserved_for(batch, test, slot.host_id):
        return
    if predicted_durable_finish_of_copy_from_now(test, slot) >= expected_durable_finish_of(origin):
        return
    key = (batch.id, test.id, slot.host_id)
    return reserve_once_durably_and_start_idempotently(key, slot, origin,
        recheck_batch_rank_tail_of_predecessors_last_test_ETA_and_capacity=true)

on_attempt_result(attempt, result):
    verify_completion_status_and_required_data_for_that_status(attempt, result)
    protect_and_durably_publish_external_objects_before_recording_references(result)
    with durable_transaction_on_dedicated_writer(attempt.batch):
        delivery = record_or_compare_attempt_delivery(attempt, result)
        if delivery.conflicts_with_stored_content:
            return report_content_conflict(attempt.id)
        if batch_is_open(attempt.batch) and result_is_usable(delivery.stored_result):
            accept_first_logical_result_once(attempt, delivery.stored_result)
            if all_required_logical_results_are_durable(attempt.batch):
                record_adapter_outcome_and_revoke_unstarted_work(attempt.batch)
    refresh_latest_measurement_once_if_eligible_after_commit(attempt, delivery)
    acknowledge_this_attempt_and_stored_content(attempt.id, delivery.content_binding)
    if logical_result_is_durable(attempt.batch, attempt.test):
        retire_redundant_nonlearning_attempts_and_reservations(attempt.batch, attempt.test)
    refresh_dispatch()

on_confirmed_cancel_or_definitive_infrastructure_failure(batch, reason):
    with durable_transaction_for_batch(batch):
        if batch_is_open(batch):
            record_terminal_outcome_and_revoke_unstarted_work(batch, reason)
    refresh_dispatch()

on_cleanup_confirmed(host, slot, occupancy_id):
    release_if_current_occupancy_matches_and_all_started_attempts_acknowledged(
        host, slot, occupancy_id, require_verified_cleanup_and_safe_boundary=true)
    refresh_dispatch()

on_learning_attempt_progress(attempt):
    reference = measured_runtime_on_demonstrably_faster_eligible_other_host(attempt.test, attempt.host)
    if reference exists and needed_logical_result_is_secured_or_recoverable(attempt) and
       attempt.elapsed >= reference.duration + learning_excess_timeout:
        stop_learning_attempt(attempt)
        factor = arithmetic_mean_of_latest_valid_ratios_for_shared_runtime_keys(
                     attempt.host, reference.host)
        if factor.comparison_test_count >= 1:
            estimate = max(attempt.elapsed, reference.duration * factor)
            persist_estimate_with_provenance(attempt, estimate, factor)
        else:
            persist_censored_lower_bound(attempt, attempt.elapsed)
        persist_suspended_learning_preference_with_durable_abort_ack()
        release_after_ack_and_verified_cleanup_then_replan()
```

<a id="artifact-53502d424c4f434b2d36313138374230503638505a3538575857584b33343543534354"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d325337343452374e4e5347533148303938464131485438363044"></a>

#### SP\-REQ\-2S744R7NNSGS1H098FA1HT860D — Tatsächliche freie Kapazität bestimmen

normative\_force: Muss

Laufende Versuche aller Batches, gültige Reservierungen, ausstehender Rücktransport und Cleanup belegen ihre tatsächlichen Ressourcen\. Der Scheduler plant nur mit geeigneter verfügbarer Kapazität\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d37393535565746363943574d4b3254594a314d36583451584242"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d353252505752435a535a36563142305853484e48505153544534"></a>

#### SP\-REQ\-52RPWRCZSZ6V1B0XSHNHPQSTE4 — Hostbewusste Greedy\-Zuordnung

normative\_force: Muss

Der Steuerungsserver berechnet den ersten zulässigen Plan mit einer eigenen hostbewussten Greedy\-Heuristik in Rust\. Bei vergleichbaren Laufzeitdaten bevorzugt er zulässige Einheiten, für die nur ein Runner infrage kommt oder die Laufzeitdifferenz zwischen bestem und zweitbestem geeigneten Runner groß ist\. Jede Einheit geht unter Berücksichtigung der bereits belegten und verplanten Slots auf den geeigneten Slot mit dem frühesten prognostizierten Abschluss\. Die Prognose umfasst Bereitstellung, Prozessstart, Importe, Collection, Ausführung, Nachforderung und dauerhafte Bestätigung\. Pflichtgruppen bleiben ganz\. Unabhängige Tests desselben Moduls dürfen für gemeinsame Einrichtung zusammenbleiben, wenn der erwartete Batchabschluss mindestens gleich früh bleibt und Eignung, Priorität und Lernabdeckung gewahrt sind\.

artifact\_type: requirement

revision: 67

<a id="artifact-53502d424c4f434b2d3546335735413150344553364b30454a4a33394e374b34393752"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d34514a413352303946593246394142394b484154534d4b564656"></a>

#### SP\-REQ\-4QJA3R09FY2F9AB9KHATSMKVFV — Cache bei vergleichbaren Laufzeiten berücksichtigen

normative\_force: Darf

Bei vergleichbaren Laufzeiten dürfen vorhandene Cache\-Inhalte und fehlende Transferbytes die Hostwahl beeinflussen\. Eignung, Fokus und Lernpflicht haben Vorrang\.

artifact\_type: requirement

revision: 63

<a id="artifact-53502d424c4f434b2d365646414e5a35314e33314856363830593043535a3357385459"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3032503039573348594839443251565650375439574432525a4a"></a>

#### SP\-REQ\-02P09W3HYH9D2QVVP7T9WD2RZJ — Restplan in begrenzter Zeit verbessern

normative\_force: Muss

Eine eigene Rust\-Suche verbessert den gültigen Restplan im Hintergrund\. Sie wählt wenige geeignete ungestartete Einheiten für Verschiebungen oder Tausche\. Das einstellbare Zeitbudget optimizer\_time\_budget beträgt standardmäßig 10 ms je Runde und umfasst Kandidatenauswahl, Vorbereitung, Suche, Gültigkeitsprüfung und Bereitstellung der Verbesserung\. Ein konfigurierter Wert, etwa 100 ms, ersetzt den Standard\. Die Suche darf früher enden\. Nur eine innerhalb der Frist bereitgestellte Verbesserung für die weiterhin aktuelle Plangeneration darf den gültigen Plan ersetzen\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d345654524152543658383451485330395159344d3854335a4b53"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3150344645433730393350525756354641535652595836463048"></a>

#### SP\-REQ\-1P4FEC7093PRWV5FASVRYX6F0H — Freie Slots aus gültiger Ready\-Queue belegen

normative\_force: Muss

Vor der Freigabe aus der priorisierten Ready\-Queue prüft der Scheduler die Freigabe des Batches für den Slot einschließlich Rangfolge und Endphase vorrangiger Batches, Plangeneration, Eignung, Slot\- und RAM\-Kapazität sowie Cleanup\. Aufwendige Verbesserungen laufen außerhalb des Startpfads und gelten nur für den weiterhin aktuellen Zustand\.

artifact\_type: requirement

revision: 66

<a id="artifact-53502d424c4f434b2d315132355a34364b4b3336335048575742373334515a41315135"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d324457315a585031425838374254325a35504534353933413437"></a>

#### SP\-REQ\-2DW1ZXP1BX87BT2Z5PE4593A47 — Restplan ereignisgesteuert neu bewerten

normative\_force: Muss

Neue Ergebnisse, Abweichungen von erwarteten Laufzeiten, geänderte Limits, Fokuswechsel und freie Slots lösen eine inkrementelle Neubewertung aus\. Erwartet der Server durch eine Nachforderung einen früheren dauerhaften Abschluss, teilt er noch nicht begonnene zulässige Arbeit einem geeigneten Slot zu, auch wenn sie bereits anderswo vorgemerkt oder übertragen wurde\. Eine reine Vormerkung kann der Server atomar umverteilen\. Bei bereits versandter Freigabe gilt der Abgleich nach SP\-01\.10\. Begonnene Versuche und Gruppen behalten ihre Belegung bis zur sicheren Grenze\.

artifact\_type: requirement

revision: 65

<a id="artifact-53502d424c4f434b2d37443246424a34415a335132424254563647465350474d4e4b34"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d37304a52454b3739343751564556354454323343423947503256"></a>

#### SP\-REQ\-70JREK7947QVEV5DT23CB9GP2V — Nachschub nach erwarteter Laufzeit bemessen

normative\_force: Muss

Bei vergleichbaren Laufzeitdaten bemisst der Scheduler den Nachschub anhand der erwarteten Restdauer, der verfügbaren geeigneten Slots und der Kosten für Nachforderung, Prozessstart und Collection\. Er bindet nur so viel im Voraus, dass andere geeignete Slots noch unbegonnene Arbeit übernehmen können, wenn das den Batch früher beendet\. Fehlen vergleichbare Zeiten, vergibt er kleine nachforderbare Einheiten, sodass freie Slots vorhandene teilbare Arbeit sofort übernehmen können\. Eine vorgegebene oder zwingende Gruppe zählt als eine Ausführungseinheit\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d30393838375a5444323943443235344636474e364d4247523553"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d313231425a483930364a375a3335335351464b56574441323354"></a>

#### SP\-REQ\-121BZH906J7Z353SQFKVWDA23T — Startfähige Arbeit beim auslösenden Ereignis freigeben

normative\_force: Muss

Treffen Freimeldung und passende Arbeit in beliebiger Reihenfolge ein, löst das zweite Ereignis die unmittelbare Prüfung und Freigabe aus dem gültigen Plan aus\. Der Dispatcher wartet dabei weder auf einen periodischen Takt noch auf das Ende einer Optimierung\. Ohne startbare Arbeit wartet er blockierend auf Ereignisse oder tatsächlich fällige Fristen und verbraucht dafür keine CPU in einer aktiven Warteschleife\.

artifact\_type: requirement

revision: 59

<a id="artifact-53502d424c4f434b2d34595341524732565144454148565a515a4537383036394b465a"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d37443638533337574130583256374a39415a58514630524b4135"></a>

#### SP\-REQ\-7D68S37WA0X2V7J9AZXQF0RKA5 — Wiederholungsfristen auf den betroffenen Runner begrenzen

normative\_force: Muss

Eine Wiederholungsfrist für einen unerreichbaren Runner gilt nur für diesen Host\. Während der Frist kann der Server geeignete Arbeit auf anderen freien Runnern unmittelbar freigeben\. Die Rückkehr des Hosts löst seine erneute Eignungs\- und Kapazitätsprüfung aus\.

artifact\_type: requirement

revision: 59

text\_direction: auto

<a id="artifact-53502d5345432d364e4e39464b41583832515159314d414b524532384e375a5839"></a>

### Beschleunigungskopien für den letzten offenen Test

text\_direction: auto

<a id="artifact-53502d424c4f434b2d315148503548413533334b39594a5646444334484d5138573957"></a>

**Auslöser\.** In einem für diesen Slot nach der Rangfolge zugelassenen Batch fehlt genau **ein** logisches Testergebnis\. Alle anderen benötigten Ergebnisse und Pflichtartefakte sind dauerhaft bestätigt\. Auf dem Ursprungshost läuft für diesen letzten Test noch die eigentliche Ausführung\. Ein wartender Test, ein bereits beendeter Test mit ausstehendem Upload oder reiner Cleanup erfüllen die Bedingung nicht\. \(SP\-12\.01\)

**Zielhost wählen\.** Der Adapter muss die isolierte parallele Einzelausführung dieses Tests zulassen\. Bei Pytest erteilt der Aufrufer diese Freigabe beim Einreichen mit <code>--allow-copy-test NODE-ID</code> für einzelne Tests oder mit <code>--allow-copies</code> für alle unabhängig ausführbaren Tests des Batches\. Ein unteilbarer Fixture\-Verbund kann dafür nicht als Gruppe wiederholt werden\. Der Zielhost benötigt einen freien, bereinigten Slot, freie Ressourcen und eine passende Umgebung\. Ein bereits laufender oder reservierter Versuch desselben Tests auf dem Zielhost hat Vorrang\. Vorrangige geeignete Lernarbeit wird berücksichtigt\. Mit vergleichbaren Laufzeitdaten muss die prognostizierte Zeit **ab jetzt** bis zum dauerhaften Ergebnis auf dem Zielhost kürzer sein als die erwartete Restzeit bis zum dauerhaften Ergebnis des Originals\. In diese Rechnung gehen Bereitstellung, Transfer, Start, Ausführung und Ergebnisbestätigung ein\. Bei unzureichender Grundlage läuft der Ausgangsversuch weiter\. \(SP\-03\.11 · SP\-12\.02 · SP\-12\.03\)

**Feste Grenze je Host\.** Der Ursprungshost führt das Original aus\. **Jeder andere geeignete Host darf für diesen letzten Test in diesem Batch höchstens eine zusätzliche Beschleunigungskopie starten\.** Die Grenze gilt über alle Slots und über die gesamte Laufzeit dieses Testaufrufs\. Mehrere verschiedene Zielhosts dürfen gleichzeitig je eine Kopie übernehmen\. Ein normal laufendes Original wird zur Beschleunigung weder abgebrochen noch auf einen anderen Host verlagert\. \(SP\-12 · SP\-12\.07\)

**Einmal reservieren und starten\.** Der Server reserviert Slot und Kopienrecht atomar mit dem Schlüssel <code>(batch_id, test_id, host_id)</code> und einer eindeutigen <code>attempt_id</code>\. Die Startfreigabe prüft Rangfolge, Freigabe des Batches auf diesem Slot, Planstand, letzten offenen Test, weiterhin laufendes Original, erwartete Zeitersparnis und freie Kapazität gemeinsam\. Sie wird mit konkurrierenden Ergebnisübernahmen und Fokuswechseln in eine eindeutige Reihenfolge gebracht\. Konkurrierende Slotmeldungen, Wiederverbindung, Dienstneustart oder ein späterer Fokuswechsel erneuern das Kopienrecht nicht\. Ein vor dem Start nachweislich verworfener Auftrag kann freigegeben werden\. Bei unklarem Startstatus wird dieselbe Versuchs\-ID mit dem Runner abgeglichen\. Der Runner behandelt wiederholte Zustellungen idempotent\. Eine bereits gestartete Kopie verbraucht das Kopienrecht dieses Zielhosts, auch wenn sie fehlschlägt\. \(SP\-12\.04 · SP\-12\.05\)

**Ein Ergebnis zählen\.** Das erste verwertbare, dauerhaft bestätigte Testergebnis von Original oder Kopie schließt den logischen Test genau einmal ab\. Auch ein regulär festgestellter Testfehler ist ein Testergebnis\. Infrastrukturabbrüche und unvollständige Übertragungen erfüllen den Test nicht\. Weitere vollständige Ausgänge werden dem jeweiligen Versuch zugeordnet, Abweichungen bleiben sichtbar\. Mit <code>batch attempts BATCH</code> lassen sich Ursprung, Zielhost, beide Restzeitprognosen bei der Reservierung, beobachteter Start und der übernommene Versuch abrufen\. <code>--test</code> grenzt die Anzeige auf eine Test\-ID oder Auswahlkennung ein\. Ausstehende Kopieraufträge werden aufgehoben\. Redundante bereits laufende Versuche werden an einer sicheren Grenze beendet oder laufen geordnet aus\. Teilmessungen werden als <code>incomplete/censored</code> erfasst\. Für jeden gestarteten Versuch werden Ergebnis oder Abbruchstatus, bestätigte Datenübernahme und Cleanup getrennt erfasst\. Lernversuche dürfen nach ihren Lernregeln weiter messen\. \(SP\-12\.06 · SP\-12\.07\)

**Beispiel mit drei Hosts\.** Der letzte Test läuft langsam auf A\. B und C haben je mehrere freie Slots und würden das Ergebnis jeweils früher liefern\. B darf eine Kopie starten, C ebenfalls eine\. Auf A, B und C laufen damit höchstens drei Versuche dieses Tests zur Ergebnisbeschaffung\. Sobald einer ein verwertbares Ergebnis dauerhaft abgeliefert hat, zählt der Batch genau einen Testabschluss\.

Der Server unterscheidet den eingereichten Erstlauf, eine zulässige Beschleunigungskopie des letzten Tests und eine vom Adapter erlaubte Infrastrukturwiederholung\. Ein Erstlauf kann eine noch fehlende Hostmessung liefern\. Die Datenbankabdeckung allein begründet keinen weiteren Versuch in diesem Batch\. \(SP\-09\.02 · SP\-12 · SP\-17\)

<a id="artifact-53502d424c4f434b2d325138574842565339354a514532565747335346564357595631"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d36523936353544335044414e34473937484e56323738585a3553"></a>

#### SP\-REQ\-6R9655D3PDAN4G97HNV278XZ5S — Höchstens eine zusätzliche Kopie je anderem Host

normative\_force: Muss

Für den letzten noch laufenden Test darf jeder andere geeignete Host während des gesamten Batches höchstens eine zusätzliche Beschleunigungskopie starten\. Das Recht gilt über alle Slots und Verbindungen des Hosts\.

artifact\_type: requirement

revision: 63

<a id="artifact-53502d424c4f434b2d37484a42594b47584653484d3253304a4656393947384b354d54"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d33384754323353585a34574242313246325051475a565658414a"></a>

#### SP\-REQ\-38GT23SXZ4WBB12F2PQGZVVXAJ — Kopien nur für den letzten noch laufenden Test

normative\_force: Muss

Eine Beschleunigungskopie setzt einen auf dem Zielslot zulässigen Batch mit genau einem fehlenden logischen Ergebnis voraus\. Alle anderen Pflichtresultate sind dauerhaft bestätigt, und das Original läuft noch auf dem Ursprungshost\.

artifact\_type: requirement

revision: 63

<a id="artifact-53502d424c4f434b2d3048374d3742565a50384746584d44445a443541343650453259"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3459464b32413851413034525037544e51424447303348415847"></a>

#### SP\-REQ\-4YFK2A8QA04RP7TNQBDG03HAXG — Zielhost für eine Kopie zulassen

normative\_force: Muss

Der Zielhost benötigt einen freien bereinigten Slot, geeignete Ressourcen und Umgebung sowie eine Freigabe für parallele Einzelausführung\. Bereits reservierte oder laufende Versuche desselben Tests und vorrangige geeignete Lernarbeit werden berücksichtigt\.

artifact\_type: requirement

revision: 62

<a id="artifact-53502d424c4f434b2d354444474e57435254534854535644564d4356434a575453394a"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3646434834513148324e41374b583457544848315a3446565256"></a>

#### SP\-REQ\-6FCH4Q1H2NA7KX4WTHH1Z4FVRV — Früheres dauerhaftes Ergebnis prognostizieren

normative\_force: Muss

Der Scheduler startet eine Kopie nur bei vergleichbaren Laufzeitdaten und einer ab jetzt erwarteten früheren dauerhaften Fertigstellung als beim Original\. Die Prognose umfasst Bereitstellung, Transfer, Start, Ausführung und Ergebnisbestätigung\.

artifact\_type: requirement

revision: 62

<a id="artifact-53502d424c4f434b2d374d51573243344653415356425136365731544451594e47364a"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d35505944374657383231535a5257364a344e4b3135325a434d51"></a>

#### SP\-REQ\-5PYD7FW821SZRW6J4NK152ZCMQ — Kopienrecht atomar reservieren

normative\_force: Muss

Der Server reserviert Slot und Kopienrecht gemeinsam unter Batch\-, Test\- und Host\-ID mit einer eindeutigen Versuchs\-ID\. Die Freigabe prüft die Voraussetzungen im selben geordneten Ablauf wie Fokuswechsel und Ergebnisübernahme\. Bevor der erste SSH\-Start gesendet wird, speichert der Server diese gemeinsame Reservierung dauerhaft\. Der Runner führt wiederholte Zustellungen derselben Startfreigabe idempotent aus\.

artifact\_type: requirement

revision: 63

<a id="artifact-53502d424c4f434b2d364353533635393956414b593533354b58333653503356385a34"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d304a35374a434e464b4842484e43534a354b4245374451314d33"></a>

#### SP\-REQ\-0J57JCNFKHBHNCSJ5KBE7DQ1M3 — Kopienrecht über Wiederanläufe erhalten

normative\_force: Muss

Eine gestartete, auch fehlgeschlagene Kopie verbraucht das Recht des Zielhosts\. Eine unklare Ausführung wird unter derselben Versuchs\-ID abgeglichen\. Nur ein nachweislich vor dem Start verworfener Auftrag kann das Recht freigeben\.

artifact\_type: requirement

revision: 65

<a id="artifact-53502d424c4f434b2d335a444e383052594a5a56564a4230544d335a5143504d575842"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3157504a50384345395059355330424651484e4b59584b425132"></a>

#### SP\-REQ\-1WPJP8CE9PY5S0BFQHNKYXKBQ2 — Original und Kopien logisch einmal zählen

normative\_force: Muss

Das erste verwertbare, dauerhaft bestätigte Ergebnis schließt den logischen Test einmal ab\. Ein regulärer Testfehler zählt als Ergebnis\. Infrastrukturabbrüche und unvollständige Übertragungen erfüllen den Test nicht\.

artifact\_type: requirement

revision: 63

<a id="artifact-53502d424c4f434b2d37535834525742364d3258333759475053305748373135584a4e"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d363736464b42394b4a3358394b354b5257475343303241584d53"></a>

#### SP\-REQ\-676FKB9KJ3X9K5KRWGSC02AXMS — Verbleibende Kopien sicher beenden

normative\_force: Muss

Nach logischem Abschluss hebt der Server offene Kopieraufträge auf\. Laufende redundante Versuche enden an einer sicheren Grenze oder laufen geordnet aus\. Vollständige Ergebnisse und Teilmessungen bleiben je Versuch nachvollziehbar\. Ein vor seiner Ausführung aufgehobener Kopierauftrag erscheint ohne tatsächlichen Start\. Ein bereits gestarteter Gegenversuch behält seine eigene Kennung und seinen beobachteten Ausgang\. Seine spätere Meldung kann das übernommene Ergebnis nicht ändern\.

artifact\_type: requirement

revision: 64

text\_direction: auto

<a id="artifact-53502d5345432d32574436315730384647343754475a3047344841524d514a3843"></a>

## Ergebnisse, Messdaten und Monitor

text\_direction: auto

<a id="artifact-53502d5345432d36434b484b5332424d42355a564d31435a42444e395853464735"></a>

### Begriffe, Identitäten und Messdaten

text\_direction: auto

<a id="artifact-53502d424c4f434b2d35524a34593350544d5042584650303050304a59424e4530365a"></a>

- Das **Repository** bezeichnet die Codequelle\. Der aufgelöste Snapshot identifiziert den Stand für Ausführung, Messdaten und Cache\. Die Quelle kann bei der Einreichung direkt angegeben werden\. \(SP\-17\.01\)
- Ein **Batch** ist ein einzelner Auftrag\. Für Testadapter bindet er die ausgewählte Testsammlung, für den Skriptadapter ab V3 einen beschriebenen Prozess samt Ein\- und Ausgaben\. Er hat eine <code>batch_id</code>, eine eigene <code>batch_priority</code> und eine serverseitige Eingangsfolge\. Eine konkrete Ausführung eines Tests auf einem Worker ist ein **Versuch**\. \(SP\-01\.01 · SP\-01\.02 · SP\-17 · SP\-17\.01\)
- Der **vorrangige Batch** ist der offene Auftrag mit dem ersten Zugriff auf freie Kapazität \(Fokus\)\. In seiner **Endphase** sind alle noch erforderlichen Ausführungseinheiten tatsächlich begonnen oder ihre Pflichtdaten warten auf dauerhafte Übernahme\. Dann kann ein **nachfolgender Batch** geeignete freie Ressourcen nutzen und dabei selbst Fortschritt oder seinen Abschluss erreichen\. Zurückgestellte Batches behalten ihre Ergebnisse und ihre Eingangsfolge\. \(SP\-01 · SP\-01\.06 · SP\-01\.09\)
- Ein **Host** kann mehrere Worker\-Slots haben\. Die Lernabdeckung wird je **Test und geeignetem Host** erfasst; der Scheduler verplant die konkrete Kapazität je **Worker\-Slot**\. Soweit die Slots eines Hosts in ihrer Leistungsfähigkeit erheblich differieren, muss die Leistungsidentität entsprechend feiner abgebildet werden\. \(SP\-09 · SP\-17\.04\)
- Jeder Versuch hat eine eigene <code>attempt_id</code> und den Zweck <code>learning</code> \(Hostmessung\), <code>regular</code> \(reguläre Bearbeitung\) oder <code>speculative</code> \(Beschleunigungskopie des letzten offenen Tests\)\. Alle Versuche belegen reale Worker\-Slots\. Die Beschleunigungsgrenze bezieht sich auf die stabile <code>host_id</code> des Rechners über alle seine Worker und SSH\-Verbindungen hinweg\. \(SP\-02\.05 · SP\-17\)
- Der Adapter meldet Ausgang, Aufbauzeit, Ausführungszeit und Abbauzeit getrennt\. Der Server persistiert je Versuch Batch, Test, Host, Worker, Zweck, Ergebnis, Zeitstempel, Phasenzeiten und Abbruchgrund\. Aufrufer können Status, Ergebnisse und Messwerte nach Batch und Aufgabe abfragen\. \(SP\-17\)
- Laufzeitwerte haben ausdrücklich unterschiedliche Qualitätszustände: <code>measured</code> \(vollständig tatsächlich gemessen\), <code>estimated</code> \(aus anderen Messungen geschätzt\) und <code>incomplete/censored</code> \(unvollständig, nur eine untere Schranke beziehungsweise Teilmessung bekannt\)\. Der Rust\-Adapter misst die Phasen unabhängig von der Python\-Uhr\. Ungültige Pytest\-Zeitangaben betreffen nur die Messqualität\. Ein vollständiges Ergebnis bleibt gültig und die letzte gültige Planungszeit bleibt erhalten\. Ein geschätzter Wert darf niemals stillschweigend wie ein Messwert behandelt werden\. \(SP\-13\.08 · SP\-17\.02\)
- Schätzungen enthalten Herkunft, verwendeten Referenzhost und Referenzwert, Geschwindigkeitsfaktor, Stichprobengrundlage sowie die bekannte minimale verstrichene Laufzeit\. Ein späterer vollständiger Messwert kann die Schätzung ersetzen; die Historie bleibt nachvollziehbar\. \(SP\-17\.03\)
- Der Rust\-Scheduler hält die für die aktuelle Planung relevanten Laufzeitschätzungen je Aufgabe und Runner im Arbeitsspeicher\. Die Freimeldung aktualisiert nur betroffene Einträge der Ready\-Queue und des Laufzeitindex\. \(SP\-17\.05\)
- Der Server ordnet die Planungszeit dem stabilen <code>runtime_key</code>, der Host\- und Leistungsidentität sowie einer vergleichbaren Umgebung zu\. Für jeden Versuch speichert er Batch, exakte <code>test_id</code>, Snapshot und Versuchs\-ID separat\. Nur die jüngste gültige Laufzeit zählt\. Eine erneute Zustellung zählt einmal\. \(SP\-17\.02 · SP\-17\.10 · SP\-17\.14\)
- **Identitätsnachweis\.** Der Server bildet eine versionierte, kanonisch serialisierte Identitätsbeschreibung aus stabiler Codequelle, Adapterkennung, vollständigem Code\-Manifest, logischem Testpfad und Parametern\. Das Manifest enthält relative Pfade und Inhaltsdigests des gesamten eingereichten Produkt\- und Testcodes einschließlich Fixtures, Hilfsmodulen und ausführbarer Testkonfiguration\. Ein SHA\-256\-Digest dient als Suchschlüssel\. Für die Wiederverwendung einer exakten Ausführungsidentität müssen die strukturierte Beschreibung und das gebundene Inhaltsmanifest übereinstimmen\. Batch\-ID, Checkout\-Verzeichnis und Commit\-Metadaten gehören nicht zum Schlüssel\. Bei mehrdeutiger Zuordnung oder einem Digestkonflikt führt der Server das aktuelle Vorkommen separat aus und speichert den Grund\. Neue oder historische Einträge ohne belastbaren Identitätsnachweis zählen nicht als gültige Messung für den Laufzeitschlüssel\. \(SP\-03\.04 · SP\-17\.04 · SP\-17\.06\)

**Ablaufspur und Batchdauer\.** Bei eingeschalteter Ablaufspur erfasst ShardPacer für die jeweilige Phase monotone Start\- und Endzeitpunkte sowie die zugehörigen Kennungen <code>batch_id</code>, <code>snapshot_id</code>, <code>test_id</code>, <code>attempt_id</code>, <code>host_id</code>, <code>worker_id</code> und <code>block_id</code>\. Die Phasen heißen <code>collect</code>, <code>cache_lookup</code>, <code>transfer</code>, <code>materialize</code>, <code>python_start</code>, <code>import</code>, <code>setup</code>, <code>call</code>, <code>teardown</code>, <code>result_upload</code>, <code>result_durable_ack</code> und <code>cleanup</code>\. Prioritätsänderungen, Fokuswechsel und Startfreigaben tragen die aktuelle Batch\-Priorität sowie Plan\- und Fokusgeneration\. Soweit verfügbar erfasst ein Ereignis Bytezahlen, Disk\-Cache\-Treffer oder \-Fehlschlag und Workerzahl\. Die Spur enthält ausschließlich Betriebsmetadaten\. Beim Umschalten während einer laufenden Phase trägt jeder gemessene Ausschnitt die Messlaufkennung und die Kennzeichnung seiner beobachteten Grenzen\. Geheimnisse, Testdateiinhalte und SSH\-Schlüssel sind ausgeschlossen\. Die Batchdauer wird innerhalb derselben monotonen Uhrdomäne des Servers gemessen\. Nicht vergleichbare Intervalle und vorzeitig beendete Batches werden mit Grund separat ausgewiesen\. Spätere Lernbestätigungen und Slotfreigaben haben eigene Zeitstempel\. \(SP\-17\.07\)

<a id="artifact-53502d424c4f434b2d374b564d4d505a50474a50574750445a38534630394d34305a47"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d344b4533475a4e47564559444234505937415645474147423637"></a>

#### SP\-REQ\-4KE3GZNGVEYDB4PY7AVEGAGB67 — Jeden Versuch eindeutig protokollieren

normative\_force: Muss

Jeder Versuch erhält eine eigene Versuchs\-ID und bleibt Batch, Snapshot, logischem Test, Host, Worker und Zweck zugeordnet\. Die Historie erhält Ergebnis, Phasenzeiten und gegebenenfalls den Abbruchgrund\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d33415031414b314242463448574d463238503941585738465a46"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d345a4150413536514e304456534342564b4d513839444b484339"></a>

#### SP\-REQ\-4ZAPA56QN0DVSCBVKMQ89DKHC9 — Batch und Codequelle unterscheiden

normative\_force: Muss

Jeder Batch hat eine eigene ID und eine feste serverseitige Eingangsfolge\. Codequelle und aufgelöster Snapshot bezeichnen den getesteten Stand\. Mehrere Batches können denselben Stand verwenden\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d3658333652345943385345503252504b51573236465243325037"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d363239363030524547415854394a5353505a583631574d454753"></a>

#### SP\-REQ\-629600REGAXT9JSSPZX61WMEGS — Messqualitäten unterscheiden

normative\_force: Muss

Vollständig gemessene, geschätzte und unvollständige Laufzeiten werden ausdrücklich als measured, estimated bzw\. incomplete/censored geführt\. Eine Teilmessung liefert eine untere Grenze\. Vollständige Einzelmessungen werden verlustfrei als ganzzahlige Nanosekunden gespeichert, soweit der Wertebereich dies zulässt\. Schätzungen und Teilmessungen behalten ihre Zusatzinformationen\. Die Planung nutzt je vergleichbarer Reihe ausschließlich die jüngste gültige Messung nach SP\-17\.14\. Die Einzeldaten bleiben für Historie und gezieltes Bereinigen zugänglich\. Eine fehlende, negative, nicht endliche oder in Nanosekunden nicht darstellbare Pytest\-Phasendauer kennzeichnet die Messung des betroffenen Versuchs als incomplete/censored\. ShardPacer übernimmt dessen vollständiges Ergebnis einschließlich eines Fehlers, behält die letzte gültige Laufzeit und setzt das Bündel nach den normalen Startregeln fort\. Fehlende Abschlussberichte bleiben ein Ausführungsproblem\.

artifact\_type: requirement

revision: 68

<a id="artifact-53502d424c4f434b2d3751424d424b36383130544d454a5938305836565636354a5a50"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3352415239374b3143513532433659535031393942595758354b"></a>

#### SP\-REQ\-3RAR97K1CQ52C6YSP199BYWX5K — Herkunft von Schätzungen erhalten

normative\_force: Muss

Eine Schätzung dokumentiert Referenzhost, Referenzwert, Stichprobengrundlage, bekannte Untergrenze und den verwendeten oder ausdrücklich fehlenden Hostfaktor\. Eine spätere eigene Messung ersetzt die Prognose und bewahrt die Herkunft\.

artifact\_type: requirement

revision: 63

<a id="artifact-53502d424c4f434b2d3553434335395148535254525a4450545a504858345844454139"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d35344b58445a5a324d4156583541503839574a565942384b4335"></a>

#### SP\-REQ\-54KXDZZ2MAVX5AP89WJVYB8KC5 — Vergleichbarkeit historischer Messungen prüfen

normative\_force: Muss

Innerhalb desselben Laufzeitschlüssels werden Hostmessungen nur bei vergleichbarer Runner\-Hardware, Leistungsidentität und relevanter Laufzeitumgebung gemeinsam ausgewertet\. Änderungen am eingereichten Produkt\- oder Testcode erzeugen gemäß SP\-17\.06 eine eigene Ausführungsidentität\. Die Lernabdeckung folgt dem stabilen Laufzeitschlüssel gemäß SP\-17\.10\. Der Runner liefert einen Fingerabdruck seiner Hardware\. Bei unterschiedlich schnellen Slots kann der Bediener eigene Leistungsklassen für den Host und einzelne Worker angeben\. Alte Daten bleiben dem bisherigen Stand zugeordnet\. Ein historischer Messwert ohne belegte Leistungsidentität bleibt als Einzelnachweis lesbar\.

artifact\_type: requirement

revision: 67

<a id="artifact-53502d424c4f434b2d3458374259384357464242543658453057544431583050465a48"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d315345534133535a43474244573237454a304132314b59594851"></a>

#### SP\-REQ\-1SESA3SZCGBDW27EJ0A21KYYHQ — Planungswerte im Arbeitsspeicher führen

normative\_force: Muss

Der Rust\-Scheduler hält die aktuell benötigten Laufzeitschätzungen je Aufgabe und Runner im Arbeitsspeicher\. Die priorisierte Startwarteschlange und ihre Indexe liegen ebenfalls im RAM\. Einzelereignisse aktualisieren nur betroffene Einträge\. Eine gewöhnliche Freigabe benötigt weder eine Sortierung des Gesamtbatches noch eine SQLite\-Abfrage je Start für die Planungswerte\. Rust\-Standardtypen wie VecDeque, BinaryHeap und HashMap dienen je nach Zugriffsmuster als Warteschlangen und Indexe\. Der Nachweis unterscheidet den einmaligen Aufbau der Datenstrukturen, die gezielten Aktualisierungen durch Einzelereignisse und den gewöhnlichen Startpfad\. Im gewöhnlichen Startpfad werden Datenbankzugriffe für Planungswerte getrennt von der dauerhaften Versuchsbuchung erfasst\. Die laufende Suche nach belegten Plätzen und wiederaufzunehmenden Einheiten darf frühere abgeschlossene Buchungen und erledigte Einheiten nicht vollständig durchlaufen\. Das gilt auch beim Öffnen einer bestehenden Datenbank nach dem einmaligen Aufbau der Indexe\.

artifact\_type: requirement

revision: 65

<a id="artifact-53502d424c4f434b2d32434e54304a315a3254375944454b39514250503354384b4a48"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d32534559435639364a4d5748324e57444a364145544152485358"></a>

#### SP\-REQ\-2SEYCV96JMWH2NWDJ6AETARHSX — Testidentität über Batches und Codestände sichern

normative\_force: Muss

Zwei Testvorkommen erhalten nur dann dieselbe test\_id, wenn Codequelle, vollständiger Produkt\- und Testcodestand, Adapterkennung, logischer Testpfad und typisierte Parameter eindeutig übereinstimmen\. Jede Änderung am eingereichten Produkt\- oder Testcode erzeugt eine neue Testidentität, auch bei gleicher Node\-ID\. Die Laufzeitplanung verwendet unabhängig davon den stabilen Schlüssel nach SP\-17\.10\.

artifact\_type: requirement

revision: 65

<a id="artifact-53502d424c4f434b2d37594458503931595850455359564d3137484350545338474d4a"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d344d5952533334584254423436573556473656314b4245434845"></a>

#### SP\-REQ\-4MYRS34XBTB46W5VG6V1KBECHE — Phasen eines Versuchs korrelieren

normative\_force: Muss

ShardPacer ordnet die Phasen seiner Ablaufspur über die Kennungen von Batch, Snapshot, Test, Versuch, Host, Worker und Block zu\. Es misst lokale Intervalle mit monotonen Zeitstempeln und kennzeichnet deren Uhrdomäne, etwa durch Host\- und Boot\-ID\. Für die Batchdauer zählt auf der Serveruhr die Zeit vom Eingang bis zur dauerhaften Bestätigung des letzten Pflichtresultats samt Pflichtartefakten\. Überlappende Intervalle gehen einmal in die verstrichene Zeit ein\. Das Umschalten der optionalen Ablaufspur wirkt auch bei laufenden Batches und Versuchen\. Jedes Einschalten beginnt einen neuen, dauerhaft identifizierbaren Messlauf\. Server und Runner verwenden die tatsächlich beobachteten Grenzen ihrer jeweiligen monotonen Uhr\. Beginnt oder endet eine Phase außerhalb dieses Fensters, erfasst die Spur den beobachteten Teil und kennzeichnet Anfang und Ende einzeln als angeschnitten\. Stabile Batch\- und Versuchskennungen verbinden Ausschnitte über mehrere Messläufe\. Reguläre Testlaufzeiten, Ergebnisse, Pflichtartefakte und ihre Bestätigungen werden unabhängig davon vollständig erfasst\. Der Rust\-Adapter misst Aufbau, Test und Abbau mit der monotonen Linux\-Uhr unabhängig vom Python\-Modul time\. Die vollständige Laufzeit ist die Summe der nativ gemessenen Intervalle aller ausgeführten Hauptphasen, unabhängig vom Schalten der Ablaufspur\. Untertests zählen nicht doppelt\. Eine gültige Pytest\-Dauer bleibt im Bericht als eigener Wert erhalten\. Für ungültige Zeiten gilt SP\-17\.02\. Bei einer aufgezeichneten Vorpufferübergabe ist der Messbeleg ab der erfolgreichen Übergabebestätigung auch für eine zweite Verbindung abrufbar\. Er bleibt nach dem Schließen des Übertragungskanals erhalten\.

artifact\_type: requirement

revision: 65

<a id="artifact-53502d424c4f434b2d31514e41474e33434a51334242525944434351483145504d545a"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d32574143365244363557414e33435954464d475a374d364e5a59"></a>

#### SP\-REQ\-2WAC6RD65WAN3CYTFMGZ7M6NZY — Identität eines Skriptauftrags über Batches sichern \(V3\)

normative\_force: Muss

Die logische Identität einer Skripteinheit bindet Codequelle und vollständigen Snapshot, Adapter und Formatversion, die geordnete Argumentliste, die Eingabenamen mit ihren Inhaltsprüfsummen, die Pflichtausgaben und die aufgelöste Laufzeitumgebung\. Private Versuchspfade und die Herkunft einer bytegleichen Eingabedatei beeinflussen die Identität nicht\. Eine neue Einreichung mit neuer Request\-ID bleibt ein eigener auszuführender Batch, auch wenn ihre Laufzeithistorie oder Datentransfers wiederverwendbar sind\. Dieselbe Request\-ID bindet die gesamte Einreichung einschließlich der Wiederholungs\- und Parallelfreigaben\.

artifact\_type: requirement

revision: 58

<a id="artifact-53502d424c4f434b2d345242394736345a44413836533831363243313537335139344d"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3230424836304d41385a395457395352535145424a3354354e47"></a>

#### SP\-REQ\-20BH60MA8Z9TW9SRSQEBJ3T5NG — Laufzeithistorie gezielt verwerfen

normative\_force: Muss

clean timings entfernt die gewählten Laufzeitproben, Teilmessungen und Lernvormerkungen\. Davon abhängige Schätzwerte, Hostfaktoren, Lernabdeckung und Planungswerte werden aus den verbleibenden Daten neu bestimmt oder als unbekannt geführt\. Die nächste Zuteilung berücksichtigt den gültigen Stand\. Bestätigte Testergebnisse und Diagnosezeiten im Versuchsprotokoll bleiben abrufbar\. Ein altes ACK oder eine Wiederzustellung stellt verworfene Proben nicht wieder her\. Ein späterer regulärer Erstlauf kann die Identität erneut lernen\.

artifact\_type: requirement

revision: 44

<a id="artifact-53502d424c4f434b2d3434444135534e5056313932395459324545445a584733394348"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d304d4e31313234504d473953363830314d30365834514d4d3235"></a>

#### SP\-REQ\-0MN1124PMG9S6801M06X4QMM25 — Stabilen Laufzeitschlüssel bilden

normative\_force: Muss

Für Pytest ist runtime\_key der SHA\-256\-Digest über die eindeutig abgegrenzten Felder stabile Repository\-ID, Adapterkennung und vollständige relative Pytest\-Node\-ID einschließlich Klassen und Parameterkennung in genau dieser Reihenfolge\. Commit, Dateimanifest, Batch und Checkout\-Pfad sind kein Teil dieses Schlüssels\.

artifact\_type: requirement

revision: 19

<a id="artifact-53502d424c4f434b2d32485443444151593642385a455353334a4d5946415154593044"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d37364a47505950574532394d3641415933544857373439573742"></a>

#### SP\-REQ\-76JGPYPWE29M6AAY3THW749W7B — Planungsdaten und Ausführungsnachweise trennen

normative\_force: Muss

Bei gleichem Schlüssel und vergleichbarer Umgebung bleiben Laufzeiten auch bei Änderungen an Tests, Produktcode, Fixtures oder Konfiguration über Commits nutzbar\. Snapshot, exakte test\_id und attempt\_id binden weiterhin Ausführung, Ergebnisse und Nachweise\. Jeder neue Auftrag führt seine Tests aus\. Bei mehrdeutiger Zuordnung oder einem Digestkonflikt bleibt die Wiederverwendung gesperrt\.

artifact\_type: requirement

revision: 19

<a id="artifact-53502d424c4f434b2d36533737545239575357395656525a56465a36585839485a4251"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3037395a43445150343738595239525638585739354356434656"></a>

#### SP\-REQ\-079ZCDQP478YR9RV8XW95CVCFV — Vergleichbare Umgebungen erkennen

normative\_force: Muss

Der Planungsfingerabdruck unterscheidet relevante Interpreter\-, Plugin\- und Abhängigkeitsunterschiede\. Geänderte Installationspfade, rein pfadabhängige Startskripte und bedeutungslose Installationsmetadaten allein trennen die Historie nicht\. Die vollständige Umgebungsprüfung zur Ausführung bleibt erhalten\. Der auftragsgebundene PYTHONHASHSEED trennt weder vergleichbare Laufzeitreihen noch den Bytecode\-Cache\. Die Bindung des Startwerts gilt bei jeder Ausführung\.

artifact\_type: requirement

revision: 20

<a id="artifact-53502d424c4f434b2d324845304d5132525a4238573556303936343451534556365142"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3251544d5043385a4e5238393739384434455252524a51575345"></a>

#### SP\-REQ\-2QTMPC8ZNR89798D4ERRRJQWSE — Neue Messhistorie einmal leer beginnen

normative\_force: Muss

Beim Wechsel beginnt die Planungshistorie einmalig ohne übernommene Laufzeiten, Mittelwerte, Faktoren und Lernstände\. Verspätete Altlieferungen und erneute Zustellungen füllen sie nicht\. Bestehende Ergebnisnachweise bleiben erhalten\. Neustarts und spätere Updates bewahren die neuen Messungen\.

artifact\_type: requirement

revision: 19

<a id="artifact-53502d424c4f434b2d34504352335350565654394235535745363957544d4e31563156"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3235535958443537533539374352444e38385932313930465934"></a>

#### SP\-REQ\-25SYXD57S597CRDN88Y2190FY4 — Jüngste gültige Laufzeit je Host verwenden

normative\_force: Muss

Je Laufzeitschlüssel, Host, Leistungsprofil und vergleichbarer Umgebung ersetzt ausschließlich die jüngste vollständige gültige Messung den Planungswert\. Die Messreihenfolge auf dem Runner entscheidet auch bei verspäteter Zustellung\. Ältere Werte haben weder direkt noch durch Glättung oder Mittelwert Gewicht\.

artifact\_type: requirement

revision: 19

<a id="artifact-53502d424c4f434b2d323531515638524d333038443938344e545135315a4d41414a42"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3145535930305659344a39424739454642324b33355145344457"></a>

#### SP\-REQ\-1ESY00VY4J9BG9EFB2K35QE4DW — Ungeeignete Messungen aus der Prognose heraushalten

normative\_force: Muss

Verkürzte frühe Fehlschläge, Schätzungen und Teilmessungen überschreiben keinen gültigen Planungswert\. Dauer, Status und Fehler bleiben nachvollziehbar\. Wiederzustellungen desselben Versuchs zählen einmal\. Die Einzelhistorie bleibt separat abrufbar und bereinigbar\.

artifact\_type: requirement

revision: 19

text\_direction: auto

<a id="artifact-53502d5345432d31424139514337433238564a3036303431394430384154314659"></a>

### Ergebnisübertragung und dauerhafte Einzelbestätigung

text\_direction: auto

<a id="artifact-53502d424c4f434b2d3654504a42564134523334423645335348314b58315642364350"></a>

Ergebnisse, Logs und Pflichtartefakte fließen asynchron über die bestehenden SSH\-Verbindungen\. Ein konfiguriertes Limit beschränkt die Zahl ausstehender Übertragungen\. Erreicht der Empfänger sein Limit, hält der Runner weitere Sendungen zurück und schützt die zugehörigen Daten\. Andere verfügbare Slots können unter ihren eigenen Kapazitätsgrenzen weiterarbeiten\. \(SP\-11\.01\)

Bei großen Dateien in Version 3 laufen die Daten stückweise über den Datenkanal\. Der Prozessausgang und die vollständige dauerhafte Übernahme seiner Pflichtausgaben sind getrennt erkennbar\. \(SP\-04\.06 · SP\-04\.07 · SP\-11\.08\)

Der Server prüft pro Versuch die Identität, den Abschlussstatus, die Vollständigkeit seiner statusabhängigen Pflichtdaten und deren Inhaltsprüfsummen\. Extern abgelegte Pflichtdateien veröffentlicht er zuerst vollständig, unveränderlich und absturzfest auf dem Steuerungshost\. Danach übernimmt er die Ergebnisreferenzen und bei einem verwertbaren Ausgang die einmalige Zuordnung zum logischen Test atomar\. **Jeder Versuch erhält sein eigenes dauerhaftes ACK**, sobald seine Pflichtdaten gesichert sind\. Die Bestätigung wartet auf keinen anderen Versuch\. Vorab sichtbare Metadaten kennzeichnen ausstehende Pflichtdaten\. Optionale Artefakte dürfen bei ausdrücklicher Kennzeichnung separat eintreffen\. Auch bei einem bereits beendeten Batch bleiben nachgelieferte Versuchsdaten ihrer ursprünglichen Belegung zugeordnet\. Die Bestätigung ändert den festgeschriebenen Batch\-Ausgang nicht\. \(SP\-02\.01 · SP\-11 · SP\-11\.02 · SP\-11\.03 · SP\-11\.06\) Ein Abbruch oder Infrastrukturfehler trägt Grund, Phase und die für diesen Status festgelegten Nachweise\. Ihre dauerhafte Aufnahme wird je Versuch quittiert\. Der Batch wartet weiter auf seine noch erforderlichen verwertbaren Testergebnisse, solange er offen ist\. \(SP\-11 · SP\-11\.07\)

Geht eine Verbindung nach Speicherung und vor Bestätigung verloren, liefert der Runner dieselbe <code>attempt_id</code> samt Inhaltsbindung erneut\. Der Server prüft die bereits gespeicherten Daten und bestätigt die bestehende Aufnahme\. Abweichendes Ergebnis oder abweichende Pflichtartefakt\-Hashes unter derselben Versuchs\-ID meldet der Server als Konflikt\. Die erste gespeicherte Lieferung bleibt maßgeblich\. Eine positive Bestätigung gilt ausschließlich für ihre Inhaltsbindung\. Der Runner gibt einen Slot erst nach Einzelbestätigung und geprüftem Cleanup frei\. Die logische Fertigstellung eines regulären Batches kann deshalb vor der Freigabe seiner letzten belegten Slots liegen\. \(SP\-07\.03 · SP\-11 · SP\-11\.04 · SP\-11\.05\)

<a id="artifact-53502d424c4f434b2d34475637465139524e394b52324247505a46364a415341544452"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3441335035464438373142325a31504a4b48424b46363438395a"></a>

#### SP\-REQ\-4A3P5FD871B2Z1PJKHBKF6489Z — Dauerhafte Einzelbestätigung

normative\_force: Muss

Der Server quittiert jeden Versuchsabschluss einzeln und dauerhaft, sobald die zum gemeldeten Status gehörenden Pflichtdaten vollständig und inhaltsgebunden gespeichert sind\. Bei einem Testergebnis gehören alle geforderten Ergebnisartefakte dazu\. Bei Abbruch oder Infrastrukturfehler gehören Status, Grund, Phase und die dafür vereinbarten Nachweise dazu\. Andere ausstehende Versuche verzögern dieses ACK nicht\.

artifact\_type: requirement

revision: 67

<a id="artifact-53502d424c4f434b2d31533641565351374d474e35464e383639395941375944414d45"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3256424851373656415a394e333942484541574854455a484a4a"></a>

#### SP\-REQ\-2VBHQ76VAZ9N39BHEAWHTEZHJJ — Ergebnisrücktransport begrenzen

normative\_force: Muss

Ergebnisse, Logs und Pflichtartefakte werden asynchron über bestehende SSH\-Verbindungen übertragen\. Das konfigurierte Limit begrenzt die gleichzeitig ausstehenden Transfers\. Bei Rückstau bleiben die betroffenen Daten geschützt\.

artifact\_type: requirement

revision: 62

<a id="artifact-53502d424c4f434b2d353030523132504a5934324e535151543134334a544e38435141"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d33434d374144345841454d433835333953345741435234533050"></a>

#### SP\-REQ\-3CM7AD4XAEMC8539S4WACR4S0P — Inhaltsbindung vor Ergebnisübernahme prüfen

normative\_force: Muss

Der Server prüft Versuchsidentität, Abschlussstatus, Vollständigkeit der statusabhängigen Pflichtdaten und deren Inhaltsprüfsummen\. Extern gespeicherte Pflichtdateien müssen vor dem SQLite\-Commit vollständig geprüft, unveränderlich und unter ihrem Inhaltsbezug auf dem Steuerungshost absturzfest lesbar sein\. Bei Speicherung im selben SQLite\-Commit gilt dessen Dauerhaftigkeit auch für die Bytes\. Die Transaktion ordnet dem Versuch seine Daten und der logischen Einheit höchstens ein verwertbares Ergebnis zu\. Erst nach Commit folgt das Einzel\-ACK\. Die Bereinigung unreferenzierter Dateien berücksichtigt laufende Lieferungen und bereits festgeschriebene Verweise\.

artifact\_type: requirement

revision: 65

<a id="artifact-53502d424c4f434b2d335851584a4156485633504e5a4e34374d545838443347485154"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d36364d544e3234484b4b395a44365a323154544e4d365a325237"></a>

#### SP\-REQ\-66MTN24HKK9ZD6Z21TTNM6Z2R7 — Ausstehende Pflichtartefakte kennzeichnen

normative\_force: Muss

Vorab sichtbare Metadaten kennzeichnen ausstehende Pflichtdaten\. Ausdrücklich optionale Artefakte dürfen separat eintreffen\. Der Pytest\-Adapter meldet reguläre Dateien im Unterverzeichnis optional des für den Versuch bereitgestellten SHARDPACER\_ARTIFACTS\-Verzeichnisses als optionale Dateien\. Der Name optional/DATEI bezeichnet eine einzelne Datei unmittelbar in diesem Verzeichnis\. Nach ihrem Pflicht\-ACK darf die Belegung wiederverwendet werden, sobald die üblichen Freigabebedingungen erfüllt sind\. Ausstehende optionale Dateien bleiben bis zur gesonderten Bestätigung geschützt und im Artefaktverzeichnis des Versuchs als ausstehend sichtbar\.

artifact\_type: requirement

revision: 63

<a id="artifact-53502d424c4f434b2d3257384639585a57354d443335374d5742425251413058383953"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3056503758525a5958533357414445414b5847515857524d3339"></a>

#### SP\-REQ\-0VP7XRZYXS3WADEAKXGQXWRM39 — Identische Wiederanlieferung bestätigen

normative\_force: Muss

Bei erneuter Zustellung derselben Versuchs\-ID mit derselben Inhaltsbindung bestätigt der Server die bereits gespeicherte Lieferung auch nach einem Neustart\.

artifact\_type: requirement

revision: 63

<a id="artifact-53502d424c4f434b2d3342545336564848324132353434473158394435304e44424a4d"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3248344a365132593435505a3853525238504851364356373456"></a>

#### SP\-REQ\-2H4J6Q2Y45PZ8SRR8PHQ6CV74V — Abweichende Wiederanlieferung als Konflikt behandeln

normative\_force: Muss

Abweichende Ergebnisse oder Pflichtartefakt\-Hashes unter derselben Versuchs\-ID erzeugen einen Konflikt\. Maßgeblich bleibt die erste gespeicherte Lieferung\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d36463630304e44313443335037524157544539395358524a5053"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d35384d3956315a30454a44545347305845384b4450384a533356"></a>

#### SP\-REQ\-58M9V1Z0EJDTSG0XE8KDP8JS3V — Späte Versuchsdaten zuordnen

normative\_force: Muss

Nach einem Batch\-Endzustand eingehende Versuchsdaten bleiben ihrer ursprünglichen Belegung und Historie zugeordnet\. Ihre Bestätigung lässt den festgeschriebenen Batch\-Ausgang bestehen\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d343433473136304743455a33425a4d584e4e4351324430314245"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3330304d43474e4e3638523142475a4d524b524d483358384e4e"></a>

#### SP\-REQ\-300MCGNN68R1BGZMRKRMH3X8NN — Versuchsbestätigung und logischen Testabschluss unterscheiden

normative\_force: Muss

Ein verwertbarer fachlicher Ausgang mit den für diesen Ausgang erforderlichen, dauerhaft übernommenen Daten erfüllt die logische Einheit\. Dazu zählen Testfehler und ab V3 die diagnostizierten fachlichen Skriptfehler gemäß SP\-11\.08\. Ein quittierter Abbruch oder Infrastrukturfehler beendet diesen Versuch\. Der Server hält den logischen Test offen, solange das erforderliche Ergebnis noch aussteht und der Batch weiterläuft\. Eine Wiederzustellung unter derselben Versuchs\-ID ändert die Zählung nicht\.

artifact\_type: requirement

revision: 61

<a id="artifact-53502d424c4f434b2d31423748455448544145454a3157365334464133514a374b3146"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3333484d36325a464b4b345032464d424d5a54364a443258394b"></a>

#### SP\-REQ\-33HM62ZFKK4P2FMBMZT6JD2X9K — Prozess\-Exitcode und Pflichtausgaben bestätigen \(V3\)

normative\_force: Muss

Exitcode 0 meldet den erfolgreichen Prozesslauf\. ShardPacer bestätigt den Auftragserfolg erst, wenn zu jeder deklarierten Pflichtausgabe Pfad, Länge und SHA\-256 aller zugehörigen Dateien geprüft und die Daten auf dem Steuerungshost dauerhaft übernommen sind\. Eine fehlende Pflichtausgabe ergibt einen nachvollziehbaren Auftragsfehler\. Ein regulärer Exitcode ungleich 0 ergibt einen fachlichen Fehlschlag mit unverändertem Exitcode und Diagnose\. Bei beiden fachlichen Fehlerausgängen übernimmt der Server den ursprünglichen Prozess\-Exitcode, stdout, stderr, die vorhandenen deklarierten Ausgaben und die Liste der fehlenden Pfade\. Damit kann der Batch regulär fehlschlagen\. Eine noch laufende Übertragung einer vorhandenen Pflichtdatei bleibt ausstehend\. Eine Beendigung durch die Infrastruktur ist als eigener Versuchsausgang erkennbar\.

artifact\_type: requirement

revision: 59

<a id="artifact-53502d424c4f434b2d315a4650304845394731394d395447345733594d5150374d3446"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d365651524a5052465751394a48394557394659434d4337465851"></a>

#### SP\-REQ\-6VQRJPRFWQ9JH9EW9FYCMC7FXQ — Gespeicherte Testdaten gezielt entfernen

normative\_force: Muss

clean tests entfernt bestätigte Test\- und Versuchsdetails einschließlich Logs, Ablaufspuren und Ergebnisartefakten im gewählten Umfang\. Bei einer Runner\-Auswahl werden nur Versuche dieses Hosts erfasst\. Daten offener Batches und ausstehender Lieferungen sind geschützt\. Gemeinsam genutzte Inhalte werden erst nach dem letzten benötigten Verweis freigegeben\. Laufzeitproben bleiben gesondert nutzbar\. Minimale Kennungen, Einreichbindung, Batch\-Endstatus und Quittungen sichern Wiederzustellung und batch wait\. Ein gelöschtes Detail ist als bereinigt erkennbar\. Testdateien im Repository gehören nie zum Löschumfang\.

artifact\_type: requirement

revision: 44

<a id="artifact-53502d424c4f434b2d355050364e4e4531474639564a525939505342335a385636425a"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d33574e314d33335036343943425344474b4b3534415044313645"></a>

#### SP\-REQ\-3WN1M33P649CBSDGKK54APD16E — Dauerhafte Bestätigung unter Wartung erhalten

normative\_force: Muss

Ein Schreiber verwendet synchronous=FULL und bündelt höchstens 32 bereits bereitliegende Lieferungen ohne Füllwartezeit\. Der beobachtete Bestätigungszeitpunkt bleibt getrennt gespeichert\. Automatische Wartung löscht keine Nutzdaten, ruft kein VACUUM auf und entfernt die WAL\-Datei nicht von Hand\.

artifact\_type: requirement

revision: 19

text\_direction: auto

<a id="artifact-53502d5345432d31323657374746314d51513654463958505a5059345157465433"></a>

### Endzeitprognose und Monitor

text\_direction: auto

<a id="artifact-53502d424c4f434b2d374d5a4b50584d46575141475753304346503743485954393553"></a>

- ShardPacer muss für jeden offenen Batch mit berechenbarer Prognose eine **voraussichtliche Fertigstellungsuhrzeit** sowie eine erwartete verbleibende Dauer anzeigen \(z\. B\. „Estimated finish 09:42“\)\. Die Prognose wird bei jeder neuen Zuteilungsrunde, neuen Messungen, Abschluss von Aufgaben, Start/Abbruch von Versuchen, Prioritätsänderungen, Fokuswechseln, Änderung von Kapazitäten und Neubewertung von Wartezeiten aktualisiert\. \(SP\-13 · SP\-13\.01\)
- Die Prognose reicht bis zur dauerhaften Speicherung des letzten noch erforderlichen logischen Ergebnisses samt Pflichtartefakten\. Lernarbeit, Transfer, Fixture\-Abbau und Slot\-Bereinigung gehen insoweit ein, wie sie diesen Zeitpunkt verzögern\. Für danach noch belegte Slots zeigt der Monitor den Nachlauf gesondert\. Bei berechenbarer Prognose erscheint genau eine voraussichtliche Enduhrzeit ohne Zeitspanne\. Das gilt bei wenigen und bei vielen Messungen\. \(SP\-13\.02 · SP\-13\.08\)
- Der Rust\-Monitor empfängt über den lokalen Unix\-Socket den aktuellen RAM\-Stand des Dienstes\. Ratatui und Crossterm verarbeiten die Terminaleingabe unabhängig von den gebündelten 500\-ms\-Ausgaben\. Die Hauptansicht zeigt je Batch dessen ID, aktuelle Priorität, Status und Fortschritt, einschließlich wartender und abgeschlossener Batches\. Sie kann auch das Herkunftsrepository des jeweiligen Batches anzeigen\. Solange zugelassene offene Aufrufe vorliegen, ist der vorrangige Batch als Fokus markiert; andernfalls wird kein aktiver Batch angezeigt\. Vorzeitig gestartete Nachfolger, zurückgestellte Arbeit und auslaufende Versuche sind mit ihrer jeweiligen Batch\-ID erkennbar\. Der Bediener kann die Priorität des ausgewählten Batches live ändern\. Der Monitor zeigt den bestätigten Wert und einen daraus folgenden Fokuswechsel\. \(SP\-13\.04\) Der Monitor liest Übersicht und angeforderte Detailseiten aus demselben Datenbankstand\. Er beendet die Lesetransaktion vor der Ausgabe und hält zwischen zwei Ausgaben nur Anzeigedaten im Arbeitsspeicher\. Das gilt auch ohne verbundenen Client\. Das SQLite\-Schreibprotokoll muss wiederverwendbar bleiben\. Eine offene Verbindung allein löst keine fortlaufenden SSH\-Abfragen der Runner\-Ressourcen aus\. Der Dienst bündelt die Abrufe aktiver Leser im selben Ausgabetakt\. Nach einer Lesepause bleibt die Verbindung für den nächsten Abruf nutzbar\. Die Batchübersicht aktualisiert sich aus dem Steuerungsstand, ohne zusätzliche SSH\-Abfragen für nicht angezeigte Ressourcen auszulösen\. Die Hostansicht fordert aktuelle Ressourcendaten an\.
- Die ETA wartender Batches berücksichtigt die Rangfolge und die prognostizierten Freigaben einzelner Ressourcen\. Bereits laufende Tests eines Nachfolgers zählen als dessen aktive Bearbeitung\. Die ETA des Nachfolgers darf vor der ETA des Vorgängers liegen\. Sie ist eine Prognose unter den aktuellen Prioritäten und Kapazitäten, keine Zusage bei späteren Änderungen\. Kann der Server die Restdauer des aktiven oder eines wartenden Batches nicht abschätzen, liefert er für Uhrzeit und Restdauer jeweils <code>null</code> samt Wartegrund\. Der Monitor zeigt diesen Grund\. Sobald wieder eine Prognose möglich ist, erscheinen beide Zeitwerte\. \(SP\-13\.01 · SP\-13\.03\)
- Für den aktiven Batch zeigt der Monitor die nützliche Worker\-Auslastung, begründete Leerlaufzeiten und die erwarteten letzten Arbeitsabschlüsse der beteiligten Worker/Hosts\. Damit ist erkennbar, ob die erneute Verteilung verbleibende Arbeit ausgleicht oder ein Langläufer das Ende bestimmt\. Auslaufende fremde Batch\-Arbeit wird bei Kapazität und Prognose gesondert berücksichtigt\. \(SP\-13\.05\)
- Die Versuchsansicht zeigt den Lernfortschritt je Test und Host getrennt vom logischen Batch\-Fortschritt\. Beim letzten offenen Test zeigt sie Ursprungshost, erwartete Restzeit, mögliche frühere Ziel\-ETA, je Zielhost reservierte oder gestartete Kopie, Versuchsstatus und den Ursprung des dauerhaft übernommenen Ergebnisses\. Ein gesperrter Versuch oder ein belegter Slot erhält einen nachvollziehbaren Wartegrund\. \(SP\-13\.06\)
- Die Runner\-Übersicht zeigt je Host Slots, RAM\-Budget, freien Platz auf dem Datenträger, Belegung des Disk\-Code\-Caches, Treffer/Misses, eingesparte SSH\-Bytes, Verdrängungen und gepinnte Snapshots\. Für Snapshot\-Bytecode erscheinen Belegung, Treffer/Misses und Neukompilierungen separat\. SSH\-Vorpuffer, temporäre Disk\-Arbeitsbereiche und tatsächliche Rückübertragungswarteschlangen sind einzeln erkennbar\. \(SP\-13\.07\)

Für Steuerung und Runner zeigt die Statusausgabe Datenbank\- und WAL\-Größe, verfügbaren Speicherplatz, Warteschlangentiefe, mittlere und maximale Schreibdauer, Sperren, Wiederholungen, aktuelle Wartezeit und die Startpause\. Die Betriebszähler des SQLite\-Schreibers gelten für seine Lebenszeit\. Die persistenten SSH\-Zähler nach SP\-02\.22 bleiben über Neustarts erhalten\. Die Anzeige liest ohne eigene SQLite\-Schreibtransaktion\.

**Ansichten\.** Batches, Tests, Runners und History sind getrennte Hauptansichten\. Die Testliste wird über den gesamten Batch sortiert und gefiltert, bevor der Monitor eine Seite anzeigt\. Die Abnahmeliste für die bisherige Bedienung und die Farbpalette stehen im Beschluss 04 für v1\.0\.7\.

<a id="artifact-53502d424c4f434b2d343443344d4844484536465036464543425156435a4251344d45"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d354a5856524746533357515a3346364159533153583953595235"></a>

#### SP\-REQ\-5JXVRGFS3WQZ3F6AYS1SX9SYR5 — Endzeit und Restdauer anzeigen

normative\_force: Muss

Für jeden offenen Batch mit berechenbarer Prognose zeigt ShardPacer eine voraussichtliche Fertigstellungsuhrzeit und eine erwartete Restdauer\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d353243305a433647374b3545564656394a345842475452434458"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d343941534a59344158534248314230444133395a423834464648"></a>

#### SP\-REQ\-49ASJY4AXSBH1B0DA39ZB84FFH — Prognose bei Zustandsänderung aktualisieren

normative\_force: Muss

Zuteilung, Messung, Abschluss, Versuchsstart und \-abbruch, Prioritäts\- und Kapazitätsänderungen sowie neu bewertete Wartezeiten aktualisieren die Prognose\. Die Prognose berücksichtigt schon vor dem Abschluss eines vorrangigen Batches frei werdende Ressourcen und bereits begonnene Arbeit des Nachfolgers\.

artifact\_type: requirement

revision: 65

<a id="artifact-53502d424c4f434b2d34595246595447304657444e544b453659464d5233394345594d"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d344a31424637435337303657503833333032474a414a594a4348"></a>

#### SP\-REQ\-4J1BF7CS706WP83302GJAJYJCH — ETA bis zum letzten Pflichtresultat berechnen

normative\_force: Muss

Die ETA reicht bis zur dauerhaften Übernahme des letzten logischen Ergebnisses samt Pflichtartefakten\. Lernarbeit, Transfer, Fixture\-Abbau und Cleanup gehen ein, soweit sie diesen Zeitpunkt verzögern\. Späterer Nachlauf erscheint separat\.

artifact\_type: requirement

revision: 65

<a id="artifact-53502d424c4f434b2d31545a525a32344b5a53315032515a53394852394658455a4657"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3238373452595032484a4e3653594b484e385a57545731523441"></a>

#### SP\-REQ\-2874RYP2HJN6SYKHN8ZWTW1R4A — Unbestimmte ETA erklären

normative\_force: Muss

Bei nicht abschätzbarer Restdauer liefert die Dienstabfrage null für Uhrzeit und Restdauer sowie einen Wartegrund\. Der Monitor zeigt den Grund und nach Wiederherstellung der Prognose wieder beide Zeitwerte\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d364b5435374b3254375732524439344b32444d44324e37363435"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d35575956465831574d4550534a4452485751514b4734524d5959"></a>

#### SP\-REQ\-5WYVFX1WMEPSJDRHWQQKG4RMYY — Fokus im Monitor sichtbar machen

normative\_force: Muss

Die Hauptansicht zeigt ID, aktuelle Priorität, Status und Fortschritt jedes Batches\. Sie markiert den vorrangigen Auftrag und zeigt schon laufende Nachfolger, zurückgestellte Arbeit und auslaufende Versuche mit ihren Batch\-IDs\.

artifact\_type: requirement

revision: 65

<a id="artifact-53502d424c4f434b2d3445345142525a424a32364751474638574d4156434a35505146"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d36503331535135463746443651344330504454574e4e51523856"></a>

#### SP\-REQ\-6P31SQ5F7FD6Q4C0PDTWNNQR8V — Nützliche Auslastung und Leerlauf erklären

normative\_force: Muss

Der Monitor zeigt nützliche Worker\-Auslastung, Wartegründe und erwartete letzte Abschlüsse\. Er berücksichtigt die belegte Kapazität auslaufender Arbeit anderer Batches\.

artifact\_type: requirement

revision: 63

<a id="artifact-53502d424c4f434b2d364b595135434a484a3338485951385944585a43435131573450"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d35445845475a485933504230454452415a4d3256305156353130"></a>

#### SP\-REQ\-5DXEGZHY3PB0EDRAZM2V0QV510 — Versuchs\- und Lernfortschritt anzeigen

normative\_force: Muss

Die Versuchsansicht trennt Lernabdeckung und logischen Fortschritt\. Beim letzten Test zeigt sie Ursprung, mögliche Ziel\-ETA, Kopienstatus je Zielhost und Herkunft des übernommenen Ergebnisses\.

artifact\_type: requirement

revision: 64

<a id="artifact-53502d424c4f434b2d324a4647374135394d5641593941304e37484747504b4238455a"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3439574a565846514441533842313730534d303544524d4e4a35"></a>

#### SP\-REQ\-49WJVXFQDAS8B170SM05DRMNJ5 — Runner\-Ressourcen im Monitor darstellen

normative\_force: Muss

Die Runner\-Ansicht unterscheidet Slots, RAM\-Budget, freien Disk\-Platz, Disk\-Code\-Cache, Snapshot\-Bytecode, SSH\-Vorpuffer, Arbeitsbereiche und tatsächlichen Rückstau\. Für jeden Cache erscheinen die vorgesehenen Belegungs\- und Trefferwerte\. Für Steuerung und Runner zeigt die Statusausgabe Datenbank\- und WAL\-Größe, verfügbaren Speicherplatz, Warteschlangentiefe, mittlere und maximale Schreibdauer, Sperren, Wiederholungen, aktuelle Wartezeit und die Startpause\. Die Betriebszähler des SQLite\-Schreibers gelten für seine Lebenszeit\. Die persistenten SSH\-Zähler nach SP\-02\.22 bleiben über Neustarts erhalten\. Die Anzeige liest ohne eigene SQLite\-Schreibtransaktion\. Die logische Größe des Code\-Caches umfasst die gespeicherten Inhaltsobjekte und je Snapshot die regulären Dateien der veröffentlichten Ansicht\. Geteilte Datenblöcke können den tatsächlich belegten Platz verringern\. Einsparungen beim SSH\-Transfer werden getrennt gezählt\.

artifact\_type: requirement

revision: 66

<a id="artifact-53502d424c4f434b2d33453335483737395851485433344e4b4d525959483845423944"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d354246483453504734313452344e4735454a584d4a4630574d4a"></a>

#### SP\-REQ\-5BFH4SPG414R4NG5EJXMJF0WMJ — Prognoseunsicherheit kennzeichnen

normative\_force: Muss

Der Monitor kennzeichnet die berechenbare Endzeit jedes Batches bei dünner wie bei dichter Messhistorie mit „Estimated finish“ und nennt genau eine Uhrzeit ohne Prognosespanne\. Dazu zeigt er die geschätzte Restdauer\. Bei unbestimmbarer ETA zeigt er den Wartegrund und lässt beide Zeitfelder leer\.

artifact\_type: requirement

revision: 66

<a id="artifact-53502d424c4f434b2d34323931434b4536593354453730425a46415454504b575a4e30"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3041323943434d304a37395a4844444d34335443394152575143"></a>

#### SP\-REQ\-0A29CCM0J79ZHDDM43TC9ARWQC — Konsistenten RAM\-Status über einen lesenden Unix\-Socket anbieten

normative\_force: Muss

Der Linux\-Dienst liest seinen eigenen Arbeitsspeicher und sendet einem berechtigten Abonnenten über einen lokalen Unix\-Domain\-Socket sofort einen konsistenten ersten Stand\. Er enthält Batch\-ID, Fokus, Fortschritt, ETA und Runner\- sowie Slotzustände\. Für große Testmengen erhält die Übersicht Zähler und die angeforderten sichtbaren Details derselben Zustandsversion\.

artifact\_type: requirement

revision: 60

<a id="artifact-53502d424c4f434b2d34444e43384d424a584b42383142314a51504142534534474e46"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3544485747444d314846444b33504558515647364b3246445331"></a>

#### SP\-REQ\-5DHWGDM1HFDK3PEXQVG6K2FDS1 — Statusänderungen alle 500 ms bündeln

normative\_force: Muss

Nach dem ersten Stand liefert ein eigener Ausgabetask bei Änderungen höchstens ein Statusbild je 500 ms\. Ein mitlesender Client erhält den jüngsten Stand spätestens mit der nächsten vorgesehenen Ausgabe\. Für einen langsamen Leser hält der Dienst nur eine begrenzte Menge an Ausgabedaten vor und darf überholte Zwischenbilder verwerfen\. Ein blockierter oder getrennter Client lässt Startfreigaben, Commit und Ergebnisbestätigung weiterlaufen\. Der Monitor liest Übersicht und angeforderte Detailseiten aus demselben Datenbankstand\. Er beendet die Lesetransaktion vor der Ausgabe und hält zwischen zwei Ausgaben nur Anzeigedaten im Arbeitsspeicher\. Das gilt auch ohne verbundenen Client\. Das SQLite\-Schreibprotokoll muss wiederverwendbar bleiben\. Eine offene Verbindung allein löst keine fortlaufenden SSH\-Abfragen der Runner\-Ressourcen aus\. Der Dienst bündelt die Abrufe aktiver Leser im selben Ausgabetakt\. Nach einer Lesepause bleibt die Verbindung für den nächsten Abruf nutzbar\. Die Batchübersicht aktualisiert sich aus dem Steuerungsstand, ohne zusätzliche SSH\-Abfragen für nicht angezeigte Ressourcen auszulösen\. Die Hostansicht fordert aktuelle Ressourcendaten an\. Nach dem Erstaufbau lösen Änderungen des Steuerungszustands allein keine Neuberechnung der Anzeige aus\. Ein Leser fordert mit jedem weiteren Abruf den nächsten Stand an\. Ist das bereitgehaltene Bild mindestens 500 ms alt, veranlasst auch ein neu verbundener oder zurückkehrender Leser unmittelbar eine Aktualisierung ohne zusätzliche Wartefrist\. Gleichzeitige Abrufe teilen sich die Übersicht und die jeweils benötigten Detailseiten\.

artifact\_type: requirement

revision: 60

<a id="artifact-53502d424c4f434b2d3458534b4342594a583341453032574e334e3258544448524e30"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d305836325738463348544b4d4157524856344238323033524358"></a>

#### SP\-REQ\-0X62W8F3HTKMAWRHV4B8203RCX — Terminalansicht in einem eigenen Rust\-Prozess zeichnen

normative\_force: Muss

shardpacer monitor läuft als eigener Rust\-Prozess mit Ratatui und Crossterm\. Der Client verarbeitet Tastatur, Scrollen und Ansichtswechsel unmittelbar unabhängig vom Statusintervall\. Er zeichnet geänderte Bildschirmzellen aus dem zuletzt empfangenen Zustand\.

artifact\_type: requirement

revision: 58

<a id="artifact-53502d424c4f434b2d3053563745425343434742335653583036424243383031354631"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d303654504b5a5144514e564353364a3859334a424a31364d3743"></a>

#### SP\-REQ\-06TPKZQDQNVCS6J8Y3JBJ16M7C — Monitoraktionen über den regulären Steuerbefehl ausführen

normative\_force: Muss

Ändert ein Bediener im Monitor etwa die Priorität eines Batches, verwendet der Monitor denselben autorisierten Steuerbefehl samt Batch\-ID, Prüfung und Bestätigung wie die CLI\. Der Statuskanal erlaubt ausschließlich lesenden Zugriff\.

artifact\_type: requirement

revision: 58

<a id="artifact-53502d424c4f434b2d32504539323236505459394a4e394e45504e394b325045464335"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d31365033354834474239384345394d4e38524432375151354e39"></a>

#### SP\-REQ\-16P35H4GB98CE9MN8RD27QQ5N9 — Rohwerte trotz gerundeter Anzeige erhalten

normative\_force: Muss

Berechnung, Sortierung und Grenzprüfung verwenden Originalbytes und Nanosekunden\. Fehlende Messwerte sind von null unterscheidbar\. Ein unterschrittenes Limit ist auch bei gleicher gerundeter Anzeige sichtbar\. Prozentwerte und Hostfaktoren haben höchstens zwei Nachkommastellen\.

artifact\_type: requirement

revision: 18

<a id="artifact-53502d424c4f434b2d313443454e41504a46413933465331474b593744464b4d563643"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d324e4d45324834563243395136423456444e314a365034445450"></a>

#### SP\-REQ\-2NME2H4V2C9Q6B4VDN1J6P4DTP — Vier Hauptansichten mit eigenem Zustand

normative\_force: Muss

Batches, Tests, Runners und History sind direkt erreichbare Hauptansichten\. Tab oder Klick wechselt die Ansicht, t und r öffnen Tests und Runners\. Enter oder Klick öffnet Details\. Esc stellt die Liste mit Batch, Filter, Sortierung, Auswahl nach Kennung und Scrollposition wieder her\.

artifact\_type: requirement

revision: 19

<a id="artifact-53502d424c4f434b2d324156484830524d373439424438584b3559574752315a353853"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d32323336583835455346384a443843595034595a564856465348"></a>

#### SP\-REQ\-2236X85ESF8JD8CYP4YZVHVFSH — Rahmen durch klare Gliederung ersetzen

normative\_force: Muss

Kopfzeile, unterstrichener aktiver Reiter, feste Spaltentitel, Ausrichtung, Abstände und die untere Befehlszeile gliedern die Ansicht ohne Außen\- und Innenrahmen\. Das Sortiermenü nutzt vorübergehend die Befehlszeile\. Bei 80 × 24 Zeichen bleiben mindestens 16 einzeilige Listeneinträge lesbar\.

artifact\_type: requirement

revision: 19

<a id="artifact-53502d424c4f434b2d3442325756394432435a394151384837383246433648544e4454"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d363948535735513343433851535459514634334543445056314b"></a>

#### SP\-REQ\-69HSW5Q3CC8QSTYQF43ECDPV1K — Farben und Symbole durchgängig verwenden

normative\_force: Muss

Die festgelegte helle und dunkle Palette gilt für Listen, Auswahl, Menüs, Suche und Meldungen\. Status sind per Text und Symbol erkennbar\. Die markierte Zeile behält ihre Statusfarbe\. Blinkeffekte entfallen\. 16 Farben, 256 Farben, \-\-no\-color, NO\_COLOR und fehlende Farbunterstützung bleiben bedienbar\.

artifact\_type: requirement

revision: 19

<a id="artifact-53502d424c4f434b2d33444b4d344e51304d5a385835524239314a335843484e413244"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d355752594e435a39483039524454384153354b3942534a503357"></a>

#### SP\-REQ\-5WRYNCZ9H09RDT8AS5K9BSJP3W — Alle Tests des Batches als Liste zeigen

normative\_force: Muss

Je logischem Test gibt es eine Zeile mit Status, Test, Runner, Worker, Total und Elapsed\. Auf breiten Terminals kommen Setup, Call, Teardown, Start und End hinzu\. Total summiert abgeschlossene Pytest\-Phasen\. Gruppen, Wiederholungen und Kopien verändern die Zahl der Tests nicht\.

artifact\_type: requirement

revision: 18

<a id="artifact-53502d424c4f434b2d35514546565734383750385752424e3650574633473957523134"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d35504a364e59433953313939423930305a475a41333136364d42"></a>

#### SP\-REQ\-5PJ6NYC9S199B900ZGZA3166MB — Vor dem Seitenwechsel filtern und sortieren

normative\_force: Muss

Die Testliste durchsucht vollständige Namen mit Parametern\. Filter für Status, Runner, Mindestlaufzeit und Teiltext sowie Running, Failed und All zeigen Trefferzahl und Gesamtzahl\. Alle Spalten sind über Kopf oder Menü umkehrbar sortierbar\. Standard ist Total absteigend\. Fehlende Werte stehen zuletzt, Gleichstand löst sich nach Name und Kennung\.

artifact\_type: requirement

revision: 18

<a id="artifact-53502d424c4f434b2d313844385936473656383848305351514b535739424e58383630"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3047525730325147413638444142465034535353443430333751"></a>

#### SP\-REQ\-0GRW02QGA68DABFP4SSSD4037Q — Messhistorie, Versuche und Fehler aufschlüsseln

normative\_force: Muss

Die Ansicht trennt exakte Historie des Snapshots von wiederverwendeten Vergleichswerten\. Details zeigen vermessene und fehlende Runner, ungeklärte Zuordnungen, Gruppe, Versuche, Endkopien, Zeitpunkte, Prognose, Phasenfehler einschließlich Teardown, Untertest, Adapterbericht und Artefakte\. Nur die neue Historie zählt\.

artifact\_type: requirement

revision: 18

<a id="artifact-53502d424c4f434b2d324734314b3734485a4739594b524a34395a4754324259534e45"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d344b3651303936333646385352534e345036384b575248584e4b"></a>

#### SP\-REQ\-4K6Q09636F8SRSN4P68KWRHXNK — Bündel und vermiedene Prozessstarts anzeigen

normative\_force: Muss

Je Worker erscheinen Position und tatsächliche Bündelgröße\. Je Batch stehen tatsächliche Pytest\-Starts einschließlich Wiederholungen und vermiedene Einzelstarts gegenüber\. Für automatisch gebündelte tatsächlich begonnene Tests zählt je ein hypothetischer Einzelstart\. Ermittlung, Pflichtgruppen und \-\-single\-session werden separat erfasst\.

artifact\_type: requirement

revision: 19

<a id="artifact-53502d424c4f434b2d3142383338364842464439363638304350544a4e394656383151"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d304430504d5332303747394b50563259325a41514737345a5433"></a>

#### SP\-REQ\-0D0PMS207G9KPV2Y2ZAQG74ZT3 — Runner und Datenbanken vergleichen

normative\_force: Muss

Runners zeigt alle aktiven Hosts mit sortierbaren Messwerten, Steuerungshost, Belegung, Limits, CPU, freiem RAM, Platte, Reserve, Aktualität und Gründen\. Entfernte Hosts lassen sich einblenden\. Details erhalten Kalibrierung, Cache, Vorpuffer, Übertragung, Bestätigungen, SSH\- und Datenbankzustand\.

artifact\_type: requirement

revision: 19

<a id="artifact-53502d424c4f434b2d304e5a30324d3252354838323356425936564d45584b37374136"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3736344b545a5648534a3946564241315739484d563750485831"></a>

#### SP\-REQ\-764KTZVHSJ9FVBA1W9HMV7PHX1 — WAL\-Größe und Rückstand auseinanderhalten

normative\_force: Muss

Für Controller und Runner erscheinen Hauptdatei, WAL\-Größe, beim regulären Checkpoint noch offene Einträge und Zeitpunkt der letzten erfolgreichen Übernahme getrennt\. Bei fehlender Messung steht Unknown\. Nur ausbleibender Fortschritt oder knapper Platz lösen eine WAL\-Warnung aus\. Der Monitor initiiert keine Schreibvorgänge\.

artifact\_type: requirement

revision: 18

<a id="artifact-53502d424c4f434b2d3451585154375942475838395741373634443059414a36515036"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3350565241584d4e5a5839564856423432343659593843373153"></a>

#### SP\-REQ\-3PVRAXMNZX9VHVB4246YY8C71S — Alle Monitorfunktionen im Live\-Betrieb erhalten

normative\_force: Muss

Alle bisherigen Informationen und Aktionen bleiben in Hauptansichten, über Scrollen oder in Details erreichbar\. Alle 500 ms werden nur geänderte sichtbare Bereiche gezeichnet\. Eine kurze einmalige Überschreitung beim ersten Laden eines großen Bestands ist zulässig\. Sie ändert den regelmäßigen Takt nicht\. Filter und Sortierung verwenden passende vorhandene Ergebnisse\. Eine komplette Datenbankabfrage pro Bild entfällt\.

artifact\_type: requirement

revision: 19

<a id="artifact-53502d424c4f434b2d3135324246385a454130385352534d314d44484e595750593335"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d313250455656375a484d384a54393138364430363231425a3442"></a>

#### SP\-REQ\-12PEVV7ZHM8JT9186D0621BZ4B — Start, Ermittlung und Ausführung getrennt messen

normative\_force: Muss

ShardPacer trennt in den abfragbaren Zeitdaten die gemessene Prozessvorbereitung bis zum Eintritt in den Adapter, die Ermittlung der Auswahl und die eigentliche Testausführung\. Innerhalb eines Aufrufs werden gemeinsame Zeiten einmal erfasst\. Unbekannte Phasen bleiben erkennbar\. Parallele Zeiten werden nicht als vergangene Batchdauer ausgegeben\. Die Darstellung verwendet englische Bezeichnungen und skalierte Einheiten, die Rohwerte bleiben ganzzahlige Nanosekunden\. batch show trennt die anfängliche Ermittlung eines Auftrags von den kumulierten Zeiten der nachfolgenden Worker\-Aufrufe\. Bei Pytest dauert die Prozessvorbereitung vom Prozessstart im vorbereiteten Arbeitsbereich bis zum Eintritt in pytest\_sessionstart\. Für die anfängliche Ermittlung beginnt sie unmittelbar vor dem Start des isolierten Prozesses\. Die Auswahl dauert vom Beginn der Collection bis zum Abschluss der Sammlung bzw\. der Übergabe an die gebundene Testschleife\. Die Ausführung verwendet die gemessenen Einzelzeiten ohne zusätzliche Startkosten\. Bei Adaptern mit eigener Ermittlung ist deren Dauer separat ausgewiesen\. Phasen ohne beobachtbare Grenzen bleiben unbekannt\. Die Option \-\-json liefert auch für test list und fehlgeschlagene Ermittlungen die verfügbaren Rohzeiten\. Zeitwerte und fehlende Messungen verändern weder Testergebnis noch Lernwert\.

artifact\_type: requirement

revision: 8

<a id="artifact-53502d424c4f434b2d31533341304b5241504a39325953593558504b5a344248465257"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d325a30305737384d3930394b4d5446344a3550374e4b59355156"></a>

#### SP\-REQ\-2Z00W78M909KMTF4J5P7NKY5QV — Infrastrukturfehler bis zur Ausgabe verfolgen

normative\_force: Muss

Für gescheiterte Versuche einschließlich Infrastrukturfehlern zeigt die Versuchsabfrage die vorhandenen abrufbaren Referenzen auf stdout und stderr\. Eine knappe Diagnose nennt die erste belegte Ursache samt verfügbarer Phase, Task und Abhängigkeit\. Gleiche Ursachen werden je Batch mit Anzahl und betroffenen Runnern zusammengefasst\. Zugangsdaten, URL\-Parameter und ungefilterte Protokolle gehören nicht in die Kurzdiagnose\.

artifact\_type: requirement

revision: 8

<a id="artifact-53502d424c4f434b2d314a46424850385832543941415347593536515958314e384837"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d34534b3732444d4b30393953585331443553525a453638345141"></a>

#### SP\-REQ\-4SK72DMK099SXS1D5SRZE684QA — Nachlauf bei vorzeitigem Batchende zeigen

normative\_force: Muss

Nach einem vorzeitigen Batchende zeigen CLI und Monitor den Ausgang getrennt von noch belegten Plätzen und offenen Versuchen\. Sie erklären den Nachlauf und aktualisieren die Zähler bis zur tatsächlichen Freigabe\. Ein früher Fehler beendet die weitere Vergabe nach den bestehenden Regeln\. Bereits freigegebene Versuche und ihre Rückmeldungen bleiben nachvollziehbar\.

artifact\_type: requirement

revision: 8

<a id="artifact-53502d424c4f434b2d32474533375858304d48394e3938335858414a53394b474a4b4b"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d344a4344313450563336385434564a3831393142394e50593430"></a>

#### SP\-REQ\-4JCD14PV368T4VJ8191B9NPY40 — Gemeinsame Fehler beim Klassenstart erkennen

normative\_force: Muss

Bei abweichender JVM\-Auswahl weist die Diagnose belegte Fehler beim Einrichten von Testklassen samt Task und Zahl unterschiedlicher betroffener Klassen aus\. Für belegte Abruffehler erklärt sie die getrennten Ablagen maven\_repository und gradle\_user\_home\. Paketkoordinaten und HTTP\-Status werden nur bei Nachweis genannt, ohne URLs oder Zugangsdaten\.

artifact\_type: requirement

revision: 6

<a id="artifact-53502d424c4f434b2d34484745353736395337384d57424d5037444a43545656315259"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3247534247323031445738334d41323039335a544d594d4a3148"></a>

#### SP\-REQ\-2GSBG201DW83MA2093ZTMYMJ1H — Gemeinsame Maven\-Abruffehler zusammenfassen

normative\_force: Muss

Die Batchdiagnose fasst nachweislich gleiche fehlgeschlagene Maven\-Abrufe aus vorhandenen Ergebnisgründen zusammen\. Sie nennt Koordinaten, Anzahl unterschiedlicher Tests und Runner sowie maven\_repository\. Sie bewahrt Einzelgründe, vermeidet Geheimnisse und löst keine Netzanforderung aus\.

artifact\_type: requirement

revision: 6

<a id="artifact-53502d424c4f434b2d3033345a56523533504138573139384236334b47414344424138"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d36594e575839394836413941543957374d583737375645325653"></a>

#### SP\-REQ\-6YNWX99H6A9AT9W7MX777VE2VS — Gradle\-Downloads und vorbereitete Ablagen erklären

normative\_force: Muss

Bei belegtem Download der Gradle\-Distribution nennt die Diagnose nur den sicheren Dateinamen und erklärt die wirksame Konfiguration\. Ohne gradle\_user\_home erklärt sie die frische Ablage je Aufruf\. Bei gesetztem Profil nennt sie die Prüfung der passenden Distribution und Abhängigkeiten je Runner\. Private Ablagen werden niemals automatisch freigegeben\.

artifact\_type: requirement

revision: 6

<a id="artifact-53502d424c4f434b2d3559413843514e4346353933513941454334574847444257544d"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3542434658384851583938543941355a314b32364b484d373950"></a>

#### SP\-REQ\-5BCFX8HQX98T9A5Z1K26KHM79P — Gemeldete Nullzeiten von fehlenden Zeiten trennen

normative\_force: Muss

Die JUnit\-Laufzeitübersicht zählt gemeldete Nullwerte gesondert\. Die Einzelansicht unterscheidet 0 s mit Herkunft aus dem Bericht von unbekannter Dauer\. Eine gemeldete Null wird nicht aufgerundet\. Rohwerte, Sortierung, jüngste Messung und Faktorregeln bleiben maßgeblich\.

artifact\_type: requirement

revision: 6

<a id="artifact-53502d424c4f434b2d355a52595456474e47563959474133364e4b4a47344359564d58"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d30395233355754483150394b53523158305a444b47414a415741"></a>

#### SP\-REQ\-09R35WTH1P9KSR1X0ZDKGAJAWA — Gemeinsame Sitzungen vergleichbar messen

normative\_force: Muss

Bei \-\-single\-session stellt ShardPacer je Runner die Summe gültiger Einzelzeiten der Dauer von der Startfreigabe bis zur letzten Pflichtbestätigung gegenüber\. Die Wartezeit vor der Freigabe steht getrennt\. Es gelten jeweils vergleichbare Zeitquellen und sichtbare Lücken\. Eine geänderte Runnerwahl erfordert einen reproduzierbaren Vorteil bei identischer Auswahl\.

artifact\_type: requirement

revision: 7

<a id="artifact-53502d424c4f434b2d334e5638343459303145394133414644583646464e5156593230"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d32505851544632533754384d544139364d4836315354474b5243"></a>

#### SP\-REQ\-2PXQTF2S7T8MTA96MH61STGKRC — CTest\-Vorbereitung und Nutzzeit trennen

normative\_force: Muss

ShardPacer weist Ermittlung, CMake\-Konfiguration, Build und Testausführung für CTest nach Aufrufzahl und Zeit getrennt aus\. Parallele Zeiten zählen nicht additiv als Batchdauer\. Eine gemeinsame Vorbereitung erfordert belegten Vorteil und gleichwertige Isolation, Fixture\-Grenzen, Profile und Einzelergebnisse\.

artifact\_type: requirement

revision: 6

<a id="artifact-53502d424c4f434b2d31485630364d4d5a574e393156525136464e5a43303050343241"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d344e463858514a5159443833304151504e424632484534533553"></a>

#### SP\-REQ\-4NF8XQJQYD830AQPNBF2HE4S5S — Cargo\-Builds und Testlaufzeiten trennen

normative\_force: Muss

Für Rust weist ShardPacer je Runner Ermittlung, Anzahl und Zeit der Workspace\-Builds mit \-\-no\-run, Testausführung und Zeit bis zur letzten Bestätigung getrennt aus\. Ausschließlich die reine Testzeit dient als Lernwert\. Ein bereits gebautes Programm darf nur bei geprüfter identischer Grundlage und nachgewiesenem Nutzen wiederverwendet werden\.

artifact\_type: requirement

revision: 6

<a id="artifact-53502d424c4f434b2d304a4b504b35595148503947355235514d54584d4b5853563635"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3556334238384a3630423841415245414b41364a37414d314551"></a>

#### SP\-REQ\-5V3B88J60B8AAREAKA6J7AM1EQ — Gleiche Fehler zusammenfassen

normative\_force: Muss

Die Batchdiagnose gruppiert bestätigte Fehlschläge mit übereinstimmendem Ausgang, Fehlerort im Ablauf und bekanntem Fehlerbild\. Gegenläufige Befunde bleiben getrennt\. Unvollständige Angaben führen nicht zu einer unbegründeten Gleichsetzung\. Die Einzelversuche und ihre Protokolle bleiben zugänglich, Mehrfachlieferungen erhöhen die Zahl betroffener Tests nicht\. Die Gruppe weist, sofern sicher möglich, einen repräsentativen Testnamen aus\. Verzeichnispfade, Parameterwerte, Steuerzeichen und vertrauliche Angaben werden nicht übernommen\. Die Wahl des Beispiels verändert weder Gruppierung noch Testzahl oder Versuchszuordnung\.

artifact\_type: requirement

revision: 5

<a id="artifact-53502d424c4f434b2d365052454b355843415839483452335a42415743573237344841"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d343633304e50584a423539303541305958474b52564a45334146"></a>

#### SP\-REQ\-4630NPXJB5905A0YXGKRVJE3AF — Fehler nach Runner zuordnen

normative\_force: Muss

Für jede Fehlergruppe zeigt die Diagnose die betroffenen Runner und deren Anzahl bestätigter fehlerhafter Tests\. Allein eine Häufung auf einem Rechner gilt nicht als Beweis eines Hostfehlers\. Eine fehlende Zuordnung ist erkennbar\.

artifact\_type: requirement

revision: 5

<a id="artifact-53502d424c4f434b2d31334e355a355132445a38385056564a45374235323656524e46"></a>

language: de\-DE

text\_direction: auto

<a id="artifact-53502d5245512d3058384d32594e324e5a39355042514e51564338333944413252"></a>

#### SP\-REQ\-0X8M2YN2NZ95PBQNQVC839DA2R — Diagnose im englischen Monitor

normative\_force: Muss

Der Monitor macht Diagnose, betroffene Runner und nächste Prüfung für einen ausgewählten Batch auf Englisch erreichbar\. Eine Detailabfrage lädt keine Rohprotokolle und läuft nur bei Bedarf\. Auch fehlende, veraltete oder leere Befunde sind erkennbar\. Der Monitor verwendet dieselben Beispiele und konkreten Prüfbefehle wie die CLI\. Bei der Auswahl eines anderen Batches dürfen keine Beispiele des vorigen Auftrags stehen bleiben\.

artifact\_type: requirement

revision: 6

text\_direction: auto

<a id="artifact-53502d5345432d345a374539485130353234415336384543504458463139503738"></a>

## Konfiguration

<a id="artifact-53502d424c4f434b2d3337585a5736594d313946414541335147594e4d53424e5a4b56"></a>

| Parameter | Funktion | Ausgangswert / Vorgabe |
| --- | --- | --- |
| \[text\_direction=auto\] batch\_priority | \[text\_direction=auto\] Eigene Priorität des Batches, bei der Einreichung gesetzt und für diesen Auftrag live änderbar | \[text\_direction=auto\] ganze Zahl, Standard 0\. Größere Werte zuerst\. Bei gleicher höchster Priorität bleibt der aktive Batch im Fokus, sonst entscheidet die ursprüngliche Eingangsfolge\. \(SP\-01\.02 · SP\-01\.03 · SP\-01\.04\) |
| \[text\_direction=auto\] profiling\_enabled | \[text\_direction=auto\] Strukturierte Ablaufspur für Server und Runner | \[text\_direction=auto\] Standard 0 \(aus\)\. Die Änderung wirkt auch während laufender Versuche und erfasst ausschließlich Betriebsmetadaten \(SP\-17\.07\) |
| \[text\_direction=auto\] profiling\_run\_id | \[text\_direction=auto\] Kennung für die Zuordnung der Ablaufspur | \[text\_direction=auto\] Nur lesbar\. Vor dem ersten Start 0\. Bei jedem Wechsel von aus zu ein wird eine neue dauerhafte Kennung vergeben \(SP\-17\.07\) |
| \[text\_direction=auto\] pytest\_plugin\_autoload\_opt | \[text\_direction=auto\] Im geprüften Testprofil erforderliche Plugins explizit laden | \[text\_direction=auto\] bei unbekannter Verträglichkeit gelten die Plugin\-Einstellungen des Snapshots \(SP\-03\.10\) |
| \[text\_direction=auto\] cache\_aware\_assignment\_opt | \[text\_direction=auto\] Erwartete Kosten der Bereitstellung aus dem Disk\-Code\-Cache bei vergleichbaren Hostlaufzeiten als nachrangiges Auswahlkriterium verwenden | \[text\_direction=auto\] nur mit geeigneten Messwerten, nach Fokus, Eignung und Lernabdeckung \(SP\-10\.02 · SP\-10\.03\) |
| \[text\_direction=auto\] learning\_excess\_timeout | \[text\_direction=auto\] Toleranz über der gemessenen Referenzlaufzeit, bis ein zu langsamer Lernversuch abgebrochen wird | \[text\_direction=auto\] 30 Minuten als Standard, einstellbar in ganzen Minuten ab null \(SP\-09\.05\) |
| \[text\_direction=auto\] optimizer\_time\_budget | \[text\_direction=auto\] Rechenzeitbudget für lokale Verschiebungen und Tausche im Hintergrund | \[text\_direction=auto\] 10 ms je Hintergrundrunde als Standard, einstellbar\. Freie Worker starten sofort aus dem gültigen Plan \(SP\-10\.04\) |
| \[text\_direction=auto\] transfer\_concurrency\_limit | \[text\_direction=auto\] Maximale Zahl gleichzeitig ausstehender Ergebnisübertragungen mit Einzelbestätigung | \[text\_direction=auto\] Standard 4 gleichzeitige Übertragungen\. Konfigurierbar, Rückstau bei Erreichen der Grenze \(SP\-11\.01\) |
| \[text\_direction=auto\] prefetch\_enabled | \[text\_direction=auto\] Nur SSH\-Testblockübertragung während laufender Tests in einen getrennten Host\-RAM\-Puffer; Worker\-Bereitstellung und Python\-Preparation folgen erst nach Freigabe | \[text\_direction=auto\] ein \(verbindlich unterstützt\) \(SP\-05\) |
| \[text\_direction=auto\] prefetch\_host\_ram\_budget | \[text\_direction=auto\] Maximale Nutzbytes im Vorpuffer eines Hosts für den einen kommenden Block | \[text\_direction=auto\] 32 MiB je Host als konfigurierbarer Startwert\. Eine Absenkung wirkt sofort auf zu große Vorpuffer\. Das hostweite RAM\-Sicherheitslimit gilt zusätzlich \(SP\-05\.02\) |
| \[text\_direction=auto\] runner\_worker\_slots | \[text\_direction=auto\] Gleichzeitig nutzbare Slots pro Host; gemeinsames Limit für alle Batch\- und Versuchstypen | \[text\_direction=auto\] Dauerlimit je Host, während einer exklusiven Kalibrierung zeitweilig der zulässige Kandidat \(SP\-02\.05\) |
| \[text\_direction=auto\] runner\_min\_free\_disk\_space | \[text\_direction=auto\] Untergrenze freien Speicherplatzes auf dem Dateisystem der Arbeitsverzeichnisse vor neuen Starts | \[text\_direction=auto\] je Runner konfigurierbar, z\. B\. 10 GB \(SP\-07\.06\) |
| \[text\_direction=auto\] calibration\_worker\_counts | \[text\_direction=auto\] Bei manueller Kalibrierung zu testende Workerzahlen | \[text\_direction=auto\] vom Benutzer übergebene zulässige Kandidaten, auch oberhalb des aktuellen Dauerlimits \(SP\-14\.01\) |
| \[text\_direction=auto\] calibration\_test\_list | \[text\_direction=auto\] Bei manueller Kalibrierung für jeden Kandidaten identische Testliste | \[text\_direction=auto\] vom Benutzer übergebene Liste \(SP\-14\.01\) |
| \[text\_direction=auto\] pytest\_version\_range | \[text\_direction=auto\] Versionen, die der erste Pytest\-Adapter aktiv unterstützt; nicht unterstützte Versionen werden vor dem Start diagnostiziert | \[text\_direction=auto\] &gt;=9\.0\.0,&lt;10\.0\.0, Referenzversion 9\.2\.0 \(02\.12\.2026\) \(SP\-03\) |
| \[text\_direction=auto\] pytest\_python\_executable | \[text\_direction=auto\] Python\-Interpreter in der reproduzierbaren Testumgebung des jeweiligen Hosts | \[text\_direction=auto\] pro Host/Umgebung zu konfigurieren; Python &gt;=3\.10 \(SP\-03\.01\) |
| \[text\_direction=auto\] test\_block\_max\_tests | \[text\_direction=auto\] Maximale Zahl logisch getrennter Pytest\-Tests in einem Übertragungsblock | \[text\_direction=auto\] 32 Tests als konfigurierbarer Startwert \(SP\-04\.02\) |
| \[text\_direction=auto\] test\_block\_max\_bytes | \[text\_direction=auto\] Maximale Größe eines Blocks für die SSH\-Übertragung | \[text\_direction=auto\] 8 MiB als konfigurierbarer Startwert\. Beim Vorladen gilt zusätzlich das RAM\-Budget des Hosts \(SP\-04\.02\) |
| \[text\_direction=auto\] test\_block\_target\_duration | \[text\_direction=auto\] Zusätzlicher Zeitrichtwert für eine Transportlieferung | \[text\_direction=auto\] Optional in Millisekunden konfigurierbar\. Der Startwert 0 schaltet den Zeitrichtwert aus\. Ohne Vorgabe bemisst der Scheduler den Nachschub aus Restdauer und Zuteilungskosten \(SP\-04\.02 · SP\-10\.07\) |
| \[text\_direction=auto\] test\_block\_shared\_pytest\_session | \[text\_direction=auto\] Fortführung einer für den Batch, Snapshot und Umgebungsfingerprint freigegebenen Pytest\-Session über Transportblöcke | \[text\_direction=auto\] bei kompatibler Arbeit und früherem erwartetem Abschluss verwenden\. Einzelstarts und zwingende gemeinsame Gruppen behalten ihre Freigabegrenzen \(SP\-03\.08 · SP\-01\.07\) |
| \[text\_direction=auto\] bundle\_max\_tests | \[text\_direction=auto\] Maximale Zahl pro automatischem Pytest\-Aufruf | \[text\_direction=auto\] 1 bis 1\.000, Standard 1\.000\. 1 deaktiviert automatische Bündel\. \(SP\-15\.24\) |
| \[text\_direction=auto\] bundle\_target\_seconds | \[text\_direction=auto\] Richtwert der reinen Testlaufzeit pro automatischem Aufruf | \[text\_direction=auto\] Positive Dauer in Sekunden, Standard 30\. Kein Test\-Timeout\. \(SP\-15\.24\) |

text\_direction: auto

<a id="artifact-53502d424c4f434b2d315656593141325045374a465a354241303647594b35544a3739"></a>

Zwei Obergrenzen gelten unabhängig von der Anzahl der Worker\-Slots\. Ein Host hat höchstens einen kommenden Prefetch\-Block\. Für den letzten offenen Test eines Batches erlaubt jeder andere geeignete Zielhost höchstens eine zusätzliche Beschleunigungskopie\. \(SP\-05 · SP\-12\)

text\_direction: auto

<a id="artifact-53502d5345432d32414b423139544338384646514a475a5033574e4244525a5744"></a>

## Akzeptanzkriterien und Testszenarien

text\_direction: auto

<a id="artifact-53502d424c4f434b2d37385a3530344141344246384147544458453154465457353545"></a>

1. Für N geeignete freie Hosts und N aufeinanderfolgende Batches mit derselben nachgewiesenen Test\-ID liefert jeder Batch genau einen Erstlauf und sein eigenes Ergebnis\. Ohne Kopienvorteil, Fehler oder Zeitabbruch liegen danach N echte Hostmessungen vor\. Die Produktabnahme verwendet drei reale Hosts und drei Batches\. Ein vierter Batch nutzt die Historie und startet einmal\. Der Scheduler\-Test spielt denselben Ablauf separat mit fünf simulierten Hosts durch\. Bei zwei überlappenden Batches bevorzugen die Erstläufe unterschiedliche geeignete unvermessene Hosts, soweit parallele Ausführung sicher ist\. Halte den Erstlauf auf einem Host an einem Prüfpunkt an, während ein zweiter geeigneter Host frei ist\. Zähle für denselben Test alle tatsächlichen Starts bis zum Batchende\. Bei ausgeschlossenen Kopien, Fehlern und Zeitabbrüchen bleibt es je Batch bei einem Start, auch wenn am Ende weitere Hostmessungen fehlen\.
2. Ein Runner darf reguläre Tests starten, während der Erstlauf eines anderen Tests zur Messung auf einem anderen Runner noch läuft\. Die Lernphase blockiert den Batch nicht global\. Reserviert Batch A für den Erstlauf von T den ungemessenen H2, wählt ein ebenfalls zugelassener Batch B für seinen eigenen Erstlauf von T bei sonst gleicher Eignung den ebenfalls ungemessenen freien H3\. A und B haben getrennte Versuchs\- und Ergebniskennungen\. Ein vollständiges Ergebnis auf H2 ergänzt die gemeinsame Historie\. B bleibt bis zu seinem eigenen Ergebnis offen\. Während H2 und H3 messen, startet auf H1 ein anderer bereiter regulärer Test des auf diesem Slot zugelassenen Batches\.
3. Liegt für einen Test eine gültige Referenzmessung von 120 Minuten vor, bricht der Scheduler den langsamen Lernversuch bei 30 Minuten Toleranz nach 150 Minuten ab, sofern das aktuelle Batch\-Ergebnis gesichert oder ein sicherer Ersatzweg verfügbar ist\. Ein einziger anderer Test mit gemessenen Laufzeiten von 10 Minuten auf dem Referenzrunner und 20 Minuten auf dem Zielrunner ergibt Faktor 2 und die Schätzung 240 Minuten mit Status <code>estimated</code>\. Bei einem Faktor von 1 bleibt die Schätzung bei den bereits verstrichenen 150 Minuten\. Drei Vergleichstests mit je 10 Sekunden auf dem Referenzrunner und 10, 20 und 90 Sekunden auf dem Zielrunner ergeben aus 1, 2 und 9 den Faktor 4\. Liegen für den ersten Test auf dem Zielrunner stattdessen zwei vollständige Läufe mit 8 und 12 Sekunden vor, zählt nur die jüngste Zeit von 12 Sekunden\. Sein Beitrag beträgt 1,2 und der Hostfaktor \(1,2 \+ 2 \+ 9\) / 3\. Nach Bestätigung des Abbruchstatus und abgeschlossener Bereinigung wird der Worker frei\. Ändere während des Lernversuchs die Python\-Umgebung des vorgesehenen Ersatzrunners\. Ohne weiteren geeigneten Runner läuft der ursprüngliche Versuch bis zu seinem Ergebnis\. Mit einem weiteren passend vermessenen Runner startet der Ersatz nach bestätigt abgeschlossenem Cleanup dort genau einmal\. Historie und Laufnachweis nennen den tatsächlich verwendeten Referenzrunner\. Warte in einer getrennten Gegenprobe während der Eignungsprüfung auf eine dringende Einreichung\. Der geprüfte Slot bleibt bis zum tatsächlichen Ende der Prüfung belegt\. Danach erhält die dringende Einreichung den Slot und beide Batches liefern ihr Ergebnis\. In einer weiteren Gegenprobe schließt der Batch eine Wiederholung aus und der ursprüngliche Versuch läuft weiter\. Im Gegenfall liegt nur eine historische Referenz vor und dieser Versuch ist die einzige sichere Möglichkeit für das aktuelle Batch\-Ergebnis\. Er läuft über die Schwelle hinaus weiter\. Eine getrennte Gegenprobe verwendet zwei andere Vergleichstests mit unterschiedlichen Referenzzeiten\. Test A braucht 10 s auf dem Referenzrunner und 20 s auf dem Zielrunner, Test B entsprechend 100 s und 100 s\. Die beiden Quotienten 2 und 1 ergeben gleichgewichtet den Hostfaktor 1,5\. Für die Referenz von 120 Minuten und bereits verstrichene 150 Minuten beträgt die Schätzung 180 Minuten\. Prüfe die Abbruchentscheidung unmittelbar vor und genau an der Schwelle bei gemessener Referenz und sicherem Ersatzweg\. Entferne anschließend alle gültigen Vergleichspaare, lasse jedoch eine Messung mit jüngster gültiger Referenzzeit null stehen\. Bei weiterhin sicherem Abbruch bleibt die verstrichene Zeit als Untergrenze ohne Hostfaktor erhalten\. Eine vollständige Zielmessung von null bei positiver Referenzzeit liefert den gültigen Faktor null und eine Schätzung in Höhe der Untergrenze\. Mit einem gültigen Paar sind Schätzwert, Referenzhost, Stichprobe und Untergrenze einzeln nachvollziehbar\.
4. Nach einem zulässigen Abbruch ohne gemeinsamen vollständig gemessenen Vergleichstest bleibt nur die verstrichene Laufzeit als Untergrenze mit Status <code>incomplete/censored</code>\. Dasselbe gilt, wenn alle Kandidaten lediglich geschätzt, unvollständig, verschiedenen Laufzeitschlüsseln zugeordnet oder wegen einer jüngsten gültigen Referenzlaufzeit von null nicht teilbar sind\. Prüfe bei einer gemessenen schnellen Referenz von 120 Minuten und dem Standardzuschlag von 30 Minuten die Zeitpunkte 149 Minuten 59 Sekunden und 150 Minuten\. Erst am zweiten Zeitpunkt kommt der kontrollierte Abbruch in Betracht\. Ein dauerhaftes Ergebnis eines früheren Batches allein sichert den aktuellen Batch nicht ab\. Ohne eigenen dauerhaften Abschluss oder konkreten, vom Adapter erlaubten Ersatz läuft der Versuch bei erreichter Schwelle weiter\. Bei zulässigem Abbruch ergeben null gültige Vergleichsquotienten nur die beobachtete Untergrenze\. Ein gültiger Quotient erlaubt die Schätzung samt Herkunft\. Ersetzt eine Vollmessung die Schätzung, bleiben Referenz, Faktor, Stichprobe und Untergrenze nachvollziehbar\.
5. Eine optimierte Zuordnung muss in dem Beispiel A=\(8,9\), B=\(7,100\), C=\(7,100\) Minuten auf zwei Hosts die 14\-Minuten\-Lösung \(A auf Host 2; B und C auf Host 1\) finden können, statt alle drei Tests 22 Minuten auf Host 1 laufen zu lassen\. Verwende je einen anfangs freien Slot und setze die übrigen Kosten im Planungsbeispiel auf null\. Zähle alle acht Hostzuordnungen unabhängig auf\. Prüfe am ausgegebenen Plan die eindeutige optimale Zuordnung mit einem spätesten Abschluss nach 14 Minuten\. Die Belegung aller Tests auf Host 1 ergibt 22 Minuten\. Ergänze einen getrennten Cache\-Vergleich mit acht Minuten Ausführungszeit auf beiden Hosts\. Die für diese Probe angesetzten Transferkosten betragen null Minuten bei vorhandenem Objekt und vier bei fehlendem Objekt\. Tausche die Cachebelegung bei gleichen übrigen Bedingungen und weise die Kosten je Host getrennt aus\. Soweit der Planer Cachekosten zur Wahl heranzieht, muss die erklärte Auswahl zu den angesetzten Kosten passen\. Prüfe getrennt einen ungeeigneten warmen Host, eine bindende Lernzuteilung zum kalten Host und einen Batch ohne Startrecht\. Ein Cachetreffer hebt keine dieser Grenzen auf\.
6. Enden viele kurze Tests gleichzeitig, belegt der Scheduler freie geeignete Slots aus der gültigen Ready\-Queue\. Beim Erreichen des Übertragungslimits wird echter Rückstau sichtbar\. Jeder Versuch wird einzeln bestätigt, sobald seine Pflichtdaten dauerhaft gespeichert sind\. Setze das Transferlimit auf zwei, halte zwei tatsächlich begonnene Lieferungen auf und melde weitere fertige Versuche\. Beobachte zwei laufende Transfers, wartende geschützte Daten und weiterhin bediente unabhängige freie Slots\. Gib genau eine Lieferung frei\. Erst dann darf eine wartende Lieferung bis zum Limit nachrücken\. Weise das Einzel\-ACK jedes vollständig gesicherten Versuchs anhand seiner eigenen Kennung nach\.
7. Geänderte Testlaufzeiten, Worker\-Limits oder Warteschlangen aktualisieren den Restplan und die ETA\. Bei einem gesunden laufenden Versuch kann eine günstigere Prognose auf einem anderen Host ausschließlich die Regel für den letzten offenen Test auslösen\. Ist bei fehlender zulässiger Kapazität keine Restdauer bestimmbar, liefern die Zeitfelder null und die Anzeige nennt den Grund\. Nach Rückkehr eines geeigneten Slots und bei vorhandenen Laufzeitdaten erscheinen Uhrzeit und Restdauer wieder\. Um 14:58 Uhr hat Batch A noch 12 Minuten bis zur Übernahme des letzten Ergebnisses samt Pflichtartefakt\. Weitere drei Minuten Cleanup dieses Slots erscheinen als Nachlauf\. In der bereits erreichten Endphase kann ein anderer geeigneter Slot Batch B sofort bedienen\. Bei vier Minuten bis zu dessen eigener dauerhafter Übernahme lauten die Prognosen für A 15:10 Uhr und für B 15:02 Uhr\. Prüfe erneut nach einer Änderung der verfügbaren Slots\. Solange vorrangige startbare Arbeit von A den Slot beansprucht und B noch keinen Versuch begonnen hat, darf die Neuberechnung keinen laufenden Versuch für B ansetzen\. Vergleiche bei gleicher Eignung zwei zulässige Restpläne mit versetzter Rücklieferung\. Ein früheres Ende des Testkörpers kann zum späteren letzten Pflicht\-ACK führen\. Bestimme Enduhrzeit und Restdauer je Batch aus dem gewählten Plan und der vorgegebenen Serverzeit\.
8. Gemessene, geschätzte und nur teilweise beobachtete Laufzeiten dürfen in Datenbank, API und TUI nicht verwechselt werden\. Bei vorgegebener Zeit 14:58 Uhr und prognostizierten 12 Minuten Restdauer zeigt der Monitor sowohl mit einem als auch mit vielen passenden Messwerten „Estimated finish 15:10“ und „12 min remaining“\. Es erscheint genau eine Enduhrzeit ohne Spanne\. Fehlt bei unbekannter Wartezeit eine ETA, bleiben beide Zeitfelder leer und der Monitor nennt den Wartegrund\. Gib einem echten Messwert, einem Schätzwert und der Untergrenze eines abgebrochenen Versuchs denselben Zahlenwert\. Vergleiche die Qualitätskennzeichnung in Datenbank, API und TUI\. Der gespeicherte Schätzwert verweist auf Referenzrunner, Referenzwert, Hostfaktor, Stichprobe und Untergrenze\. Die Untergrenze gilt weiterhin als Teilbeobachtung\. Nach einer zwischenzeitlich unbestimmbaren Wartezeit müssen Uhrzeit und Restdauer des betroffenen Batches gemeinsam verschwinden und bei wieder bestimmbarer Prognose gemeinsam wieder erscheinen\. Verwende zwei gemeinsame Vergleichstests\. Für den ersten betragen die jüngsten gültigen Laufzeiten auf Referenz\- und Zielrunner 2 und 4, für den zweiten 8 und 4\. Auch bei verschieden vielen Wiederholungen ist der Faktor 1,25\. Eine Referenzzeit von 8 ergibt 10, bei bereits verstrichenen 12 liegt die Schätzung bei 12\. Ändere den Codestand bei unverändertem Laufzeitschlüssel und vergleichbarer Umgebung\. Eine neuere gültige Messung desselben Runners ersetzt für die Planung die ältere\. Die getrennten Ausführungsnachweise bleiben erhalten\. Messungen einer inkompatiblen Leistungs\- oder Umgebungsreihe gehen nicht in die Rechnung ein\. Prüfe je Versuch Batch, Test\-ID, Runner, Zweck und Herkunft der Schätzung\. Erzeuge innerhalb einer gemeinsamen Sitzung negative, nicht endliche und zu große Phasendauern\. Prüfe für jeden betroffenen Test den vollständigen Ausgang und incomplete/censored\. Kein solcher Messwert ersetzt die jüngste gültige Laufzeit\. Nachfolgende reguläre Tests liefern weiterhin gültige Messungen\.
9. Reguläre Versuche, gleichzeitige Messungen verschiedener Testaufträge, Beschleunigungskopien und auslaufende Arbeit zählen gegen die wirklichen Slot\- und Ressourcenlimits\. Mehrere freie Slots desselben Zielhosts erlauben für den letzten Test dieses Batches insgesamt nur eine Beschleunigungskopie\. Senke das bestätigte Hostlimit außerhalb einer Kalibrierung bei drei belegten Slots von drei auf zwei\. Halte nach dem Testende eines Versuchs zunächst dessen Pflichtübertragung und danach das Cleanup auf\. Vor der tatsächlichen Freigabe und auch bei genau zwei belegten Slots darf kein zusätzlicher Slot belegt werden\. Erst bei einem belegten Slot kann ein wartender geeigneter Versuch einen zweiten belegen\. Erhöhe das Limit bei verfügbarem RAM und Diskplatz und prüfe eine neue Zuteilung ohne Dienstneustart\. Die Spur weist die bestehenden Belegungen über alle Batches aus\. Prüfe nach dem Abbruch einer Kalibrierung und dem Abgleich eines verwaisten Startrechts die Rückkehr zum Dauerlimit ohne fünften regulären Start\.
10. Mit einer Testliste und Workerzahlen <code>4, 6, 8</code> führt die manuelle Kalibrierung jeden Test für jeden Kandidaten vollständig aus, vergleicht die gemessenen Batchdauern und speichert die beste zulässige Workerzahl, ohne reguläre Batch\-Workerzahlen automatisch nachzuregeln\. Starte die Reihe über calibration run und lies zu ihrer ID Host, Snapshot, Eingabeliste, Umgebung, Kandidatenergebnisse und wirksames Limit aus\. Nutze vollständige Testauswahlen und kontrollierte Gesamtzeiten\. Bei 32 s für vier und 24 s für sechs Worker ist ein fehlgeschlagener Acht\-Worker\-Lauf mit 16 s ausgeschlossen\. Bei exaktem Gleichstand von vier und sechs gewinnt vier\. Bei nur gleich gerundeten Anzeigewerten entscheidet die kürzere tatsächlich gemessene Dauer\. Ein unvollständiger Lauf oder ein Lauf mit geändertem Testsatz oder unvergleichbarem Cachezustand kann nicht gewinnen\. Sind alle Kandidaten ungültig, bleiben Diagnose und bisheriges Dauerlimit sichtbar\. Ein regulärer anschließender Batch lässt das bestätigte Dauerlimit bestehen\. Prüfe in einem separaten Lauf die Anzeige der aktiven Reihe und den geordneten Abbruch über dieselbe Kalibrier\-ID gemäß AK\-97\.
11. Auch auf einem Host mit speicherbasiertem System\-Temp liegen die schreibbaren Testpfade auf Disk\. Temporärdateien von Python, Pytest und Kindprozessen bleiben im isolierten Arbeitsbereich des Versuchs\. Bei ausreichend freiem Platz schreibt ein Test dort erfolgreich eine Datei, die größer als <code>test_block_max_bytes</code> ist\. Ermittle die tatsächlich genutzten Pfade am Testprozess und an einem Kindprozess\. Prüfe Arbeitsverzeichnis, temporäre Datei, Test\-Home und schreibbaren Cache anhand der zugehörigen Belegung und des Dateisystems\. Schreibe bei kleinem Transportlimit eine größere private Datei\. Ihr vollständiger Inhalt ist vor dem Einzel\-ACK lesbar\.
12. Meldet das Dateisystem des Arbeitsbereichs beim Schreiben tatsächlich Platzmangel \(<code>ENOSPC</code>\), erfasst der Runner Versuchs\-ID, Phase und Fehler\. Er schützt ausstehende Pflichtdaten bis zur dauerhaften Bestätigung\. Der Slot wird erst nach den Einzelbestätigungen aller gestarteten Versuche dieser Belegung und geprüfter Bereinigung frei\. Bei einem sicher wiederholbaren Test setzt eine neue Zuteilung ausreichend verfügbaren Platz voraus\. Unterscheide drei Beobachtungen\. Unter der eingestellten Startschwelle erhält ein neuer Versuch einen Wartegrund\. Ein bereits laufender Versuch mit erfolgreichem Schreibzugriff behält seinen Status\. Erst der fehlgeschlagene Zugriff liefert ENOSPC mit Versuchs\-ID und Phase\. Prüfe bei der Bereinigung die älteste löschbare Umgebung zuerst und miss nach jeder Löschung erneut\. Ein aktiver Bereich und eine ausstehende Pflichtlieferung bleiben erhalten\. Stelle genau die konfigurierte Schwelle wieder her und vergleiche einen sicher wiederholbaren und einen vom Adapter für Wiederholung gesperrten Versuch\.
13. Nach dauerhafter Bestätigung seines Ergebnisses oder Abbruchstatus und geprüfter Bereinigung sind die ausschließlich diesem Versuch zugehörigen temporären Dateien, Caches, Verzeichnisse und Schreibschichten entfernt\. Verifizierte Disk\-Snapshots, gezielt freigegebene <code>.pyc</code> aus dem Snapshot und geprüfte Python\-Umgebungen bleiben für weitere Versuche verfügbar\. Halte den zweiten Test einer ausdrücklich eingereichten Gruppe an, während der Server den ersten dauerhaft bestätigt\. Prüfe auf dem Runner, dass dessen private Ausgaben und Artefaktverzeichnis nach dem Einzel\-ACK entfernt sind und der Slot belegt bleibt\. Lass erst danach den zweiten Test bedingt eine Datei aus dem gemeinsamen Arbeitsverzeichnis lesen\. Sie bleibt bis zum Gruppenende verfügbar, auch nach einem Neustart des Steuerungsservers\. Nach Abschluss und geprüfter Bereinigung ist der Slot frei\. Reiche schreibende Tests ohne Gruppenvorgabe ein und prüfe ihre getrennten Arbeitsverzeichnisse\. Prüfe getrennt einen fehlgeschlagenen Bereinigungsschritt\. Der Worker meldet cleanup\_failed und bleibt für den nächsten Versuch gesperrt, bis eine geprüfte Wiederherstellung vorliegt\.
14. Ein auf Disk ausgeführter Test, der viele Dateien schreibt, hinterlässt nach Abschluss keinen persistierten Test\-Arbeitsbereich; 100 solcher Tests dürfen den Datenträger nicht mit Testresten zunehmend füllen\. Der nächste unabhängige Test sieht keine privaten Schreibdaten des vorherigen Versuchs\. Verwende für alle 100 unabhängigen Versuche dieselben privaten Dateinamen mit unterschiedlichen Inhalten\. Prüfe jeweils den frischen Startzustand und nach dem letzten bestätigten Cleanup die Zahl verwaister Versuchsverzeichnisse\. Bestätigte Cacheobjekte werden separat gezählt\.
15. Bei Unterprozess\-Resten, Cleanup\-Fehler, Runner\-Absturz oder Wiederanlauf werden ShardPacer\-eigene verwaiste Bereiche sicher erkannt und entfernt\. Bei fehlendem Nachweis vollständiger Rücksetzung bleibt der betreffende Worker gesperrt und der Zustand <code>cleanup_failed</code> ist sichtbar\. Nach bestätigter Freigabe von A wird derselbe Slot B zugeteilt\. Eine doppelte Freigabemeldung für A nach Wiederanlauf lässt B belegt und löst keinen weiteren Start aus\. Unterbrich den Runner bei einem noch lebenden Kindprozess und halte einen zweiten Worker frei\. Nach dem Wiederanlauf bleiben der zugeordnete Arbeitsbereich und die ausstehende Lieferung bis zum Prozessende und ACK erhalten\. Erzwinge danach eine fehlgeschlagene Rücksetzung\. Server und Monitor zeigen cleanup\_failed für genau den betroffenen Worker, der zweite bleibt nutzbar\. Erst eine nachgewiesene erfolgreiche Rücksetzung erlaubt die nächste Belegung\. Unterbrich den Schreiber nach der lokalen Ergebnissicherung und vor dem Commit\. Auch nach einem Neustart des Servers darf die Wiederzustellung weder einen neuen Prozess starten noch einen fremden Slot freigeben\.
16. Ein Test versucht, außerhalb seiner isolierten Testumgebung eine Host\-Datei zu ändern\. ShardPacer verhindert den Schreibzugriff oder führt den Test nur in einer nachweisbar rücksetzbaren isolierten Umgebung aus; eine fremde Host\-Datei darf durch Cleanup nicht gelöscht werden\. Verwende zwei gleichzeitige Versuche mit getrennt erkennbaren Daten in Arbeitsverzeichnis, Temp, Home, Cache, Artefakt\- und Konfigurationspfad\. Verfolge auch die Schreibziele eines Kindprozesses\. Halte den zweiten Versuch für den Bestandsvergleich an einer Beobachtungsmarke\. Bei nachgewiesener Rücksetzung müssen die dafür deklarierten dauerhaften Pfade nach dem Versuch ebenfalls ihren Ausgangszustand haben\. Nach der geprüften Bereinigung des ersten Versuchs stimmen Bestand und Inhalt des zweiten Versuchs und einer fremden Kontrolldatei mit dem Ausgangszustand überein\. Fehlt für den betroffenen Auftrag der Nachweis wirksamer Isolation oder sicherer Rücksetzung, beobachte vor jedem Prozessstart den Eignungsgrund und null Starts auf diesem Slot\. Prüfe bei einer unterstützten Resolver\-Verknüpfung im isolierten Prozess die Lesbarkeit der Zieldatei und deren schreibgeschützte Einbindung\. Host\-Dienst\-Sockets bleiben unzugänglich\.
17. Testergebnisse und Laufzeiten sind nach bestätigter zentraler Speicherung auch dann verfügbar, wenn auf dem Runner sämtliche testbezogenen Dateien und temporären Übertragungspuffer entfernt wurden\. Entferne nach dem Einzel\-ACK ausschließlich die versuchseigenen Daten des Runners und starte den Dienst neu\. Rufe über die CLI Ergebnis, Versuch, Log, Laufzeit und Pflichtartefakt vom Steuerungsserver ab\. Vergleiche die vollständigen Artefaktbytes sowie Batch, Snapshot, Test, Versuch, Host, Worker und Versuchszweck mit der ursprünglichen Ausführung\. Bei einem Abbruch bleiben Grund und beobachtete Phasenzeiten abrufbar\. Bei gleicher Test\-ID in einem zweiten Batch bleiben dessen abweichendes Ergebnis und Laufzeit separat\. Ein abgebrochener Versuch mit gleichem Zeitwert bleibt als Untergrenze gekennzeichnet\.
18. Ergebnisse, Messwerte, Logs und Pflichtartefakte werden aus dem isolierten Arbeitsbereich mit begrenzten Puffern übertragen\. Nach Verbindungsabbruch kann der Runner unbestätigte Daten unter derselben Versuchs\-ID erneut liefern\. Das Löschen des Arbeitsbereichs setzt das dauerhafte Server\-ACK voraus\. Nach verlorenem ACK erhält eine inhaltsgleiche Wiederholung die Bestätigung der ursprünglichen Speicherung\. Eine abweichende Pflichtdatei unter derselben Versuchs\-ID ergibt einen Konflikt\. Es gibt dafür kein Erfolgs\-ACK\. Gespeichertes Ergebnis, Artefakthash und Anzahl der logischen Abschlüsse bleiben gleich\. Sende nach dem Neustart in einer eigenen Gegenprobe dieselbe Versuchs\-ID mit denselben Pflichtdateien, jedoch mit einem abweichenden fachlichen Ausgang\. Das ergibt ebenfalls einen Konflikt\. Die ursprüngliche inhaltsgleiche Lieferung erhält weiterhin ihr ACK\. Vergleiche die dauerhaft gespeicherten Ergebnis\- und Artefaktbindungen und den logischen Abschlusszähler vor und nach beiden Konfliktarten\. Beim Wiederverbinden muss der Runner seine Belegung abgleichen\. Halte nach dem ACK einen zugehörigen Kindprozess aktiv und weise nach, dass sein Arbeitsbereich bis zum bestätigten Prozessende geschützt bleibt\. Unterbrich zuerst vor dem dauerhaften Commit und dann nach dem Commit vor Ankunft des ACK\. Prüfe mit einer zweiten Datenbankverbindung die gespeicherte Zuordnung samt lesbaren Pflichtbytes\. Unvollständige und gleich lange beschädigte Daten erhalten kein ACK\. Bei identischer Wiederzustellung gibt es genau eine dauerhafte Zuordnung mit der erwarteten Prüfsumme\.
19. Ein fehlerhaftes Archiv mit Pfadbestandteilen wie <code>../</code> oder auf außen liegende Pfade verweisenden Symlinks darf beim Streaming\-Entpacken keine Host\-Dateien außerhalb der isolierten Testumgebung überschreiben\. Prüfe beim gültigen Strom die Zielbytes im zugeteilten Arbeitsbereich\. Prüfe getrennt ein unzulässiges Arbeitsziel, ein außerhalb liegendes Archivziel und ein über einen vorhandenen Verweis nach außen aufgelöstes Ziel\. Vergleiche den Außenbestand vor und nach jedem Fall nach Dateinamen und Inhalt\. Es entstehen dort weder neue Dateien noch Änderungen an vorhandenen Dateien\.
20. Auf einem kompatiblen Runner kann ShardPacer mit Pytest 9\.x \(Mindestversion 9\.0\.0, Referenzversion 9\.2\.0\) einen einzeln ausgewählten Test ausführen\. Eine zu alte Pytest\-Version wird vorab verständlich abgelehnt; verwendete Python\- und Pytest\-Versionen werden gespeichert\. Führe dieselbe eindeutig parametrisierte Auswahl auf demselben Snapshot mit 9\.0\.0 und 9\.2\.0 aus\. Vergleiche Node\-ID, typisierten Parameter und tatsächlichen Fingerprint\. Prüfe mit vorgegebenen Versionsangaben auch 8\.4\.0 und 10\.0\.0\. Beide führen vor dem Teststart zu einer Diagnose mit unterstütztem Bereich\. Prüfe bei einer virtuellen Umgebung schon während der Ermittlung VIRTUAL\_ENV und den zuerst gefundenen Python\-Starter\. Starte Python über PATH im Test\. Prüfe den Interpreterpräfix und denselben String\-Hash bei Ermittlung, getrennten Sitzungen des Batches und Kindprozessen\. Der vor dem Start gesetzte Hash\-Startwert liegt im zulässigen Bereich und übersteht die Neuvergabe\.
21. Der Rust\-Scheduler funktioniert **ohne pytest\-xdist**\. Ein Test\-Repository mit mehreren pytest\-Dateien und parametrisierten Tests wird über Collection in einzelne Node\-IDs zerlegt und ohne konkurrierenden Python\-Verteilungsscheduler ausgeführt\. Vergleiche bei fehlendem xdist die tatsächlich ausgeführte Auswahl mit der direkten Collection einschließlich der Parameter\. Kontrolliere Prozessbaum und verantwortliche Startfreigaben\. Prüfe gesondert eine zwingend xdist\-spezifische Voraussetzung, die der Adapter nicht erfüllen kann\. Die Diagnose benennt sie und der Checkout bleibt unverändert\.
22. **Pytest\-Gruppe in einer oder mehreren Lieferungen\.** Im ersten Prüfaufbau passen Produktcode und 20 geeignete Pytest\-Tests einer Gruppe gemeinsam in die konfigurierten Transportgrenzen\. Übertrage sie in einem gemeinsamen manifestierten Block\. Der Zielhost empfängt benötigte gemeinsame unveränderliche Dateien nicht 20\-mal; trotzdem werden **20 einzelne Testidentitäten, Statusmeldungen und Laufzeitmessungen** erfasst\. Senke im zweiten Lauf die Testzahlgrenze auf acht\. Die 20 Einheiten verteilen sich auf mindestens drei manifestierte Lieferungen mit höchstens acht Einheiten je Lieferung\. Die zwingende Gruppe behält einen Pytest\-Aufruf\. Kontrolliere je Manifest Block\-ID, Codequelle, aufgelösten Snapshot, Umgebung, Adapter, Einheiten, Dateipfade, Inhaltsprüfsummen und Größen\. Ein bereits verifiziertes gemeinsames Objekt verursacht keine erneute Übertragung seiner Nutzbytes\. Ordne jeder Test\-ID ihre eigenen Phasendaten zu und erfasse gemeinsame Transportzeit getrennt\.
23. Ein Fehler innerhalb eines Blocks lässt die bereits dauerhaft übernommenen Einzelergebnisse bestehen\. Nach einem Verbindungsabbruch und Neuanschluss liefert der Runner unbestätigte Ergebnisse erneut unter derselben Versuchs\-ID\. Erst der Abgleich über laufende und abgeschlossene Arbeit kann für einen weiterhin offenen und sicher wiederholbaren Test einen neuen Versuch freigeben\. Brich die Verbindung nach dem dauerhaften Einzelabschluss von T1 ab und halte das ACK an den Runner zurück\. Die identische Wiederanlieferung ergibt dasselbe ACK für T1\. Solange der Runner eine frühere Freigabe für T2 noch annehmen könnte oder T2 läuft, bleibt T2 an den bisherigen Versuch gebunden\. Ist T2 nachweislich beendet und sein Ausgang unklar, vergleiche zwei Adapterfreigaben\. Nur bei sicherer Wiederholbarkeit und fehlendem logischem Ergebnis darf genau ein regulärer Neuversuch mit eigener ID starten\. Der bestätigte T1 wird in beiden Fällen nicht neu ausgeführt\. Vergleiche bei T1 und T2 die einzeln korrelierten Pytest\-Phasen, Ausgänge und Diagnoseverweise nach Wiederanschluss mit dem direkten Pytest\-Lauf\. Halte in einer eigenen Variante das letzte Einzel\-ACK und anschließend den Rücksetzungsnachweis der gemeinsamen Belegung zurück\. Die erste Bestätigung allein gibt den Slot in keiner dieser Situationen frei\. Prüfe mit dem echten Pytest\-Adapter den Standardfall und den gezielten Ausschluss einer ausgewählten Node\-ID\. Erhalte bei einer verpflichtenden Gruppe die Reihenfolge\. Prüfe getrennt, dass ein ausgeschlossenes oder bereits bestätigtes Gruppenmitglied keinen erneuten Start der Gruppe erlaubt\. Eine unterbrochene SSH\-Verbindung allein berechtigt auch bei Standardfreigabe zu keinem Doppelstart\.
24. Ein teilbarer Sammelblock überschreitet die konfigurierte Paketgröße\. Der Dispatcher bildet kleinere Blöcke, erhält unteilbare Fixture\-Verbünde und prüft den Platzbedarf der schreibbaren Arbeitsdateien getrennt von bereits vorhandenen Snapshot\-Objekten\. Setze die Testzahlgrenze auf vier und lasse einen zwingenden Verbund aus fünf Tests mit gemeinsamen Fixture\-Daten zu\. Jede Lieferung hält das Limit ein\. Der Verbund bleibt auf derselben Belegung ein zusammenhängender Aufruf\. Prüfe bei gleicher Testauswahl einmal mit bereits vorhandenem und einmal mit fehlendem Inhaltsobjekt den zusätzlichen Disk\-Bedarf\. Versuchseigene Schreibdaten benötigen in beiden Fällen realen Platz\.
25. Eine Pytest\-Gruppe mit gemeinsam benötigter <code>module</code>\-/<code>session</code>\-Fixture durchläuft auf demselben Slot den vereinbarten Aufbau und Abbau\. Ein erstes Einzel\-ACK gibt den Slot noch nicht frei\. Erst nach allen Einzelbestätigungen, Gruppenabbau und geprüftem Cleanup kann dort neue Arbeit starten\. Unabhängige Tests ohne Freigabe für eine gemeinsame Session laufen separat\. Kann ein zwingend unteilbarer Verbund auf dem Runner nicht sicher isoliert werden, meldet der Adapter die fehlende Eignung und startet dort kein Gruppenmitglied\. Ein gezielt fehlschlagender Fixture\-Abbau erzeugt denselben zugeordneten Fehler wie direkter Pytest und kein vorzeitig bestätigtes Erfolgsergebnis\. Vergleiche bei zwei Gruppenmitgliedern im direkten Pytest\-Aufruf die Berichte für Setup, Call und Teardown je Node\-ID\. Beobachte getrennt ein fehlendes Isolationsrecht vor Start, die fortbestehende Bindung eines schon begonnenen unteilbaren Verbunds bei einem Fokuswechsel und den ersten zulässigen Start nach seiner sicheren Grenze\. Halte Zeitpunkte von Fokuswechsel, Gruppengrenze, Cleanup und Slotfreigabe fest\. Ein im selben Block mitgelieferter unabhängiger alter Test erhält nach dem Wechsel keine neue Freigabe\. Gemeinsame Fixture\-Dateien bleiben bis zum vorgesehenen Abbau verfügbar, ausschließlich einem bestätigten Mitglied zugehörige Schreibdaten werden an dessen zulässiger Grenze geprüft bereinigt\. Der Adapter meldet die Rechte für Parallel\- und Wiederholungsausführung\. Bei untersagter Ausführung bleiben die entsprechenden Startzähler null\.
26. Die Messdaten unterscheiden nachweisbar **Block\-Paketierung, SSH\-Streaming, Entpacken, Pytest\-Start, Testphasen, Ergebnisübertragung und Bereinigung**\. Eine Block\-Gesamtdauer ersetzt keine individuelle Testlaufzeit\. Bei aktivierter Ablaufspur lassen sich überlappende Phasen an den zugehörigen Kennungen und monotonen lokalen Intervallen nachvollziehen\. Fokusereignisse tragen Priorität und Generationen\. Der Test prüft die Zeitdifferenz auf der Serveruhr und die Beschränkung auf Betriebsmetadaten\. Verfolge zwei zeitlich überlappende Pflichtversuche auf unterschiedlichen Runnern\. Ordne die Ereignisse über Batch\-, Snapshot\-, Test\-, Versuchs\-, Host\-, Worker\- und Block\-ID eindeutig der jeweiligen Ausführung zu, auch bei gleicher lokaler Workernummer\. Jeder lokale Messabschnitt hat beide Endpunkte in derselben gekennzeichneten Uhrdomäne\. Gleiche die auf der Serveruhr verstrichene Batchzeit mit dem letzten dauerhaften Pflicht\-ACK ab\. Ergänze einen einzelnen Transportblock mit zwei Testversuchen unterschiedlicher Dauer und unterschiedlichen Ausgangs\. Lies Vorladebeginn, fertigen Puffer, Nutzbytes und Pufferbelegung sowie die spätere Materialisierung, Python\-Vorbereitung und den Teststart aus der Spur\. Ordne Ergebnis, Zeit und gegebenenfalls Abbruchgrund jedem Versuch einzeln zu\. Die SSH\-Zeit des Blocks darf in keiner der beiden individuellen Testlaufzeiten als Testausführung erscheinen\. Starte außerdem einen Test bei ausgeschalteter Spur und halte seinen Call an einer Schranke\. Schalte die Spur ein, aus und erneut ein, bevor der Test weiterläuft\. Weise zwei verschiedene Messlaufkennungen und zwei Ausschnitte derselben lokalen Phase nach\. Der erste Ausschnitt ist an beiden Grenzen angeschnitten, der zweite am Anfang\. In der ausgeschalteten Zeit entsteht kein Spurereignis\. Ordne die drei Phasen des Pytest\-Berichts den vollständigen nativen Intervallen zu\. Vergleiche deren Summe in Nanosekunden exakt mit der regulären Laufzeit\. Lasse Pytest für den blockierten Call absichtlich null Sekunden melden\. Der Bericht behält die Null, die native Messung erfasst die vollständige Wartezeit\. Prüfe genau ein dauerhaft bestätigtes Pflichtresultat samt Artefakten\. Wiederholte gleichlautende Schaltbefehle behalten die Messlaufkennung bei\. Ersetze im laufenden Python\-Test das Modul time durch ein Modul ohne monotonic\_ns\. Der Adapter bestätigt den Test und misst die Dauer über die native monotone Uhr\.
27. Bei direkter Übertragung für eine neue Worker\-Belegung werden Arbeitsdateien aus dem SSH\-Strom unmittelbar im isolierten Disk\-Bereich bereitgestellt\. Beim Vorladen empfängt zuerst der Host\-RAM\-Puffer den Block\. In beiden Fällen belegt die Ablaufspur die Bereitstellung ohne zusätzliche vollständige Paketdatei auf Disk sowie die anschließende Python\-Vorbereitung\. Weise bei zwei Übertragungen zum selben Runner aus, welche authentifizierte Verbindung beide benutzt haben\. Vergleiche Inhaltsprüfsumme und Byteumfang nach stückweisem Empfang\. Halte den Verbraucher zwischen zwei Stücken an\. Beim Vorladen bleiben empfangene Bytes bis zur gültigen Übernahme im Hostpuffer\. Python\-Vorbereitung und Materialisierung für einen neuen Aufruf beginnen erst am zugeteilten bereinigten Slot\. Eine zulässig fortgeführte Session behält ihre bestehende Python\-Umgebung\. Beobachte bei beiden Transportwegen auch den Zwischenzustand auf Disk\.
28. Während auf einem Host alle Worker Tests ausführen und der Folgeblock eine neue Belegung benötigt, startet ShardPacer bei freiem Hostpuffer und ausreichendem Budget den SSH\-Prefetch des nächsten Testblocks **nur in den separaten Host\-RAM\-Puffer**\. Kein aktives Worker\-Dateisystem wird verändert, und kein Python\-Preparation\-Code wird ausgeführt\. Erst wenn ein Worker vollständig bereinigt und frei ist, wird der Block dort bereitgestellt und Python bereitet die Tests vor\. Ein erneuter vollständiger SSH\-Transfer ist dann nicht nötig; die Python\-Vorbereitungszeit bleibt bestehen\. Halte den Empfang eines Blocks bei belegten Workern an\. Eine zweite Verbindung desselben Hosts darf weder während des Empfangs noch zwischen vollständigem Empfang und Übergabe einen weiteren Vorpuffer belegen\. Ein zweiter Host mit eigenem freien Budget kann vorladen\. Prüfe getrennt den zu großen Block sowie die direkte Belieferung eines inzwischen zugeteilten Workers bei belegtem Vorpuffer\. Die Ergebnisübertragung eines laufenden Versuchs bleibt bedienbar\. Ändere das Budget bei einem laufenden Test und schalte in einer zweiten Probe das Vorladen aus\. Prüfe vor Freigabe des Tests den Vorpufferzustand und danach sein dauerhaft bestätigtes Einzelergebnis\.
29. Ist ein Prefetch für eine neue Worker\-Belegung abgeschlossen, werden bis zur Freigabe eines passenden Workers für diesen kommenden Block **keine neuen Python\-Importe, Fixtures oder Test\-Setup\-Schritte** gestartet\. Der Rust\-Runner verwaltet ausschließlich die Pufferbytes und das Manifest\. Erst nach Materialisierung im Testarbeitsbereich beginnt der Rust\-Adapter mit der Vorbereitung in der gebundenen Pytest\-Umgebung\. Halte den vollständigen Block vor der Zuteilung zurück und beobachte den für ihn vorgesehenen Worker\-Arbeitsbereich sowie Import, Fixture\-Setup und Testaufruf\. Auch ein freier Slot mit ausstehendem Cleanup reicht nicht\. Erst die bestätigte Zuteilung des passenden bereinigten Slots führt beim neuen Aufruf zu diesen Ereignissen\. Die vorgängige Collection zur Batchannahme und bereits laufende Versuche werden über ihre eigenen Kennungen getrennt\.
30. Zwei freie Übertragungskanäle oder mehrere belegte Worker eines Hosts können zusammen höchstens einen kommenden Block in Übertragung oder im Vorpuffer haben\. Ist der Puffer voll, greift Rückstau\. Halte den ersten Block während des Empfangs an\. Der zweite Kanal desselben Hosts kann keinen zweiten Vortransport beginnen\. Die Reservierung zählt bis zur Übergabe oder zum Verwerfen auch im Zustand „vollständig gepuffert“\. Auf einem zweiten Host ist eine eigene Reservierung möglich\. Weise bei vollem Puffer die weiterhin mögliche direkte Belieferung eines zugeteilten freien Workers und die Übertragung einer Ergebnisbestätigung nach\. Halte den Empfang eines für 24 MiB reservierten Blocks nach einem Teilstück an und senke das Budget auf 8 MiB\. Prüfe die Freigabe ohne weitere SSH\-Nutzbytes\. Ein fertig empfangener Block in genau der neuen Budgetgröße bleibt reserviert\. Schalte das Vorladen aus und prüfe seine Freigabe vor der Worker\-Übergabe\.
31. Bei Änderung der Host\-Zuordnung oder bei Crash darf ein veralteter, unvollständiger oder falschem Code\-Snapshot zugeordneter Block nicht ausgeführt werden\. Überflüssige Vorpuffer werden sicher gelöscht und die Änderungen in der ETA berücksichtigt\. Ändere gegenüber einem vollständigen Puffer jeweils nur Batch, Zielhost, Block, Snapshot, Fokusgeneration oder Plangeneration\. Halte den Codeinhalt beim Batch\- und Generationswechsel bytegleich\. Keiner dieser Puffer darf einen Teststart auslösen\. Ein unvollständiger Puffer und eine verspätete erneute Zustellung bleiben ebenfalls wirkungslos\. Eine anschließend aktuelle, vollständige Zuteilung startet genau einmal\. Bereits geprüfte Cacheobjekte und fremde Belegungen bleiben erhalten\.
32. Zwei Worker eines Hosts lesen denselben verifizierten Snapshot direkt aus dem gemeinsamen Disk\-Code\-Cache\. Beide schreiben in getrennte Disk\-Arbeitsbereiche\. Die referenzierten Quellen werden hostweit nur einmal bereitgestellt\. Lasse die beiden Worker gleichzeitig dieselbe Quellversion lesen und denselben relativen Ausgabepfad mit verschiedenen Inhalten im jeweiligen Arbeitsbereich beschreiben\. Vergleiche danach beide Ausgaben sowie die unveränderten Quellbytes mit dem Manifest\. Zähle für den zweiten Leser die zusätzlich übertragenen Inhaltsbytes\. Schreibe in zwei gleichzeitig laufenden Versuchen gleichnamige Dateien unter /tmp und /var/tmp\. Beide Pfade müssen ohne symbolische Links erreichbar und voneinander sowie zwischen den Versuchen unabhängig sein\. Prüfe im Prozess die Speicherart von /dev/shm und die Trennung vom temporären Disk\-Verzeichnis\. Schreibe unter /dev/shm und /run/systemd bei zwei parallelen Versuchen jeweils unter gleichem Namen unterschiedliche Werte\. Jeder Versuch darf nur eigene Werte sehen\. Eine Wiederholung beginnt ohne diese Dateien und hat keinen Zugriff auf den Systemdienst des Hosts\.
33. Sind auf demselben Host mehrere Repositorys und unterschiedliche Revisionen registriert, wird jede ausgewählte Test\-Node\-ID nachweislich mit ihrer korrekten Produkt\-/Testcode\-/Konfigurationsversion ausgeführt\. Ein vorhandener falscher Snapshot zählt niemals als Cache\-Treffer\. Prüfe erst dieselbe Quelle mit geändertem Hilfsmodul bei gleicher Node\-ID und dann eine zweite Quelle mit bytegleichem Manifest\. Beide erhalten ihre jeweils eigene Snapshotbindung\. Die identischen Objekte dürfen bereits vorliegen\. Eine angebotene vollständige Bindung der jeweils anderen Quelle oder Revision wird abgewiesen\.
34. Fehlt auf dem Datenträger Platz für einen neuen Snapshot, verdrängt der Runner ausschließlich ungenutzte, rekonstruierbare ShardPacer\-Objekte aus dem Code\-Cache\. Reicht der Platz danach weiterhin nicht aus, meldet er Rückstau\. Laufende Tests behalten Zugriff auf ihre Version\. Stelle zwei freigegebene, rekonstruierbare Cache\-Objekte mit bekannter letzter Nutzung bereit\. Die Verdrängung des älteren allein schafft ausreichend Platz\. Prüfe nach dem Aufräumen, dass das jüngere noch vorhanden ist und die Aufnahme fortgesetzt wird\. Halte aktive und reservierte Objekte als Kontrolle im Cache\. Reserviere während der Pflege ein zuvor freigegebenes Objekt vor dessen Entfernung und starte den Runner mit einem weiter benötigten Snapshot und einer verwendeten Umgebung neu\. Nach dem Abgleich liest der Verbraucher deren bekannte Bytes\. Die erneute Prüfung darf nur einen noch unbenutzten, rekonstruierbaren Kandidaten verdrängen\.
35. Nach konkurrierender Bereitstellung derselben Revision sehen beide Worker einen vollständigen, geprüften Snapshot\. Nach einem abgebrochenen Transfer akzeptiert der Runner nur Objekte, deren Manifest und Inhaltsprüfung gültig sind\. Unterbrich den schreibenden Prozess vor der atomaren Veröffentlichung, nachdem ein Teil der neuen Objekte schon vorliegt\. Ein paralleler Leser fordert genau den neuen Snapshot an\. Er darf zu keinem Zeitpunkt eine unvollständige oder gemischte Version verwenden\. Ein bereits laufender Versuch liest seinen bisherigen Snapshot weiter\. Nach Wiederanlauf und vollständiger Bereitstellung sehen beide Leser das korrekte Inhaltsmanifest und alle zugehörigen Bytes\.
36. Beim Wiederholen eines Tests verkürzt ein Treffer im persistenten Disk\-Code\-Cache die Bereitstellung\. Über SSH werden anhand des Manifests ausschließlich fehlende Inhaltsobjekte nachgefordert\. Vergleiche einen leeren Cache, den vollständig warmen identischen Stand und eine neue Revision mit genau einem geänderten Objekt\. Halte die tatsächlichen Nutzbytes und die Vorbereitungsdauer getrennt fest\. Der warme Lauf benötigt keine Objektbytes, die neue Revision nur die fehlenden\. Vergleiche die Vorbereitungsdauer in wiederholten gleich belasteten Kalt\-Warm\-Paaren\. Jeder Durchgang behält seine eigene Ausführung und Bestätigung\. Prüfe für neue und übernommene Snapshots, dass reguläre Dateien im Testprozess genau einen Verzeichniseintrag haben, gleiche Inhalte getrennte Dateien bleiben und Ausführungsrechte erhalten sind\. Ein warmer Start überträgt keinen unveränderten Dateiinhalt erneut\.
37. Nach dem Einzel\-ACK entfernt der Runner die Schreibdateien, Overlays und Transportreste des bestätigten Versuchs\. In einer freigegebenen gemeinsamen Session bleibt der benötigte Fixture\-Zustand bis zum sicheren Gruppenabbau verfügbar\. Ein gültiger Vorpuffer für den Folgeblock und aktive schreibgeschützte Snapshots bleiben verwendbar\. Bei niedrigem Disk\-Freiraum löscht die Cache\-Pflege ausschließlich ungenutzte, rekonstruierbare ShardPacer\-Objekte\. Eine fremde Datei bleibt unverändert\. Reserviere zusätzlich einen Snapshot samt vorbereiteter Umgebung für einen noch nicht gestarteten Versuch\. Starte den Runner neu und löse bei fortbestehender Reservierung die Cache\-Pflege aus\. Prüfe den Inhaltsdigest der reservierten Objekte und die Benutzbarkeit der Umgebung beim späteren Start\. Ein ungenutztes, rekonstruierbares Kontrollobjekt darf bei Platzbedarf weichen\.
38. Der Monitor zeigt je Host den freien Platz auf dem Datenträger, die Belegung des Disk\-Code\-Caches, Treffer und Misses, eingesparte SSH\-Bytes, Verdrängungen und gepinnte Versionen\. Für Snapshot\-Bytecode, SSH\-Vorpuffer und temporäre Disk\-Arbeitsbereiche sind die jeweils zugehörigen Werte unterscheidbar\. Erzeuge auf einem Host erst einen kalten und dann einen warmen Snapshot, anschließend einen neuen Hilfsmodulstand\. Vergleiche die Zählerdifferenzen mit den bekannten Objektnutzbytes\. Verändere getrennt Snapshot\-Bytecode, RAM\-Vorpuffer, Arbeitsbereich und noch unbestätigten Rücktransfer\. Jede Anzeige folgt ihrer Quelle\. Ein zweiter Host mit unverändertem Bestand behält seine hostbezogenen Zähler\. Vergleiche bei einer externen Schreibsperre die Datenbankanzeige mit dem tatsächlichen Rückstau\. Wartezeit und Wiederholungszähler steigen, die Pause ist ab einer Sekunde sichtbar und endet nach Entsperrung\. Prüfe die logischen Größen von Objekten und Snapshot\-Ansichten getrennt von den über SSH übertragenen Bytes\. Die Slotzahl vervielfacht die Größe der gemeinsam genutzten Ansicht nicht\.
39. Hostweiter Speicherdruck durch Testprozesse und SSH\-Vorpuffer bremst weitere Starts\. Sinkt der freie Platz während eines laufenden Versuchs unter <code>runner_min_free_disk_space</code>, kann der Versuch weiter schreiben\. Bleibt der freie Platz nach der Bereinigung unter der Schwelle, warten neue Starts und der Monitor zeigt den Grund\. Stelle den Mindestfreiraum auf 10 GB und halte alle übrigen Startbedingungen erfüllt\. Prüfe bei einem bekannten Freiwert knapp unter der konfigurierten Schwelle den sichtbaren Rückstau\. Aktive Schreibbereiche und eine unbestätigte Pflichtlieferung bleiben erhalten\. Stelle genau den konfigurierten Mindestfreiraum wieder her\. Ein wartender geeigneter Test kann jetzt starten\. Führe die Kontrolle auf dem Dateisystem der Arbeitsverzeichnisse aus\. Halte die Startschwelle und die Paketgrenze in getrennten Proben fest\. Im ersten Fall schafft das älteste entbehrliche Cache\-Objekt gerade genug Platz\. Die erneute Freiraummessung verhindert eine weitere Löschung\. Im zweiten Fall ist der Start zulässig, zwei unabhängige Nutzlasten passen jeweils einzeln in den für die Lieferung verfügbaren Platz, gemeinsam überschreiten sie ihn\. Prüfe die Bytezahl jeder tatsächlichen Lieferung bei ausreichend hohem Testzahl\- und Paketlimit\.
40. Die regulären Pfade für Standardbibliothek und installierte Pakete der geprüften Umgebung bleiben beim Aktivieren von Snapshot\-Bytecode erhalten\. Ein bereits importiertes Modul aus dem Snapshot liefert bei passenden Schlüsselwerten einen nachweislich verwendeten Cachetreffer\. Reiche zwei Batches mit einem gewöhnlichen Pytest\-Repository ohne zusätzliche Freigabe ein und importiere dasselbe Modul in zwei getrennten Interpreterprozessen\. Ein weiteres Modul im selben Snapshot bleibt unimportiert und erzeugt keinen Bytecode\-Eintrag\. Weise beim Kaltlauf die Kompilierung und beim Warmlauf das tatsächliche Lesen des passenden Bytecodes mit identischem Modulverhalten nach\. Ein vorhandener Dateiname genügt als Trefferbeleg nicht\. Vergleiche die Herkunfts\- und Cachepfade eines Standardbibliotheksmoduls und eines installierten Pakets mit einem direkten Lauf derselben Umgebung\. Im Runner\-Monitor die Änderung der getrennten Zähler für Bytecode\-Treffer, Miss und Neukompilierung kontrollieren\. Die festgehaltenen SSH\-Transferbytes bleiben beim isolierten warmen Import gleich\.
41. Zwei Worker importieren nacheinander und parallel dasselbe Test\-/Produktmodul mit identischer Snapshot\- und Python\-/Pytest\-Umgebung\. Der zweite kann validierten <code>.pyc</code>\-Bytecode aus demselben Host\-Cache nutzen; es entstehen weder beschädigte Concurrent\-Write\-Artefakte noch unkontrollierte Änderungen an schreibgeschützten Quellen\. Halte eine Veröffentlichung nach dem Schreiben eines Teilstücks im privaten Bereich an\. Währenddessen liest ein anderer Worker entweder das zuvor vollständig veröffentlichte und geprüfte Objekt oder verwendet bei fehlendem Treffer die Quelle\. Brich den ersten Erzeuger vor der Veröffentlichung ab und lasse einen anderen Versuch fertigstellen\. Der nächste Leser erhält vollständige, geprüfte Bytes\. Vergleiche die Prüfsummen des Snapshots vor und nach beiden Abläufen\.
42. Eine Änderung am Quelltext, an der Python\-Implementierung, am Cache\-Tag oder am Optimierungsmodus führt zu einem Cache\-Miss und zur Kompilierung der passenden Quelle\. Bei umgeschriebenen Testmodulen gilt das zusätzlich für eine geänderte Pytest\-Version, Rewriting\-Konfiguration oder relevante Plugins\. Ausgeführt wird nur die passende Fassung\. Ändere bei gleicher Dateigröße und identischem Änderungszeitpunkt den vom Modul zurückgegebenen Wert\. Im nächsten Prozess muss der neue Wert sichtbar sein\. Prüfe getrennt einen abgeschnittenen Cache\-Eintrag sowie eine für diesen unveränderten Quelltext unpassende Snapshot\- oder Pfadbindung\. Jeder Fall muss einen Miss und die Verwendung der aktuellen Quelle ergeben\.
43. Bei freigegebener Wiederverwendung des Assertion\-Rewriting\-Bytecodes bleiben Ausgang, Fehlerdetails und Assertion\-Introspektion identisch\. Bei einer geänderten Rewriting\-Konfiguration greift die normale Quellverarbeitung\. Ein absichtlich fehlschlagender Vergleich läuft einmal direkt aus der Quelle und einmal mit einem nachgewiesenen Treffer im Rewriting\-Cache\. Vergleiche Node\-ID, Ausgang und expandierte Operanden in der Fehlermeldung\. Wechsle anschließend zur im Snapshot festgelegten Einstellung für normale Assertions und vergleiche mit einem direkten Lauf dieser Einstellung\. Prüfe zusätzlich einen Test mit benötigtem Assertion\-Plugin gegen seinen direkten Pytest\-Lauf\. Ein Pluginwechsel darf den alten umgeschriebenen Eintrag nicht benutzen\.
44. Nach einem Lauf mit deaktiviertem Bytecode\-Schreiben sind weder im schreibgeschützten Snapshot noch in der geprüften Python\-Umgebung neue Testdateien entstanden\. Für den Versuch temporär erzeugte Daten verschwinden bei der Bereinigung\. Starte einmal ohne passenden Eintrag und einmal mit einem bereits gültigen Eintrag unter deaktiviertem Schreiben\. Vergleiche vor und nach jedem Lauf den Bestand und die Inhaltsprüfsummen von Snapshot, freigegebenem Bytecode\-Cache und geprüfter Umgebung\. Beide Läufe müssen das erwartete Ergebnis liefern\. Die Schreibsperre verhindert neue oder geänderte Bytecode\-Dateien auch nach dem Cleanup\.
45. Während des SSH\-Prefetch verwaltet Rust nur Bytes und Manifest\. Bei einer neuen Belegung beginnen Snapshot\-Prüfung, Veröffentlichung, Python\-Imports, Bytecode\-Erzeugung, Collection und Fixtures erst nach der Zuteilung eines freien, bereinigten Workers\. Bei einer passenden bestehenden Belegung bleiben Folgebytes bis zur bestätigten Übernahme an der sicheren Grenze im Vorpuffer\. Die bereits gültige Collection und die laufende Pytest\-Session werden dabei weiterverwendet\. Vergleiche bei demselben kompatiblen Snapshot die Fixture\-Lebensdauer mit einem direkten Pytest\-Aufruf\. Beim bloßen Puffern sind Testmodul, Fixtures und Worker\-Arbeitsbereich unberührt\. Ein bestätigter Folgeblock darf gültige Collection und Fixture\-Zustand der gebundenen Session an der sicheren Grenze verwenden\. Ein neu benötigtes Modul durchläuft die reguläre Collection\. Erfordert die Auswahl für korrekte Semantik einen frischen Aufruf, muss dessen eigene Session mit dem direkten Lauf übereinstimmen\. Halte beim stückweisen Empfang den Verbraucher an und beobachte die Flusskontrolle\. Ordne zum selben Block Vorladebeginn, fertigen Puffer, bereitgestellten Arbeitsbereich, Beginn und Ende der Vorbereitung sowie Teststart einzeln zu\. Die fortlaufende Hashberechnung an den Objektnutzbytes bewirkt keine vorzeitige Veröffentlichung\. Vergleiche bei der direkten Belieferung die bereitgestellten Bytes mit derselben Manifestdatei im zugewiesenen Arbeitsbereich\.
46. Der direkte Pytest\-Lauf und der ShardPacer\-Batch verwenden denselben Snapshot, dieselbe Umgebung und dieselbe Testauswahl mit gemeinsamen Fixtures\. Auf den vorgesehenen Runnern stimmen Testidentitäten, Fixture\-Semantik und Ausgänge überein\. Alle erwarteten Pflichtartefakte sind mit korrektem Inhalt dauerhaft gespeichert\. Ein nachfolgender Versuch findet einen bereinigten Arbeitsbereich vor\. Vergleiche pro Test und Versuchs\-ID Setup, Aufruf, Teardown, Subtests sowie Skip, XFail und XPass einschließlich strengem XPass mit der direkten Referenz\. Liefere ein Pflichtartefakt zunächst mit falschem Inhalt bei richtiger Länge und anschließend korrekt\. Das Einzel\-ACK folgt erst dem dauerhaften korrekten Stand\. Versuchseigene Dateien verschwinden nach dem ACK\. Eine noch benötigte Modul\-Fixture bleibt dem nächsten Gruppenmitglied bis zur sicheren Grenze erhalten\.
47. Der Prüflauf protokolliert auf der Serveruhr den Batcheingang und die dauerhafte Bestätigung des letzten erforderlichen logischen Ergebnisses samt Pflichtartefakten\. Die Differenz ergibt die angezeigte Batchdauer\. Ein verzögertes Pflichtartefakt verschiebt den Abschluss\. Ein später beendeter Lernversuch und die letzte Slotfreigabe erhalten eigene Zeitstempel\. Eine unvollständige Messung bleibt als solche erkennbar\. Rekonstruiere den Abschluss aus der Ablaufspur von AK\-26\. Ordne die nachlaufende Lernbestätigung ihrer eigenen Versuchs\-ID und die spätere Slotfreigabe der betreffenden Belegung zu\. Beide Ereignisse lassen die bereits gemessene Endzeit bestehen\. Kennzeichne im selben Beispiel eine vollständig gemessene Versuchsdauer, eine abgeleitete Schätzung und einen vorzeitig beendeten Versuch als measured, estimated und incomplete/censored\. Die Teilzeit dient als Untergrenze\. Lies den Batch\-Endpunkt auf der Serveruhr auch bei verlorener ACK\-Antwort ab\. Eine spätere Wiederzustellung verschiebt ihn nicht\. Vergleiche die Laufzeiten vor und nach Kompaktierung einschließlich Messqualität, unterer Grenzen und Stichprobenzahl\. Die Planungswerte müssen unverändert bleiben\.
48. Im isolierten Einzelprozess und in einer kompatiblen gemeinsamen Pytest\-Sitzung stimmen die erwarteten Plugins, Fixtures, Node\-IDs und Ergebnisse mit der Referenzausführung derselben Auswahl überein\. Bei deaktiviertem Autoload sind die benötigten Plugins explizit geladen\. Erfordert ein Test Isolation, lehnt ShardPacer die gemeinsame Sitzung für ihn ab\. Führe eine Auswahl mit einem über einen Pytest\-Einstiegspunkt gefundenen Fixture\-Plugin aus\. Wiederhole sie mit geprüftem Profil, abgeschaltetem Autoload und expliziter Pluginliste\. Vergleiche die Phasen jedes Tests und die Lebensdauer einer gemeinsam verwendeten Fixture mit dem jeweils passenden direkten Aufruf\. Fehlt das benötigte Plugin, macht die Gegenprobe dessen Ausfall im Setup sichtbar\. Ohne geprüfte Gleichwertigkeit gelten die ursprünglichen Einstellungen\.
49. Bei einer neuen Belegung zeigt die Ablaufspur nach <code>prefetch_buffered</code> die Zuteilung eines freien, bereinigten Workers, dann die Rust\-seitige Snapshot\-Bereitstellung und anschließend Python\-Preparation\. Ein zwischenzeitlicher Fokuswechsel kann den gepufferten Auftrag vor seiner Verwendung verwerfen\. Unterscheide in der Spur den Erstaufruf von der bestätigten Fortführung desselben Snapshots\. Die Fortführung weist die Übernahme an der sicheren Grenze aus\. Gültige Collection\-Ergebnisse erfordern dort weder einen neuen Interpreter noch eine zweite identische Collection\. Beim Verwerfen eines überholten Folgeblocks sind dessen Transferdauer, Nutzbytes und Pufferbelegung beobachtbar\. Für diesen Block gibt es keine Bereitstellung, Python\-Vorbereitung oder Startfreigabe\. Unterbrich während eines weiteren Vorladens die Ablaufaufzeichnung und starte sie vor der Übergabe erneut\. Weise den Ausschnitten desselben Blocks ihre jeweilige Messlaufkennung und die auf der lokalen Uhr beobachteten Grenzen zu\. Eine Bytezahl für den gesamten Transfer darf keinem einzeln angeschnittenen Teil als dessen Nutzlast zugeschrieben werden\. Schließe unmittelbar nach bestätigter Übergabe den Vorladekanal und frage den Messbeleg zweimal auf einer anderen Verbindung ab\. Beide Abfragen weisen Empfang, Pufferzeit, Übergabe und die tatsächliche Bytezahl für denselben Block aus\. Ein abgebrochener gemeinsamer Schreibvorgang darf keine bestätigte Übernahme ohne Beleg hinterlassen\.
50. Bei vielen kurzen Tests auf mehreren Hosts bleiben die Lernprioritäten und die Zuordnung aller Ergebnisse korrekt, während der Scheduler freie Worker nachbelegt\. Ohne Vorgabe gilt <code>optimizer_time_budget</code> von 10 ms\. Im zweiten Lauf stellt der Betreiber 100 ms ein\. Unter anhaltender Sucharbeit prüft eine kontrollierte Uhr beide Fristen und den vorzeitigen Abschluss bei erschöpfter Suche\. Während der Hintergrundsuche startet ein freier geeigneter Worker sofort zulässige Arbeit aus dem gültigen Plan\. Die Suche darf einen inzwischen überholten Planstand nicht übernehmen\. Trenne bei beiden Budgets den freien Slot, das Ende der Frist und den Wechsel der Plangeneration\. Zeige eine rechtzeitige gültige Verbesserung, eine verspätete Verbesserung im Standardbudget sowie eine zeitlich zulässige, inzwischen überholte Verbesserung im größeren Budget\. Die zuletzt genannte bleibt verworfen\. Der Start aus dem aktuellen gültigen Plan gelingt schon während der Suche\.
51. Ein Wechsel zwischen zwei Python\-Umgebungen und zurück verwendet den passenden Fingerprint für Interpreter, ABI, Plattform, Wheels und Plugins\. Eine intakte passende Umgebung wird ohne erneute Installation benutzt\. Bei geändertem Produkt\- oder Testcode entsteht ein neuer Snapshot\. Beschädigter Snapshot\-Bytecode wird für den betroffenen Eintrag verworfen\. Beobachte getrennt den Aufbau der Umgebung, den Snapshotbezug, die Bytecode\-Prüfung und die Messhistorie\. Eine Änderung allein am Testcode beginnt mit neuer Ausführungs\-ID und behält bei unverändertem Laufzeitschlüssel und vergleichbarer Umgebung die Hostabdeckung\. Bei einer beschädigten Bytecode\-Datei im sonst unveränderten Stand wird die geprüfte Quelle geladen\. Bei deaktiviertem Schreiben bleiben Cache und Umgebung unverändert\. Eine reine Umgebungsänderung behält die Codeidentität und trennt unvergleichbare Messreihen\.
52. Ein Batch verarbeitet große Pflichtartefakte bei verzögerter Verbindung\. Während ein Upload aussteht, kann der Server ein anderes vollständiges Ergebnis dauerhaft bestätigen\. Nach SSH\-Abbruch und Server\-Neustart lässt sich die unterbrochene Lieferung fortsetzen oder erneut zustellen\. Bis zur dauerhaften Bestätigung bleiben Arbeitsdaten geschützt und der Batch offen\. Jedes Ergebnis und jedes Pflichtartefakt ist am Ende genau einmal richtig zugeordnet\. Setze für die Gegenprobe zwei freie Transferplätze voraus und halte bei Versuch A ein verpflichtendes Artefakt zurück\. Seine bereits sichtbaren Metadaten kennzeichnen die ausstehende Lieferung\. Bei Versuch B fehlen zunächst ausschließlich ausdrücklich optionale Daten\. Halte A weiter offen, während B sein eigenes dauerhaftes ACK erhält\. Die spätere Lieferung der optionalen Daten erzeugt keinen weiteren logischen Abschluss\. Nach der Wiederverbindung muss A seine noch benötigten Pflichtdaten bis zum eigenen ACK unter seiner ursprünglichen Kennung behalten\. Protokolliere Transferlimit, Warteschlange und die beiden Bestätigungszeitpunkte\. Sende nach dem Verbindungsabbruch einmal einen verkürzten Inhalt und einmal gleich viele Bytes mit falschem Hash\. Prüfe nach korrekter Speicherung und erneutem Dienststart die identische sowie die widersprüchliche Wiederzustellung unter derselben Versuchs\-ID\. Vergleiche Antwort, Hash der lesbaren Pflichtbytes, fachlichen Ausgang und Anzahl der dauerhaften Zuordnungen in jedem Fall\. Wiederhole den Fall im selben Pytest\-Aufruf mit zwei Gruppenmitgliedern und einem vollständig belegten Transferplatz\. Prüfe das erste verfügbare Einzel\-ACK im dauerhaften Runner\- und Serverzustand\. Beim optionalen Nachlauf prüfe ausstehende und übernommene Namen nach Wiederbelegung, die inhaltsgleiche Wiederbestätigung und den erhaltenen ursprünglichen Abschlusszeitpunkt\.
53. Bleibt ein Pflichtartefakt von Versuch A aus, darf der Server Versuch B mit vollständigen Pflichtdaten bereits dauerhaft bestätigen\. Der Slot von A und seine Daten bleiben geschützt\. Nach Wiederanlieferung erhält A sein eigenes ACK\. In einer zweiten Gegenprobe sind die bis dahin erwarteten Dateien von A vollständig angekommen und sein Testkörper ist erfolgreich beendet\. Halte den für das Ergebnis erforderlichen gemeinsamen Fixture\-Abbau von A offen\. Auf einem anderen Slot muss der unabhängige Versuch B mit vollständigem Ergebnis sein ACK erhalten\. Für A gibt es bis zum Abbau weder ein endgültiges Erfolgsergebnis noch dessen ACK\. Lasse den Abbau gezielt fehlschlagen\. Ausgänge und Fehlerzuordnung der betroffenen Gruppenmitglieder müssen nach der dauerhaften Übernahme mit direktem Pytest übereinstimmen\. Lies vor und nach der Lieferung von A dessen Kennzeichnung für ausstehende Pflichtdaten sowie die ETA des Batches ab\. Bei vorgegebener bekannter Transferrestzeit reicht die Prognose bis zur erwarteten letzten dauerhaften Übernahme\. Bei unbestimmter Wartezeit zeigt der Monitor den Grund und lässt beide Zeitfelder leer\. Variiere nach dem ACK allein den überprüften Cleanup\. Die Belegung bleibt bis dahin gebunden, der bereits bestätigte Abschlusszeitpunkt besteht fort\. Vergleiche bei einem fehlschlagenden Modulabbau sowohl zwei Fixture\-Nutzer als auch ein letztes Modulmitglied ohne eigenen Fixture\-Bezug mit direktem Pytest\. Beobachte die Felder für Wartegrund, Zeitprognose und fortbestehende Belegung nach dem dauerhaften Ergebnis\.
54. **Fokus bei überlappenden Batches\.** Zwei Batches A und B verwenden denselben Snapshot\. Ein dritter Batch C kommt aus einem anderen Repository\. Bei A=0, B=10 und C=5 erhält vor der Endphase von B nur B neue zulässige Starts\. In der Endphase darf C einen freien geeigneten Slot übernehmen, sobald B ihn auch für eine zulässige Beschleunigungskopie nicht sinnvoll nutzen kann\. Ist C beim dauerhaften Abschluss von B noch offen, erhält C den Fokus\. Ist C bereits fertig und A noch offen, erhält A den Fokus\. A behält seine Priorität 0\. Spiele beide Abschlussreihenfolgen mit denselben Anfangsprioritäten durch\. Blockiere B in einer getrennten Gegenprobe vor seiner Endphase\. Ein für C geeigneter freier Slot bleibt frei, und der Monitor nennt den Wartegrund von B\. Protokolliere Fokus und Empfänger jeder neuen Zuteilung mit der Batch\-ID\. Vergleiche sie mit Fokusmarkierung und Fortschritt der Batches im Monitor\. Nach dem letzten dauerhaften Batchabschluss ist der Fokus leer, auch wenn ein Slot noch aufräumt\. Reiche über zwei Clients desselben Dienstes bei A und B dieselbe Auswahl, Codequelle, Umgebung und denselben Snapshot mit unabhängigen Anfragen ein\. Vergleiche beide Batch\-IDs und ihre gespeicherte Eingangsfolge in derselben Warteschlange und nach Wiederanlauf\. C behält seine eigene Codequelle\. Ein Ergebnis und ein Prioritätswechsel von B müssen weiterhin eindeutig B zugeordnet sein\.
55. **Gleichstand und Reihenfolge\.** Für einen Batch ohne explizite Anfangspriorität ist 0 gespeichert\. Bei gleicher höchster Priorität bleibt der aktive Batch im Fokus\. Gehört der aktive Batch nicht zu den höchstpriorisierten offenen Aufträgen oder ist keiner aktiv, entscheidet deren ursprüngliche serverseitige Eingangsfolge\. Das gilt auch bei unterschiedlichen Repositories\. Reiche A vor B ein\. B ist bereits aktiv, wenn A durch eine bestätigte Änderung mit B gleichzieht\. Beide sind offen und zugelassen\. B behält den Fokus\. In einem getrennten Lauf mit denselben Spitzenkandidaten und einem aktiven C niedrigerer Priorität erhält A den Fokus\. Ändere die Priorität von A zwischenzeitlich und stelle sie wieder her\. Für die Gleichstandsentscheidung zählt weiterhin der ursprüngliche Eingang von A\. Lasse auf einem einzigen geeigneten Slot einen Test von A mit Priorität 0 laufen und einen zweiten Test von A startbereit warten\. Reiche B mit \-\-all und Priorität 100 ein, sodass seine Auswahl erst ermittelt werden muss\. Die Ermittlung von B erhält den nächsten frei werdenden Slot\. Vor ihrem erfolgreichen Abschluss gibt es für B keine Batch\-ID\. Im Gegenlauf mit gleicher Priorität erhält der aktive Batch A den Slot\. Ein gleichzeitig wartendes eigenständiges test list nutzt erst die übrige freie Kapazität\. Der bereits laufende Test von A endet jeweils regulär\.
56. **Priorität live erhöhen und senken\.** A läuft mit Priorität 0\. B und C mit derselben Codequelle warten ebenfalls bei 0\. Der Bediener erhöht B anhand seiner ID auf 10\. Die nächsten freien geeigneten Slots erhalten B\. Nach der Absenkung von B auf −1 übernimmt A wieder\. A und C behalten 0\. Laufende Versuche behalten Ergebnisse und Cleanup\-Verpflichtungen\. Nach Dienstneustart sind alle drei zuletzt bestätigten Prioritäten abrufbar\. Reiche A vor C ein\. Halte während der bestätigten Prioritätsänderung einen gestarteten Versuch und später seinen Rücktransport auf demselben Slot fest\. Der Versuch bleibt A zugeordnet\. Neue Starts von B verwenden geeignete tatsächlich freie Slots\. Gleiche die bestätigte Priorität mit den gespeicherten Werten nach dem Neustart und der jeweiligen Batch\-ID im Monitor ab\. Führe zusätzlich einen Fall mit einem geeigneten Slot und zwei offenen Batches auf fester Serveruhr durch\. Ab 14:00 Uhr benötigt der laufende Versuch von A noch zwei Minuten, seine weitere Einheit drei und B fünf Minuten einschließlich der erforderlichen Übernahmen\. Ohne zusätzliche Wartezeiten lauten die ETAs vor dem Wechsel 14:05 für A und 14:10 für B\. Erhöhe B noch um 14:00 Uhr vor der nächsten Freigabe\. Nun lauten sie 14:10 für A und 14:07 für B\. Der laufende Versuch von A bleibt auf seinem Slot\.
57. **Unterbrochenen Batch fortsetzen\.** Nach der Rückkehr des Fokus zu A plant der Server nur dessen noch erforderliche Versuche\. Bereits bestätigte Ergebnisse und Messdaten bleiben erhalten\. Bei gleicher Priorität behält A seine frühere Eingangsfolge gegenüber C\. Unterbrich A mit drei verschiedenen Einheiten\. Eine ist dauerhaft bestätigt, eine läuft noch und die dritte hat keine erteilte Startfreigabe\. Bei der Rückkehr zu A behält der laufende Versuch seine ID, die bestätigte Einheit startet nicht erneut und nur die dritte benötigt einen neuen Erststart\. Prüfe getrennt den Gleichstand mit bereits aktivem C\. Die erhaltene Eingangsfolge verdrängt C in diesem Fall nicht\.
58. **Veraltete Pläne und Blöcke:** Ein alter Ready\-Queue\-Eintrag, eine Reservierung oder ein bereits vorab übertragener Block darf nach einem Fokuswechsel keine neue Arbeit des alten Batches starten\. Parallel eintreffende Prioritätsänderungen und Startfreigaben werden mit eindeutiger Reihenfolge und Plan\-/Fokusbindung behandelt\. Nur nachweislich bereits begonnene, unteilbare Gruppen laufen bis zur sicheren Grenze aus\. Halte eine noch unbenutzte Vormerkung und einen fertig vorgepufferten Block von A zurück\. Wechsle von A zu B und wieder zu A\. Stelle den alten Block erneut zu, bevor der Server eine neue Freigabe erteilt\. Trotz passender Batch\-ID bleibt der Startzähler null\. Mit aktuellen Generationen und neuer zulässiger Freigabe startet die Einheit genau einmal\. In einem getrennten Lauf darf eine vor dem ersten Wechsel tatsächlich gestartete Pflichtgruppe bis zu ihrer sicheren Grenze fortfahren\. Erfasse Fokuswechsel und sichere Gruppengrenze mit monotonen Zeitstempeln\. Der nächste unabhängige Test desselben Blocks wartet auf eine aktuelle Freigabe\. Bricht der Block nach einem bestätigten Einzelresultat ab, bleibt dieses gespeichert\. Vor einer erneuten Zuteilung des offenen Versuchs weist die Spur den Abgleich seines tatsächlichen Zustands nach\.
59. **Erneut optimieren statt starr abarbeiten:** Während eines Batches ändern sich gemessene Hostlaufzeiten, ein Slot wird frei oder ein Host\-Limit wird angepasst\. Bei der nächsten Zuteilung verwendet der Scheduler den aktuellen Restplan, verteilt bei Bedarf sicher umplanbare Einheiten neu und aktualisiert seine Prognosen\. Ein alter Gesamtplan darf nicht ungeprüft weiter abgearbeitet werden\. Vergleiche eine reine Vormerkung, eine bereits versandte Freigabe ohne geklärten Start und einen tatsächlich laufenden Versuch\. Nur die Vormerkung kann unmittelbar wechseln\. Die versandte Freigabe bindet ihre Belegung bis zum eindeutigen Abgleich\. Der laufende Versuch bleibt gebunden\. Stelle dem Vorteil einer Nachforderung die Vorbereitung, den Transfer, bestehenden Cleanup und das letzte Pflicht\-ACK gegenüber\. Ein ansonsten identischer Fall mit späterem prognostiziertem Abschluss bleibt auf der bisherigen Zuteilung\.
60. **Auslastung und ausgewogene Endzeiten:** Auf unterschiedlich schnellen Hosts mit ausreichend unabhängigen geeigneten Tests vermeidet der Scheduler unnötigen Leerlauf und gleicht prognostizierte Restlasten anhand der Laufzeiten aus\. Gleiche Testanzahlen, künstliches Warten oder nutzlose Kopien gelten nicht als Nachweis\. In einer kontrollierten Gegenprobe haben zwei teilbare Restmengen dieselbe Testzahl und dieselben Transportgrenzen\. Die Laufzeitdaten und Nachforderungskosten sind so gewählt, dass mehrere kurze Tests in den günstigen Zeitrahmen passen und ein langer ihn ausschöpft\. Eine Nachforderung umfasst bei den kurzen Tests mehr Tests als bei den langen\. Bei den langen Tests übernimmt der zweite freie Slot bereits Arbeit, während der erste noch läuft\. Für voneinander unabhängige Tests desselben Moduls werden außerdem zwei Prognosen verglichen\. Überwiegt die eingesparte Collection\-Zeit, ist die gemeinsame Zuordnung zulässig\. Erzielt die Verteilung auf zwei Slots einen früheren Batchabschluss, müssen beide Slots Arbeit erhalten\. Ergänze einen vollständig aufzählbaren Fall\. H1 ist sofort frei, H2 ab Zeiteinheit 3 durch auslaufende Arbeit\. X braucht auf H1 sechs Einheiten und ist nur dort zulässig\. Y benötigt auf H1/H2 drei oder vierzehn, Z acht oder vier\. Alle Kosten reichen bis zur Pflichtbestätigung\. Bei vergleichbaren bekannten Messungen ohne Lernbedarf führt X/Y auf H1 und Z auf H2 zu Endzeiten 9 und 7\. Prüfe die Zuteilung, die anfängliche Fremdbelegung und den letzten Pflichtabschluss in der Anzeige\. Ein anschließend drei Einheiten später freigegebener Slot verschiebt die Batch\-ETA nicht\.
61. **Begrenzte Arbeit und Blockaden:** Ist der vorrangige Batch vor seiner Endphase blockiert oder fehlen die erforderlichen Ressourcen, wird der Leerlauf\-/Blockadegrund angezeigt\. Die Warteschlange bleibt bis zur Aufhebung der Blockade, einer Prioritätsänderung oder dem nachgewiesenen Eintritt in die Endphase geordnet\. Das Slotlimit gilt über alle Batches\. Ein Bediener kann den Fokus über die Batch\-Prioritäten ändern\. Stelle B vor C und A in die Rangfolge\. Ein freier Slot bleibt für C und A gesperrt, solange bei B eine selbstständig zuteilbare Einheit nur vorgemerkt ist\. Hat B seine Endphase tatsächlich erreicht und kann den Slot nicht nutzen, darf C starten\. Ist auch C vor seiner Endphase blockiert, wird C nicht übersprungen\. Weise im Monitor den jeweiligen Grund sowie den weiterhin durch Rücktransport oder Cleanup belegten Slot nach\.
62. **Lernen, Cache und Ergebnisübernahme erhalten:** Lernbedarf oder ein warmer Cache allein berechtigt einen nachrangigen Batch nicht zur Belegung eines Slots\. Bereits laufende alte Lernversuche und Rücktransfers bleiben korrekt zugeordnet; fehlende Ergebnisbestätigung oder Cleanup gibt keinen Slot frei\. Ein Fokuswechsel löscht keine gültigen Code\-Cache\-Inhalte oder serverseitigen Nachweise\. Prüfe denselben freien Slot vor und nach belegter Endphase aller vorrangigen Batches\. Erst im dafür zulässigen Fall kann der Nachfolger beginnen\. Innerhalb des startberechtigten Batches erhält bei offenem Lernvorrang der geeignete Runner ohne vergleichbare Messung den regulären Versuch\. Nach erfüllter Lernpflicht darf bei vergleichbaren Laufzeiten der geringere Transferaufwand entscheiden\.
63. **Bedienung und Messnachweis\.** CLI, API und Monitor zeigen Batch\-Prioritäten und bei zugelassenen offenen Aufrufen den vorrangigen Batch und gegebenenfalls bereits laufende Nachfolger\. Ist der letzte Batch beendet, melden alle drei einen leeren Fokus, auch wenn noch ein Slot aufräumt\. Bei einem Fokuswechsel bleiben zurückgestellte Aufrufe und auslaufende Arbeit erkennbar\. Die zur Laufzeit bedienbare Prioritätsänderung ist gespeichert und nachvollziehbar\. Phasenmessungen binden Batch\-ID, Batch\-Priorität und Plan\-/Fokusgeneration\. Die tatsächliche Bearbeitungszeit des Nachfolgers beginnt mit seiner ersten Arbeit, auch vor Abschluss des vorrangigen Batches\. Lass einen in der Endphase zugelassenen Nachfolger B vor dem vorrangigen Batch A fertig werden\. Vergleiche in CLI, API und Monitor die Batch\-IDs, Prioritäten und den Zeitpunkt der jeweils ersten Arbeit\. A bleibt während seines laufenden Originals ausgewiesen\. Nach dauerhafter Übernahme beider Batches bleibt nur der separat gekennzeichnete Nachlauf\. Bei einer Gegenprobe mit ungewisser Wartezeit für B verliert ausschließlich B seine beiden ETA\-Felder und erhält den Wartegrund\. Sobald seine Wartezeit wieder bestimmbar ist, erscheinen bei B beide Zeitwerte\. Nach einer bestätigten Prioritätsänderung ordnet die Anzeige jede Zeit weiterhin der richtigen Batch\-ID zu\. Vergleiche bei einem letzten Test mit zulässiger Kopie die Zahl abgeschlossener logischer Tests und die Lernabdeckung je Test und Host mit den einzeln gespeicherten Versuchen\. Zeige Ursprung, Ziel\-ETA, Kopienstatus je Zielhost und den Versuch, dessen Ergebnis der Server übernommen hat\. Gib Slots, RAM\-Budget, freien Disk\-Platz, Code\- und Bytecode\-Cache, SSH\-Vorpuffer und Arbeitsverzeichnis mit unterscheidbaren Werten vor\. Gleiche die vorgesehenen Belegungs\- und Trefferwerte und den tatsächlichen Wartegrund mit der Runner\-Ansicht ab\. Für einen berechenbaren Batch erscheint bei dünner wie bei dichter Historie genau eine als voraussichtlich gekennzeichnete Enduhrzeit mit Restdauer\.
64. **Kopie nur am tatsächlichen Batch\-Ende\.** Sind noch zwei logische Testergebnisse offen, startet keine Beschleunigungskopie\. Sobald nur noch der auf A laufende letzte Test fehlt, darf ein geeigneter, freier und voraussichtlich früher fertiger Host eine Kopie starten\. Wartet dieser Batch allein auf Pflichtartefakte oder Cleanup, entsteht keine weitere Ausführung seines letzten Tests\. Halte die dauerhafte Übernahme des letzten Pflichtartefakts an, nachdem das Original seine Ausführung beendet hat\. Ein freier, für den Nachfolger zugelassener Slot darf in der Endphase dessen ersten Test starten\. Prüfe getrennt die beiden Batch\-IDs, ausbleibende Kopienstarts des Vorgängers und den Zeitpunkt seines dauerhaften Abschlusses\. Liegt nur noch sein Cleanup hinter diesem Zeitpunkt, bleibt der Slot des Originals bis zur Bereinigung belegt\.
65. **Eine Kopie je anderem Host\.** A führt das Original aus\. B und C haben je vier freie Slots\. Bei erfüllten Bedingungen können B und C gleichzeitig je eine Kopie starten\. Weitere freie Slots auf A, B oder C erhalten keine zusätzliche Ausführung dieses Tests\. Insgesamt laufen in diesem Beispiel höchstens drei ergebnisliefernde Versuche, und der Batch zählt genau einen Abschluss\. Melde mehrere freie Slots auf B über zwei Verbindungen gleichzeitig\. Weise genau eine gestartete Kopie für B nach\. Schlägt sie nach dem Start fehl, eröffnen weder eine neue Verbindung noch ein Serverneustart ein weiteres Kopienrecht auf B\. C behält sein eigenes Recht\. Ein späterer, unabhängiger Batch mit derselben Test\-ID kann sein eigenes Kopienrecht auf B nutzen, wenn seine Bedingungen erfüllt sind\.
66. **Grenze bei Rennen und Wiederanlauf\.** Zwei zeitgleiche Freimeldungen auf B, ein zweiter SSH\-Zugang desselben Hosts, Wiederzustellung der Startnachricht und ein Neustart des Servers oder Runners führen zusammen zu höchstens einem tatsächlich gestarteten Kopienversuch auf B\. Ein zurückgekehrter Batch erhält für B kein zweites Kopienrecht\. Halte den Versand der ersten SSH\-Startfreigabe an\. Prüfe, dass auf dem Server sowohl Slot als auch Kopienrecht unter derselben Versuchs\-ID bereits dauerhaft reserviert sind\. Erzeuge an dieser Grenze einen Neustart und einen zweiten Vergabeversuch\. Bei unklarer Annahme wird die erste Versuchs\-ID abgeglichen\. In getrennten Durchläufen verbraucht eine tatsächlich gestartete und anschließend infrastrukturell gescheiterte Kopie das Hostrecht, während eine nachweislich vor dem Start verworfene Freigabe es wieder freigeben kann\. Der Startzähler des Zielhosts weist in beiden Fällen insgesamt höchstens eine gestartete Kopie aus\. Kennzeichne beim Mitschnitt der Startnachrichten jeden Blockdialog auch dann, wenn derselbe SSH\-Kanal zuvor einen anderen Auftrag übertragen hat\. Vor dem Wiedereinspielen prüft der Test die erfasste Versuchs\-ID gegen die dauerhaft angenommene Freigabe\. Die verworfene Freigabe darf keinen Test starten\. Unterbrich auch die Annahme einer Endkopie vor Prozessstart\. Der Entzug verhindert jeden späteren Start aus derselben Freigabe und lässt eine neuere Belegung unberührt\.
67. **Eignung und erwartete Zeitersparnis\.** Eine ausgeschlossene Hostbindung, fehlende Parallelfreigabe, ein einzeln nicht reproduzierbarer Fixture\-Zustand, belegte Slots oder eine ungünstige Ziel\-ETA verhindern den Kopienstart\. Ein langsames gesundes Original läuft weiter\. Ein nachgewiesener Infrastrukturfehler kann einen sicheren regulären Neuversuch erlauben\. Vergleiche vom selben Entscheidungszeitpunkt aus\. Das Original hat nach 20 Minuten noch 12 Minuten bis zur dauerhaften Ergebnisübernahme\. Für das Ziel ergeben Bereitstellung, Transfer, Start, Ausführung und Bestätigung beispielsweise 2 \+ 2 \+ 1 \+ 5 \+ 2 Minuten\. Bei 12 oder 13 Minuten startet keine Kopie\. Bei 11 Minuten ist sie unter sonst gleichen zulässigen Bedingungen möglich\. Entziehe dann jeweils einzeln den vergleichbaren Messwert, die Freigabe für parallele Ausführung oder den letzten bereinigten Slot\. In jedem Fall bleibt nur das gesunde Original in Ausführung\.
68. **Gleichzeitige Ergebnisse\.** Treffen Original und Kopien fast gleichzeitig ein, übernimmt der Server das erste verwertbare, einschließlich Pflichtartefakten dauerhaft gespeicherte Ergebnis genau einmal\. Auch ein gültig festgestellter Testfehler zählt\. Ein späterer abweichender Ausgang ist samt Versuch sichtbar\. Ein verlorenes ACK erzeugt weder einen zweiten logischen Abschluss noch einen weiteren Kopienstart\. Spiele zuerst einen Infrastrukturabbruch und in einem getrennten Lauf ein Ergebnis mit noch fehlenden Pflichtdaten ein\. In beiden Fällen bleibt der logische Test offen\. Ein anderer Versuch mit vollständig gespeicherten Pflichtdaten schließt ihn genau einmal ab\. Prüfe dies sowohl mit einem gültigen Testerfolg als auch mit einem regulären Testfehler\. Lass beim ersten dauerhaften Ergebnis einen weiteren Kopierauftrag noch vor seinem Start warten und einen Gegenversuch schon laufen\. Der wartende Auftrag wird ohne Start aufgehoben\. Für den laufenden Gegenversuch vergleiche den sicheren Abbruch mit dem geordneten Auslaufen\. Ein vollständiger späterer Ausgang und eine nur teilweise beobachtete Laufzeit bleiben an ihre jeweilige Versuchs\-ID gebunden\. Ein erneutes ACK lässt Gewinner und Zahl logischer Abschlüsse unverändert\.
69. **Fokus und Lernabdeckung\.** Wechselt die Rangfolge nach Reservierung, aber vor Ausführungsbeginn, darf die veraltete Kopie nicht starten\. Eine frühere Messung eines anderen Batches ersetzt kein Pflichtresultat im aktuellen Batch\. Auch bei mehreren freien Hosts entsteht kein Zusatzversuch allein zur Messung\. Tatsächlich vorteilhafte Endkopien und erforderliche Fehlerwiederholungen führen ihren jeweiligen Auslöser mit\. Prüfe die Wahl des nächsten erforderlichen Erstlaufs bei zwei freien geeigneten Hosts mit und ohne vergleichbare Messung\. Vergleiche eine nur vorgemerkte Kopie, eine versandte Freigabe mit unklarem Start und eine tatsächlich gestartete Kopie\. Nur ein nachweislich vor dem Start verworfener Auftrag kann das Zielhostrecht wieder freigeben\. Ein vollständig belegter Zielhost erhält keine Kopie\. Ist der einzige geeignete freie Slot eines anderen Hosts für vorrangige Lernarbeit nötig, erhält die Kopie diesen Slot ebenfalls nicht\. Im Monitor bleiben Lernabdeckung, tatsächliche Starts, Ursprung, mögliche Ziel\-ETA und die Versuchs\-ID des übernommenen Ergebnisses je Batch unterscheidbar\.
70. **Ein vollständiger CLI\-Lauf\.** Ein Skript startet den Dienst ohne TTY, registriert einen SSH\-Runner, prüft die Verbindung und reicht einen Batch ein\. Ein zweiter Client findet dieselbe Batch\-ID, fragt Status und Versuche ab, wartet auf den Abschluss und lädt ein Pflichtartefakt bytegleich herunter\. Nach geordnetem Serverneustart sind das Ergebnis und seine Zuordnung weiter abrufbar\. Nutze einen Client mit konfiguriertem Serverziel und einen zweiten mit ausdrücklich angegebenem Ziel desselben Dienstes\. Prüfe Serverstatus, Runnerliste, Verbindung und wirksame Konfiguration\. Reiche aus der Testliste eine UTF\-8\-Auswahl mit Leerzeichen in einer Node\-ID und ausdrücklicher Anfangspriorität ein\. Verwende bei der Einreichung eine ausdrückliche Request\-ID\. Im Textmodus steht allein die nach dauerhafter Annahme vergebene Batch\-ID\. Im JSON\-Modus muss die identische Wiederholung mit dieser Request\-ID dieselbe Batch\-ID liefern\. Eine eigenständige Einreichung mit neuer Request\-ID erhält eine eigene Batch\-ID\. Der zweite Client sieht die Auswahl und die gespeicherte Priorität\. Prüfe dokumentierte Hilfe und Beispiele der verwendeten Befehle, parse erfolgreiche JSON\-Ausgaben und erfasse Diagnosen getrennt\. Ordne Log, Laufzeit und eine binäre Pflichtdatei einschließlich Nullbyte genau dem gelisteten Versuch zu\. Nach Dienstneustart müssen die abgerufenen Bytes weiterhin übereinstimmen\.
71. **Große Testlisten\.** Zwei Aufrufe mit je 30\.000 unterschiedlichen Node\-IDs werden am selben Steuerungshost eingereicht, einer aus einer Datei und einer über Standardeingabe\. Beide erhalten eigene Batch\-IDs\. Die per CLI zurückgelesenen Testauswahlen stimmen einschließlich parametrisierter IDs mit Leerzeichen mit der jeweiligen Eingabe überein\. Beide Listen bleiben auch dann ihrer jeweiligen Batch\-ID zugeordnet, wenn der zweite Auftrag bereits in der Endphase des ersten beginnt\. Verwende 15\.000 gemeinsame und je 15\.000 nur in der jeweiligen Liste vorkommende Node\-IDs\. Vergleiche je Batch Anzahl und exakte Menge der vollständigen UTF\-8\-Kennungen einschließlich Leerzeichen in Parametersuffixen\. Nach dem Wiederanlauf bleiben Auswahl, unterschiedliche Batch\-ID, angenommener Snapshot und ursprüngliche Eingangsfolge korreliert\. Unterbrich in einem eigenen Fall den Upload zum Dienst vor dem vollständigen Einreichungsabschluss\. Daraus entsteht kein startbarer Teilbatch\. Nimm zusätzlich zwei unterschiedlich typisierte Parameter mit demselben gewünschten Anzeigenamen in die große Auswahl auf\. Vergleiche die gewählten vollständigen Node\-IDs und den typisierten Parameterbezug mit der Collection des eingereichten Snapshots\. Ein gleicher Anzeigename allein darf die beiden logischen Tests nicht zusammenführen\. Ein neuer Codestand mit gleich gebliebener Node\-ID erhält eine andere Test\-ID\. Halte bei einem eigenständigen test list alle geeigneten Slots besetzt\. Stelle einen Batchtest und eine höher priorisierte Ermittlung für batch submit bereit\. Am nächsten freien Slot wird zuerst die Ermittlung bedient\. Das eigenständige test list beginnt erst bei freier Restkapazität\.
72. **Wiederholung nach Verbindungsabbruch\.** Ein vorzeitig abgebrochener Upload hinterlässt keinen startbaren Teilbatch\. Geht nach vollständiger Annahme die Antwort verloren, liefert die Wiederholung mit derselben Request\-ID genau die ursprüngliche Batch\-ID\. Zwei gleichzeitige identische Einreichungen mit demselben Schlüssel erzeugen nur einen Batch\. Nach einem Wechsel des ursprünglich angegebenen Branches verweist eine identische Wiederholung weiterhin auf den zuerst gebundenen Snapshot\. Nach einer Live\-Änderung der Batch\-Priorität gibt eine identische Wiederholung die alte Batch\-ID zurück und erhält den aktuellen Wert\. Eine abweichende Einreichpriorität oder eine geänderte Auswahl unter demselben Schlüssel liefert Exitcode 2 und lässt den angenommenen Batch unverändert\. Ein unabhängiger Aufruf mit neuer Request\-ID erhält seine eigene Batch\-ID\. Eine vollständig übertragene leere Liste und ein erfolgreich aufgelöstes <code>--all</code> mit null Tests werden jeweils mit Exitcode 2 ohne startbaren Batch abgewiesen\. Halte die dauerhafte Annahme der ersten Einreichung vor dem Commit an\. Bis dahin meldet kein Client eine erfolgreiche Annahme\. Verliere die Antwort nach dem Commit, ändere die Live\-Priorität über einen anderen Client und wiederhole den ursprünglichen Auftrag nach Dienstneustart\. Im Textmodus steht allein die ursprüngliche Batch\-ID, in JSON stimmt batch\_id mit ihr überein\. Das Register enthält für diese Codequelle genau einen solchen Auftrag mit der zuletzt bestätigten Priorität\. Reiche dieselbe Request\-ID außerdem für eine zweite Codequelle ein\. Diese erhält einen eigenen Batch, und Wiederholungen in beiden Quellen finden jeweils den richtigen Auftrag\.
73. **Betrieb aus Skripten\.** Ein Skript setzt die Priorität eines offenen Batches per <code>batch set-priority</code>\. Monitor und zweiter CLI\-Client zeigen den bestätigten Wert für genau diese Batch\-ID\. Eine Änderung der Runner\-Slots ist dort ebenfalls sichtbar\. Die manuell gestartete Kalibrierung liefert je Workerzahl ein abfragbares Ergebnis\. Eine ungültige Konfigurationsänderung lässt den bisherigen Wert bestehen\. Ein Skript fordert eine Nachmessung an und sieht die Vormerkung bis zum nächsten erforderlichen Erstlauf\. Es bricht eine laufende Kalibrierung anhand ihrer ID ab und liest den Endstatus und das erhaltene Dauerlimit über einen zweiten Client\. Senke außerhalb einer Kalibrierung das Slotlimit eines Hosts von drei auf eins, während drei Versuche laufen\. Nach dem ersten und zweiten freigegebenen Slot bleiben zwei beziehungsweise ein Slot belegt\. Ein geeigneter startbereiter Versuch darf erst beginnen, wenn auch der dritte Slot wieder frei ist\. Ändere die Priorität eines von zwei offenen Batches über den ersten Client\. Der zweite liest beide Werte nach Batch\-ID\. Prüfe einen zulässigen und einen ungültigen Konfigurationswert über die Skriptschnittstelle mit getrennter Diagnose\. Unterscheide die erfolgreiche Kalibrierreihe mit gespeichertem Gewinner von der abgebrochenen Reihe und verwende bei jeder Abfrage die zurückgegebene Kalibrier\-ID\.
74. **CI\-Ergebnisse und Abbruch\.** Ein Skript liest die JSON\-Ausgabe und unterscheidet anhand der dokumentierten Exitcodes erfolgreiche Tests, Testfehler, ungültige Eingaben, Infrastrukturfehler und expliziten Batch\-Abbruch\. Nach Unterbrechen von <code>batch wait</code> läuft der Batch weiter\. Ein ausdrücklich abgebrochener Batch schützt ausstehende Pflichtdaten bis zur Serverbestätigung\. Treffen Abbruch und letztes Pflichtresultat in beiden Reihenfolgen ein, behalten erneutes Warten und Serverneustart den zuerst festgeschriebenen Ausgang bei\. Ein vorübergehend blockierter Batch bleibt offen\. Bei endgültigem Infrastrukturfehler ohne sichere Fortsetzung endet das Warten mit 3, auch wenn ein Test nie gestartet wurde\. Nachgelieferte Versuchsdaten bleiben abrufbar, die ausgegebene Entscheidung bleibt bestehen\. Halte den regulären Abschluss unmittelbar vor seinem Commit an und starte den Dienst neu\. Es darf kein dauerhaftes letztes Pflichtresultat ohne den zugehörigen regulären Endzustand geben\. Bei einem Neustart nach diesem Commit sind beide vorhanden\. Ein späterer Abbruch ändert den regulären Exitcode \(0 bei Erfolg, 1 bei Testfehler\) nicht\. Gewinnt im getrennten Durchlauf der Abbruch den Commit, bleibt der Exitcode 4 auch nach einer verspäteten Lieferung\. Halte in einem weiteren Abbruchlauf einen Test vor seiner ersten Freigabe fest, während ein anderer noch Daten liefert\. Gib anschließend einen geeigneten Slot frei\. Ab dem dauerhaften Endzustand zählt die Ablaufspur null neu erteilte Freigaben für diesen Batch\. Der erste Test bleibt als nie gestartet sichtbar und die Lieferung des laufenden Versuchs bleibt abrufbar\. Nach einem zuerst festgeschriebenen endgültigen Infrastrukturfehler bleibt der Exitcode bei späterer Versuchsmeldung 3\. Unterbrich die Verbindung eines wartenden Clients vor dessen Antwort\. Führe den Fall so aus, dass der Client den Verbindungsverlust lokal mit Exitcode 3 meldet\. Ein zweiter Client muss denselben noch offenen Batch weiter abfragen können\. Lasse ihn regulär mit einem Testfehler enden\. Erneutes Warten ergibt 1, während der Abruf der schon bestätigten Pflichtdatei mit 0 endet und die erwarteten Bytes liefert\. Stelle dem den bereits dauerhaft festgeschriebenen Infrastrukturfehler eines anderen Batches mit Exitcode 3 gegenüber\. Beende Pytest aus dem Repository mit pytest\.exit und Originalcode 0, während Tests ausstehen\. Prüfe getrennte Aufrufe und eine gemeinsame Sitzung\. batch wait liefert vor und nach Neustart 4, batch show enthält den ursprünglichen Code und Grund\. Wiederhole mit einem von 0 verschiedenen Pytest\-Code sowie nach dem letzten vollständigen Test\. Halte den Steuerungsserver nach dem letzten Ergebnis\-Commit vor der Zeitbeobachtung an\. Ein dann begonnener Aufruf von <code>batch wait</code> muss bis zum Ende der laufenden Erfassung warten und danach den festgeschriebenen Ausgang liefern\. Wiederhole mit Prozessausfall in derselben Lücke\. Nach dem Neustart bleibt der Ausgang abrufbar, die fehlende Beobachtung wird ausgewiesen\.
75. **SSH\-Identität und Runner\-Betrieb\.** Ein registrierter Runner akzeptiert eine unbeaufsichtigte Anmeldung mit dem freigegebenen Schlüssel\. Bei abweichendem Hostschlüssel, Passwortpflicht oder interaktiver Rückfrage kommt keine Arbeitsübertragung zustande\. Zwei weitere Übertragungen zum selben Runner verwenden die authentifizierte Verbindung wieder\. Der über SSH als Runner registrierte Steuerungshost durchläuft dieselben Slot\- und Bereinigungsprüfungen\. Unterscheide neue SSH\-Authentifizierungen und die darüber übertragenen einzelnen Aufträge\. Unterbrich die zuerst bestätigte Verbindung und verwende für den Neuaufbau nacheinander einen abweichenden und den registrierten Hostschlüssel\. Im ersten Fall erhält der Runner keinen Auftrag\. Nach erfolgreicher erneuter Prüfung und Public\-Key\-Anmeldung benutzen zwei weitere Übertragungen die neue Verbindung\. Prüfe beim als Runner registrierten Steuerungshost ein ausgeschöpftes Slotlimit und ausstehendes Cleanup jeweils getrennt vor der nächsten Startfreigabe\. Beobachte am selben Runner drei nacheinander abgeschlossene Blockdialoge\. Bei unterstützter Wiederverwendung und verfügbarem Kanal können mehrere Starts über denselben Kanal laufen\. Prüfe bei einem Verbindungswechsel die erneute Prüfung der Hostidentität\.
76. **SQLite 3 auf dem Steuerungshost\.** Ein Versuch mit Ergebnis, Artefaktzuordnung, Bestätigung und Laufzeit wird über den Steuerungsserver gespeichert\. Die lokale Datenbank ist als SQLite\-3\-Datenbank lesbar\. Ein Dienstabbruch vor dem Commit hinterlässt keine Teilzuordnung\. Nach einem Commit vor Auslieferung des ACK liefert die Dienstabfrage nach Neustart dieselben IDs und Laufzeiten, die identische Wiederanlieferung dieselbe Bestätigung\. Starte den Dienst über die CLI und prüfe seinen Status\. Trenne einen geordneten Stopp von zwei erzwungenen Prozessenden vor bzw\. nach dem Commit\. Vor Commit fehlen Ergebnis und Artefaktzuordnung gemeinsam, der Runner hält seine unbestätigte Lieferung\. Nach Commit und verlorenem ACK bleibt das vollständig gespeicherte Pflichtartefakt lesbar\. Die identische Wiederzustellung liefert dieselbe Bestätigung und erzeugt weder einen zweiten logischen Abschluss noch einen zweiten Laufzeitwert\. Öffne eine Datenbank aus v1\.0\.1 zweimal\. Vergleiche Versuchsschlüssel, Startdaten samt Parametern, Ergebnisbindung, Zeitstempel und Laufzeiten vor und nach der Umstellung\. Die Integritätsprüfung muss erfolgreich sein\.
77. **Nutzbarer Disk\-Platz ohne Anwendungsquote\.** Auf einem Testdateisystem mit ausreichendem Platz kann ein Versuch sein Arbeitsverzeichnis vergrößern und der Runner weitere geprüfte Objekte im gemeinsamen Cache veröffentlichen\. Es greift keine ShardPacer\-Größenobergrenze\. In einem getrennten Lauf mit 10 GB eingestelltem Mindestfreiraum pausiert ein neuer Start beim Unterschreiten der Schwelle, während aktive Bereiche geschützt bleiben\. Wähle ein kleines Transportlimit und vergrößere die privaten Schreibdaten desselben laufenden Versuchs deutlich darüber hinaus\. Vergleiche bei einstellbaren 10 GB den Freiwert unmittelbar unter und genau auf der Startschwelle\. Bei erfüllten übrigen Startbedingungen wird die wartende Arbeit ab Erreichen der Schwelle zugelassen\. Die Prüfung bezieht sich auf das Dateisystem der Arbeitsverzeichnisse\.
78. **Vergleichbarkeit nach Änderungen\.** Zwei Batches nutzen auf vergleichbaren Hosts die jüngste gültige Laufzeit derselben Quelle, desselben Adapters und derselben vollständigen Node\-ID\. Ändere ausschließlich ein Hilfsmodul\. Das neue Manifest trennt die exakte Ausführungsidentität, die Hostabdeckung bleibt erhalten\. Bei gleichem Inhalt und anderer Umgebung, Hardware oder Leistungsklasse bleiben getrennte Messreihen\. Wechselnde Checkout\-Pfade und reine Commit\-Metadaten trennen keine Reihe\.
79. **Planungswerte für den Startpfad\.** Bei gefüllter Laufzeithistorie lassen sich die für den aktuellen Plan verwendeten Test\-Host\-Schätzungen im Speicher des Rust\-Schedulers beobachten\. Ein freier Slot kann anhand des gültigen Plans bedient werden, ohne auf eine noch laufende lokale Planverbesserung warten zu müssen\. Erfasse Aufbau, Einzelereignis und gewöhnliche Startfreigabe getrennt\. Beobachte bei gefüllter Warteschlange einen veralteten und einen gültigen Eintrag nach zwei gezielten Änderungen\. Vergleiche die resultierenden Starts mit einer unabhängigen vollständigen Referenzreihung\. Instrumentiere für den gewöhnlichen Start Sortierungen des Gesamtbatches und Datenbankabfragen nach Planungswerten\. Beide Zähler bleiben dort null\. Notwendige dauerhafte Buchungen werden getrennt erfasst\.
80. A hat Priorität 10, B Priorität 5 und C Priorität 0\. Die letzten zwei Tests von A laufen auf H1 und H2\. Auf dem freien, bereinigten H3 startet B schon vor der letzten dauerhaften Pflichtbestätigung von A\. B darf vor A enden, beide Aufträge behalten ihre Ergebnisse und Endzustände\. Eine laufende Bereinigung auf H3 verschiebt den Start bis zur Freigabe\. Wird C vor der Freigabe höher als B priorisiert, startet C\. Wird erneut Pflichtarbeit für A startbar, greift deren Vorrang ab der nächsten freien Ressource\.
81. **Testidentität bei gleichem und geändertem Code\.** Zwei Batches desselben parametrisierten Tests in verschiedenen Checkouts behalten bei gleichem Inhalt die exakte test\_id und liefern getrennte Ergebnisse\. Ändere nacheinander Testcode, Fixture, Produktcode und eine weitere Codedatei\. Jedes neue Manifest erzeugt eine eigene test\_id\. Der Laufzeitschlüssel bleibt bei gleicher Quelle, Adapter und voller Node\-ID stabil\. Verschiedene Quellen, Adapter, Pfade und Parameterkennungen ergeben verschiedene Schlüssel\. Vergleiche die typisierten Parameter 1 und „1“ mit gleicher Anzeige\. Ihre exakten IDs bleiben getrennt\. Bei mehrdeutiger Zuordnung oder widersprüchlichem Nachweis findet keine Übernahme statt\. Ein erneuter Batch erhält immer sein eigenes Ergebnis\. Prüfe getrennte Leistungs\- und Umgebungsprofile und die Adaptervariation aus AK\-99\.
82. **Runner im laufenden Batch zuschalten\.** Der Testtreiber reicht einen Batch mit zwei unabhängigen Tests T1 und T2 ein\. H1 ist der einzige registrierte Runner und hat einen Slot\. T1 belegt ihn und wartet auf die Freigabe des Testtreibers\. T2 ist startbereit\. Während T1 läuft, registriert der Testtreiber H2 mit <code>shardpacer runner add H2 --ssh ZIEL --slots 1</code>\. Nach erfolgreicher SSH\-Anmeldung und Hostschlüsselprüfung muss T2 auf H2 starten, bevor der Testtreiber T1 freigibt\. Die Versuchshistorie zeigt für T1 auf H1 und T2 auf H2 dieselbe Batch\-ID und jeweils genau einen Start\. Beide Pflichtresultate werden bestätigt\. Der Steuerungsserver läuft dabei durchgehend ohne Neustart\. In einer zweiten Ausführung mit abweichendem SSH\-Hostschlüssel erhält H2 keine Startfreigabe\. T1 läuft auf H1 weiter\. Wiederhole die Zuschaltung mit einem zweiten wartenden Batch höherer Priorität und genau einem freien geeigneten Slot auf H2\. Belege anhand der Startfreigabe, dass der höher priorisierte Batch diesen Slot zuerst erhält\. Der bereits laufende Versuch auf H1 behält seine Versuchs\-ID\.
83. **Pytest\-Repository ohne Anpassungen ausführen\.** Ein unveränderter Checkout enthält gewöhnliche Pytest\-Tests, eine parametrisierte Auswahl, eine vorhandene conftest\.py und ein vom Repository benötigtes Plugin\. Ein einfacher zweiter Checkout enthält nur ein Testmodul\. Auf beiden vergleicht der Testtreiber den regulären Pytest\-Aufruf mit <code>shardpacer batch submit --all</code> bei identischem Snapshot und gleicher Umgebung, jeweils an der unterstützten Pytest\-Untergrenze und mit der Referenzversion\. Die gesammelten Node\-IDs, Einzelergebnisse einschließlich eines absichtlich fehlschlagenden Tests im ersten Checkout und der Batch\-Ausgang entsprechen der Referenz\. Vor und nach dem Auftrag stimmen die Eingabedateien byteweise überein\. Kein Checkout enthält ShardPacer\-Dateien, zusätzliche Marker oder Adapter\-Hooks\. Verwende für die Plugin\-Gegenprobe ein in der regulären Umgebung des ersten Repositories installiertes Plugin, das bei der Collection zwei unterscheidbare Parameterfälle erzeugt\. Vergleiche deren vollständige Node\-IDs und einzelne Ausgänge mit direktem Pytest\. Das Auslassen des Plugins muss im Vergleich erkennbar sein\.
84. **Vorgegebene Gruppen und unabhängige Tests im selben Batch\.** Eine unveränderte Suite enthält A, B, C und D\. Der Testtreiber reicht alle vier Tests ein und gibt über die CLI die Gruppen B/A und B/D an\. A, B und D erscheinen jeweils einmal in derselben Pytest\-Session auf demselben Runner, mit identischer Prozesskennung, einmaligem Aufbau und Abbau der gemeinsamen Session\-Fixture und derselben Reihenfolge wie im Referenzlauf\. C läuft bei zwei freien geeigneten Hosts parallel auf dem anderen Runner\. Auch bei einer Transportblockgrenze von einem Test bleibt die gemeinsame Session erhalten\. Der Lauf über die externe Gruppendatei ergibt dieselbe Gruppierung und dieselben Einzelresultate\. Ein zweiter Batch ohne Vorgabe erbt die Gruppierung des ersten nicht\. Mache auch den zweiten Batch beobachtbar\. Wähle darin A und D desselben Snapshots ohne Gruppenvorgabe und ohne zwingenden gemeinsamen Zustand\. Beide Hosts sind frei und geeignet, und die bekannten Laufzeiten begünstigen parallele Ausführung\. Halte A nach seinem Start an\. D startet auf dem anderen Host, bevor A freigegeben wird\.
85. **Standardverteilung und begründete gemeinsame Ausführung\.** Mit leerer Laufzeitdatenbank, ohne Gruppenoption und ohne ShardPacer\-Metadaten führt der Testtreiber zwei unabhängige, startbereite Tests mit zwei geeigneten Hosts zu je einem freien Slot aus\. Bei einem früheren Abschluss durch parallele Belegung überlappen sich die Versuche auf beiden Hosts\. In einem zweiten unveränderten Checkout stellt ein reguläres Pytest\-Plugin einen für die ganze Auswahl benötigten veränderlichen Sitzungszustand her\. Dem Adapter ist diese Eigenschaft bekannt\. Er meldet den konkreten Grund und führt die ursprüngliche Auswahl in einer Session aus\. Reihenfolge laut Plugin, bis zum Gruppenende benötigte Schreibdaten, Fixture\-Abbau und Einzelergebnisse entsprechen dem direkten Pytest\-Aufruf\. Nach den Einzelbestätigungen und dem Gruppenabbau ist der gemeinsame Schreibbereich bereinigt\. Lege in der gebundenen Gruppe eine ausschließlich versuchseigene Datei und eine vom Folgetest benötigte Fixture\-Datei an\. Prüfe nach dem jeweiligen ACK die getrennte Behandlung beider Pfade und den Zugriff des Folgetests auf seinen gemeinsamen Zustand\. Nach der sicheren Gruppengrenze und dem letzten erforderlichen ACK prüft der Runner die Rücksetzung\. Die nächste Belegung findet keine der beiden Dateien vor\.
86. **Gruppenvorgaben vollständig und wiederholbar einreichen\.** Eine Node\-ID mit Leerzeichen, Komma und Parameterklammern erreicht die Gruppe über beide Eingabeformen unverändert\. Ein unbekanntes oder außerhalb der Auswahl liegendes Mitglied, eine leere Gruppenvorgabe und eine unvollständige JSON\-Datei führen zu Exitcode 2 ohne startbaren Teilbatch\. Eine Wiederholung mit derselben Request\-ID, Auswahl und gleichwertigen Gruppen über CLI oder Datei liefert dieselbe Batch\-ID, auch nach Dienstneustart\. Bei geänderten Gruppen liefert dieselbe Request\-ID Exitcode 2\. Der ursprüngliche Batch behält seine Gruppen\. Vergleiche bei gleicher Auswahl die überlappenden Gruppen B/A und B/D mit der bereits zusammengefassten Gruppe D/B/A aus der Datei\. Beide beschreiben denselben Verbund und ergeben unter derselben Request\-ID dieselbe Batch\-ID\. Entferne danach D nur aus dem Verbund, während D Teil der Testauswahl bleibt\. Die Wiederholung scheitert mit 2 und der gespeicherte Verbund enthält weiterhin A, B und D\.
87. Der Rust\-Server sendet die Startfreigabe an den in Rust implementierten Pytest\-Adapter\. Dieser meldet den Abschluss eines echten Pytest\-Versuchs zurück und verarbeitet das ACK des Servers\. Die drei Nachrichten verwenden UTF\-8\-JSON der Version 1 mit genau einer Nachricht pro Zeile\. Der Test liefert eine Nachricht in zwei Teilstücken und liefert mehrere Zeilen in einem Lesevorgang\. Eine beim Verbindungsabbruch unvollständige Nachricht verändert den Zustand nicht\. Eine unbekannte Version meldet einen Protokollfehler\. Bricht die Verbindung nach dem dauerhaften Speichern und vor Empfang der Bestätigung ab, erhält die erneute Zustellung mit denselben Kennungen dieselbe Bestätigung\. Ergebnis und Pflichtartefakte bleiben genau einmal zugeordnet\. Schneide eine Zeile innerhalb eines mehrbyteigen UTF\-8\-Zeichens\. Liefere in einer zweiten Probe ein vollständig parsebares JSON\-Objekt zunächst ohne das abschließende LF\. Bis zum LF bleiben Startzähler und gespeicherter Abschlussstatus unverändert\. Schließe die Verbindung vor dem LF und liefere die vollständige Zeile auf der neuen Verbindung\. Jedes gültige Ereignis wird unter seinen ursprünglichen Kennungen genau einmal wirksam\. Für eine vollständige Zeile unbekannter Version weist die Spur die Diagnose und den unveränderten Fachzustand nach\. Vergleiche Batch\-, Test\- und Versuchs\-ID von Start, Abschluss und ACK sowie Zielhost und Belegungs\-ID des Starts mit der Freigabe\. Prüfe bei einer mehrteiligen Gruppenlieferung die Reihenfolge der gebundenen Mitgliedskennungen und die abschließende Anzahl\. In der Gegenprobe mit pytest \-s bleiben binäre Ausgaben zweier Tests einschließlich eines absichtlich unterbrochenen Tests getrennt lesbar\.
88. **Eine Sitzung über drei Transportblöcke\.** Auf einem geeigneten Slot erhält ein Batch zwölf kompatible unabhängige Tests desselben Moduls in drei Transportblöcken zu je vier\. Die beiden Folgeblöcke werden nacheinander während der laufenden Sitzung angeboten\. Ein Vergleichslauf startet Pytest einmal pro Block\. Mit aktivierter Fortführung weist die Spur für alle drei Blöcke dieselbe Belegungs\- und Sitzungskennung, genau einen Pytest\-Start und vor jedem der zwölf Setups eine aktuelle Serverfreigabe nach\. Node\-IDs, Fixture\-Lebensdauer, Subtests, Ausgänge und Pflichtartefakte stimmen mit einem normalen Pytest\-Aufruf derselben Auswahl überein\. Versuchseigene Schreibdaten sind zwischen unabhängigen Tests isoliert\. Für beide Varianten werden Prozessstarts und die Zeit bis zum letzten dauerhaften Einzel\-ACK erfasst\. Ein zweiter Batch mit demselben Snapshot erhält nach allen ACKs und geprüftem Cleanup eine neue Sitzung\. Unterscheide die zwölf unabhängigen Startfreigaben von einer einmaligen Freigabe für eine ausdrücklich unteilbare Gruppe\. In einem getrennten Lauf entziehe einer noch nicht begonnenen unabhängigen Einheit bei bereits gepuffertem Folgeblock den Vorrang\. Deren Setup bleibt aus, bis eine aktuelle Freigabe vorliegt\. Verzögere beim letzten Versuch erst das Einzel\-ACK und danach die Bereinigung\. Der nächste Batch erhält die Belegung erst nach beiden Ereignissen\. Halte einen fertig gepufferten Folgeblock vor der bestätigten Übergabe an\. Weder Arbeitsbereich noch veröffentlichter Cacheinhalt dürfen schon durch diese Folgelieferung verändert sein\. Nach Übergabe an der sicheren Grenze werden fehlende Inhalte geprüft und bereitgestellt\. Verwende getrennte Schreibmarker für einen unabhängigen Einzelversuch und noch benötigten gemeinsamen Zustand und kontrolliere ihre jeweiligen Lebensdauern\.
89. **Nachforderung und Live\-Priorität\.** Ein kontrollierter Vergleich verwendet denselben Batch, dieselben Referenzzeiten und zwei geeignete Runner\. Nach dem Start wird ein Runner gebremst\. Auf ihm läuft ein Versuch, weitere unabhängige Tests sind dort bereits vorgemerkt\. Der freie Runner fordert nach und startet mindestens einen dieser noch nicht begonnenen Tests\. Der Quellrunner kann ihn mit der alten Zuteilung nicht mehr starten\. Die Spur zeigt je Test genau einen regulären Start, den Verbleib des laufenden Versuchs auf seinem Slot und ein früheres letztes dauerhaftes Pflicht\-ACK als bei eingefrorener Vorverteilung unter derselben Bremsung\. In einem zweiten Durchlauf wird ein auf diesem Slot startbereiter anderer Batch vor der nächsten Startfreigabe höher priorisiert, während ein vorgegebener Verbund läuft\. Der Verbund bleibt in Reihenfolge und Prozess zusammen\. An der nächsten sicheren Grenze endet die alte Sitzung, der höher priorisierte Batch erhält nach bestätigter Slotfreigabe den nächsten Start in einer frischen Sitzung\. Ein bereits vorgemerkter unabhängiger Test des alten Batches startet erst nach erneuter gültiger Freigabe\. Gib am Zeitpunkt der Nachforderung eine gebundene Restarbeit von sechs Zeiteinheiten auf H1 vor\. Eine dort erst vorgemerkte unabhängige Einheit benötigt anschließend drei, auf dem sofort freien H2 einschließlich Nachforderung und Pflichtbestätigung vier\. Prüfe bei gleichen übrigen Bedingungen die Prognosen neun und sechs für den Batch, die neue Generation und genau einen tatsächlichen Start der umgeteilten Einheit\. Bei einer schon versandten alten Freigabe muss vor dem Start auf H2 deren Unwirksamkeit nachgewiesen sein\.
90. **Vorrang einer zulässigen Endkopie vor dem Nachfolger\.** A hat genau einen noch laufenden Test, B einen startbereiten Test\. Auf einem zweiten geeigneten Host erhält eine zulässige Endkopie mit früherer prognostizierter Pflichtbestätigung den Slot vor B\. In zwei unabhängigen Gegenproben ist das Kopienrecht auf dem Host schon verbraucht oder die Kopie würde später fertig\. In beiden Fällen beginnt B auf dem freien Host\. Die Vergabe bleibt bei zwei zeitgleichen Slotmeldungen und Wiederanlauf eindeutig\. Vergleiche bei acht verbleibenden Zeiteinheiten des Originals Kandidaten mit Gesamtkosten sieben, acht und neun bis zur dauerhaften Bestätigung\. Auch ein schnellerer Testkörper verliert den Vorteil, wenn Vorbereitung und Rücklieferung ihn aufzehren\. Ohne vergleichbare Messdaten startet keine Kopie\. Wiederhole die Auswahl bei zwei noch laufenden Originalen mit sonst erreichter Endphase\. Der freie Slot geht an den startbereiten Nachfolger\.
91. **Endphase einer tatsächlich gestarteten Pflichtgruppe\.** A besteht nur noch aus dem unteilbaren Verbund A1, A2, A3 auf H1\. Ein Haltepunkt in A1 belegt, dass A2 und A3 noch nicht begonnen haben\. Nach Start des Verbunds beginnt B auf dem freien H2 vor Freigabe von A1\. Die drei Mitglieder bleiben im selben Prozess\. In der Gegenprobe ist die Gruppe nur reserviert und vorgeladen, A ist vor Gruppenstart blockiert\. H2 beginnt B erst nach tatsächlichem Start der Gruppe oder einer geänderten Rangfolge\. Vergleiche die Session\-ID, Reihenfolge, Einzelergebnisse und Fixture\-Ereignisse der drei Gruppenmitglieder mit dem direkten Pytest\-Aufruf\. Fordere nach dem Start von A1 auf H2 weitere Arbeit an\. Kein Restmitglied der Gruppe darf einzeln dorthin wechseln\. In der nur vorgeladenen Variante werden Wartegrund, veraltete Freigabe und tatsächlicher neuer Gruppenstart getrennt protokolliert\. Bei gleicher Rangfolge eröffnet erst der nachgewiesene Start unter der aktuell gültigen Gruppenfreigabe die Endphase\.
92. **Dauerhaftes ACK für Abbruch und Infrastrukturfehler\.** Der echte Adapter meldet den kontrollierten Abbruch eines gestarteten Versuchs\. Für das weiterhin benötigte Ergebnis lässt der Adapter einen Ersatzversuch zu\. Nach dauerhafter Speicherung seines Status geht das erste ACK verloren\. Der Runner liefert denselben Status mit derselben Versuchs\-ID erneut\. Nach Neustart bestätigt der Server denselben Inhalt erneut\. Genau ein dauerhafter Versuchsabschluss ist gespeichert\. Nach geprüftem Cleanup ist der Slot frei\. Der logische Test steht bis zum verwertbaren Ersatzresultat aus\. Wiederhole den Ablauf mit einem bestätigten Infrastrukturfehler\. Das ACK bestätigt die dauerhafte Übernahme dieses Versuchsausgangs\. Fehlt ein für den jeweiligen Status verpflichtender Nachweis, bleibt das ACK bis zur vollständigen Lieferung aus\. Prüfe die tatsächlichen Zähler nach verlorenem ACK, Wiederzustellung und Neustart\. Ein vollständig quittierter Abbruch oder Infrastrukturfehler zählt einmal als abgeschlossener Versuch und lässt den logischen Test im offenen Batch ausstehen\. Lasse den erforderlichen Ersatzversuch mit einem echten Pytest\-Assertionsfehler enden\. Sobald dessen Pflichtdaten dauerhaft gespeichert sind, ist der logische Test genau einmal mit dem fachlichen Ausgang fehlgeschlagen abgeschlossen\. Eine erneute Zustellung der beiden Versuche erhält ihre jeweilige Bestätigung und alle Zähler\. Halte getrennt für beide Statusarten einen verpflichtenden Grund, die Phase oder die richtigen Nachweisbytes zurück\. Bis zur inhaltsgeprüften dauerhaften Zuordnung bleibt die Belegung gebunden\. Unterbrich den Runner zwischen Commit und ACK\-Empfang\. Gleiche die Belegung ab, stelle dieselben Daten erneut zu und verzögere gezielt den Cleanup\. Erst die bestätigte Rücksetzung gibt den Slot frei\. Verzögere die Bestätigung eines durch pytest\.exit unterbrochenen Versuchs\. Prüfe bei Wiederzustellung dessen Pflichtnachweise und zensierte Laufzeit, das einzelne ACK und die Freigabe nach Cleanup\. Ein parallel begonnener Test darf sein eigenes Ergebnis nach dem Batch\-Ende liefern\. Führe den sequenziellen Ersatz bei Pytest ohne zusätzliche Freigabeoption durch\. Wiederhole mit \-\-no\-retry und \-\-no\-retry\-test NODEID\. In beiden Ausschlussfällen bleiben das logische Ergebnis ausstehend, der Grund sichtbar und der Versuchszähler nach Neustart unverändert\. Eine unveränderte ältere Einreichung ohne gespeicherte Option verwendet den Standard\. Eine verspätete Bestätigung der alten Belegung darf auch nach Wiederzustellung im Bündel keine neue Belegung freigeben\.
93. **Collection\-Fehler vor Batchannahme\.** Bei batch submit \-\-all sammelt Pytest zunächst ein gültiges Modul ein und scheitert anschließend beim Laden eines zweiten Moduls oder seiner conftest\.py\. Die JSON\-Diagnose nennt collection\_error, Collection\-ID, Snapshot, betroffenen Pfad und ursprüngliche Pytest\-Diagnose\. Der Einreichaufruf endet mit 2\. Es gibt keine erfundene Test\- oder Versuchs\-ID, keinen startbaren Batch, keine Teststarts und keine belegte Request\-ID\. Ein Fehler vor der ersten Node\-ID hat dieselbe Wirkung\. Ein korrigierter Stand lässt sich danach mit dem zuvor ungebundenen Schlüssel einreichen\. Lies die tatsächliche Diagnose des Rust\-Adapters auf dem Steuerkanal und vergleiche Version, Nachrichtentyp, Collection\-ID, Snapshot, Ursprung und ursprüngliche Pytest\-Diagnose mit der CLI\-Ausgabe\. Prüfe auch einen Fehler, den ein beteiligter Collector als Collection\-Fehler meldet\. Bei partieller Collection bleiben die Startzähler aller bereits gefundenen Tests null\. Eine erfolgreich ausgeführte Collection mit leerer Auswahl wird als leere Auswahl abgelehnt\. Nach erfolgreicher Korrektur des Stands und Annahme mit demselben bislang freien Schlüssel ergibt die identische Wiedereinreichung dieselbe Batch\-ID\. Im Gegenfall sammelt Pytest vollständig und ein Test schlägt erst in der Ausführung fehl\. Die Einreichung gelingt und batch wait meldet den fachlichen Testfehler mit Exitcode 1\.
94. **Gesamte Auswahl in einem Pytest\-Aufruf\.** In einem unveränderten Pytest\-Checkout erzeugt ein Test einen Datensatz für einen späteren Test in einer externen Testdatenbank\. Der Bediener reicht die Sammlung mit \-\-single\-session ein\. Auch bei zwei freien Hosts und mehreren Transportblöcken laufen alle Mitglieder in genau einem Pytest\-Prozess auf einem Host in Referenzreihenfolge\. Ausgänge, Fixture\-Abbau und Einzelergebnisse entsprechen direktem Pytest\. Der Fall wiederholt die Prüfung mit \-\-all, \-\-test und \-\-tests\-from\. Dieselbe Request\-ID mit derselben Option liefert denselben Batch, eine geänderte Option ergibt Exitcode 2\. Ein anderer Batch mit unabhängigen Tests verwendet ohne die Option die Standardverteilung\. Ordne die einzeln ausgewiesenen Zeiten und Ergebnisse beider Tests ihren jeweiligen Test\- und Versuchskennungen zu\. Prüfe je Auswahlform die tatsächlich gestartete Prozesskennung, die Referenzreihenfolge und die Menge der bestätigten Einzelresultate\. Vergleiche den Inhaltsstand der eingereichten Repository\-Dateien vor und nach den Läufen sowie wirksame Konfiguration, Plugin und Fixture\-Ereignisse mit dem direkten Pytest\-Aufruf\. Wiederhole eine identische Einreichung nach Dienstneustart und zwischenzeitlicher Änderung der Live\-Priorität\. Sie liefert dieselbe ID und ursprüngliche Auswahl\. Die Wiederholung mit geänderter Sitzungsoption belässt den ursprünglichen Auftrag in seiner angenommenen Form\.
95. **Runner während Session und Rückübertragung abmelden\.** H1 hält eine offene Pytest\-Session mit einem noch vorgemerkten unabhängigen Test\. Der Bediener meldet H1 mit runner remove ab\. Ein begonnener Test oder unteilbarer Verbund erreicht seine sichere Grenze, der vorgemerkte unabhängige Test startet auf H2\. Zwischen Upload und ACK unterbricht der Treiber die Verbindung und startet den Steuerungsdienst neu\. H1 darf unter seinen alten Kennungen nachliefern und aufräumen\. Ein zweites remove ist idempotent\. Der Status wechselt erst nach allen Einzel\-ACKs und geprüftem Cleanup von draining auf abgemeldet\. Während H1 in draining oder abgemeldet ist, lösen verspätete Freigaben und Wiederverbindungen dort keinen weiteren Start aus\. Eine Gegenprobe hält die Antwort auf eine zuvor versandte Freigabe zurück\. Der Host bleibt beim Abgleich in draining\. Eine vor der Wiederverbindung nachweislich unbenutzte und gesperrte Freigabe löst auch bei verspäteter Zustellung keinen Start aus\. Verzögere nach dem letzten dauerhaften Einzel\-ACK den Nachweis der Rücksetzung\. Trotz wiederhergestellter SSH\-Verbindung bleibt H1 in draining und erhält keinen neuen Start\. Erst nach geprüfter Rücksetzung der letzten Belegung darf die Abmeldung enden\. Eine wiederholte alte Belegungsmeldung ändert den erreichten Zustand nicht\. Beobachte über einen zweiten CLI\-Client dieselbe Hostkennung und den gespeicherten Zustand nach dem Dienstneustart\. Verfolge die erneut zugestellten Pflichtdaten bis zum letzten Einzel\-ACK\. Das wiederholte runner remove und eine alte Freigabe lassen laufende Belegung und Kennungen bestehen\. Eine abgebrochene Startübergabe blockiert die Abmeldung nach nachgewiesenem Nichtstart und wiederholbarer Bereinigung nicht\.
96. **Ausgesetzter Lernvorrang und ausdrückliche Nachmessung\.** Ein erforderlicher Lernversuch auf H2 überschreitet mit sicherem Ersatzweg die Zeitschwelle\. Nach bestätigtem Abbruch und Neustart wird bei erneutem identischen Batch ein freier noch ungemessener H3 vor H2 gewählt\. Sind H1 und H3 bereits vermessen und schneller, erhält H2 keinen automatischen Lernvorrang\. Ist allein H2 frei und geeignet, bleibt ein regulärer Start möglich\. In unabhängigen Gegenproben mit demselben Ausgangsstand gilt Folgendes\. Mit neuer Leistungsidentität wird H2 neu bewertet\. Eine ausdrückliche Nachmessung für denselben Stand erzeugt bis zur nächsten passenden Einreichung null Starts und verbraucht die Freigabe bei genau einem erforderlichen Erstlauf\. Geschätzte und unvollständige Werte bleiben getrennt von echten Messungen\. Nach einer ausdrücklich angeforderten Nachmessung und einem Neustart bleibt die Freigabe offen, wenn ein anderer Test auf H2 oder derselbe Test auf einem anderen Host läuft\. Erst der nächste passende, ohnehin erforderliche Erstlauf auf H2 verbraucht sie\. Gleiche die Startzahlen je Batch und Test vor und nach einem weiteren Neustart ab\. Weder die Freigabe selbst noch eine wiederholte Zustandsmeldung bewirkt einen Zusatzstart\. Mit einem konfigurierten Zuschlag von zehn Minuten und einer gemessenen Referenz von 120 Minuten kann der sichere Abbruch erstmals bei 130 Minuten erfolgen\. Eine bloße Schätzung der schnellen Referenz reicht auch dann nicht\.
97. **Hostreservierung, Kandidatenlimit und Abbruch der Kalibrierung\.** Das Dauerlimit von H1 beträgt vier\. Bei der Kalibrieranforderung läuft dort noch reguläre Arbeit\. Weitere reguläre Starts auf H1 warten während der Reservierung\. Die Reihe beginnt erst, wenn der bereits belegte Slot nach Upload und Cleanup frei ist\. Im reservierten Lauf sind nacheinander vier, sechs und acht zulässige Worker wirksam\. Die Gesamtzeiten umfassen dieselbe vollständige Auswahl bis zum letzten Pflicht\-ACK\. H2 führt währenddessen reguläre Batches aus\. Beim Abbruch während des Acht\-Worker\-Laufs, auch mit Dienstneustart, bleibt das Dauerlimit vier und die Reservierung endet erst nach dem Auslaufen\. Eine zweite, erfolgreiche Reihe übernimmt genau einmal den gültigen Gewinner\. Eine konkurrierende Änderung des Dauerlimits oder eine zweite Reihe für H1 überschreibt den laufenden Versuch nicht\. Während der Reservierung ergeben set\-slots und ein zweiter calibration run jeweils Exitcode 2 sowie die erste Kalibrier\-ID\. Direkt nach der Freigabe lässt sich das Dauerlimit erfolgreich ändern\. Bei zwei identischen Gewinnerzeiten übernimmt die Reihe die kleinere Workerzahl, bei ausschließlich ungültigen Kandidaten das bisherige Dauerlimit\. Reiche nach Abbruch und Wiederanlauf fünf unabhängige reguläre Tests ohne bekannte Laufzeiten ein, für die nur H1 geeignet ist\. Der Auftrag wartet, auch wenn nur noch zwei der acht Kalibrierungsworker belegt sind\. Halte nach Ende der Reservierung die ersten vier gestarteten Tests an einem Prüfpunkt fest\. Der fünfte beginnt erst nach Freigabe eines dieser Slots\. Wiederhole die Belegungsprüfung mit fünf bereits gemessenen Tests\. Prüfe die gleichzeitig belegten Slots und die tatsächlichen Teststarts\. Mehrere nacheinander ausgeführte Tests eines Bündels belegen zusammen einen Slot\. Für beide Aufträge müssen jeweils fünf einzelne Ergebnisse dauerhaft vorliegen\. Prüfe bei einer erfolgreichen Reihe mit anschließender Wiederzustellung der Abschlussmeldung, dass dieselbe Kalibrier\-ID genau eine Übernahme des Gewinners auslöst\. Verwende bei gleicher vollständiger Auswahl zwei gültige Kandidaten\. Bei vier Workern enden die Tests nach 30 Sekunden, das letzte Pflicht\-ACK kommt nach 35 Sekunden\. Bei sechs Workern enden die Tests nach 20 Sekunden, das letzte Pflicht\-ACK kommt nach 40 Sekunden\. Ein Acht\-Worker\-Lauf mit abweichender Vergleichsbedingung erscheint mit Grund als ungültig\. Der Gewinner ist vier\. Prüfe an den Startfreigaben, dass die reservierte Kandidatenbelegung das geltende Limit einhält und die übrigen Hosts weiter reguläre Batches bedienen\. Bei vier regulären Slots und acht Kandidatenplätzen unterbrich eine Startübergabe vor der Ausführung, brich die Kalibrierung ab und starte den Dienst bei verzögerter Runner\-Rückkehr neu\. Vor der Klärung bleibt die Reservierung erhalten\. Danach stehen genau vier reguläre Slots zur Verfügung\. Prüfe die erfolgreiche Übernahme vor und nach dem dauerhaften Commit getrennt\.
98. **V1 mit Pytest auf Linux abnehmen\.** Ein Linux\-Steuerungshost nimmt über die reguläre CLI einen Batch für einen Linux\-Runner an\. Das unveränderte Beispielrepository enthält Python\-Tests und zusätzliche C\-Quelldateien\. Der Batch benötigt keine ShardPacer\-Datei und keine Adapteroption\. Auswahl und Ausgänge stimmen mit dem direkten Pytest\-Lauf auf demselben Stand überein\. Die V1\-Auslieferung führt genau einen produktiv verfügbaren Testadapter, die Rust\-Anbindung an Pytest\. Ordne im Releasepaket die ShardPacer\-eigene Steuerung, die Adapterlogik und die Pytest\-Hook\-Anbindung ihren Rust\-Quellen zu\. Prüfe dabei auch beim Start erzeugten Hilfscode\. Starte die unveränderten Tests mit deren regulären Plugins und Fixtures und vergleiche die gemeldeten Phasen und Ausgänge mit direktem Pytest\. Ein Befund von eigenem, als Python\-Code ausgeliefertem oder beim Start erzeugtem ShardPacer\-Produktcode lässt diese Abnahme scheitern\. Protokolliere Betriebssystem und ausführenden Host des Versuchs\. Vergleiche die eingecheckten Dateien vor und nach beiden Läufen byteweise, den vom Adapter gewählten Test und das Ergebnis mit der direkten Auswahl\. Die mitgelieferte C\-Datei bleibt gewöhnlicher Snapshotinhalt\. Das Paket und die gestarteten Komponenten weisen ausschließlich die produktive Rust\-Anbindung an Pytest aus\. Wähle zwei Tests A und B und aktiviere \-x in der regulären Pytest\-Konfiguration\. A schlägt fehl\. Bei gemeinsamer Sitzung sowie bei Einzelverteilung auf einem Slot bleibt B ohne Ausführung und Laufzeitprobe\. Auf zwei belegten Slots darf ein bereits laufender Test seinen Teardown abschließen\. Weitere Tests starten nach Erreichen der Grenze nicht\. Prüfe \-\-maxfail=2 über zwei Pytest\-Sitzungen, eine wiederholte Fehlermeldung und einen Neustart\. Prüfe den sichtbaren Grund für jede ausgelassene Auswahl und den dauerhaften Batch\-Exitcode 1 erst nach allen benötigten Ergebnissen und Artefakten\. Bei deaktivierter Grenze werden auch die verbleibenden Tests ausgeführt\. Vergleiche ein unverändertes Repository mit pytest\.exit unter Mindest\- und Referenzversion mit dem direkten Pytest\-Aufruf\. Prüfe abgeschlossenen, unterbrochenen und nie gestarteten Test einzeln\. Prüfe getrennt die wirksame Fehlergrenze und das ausdrückliche Sitzungsende\.
99. **Adaptergrenze mit frameworkfremden Auswahlkennungen prüfen\.** Der Prüfaufbau speist dieselbe Linux\-Scheduler\-Implementierung einmal mit den Einheiten des Pytest\-Adapters und einmal mit einem Testdouble\. Beide melden dieselben Laufzeiten, Gruppengrenzen und geeigneten Slots\. Das Testdouble verwendet Auswahlkennungen wie fall\+7 und satz@2 und liefert über den gemeinsamen Vertrag ein Versuchsergebnis mit Pflichtartefakt zurück\. In beiden Durchläufen stimmen Rangfolge, Belegung der Gruppe und Einzelbestätigung überein\. Eine gleichlautende Auswahl auf demselben Codestand unter zwei verschiedenen Adapterkennungen ergibt zwei Testidentitäten\. Die Abhängigkeitsprüfung des Scheduling\-Moduls bestätigt, dass es weder Pytest\-Node\-IDs zerlegt noch Python zur Verteilungsentscheidung lädt\. Das Testdouble gehört ausschließlich zum Prüfaufbau\. Das Transportmanifest gibt die beiden adaptereigenen Kennungen unverändert zurück und weist den Adapter aus\. Führe eine ausschließlich für H1 zugelassene Einheit mit beiden Adaptern durch und versuche ihre unzulässige Freigabe auf H2\. Reiche im Prüfaufbau beide unveränderten Kennungen des Testdoubles über den regulären CLI\-Eingang ein\. Prüfe Start, Abschluss, Einzel\-ACK und Manifest jeweils auf die passende Adapterzuordnung über den gebundenen Versuch\. Eine abweichende Adapterkennung erzeugt eine getrennte Testidentität\.
100. **Rust mit Cargo auf Linux ausführen und Pytest weiter bedienen \(V2\)\.** Ein unverändertes Cargo\-Beispiel enthält einen Unit\-Test und zwei gleichnamige Tests in unterschiedlichen Integrationstestzielen\. Auf Linux listet test list \-\-adapter cargo die drei Tests unterscheidbar auf\. Ein Batch führt die gewählte Teilmenge auf geeigneten Runnern aus\. Ein erfolgreicher und ein absichtlich fehlschlagender Rust\-Test ergeben dieselben Ausgänge wie die entsprechende direkte Cargo\-Ausführung und erhalten je eine dauerhafte Bestätigung\. Nach Änderung am Quellcode entstehen neue Testidentitäten\. Ein Fehler beim Erstellen der Testprogramme liefert eine Diagnose zum Snapshot und erzeugt keinen erfolgreich gemeldeten Test\. In einem gemischten Repository führt eine Einreichung ohne Adapteroption weiterhin dessen Pytest\-Auswahl aus\. Ein Wechsel des Adapters bei sonst identischer Einreichung mit bereits gebundener Request\-ID wird abgewiesen\. Wähle die beiden gleichnamigen Integrationstests nacheinander einzeln\. Prüfe je Batch Paket, Testziel, exakten Namen, Anzahl der tatsächlichen Starts und dauerhaft zugeordneten Ausgang\. Das jeweils andere Testziel darf keinen Versuch erhalten\. Ergänze eine Workspace\-Gegenprobe mit zwei Paketen, in denen sowohl Testziel als auch exakter Harness\-Name übereinstimmen\. Jedes Paket muss einzeln mit seinem eigenen Ergebnis auswählbar sein\. Vergleiche im gemischten Repository sowohl die Auflistung als auch die Ausführung für Cargo und für den Standardadapter\. Wiederhole die unveränderte Cargo\-Einreichung mit derselben Request\-ID\. Die ursprüngliche Batch\-ID und Auswahl bleiben auch nach dem abgewiesenen Adapterwechsel abrufbar\.
101. **Skript ohne Repository\-Anpassung mit gebundenen Eingaben starten \(V3\)\.** Ein unveränderter Checkout enthält ein gewöhnliches Skript\. Ein außerhalb liegender Deskriptor übergibt eine lokale Datei und eine bereits bekannte Objektreferenz\. Dateieingabe und stdin ergeben dieselbe Auftragsspezifikation\. Der Auftrag wartet sichtbar auf ein passendes Profil\. Nach Registrierung eines passenden Linux\-Runners erhält er seine Argumente unverändert einschließlich Leerzeichen, liest beide Eingaben schreibgeschützt, schreibt privat und liefert das deklarierte Ergebnis\. Ungültige Version, Pfadausbruch oder fehlende Eingabe scheitern vor Annahme\. Ein nach außen zeigender Ergebnislink scheitert bei der Übernahme\. Neue Request\-IDs lösen getrennte Ausführungen aus\. Eine Änderung von Code, Argumenten, Profil oder Eingabebytes ändert jeweils die logische Identität\. Eine bytegleiche Datei aus anderer Quelle behält sie\. Ein geänderter Deskriptor unter derselben Request\-ID wird abgewiesen\. Prüfe die tatsächlichen Argumentgrenzen einschließlich eines Arguments mit Leerzeichen, das Prozess\-Arbeitsverzeichnis und die vier aufgelösten absoluten Pfade\. Kontrolliere die Schreibrechte für Code, Eingaben, Arbeitsbereich und Ergebnisbereich aus Sicht des gestarteten Prozesses\. Jeder neue Versuch beginnt mit eigenem Arbeitsbereich und leerem Ergebnisverzeichnis\. Vergleiche die logische ID bei sonst gleichen Angaben für vertauschte Argumente, einen geänderten Eingabenamen und ein geändertes Pflichtziel einzeln\. Vergleiche zusätzlich lokale Datei und geprüfte Objektreferenz für denselben Eingabenamen und Inhalt\.
102. **Exitcode, fehlende Ausgaben und sichere Wiederholung unterscheiden \(V3\)\.** Vier Skriptläufe liefern \(a\) Exitcode 0 mit allen Pflichtdateien, \(b\) Exitcode 0 mit fehlender Pflichtdatei, \(c\) Exitcode 7 mit Diagnose auf stderr und \(d\) einen durch den Runner abgebrochenen Prozess\. Nur \(a\) endet nach bestätigter Übernahme der Dateien erfolgreich\. \(b\) nennt den fehlenden Pfad, \(c\) erhält die 7 samt stdout/stderr, \(d\) den Infrastrukturgrund\. Bei unklarem Start und unverändertem Standarddeskriptor bleibt die Zahl der tatsächlichen Starts eins\. Ein zweiter freier Host startet ohne erklärte Parallel\- und Wiederholbarkeit keine Endkopie\. Bei \(a\) liefert batch wait 0, bei \(b\) und \(c\) jeweils 1\. In \(c\) darf die für Erfolg deklarierte Datei fehlen\. Der Abbruch in \(d\) ergibt für batch wait erst bei einem endgültigen Infrastrukturfehler 3\. Ein zusätzlicher Gegenlauf mit verzögerter vorhandener Pflichtdatei und Prozess\-Exitcode 0 bleibt bis zu ihrer dauerhaften Übernahme offen\. Deklariere in den fachlichen Fehlerfällen zwei Pflichtdateien, liefere eine davon verzögert und lasse die zweite fehlen\. Prüfe den dauerhaft übernommenen Inhalt, die Fehlpfadliste, stdout, stderr und den ursprünglichen Prozesscode vor der abschließenden Meldung durch batch wait\. Prüfe bei der erlaubten Wiederholung getrennte Arbeits\- und Ergebnisverzeichnisse\. Hinterlasse im ersten Versuch eine Pflichtdatei, die der zweite nicht erzeugt\. Beim zweiten Versuch muss dieser Pfad als fehlend erscheinen\. Variiere repeat\_safe und parallel\_safe einzeln\. Wiederholbarkeit allein erlaubt nach einem nachweislich beendeten, im Ausgang unklaren Versuch die erneute Ausführung, jedoch keine parallele Endkopie\. Eine Parallelfreigabe allein erlaubt weder diese Wiederholung noch eine Endkopie\. Veränderte Freigaben unter gebundener Request\-ID führen zur Ablehnung\. Prüfe die tatsächlichen Starts und die ursprünglichen Freigaben am gespeicherten Batch\.
103. **Große Ein\- und Ausgaben kalt und mit gefülltem Code\-Cache übertragen \(V3\)\.** Bei ausreichend freiem Speicher oberhalb der eingestellten Reserve erhält ein Runner eine mindestens 5 GiB große, tatsächlich belegte Eingabedatei\. Das Skript erzeugt mindestens 5 GiB andere Ergebnisbytes\. Der kalte Lauf weist Nutzbytes in beiden Richtungen und übereinstimmende SHA\-256\-Referenzwerte nach\. Steuerkanal und Transferpuffer werden beobachtet\. Dateibytes bleiben im Datenkanal und die Pufferbelegung bleibt innerhalb des eingestellten Gesamtbudgets\. Beim erneuten Batch auf demselben Host laufen die Berechnung und ihre Bestätigung erneut\. Wenn Eingabe und Ausgabe jeweils denselben Inhalt wie im ersten Lauf haben und dieser auf beiden Seiten vorliegt, weist der Transferzähler null erneut gesendete Objektnutzbytes aus\. Der Client lädt das bestätigte Ergebnis mit artifact get herunter und prüft dessen SHA\-256\. Ein Folgeauftrag liest es per Objektreferenz als Eingabe\. Ergänze einen Lauf mit warmer Eingabe und einem neu erzeugten, anderen Ergebnis\. Zähle nur fehlende Nutzbytes je Richtung\. Erfasse bei kaltem und warmem Cache die CPU\-Zeit auf beiden Seiten, die Wandzeit bis zum Schluss\-ACK, den Nutzdatendurchsatz sowie gesendete Bytes für mindestens 5 GiB Eingabe und 5 GiB davon verschiedene Ausgabe\. Lass zwei große Übertragungen unter demselben konfigurierten Pufferbudget anstehen\. Beobachte die höchste Summe gleichzeitig belegter Transferpuffer und die Zahl aktiver Lieferungen bis zur Bestätigung\. Auch beim warmen Treffer müssen Manifeste und Bestätigungen zugeordnet bleiben\. Verwende als geänderte Ausgabe auch andere Bytes derselben Länge\. Der Empfänger darf sie nicht durch den bisherigen Cachetreffer ersetzen\. Prüfe das erneut ausgeführte Skript und seinen bestätigten Ausgang unabhängig von den übertragenen Objektnutzbytes\.
104. **Großen Datentransfer nach Abbruch jenseits 4 GiB fortsetzen \(V3\)\.** Der Prüftreiber unterbricht einen Eingabetransfer und anschließend den Ergebnistransfer jeweils nach mehr als 4 GiB bestätigten Daten\. Er beschädigt jeweils einen gespeicherten Teil\. Nach Wiederverbindung sendet ShardPacer nur diesen und noch fehlende Teile nach\. Vor vollständiger Gesamtprüfung bleibt das Objekt unsichtbar und ein Erfolg unbestätigt\. Eine Cache\-Bereinigung während des Rückstaus erhält aktive Eingaben und das ausstehende Ergebnis\. Die Referenzprüfsummen stimmen, der Prozess wurde genau einmal gestartet und ein verlorenes Schluss\-ACK erzeugt keinen weiteren Batchabschluss\. Wähle ein letztes Teilstück kürzer als die anderen und beschädige ein bereits bestätigtes Stück oberhalb von 4 GiB ohne Längenänderung\. Vergleiche für beide Übertragungsrichtungen Position, Länge und die genaue Menge erneut gesendeter Teile mit dem unabhängigen Manifest\. Beobachte vor der vollständigen Prüfung die fehlende Veröffentlichung und danach die korrekte Gesamtlänge sowie SHA\-256\. Bei verlorenem Schluss\-ACK müssen derselbe Versuch und genau ein dauerhaft bestätigter Abschluss abfragbar bleiben\.
105. **CTest\-Auswahl samt Abhängigkeiten gegen CTest prüfen \(V3\)\.** Ein unverändertes CMake\-Beispiel registriert Tests aus C und C\+\+, eine Fixture mit Aufbau und Abbau sowie ein einzelnes registriertes Programm mit mehreren internen Prüfungen\. test list \-\-adapter ctest und ein Batch mit Teilmenge verwenden die festgelegte Buildkonfiguration\. Ergebnisse einschließlich eines fehlschlagenden Tests und die Ausführungsreihenfolge der Abhängigkeiten stimmen mit direktem CTest überein\. Das registrierte Programm erscheint als eine Einheit\. Ein Buildfehler ist mit Snapshot und Konfiguration sichtbar\. Wähle nur den Fixture\-Nutzer\. Der native Vergleich fügt Aufbau und Abbau hinzu, ein nur über DEPENDS genannter sonstiger Test bleibt außerhalb der Auswahl\. Ein zweiter Lauf mit zwei Nutzern zählt einen gemeinsamen Aufbau und Abbau und prüft am Ablaufprotokoll, dass Tests mit gleichem RESOURCE\_LOCK nie gleichzeitig laufen\. Prüfe bei fehlgeschlagenem Aufbau auch den nativen Ausgang der Nutzer und die Ausführung des Abbaus\. Vergleiche bei parallelem CTest die tatsächlich gestarteten Registrierungen, die zwingenden Reihenfolgen und die Belegungsintervalle der Sperre\. Zwei gleichermaßen startbereite Nutzer dürfen in unterschiedlicher Reihenfolge laufen\. Nach fehlgeschlagenem Aufbau unterscheide den fehlerhaften Helfer, die nicht ausgeführten Nutzer und den ausgeführten Abbau in den nativen Einzelmeldungen\. Lasse nach bestandenen Tests den Abbau fehlschlagen\. Prüfe den Batch\-Exitcode 1, die weiterhin bestandenen Nutzer und die separate Fehlermeldung zum Helfer auch nach Wiederherstellung des Batchstatus\. Vergleiche einen einzeln deaktivierten Test, eine beabsichtigte Überspringung und ein fehlendes Programm mit direktem CTest\. Aus nicht ausgeführten Tests darf keine gemessene Laufzeit entstehen\.
106. **Flutter\-Unit\- und Widget\-Auswahl gegen flutter test prüfen \(V3\)\.** Ein gewöhnliches unverändertes Flutter\-Projekt enthält getrennte Unit\- und Widget\-Testdateien, auch mit gleichnamigen Fällen\. test list \-\-adapter flutter unterscheidet die Dateien\. Ein Batch mit Teilmenge führt mit dem gebundenen SDK mindestens einen Unit\- und einen Widget\-Test auf Linux ohne angeschlossenes Gerät aus\. Ausgänge und Diagnose eines absichtlich gescheiterten Widget\-Tests stimmen mit direktem flutter test überein\. Keine Datei außerhalb der Auswahl wird gestartet\. Verwende in zwei Dateien gleichnamige Einzelfälle\. Die gewählte Widget\-Testdatei enthält mindestens einen bestandenen und einen fehlschlagenden Fall\. Beide benötigen denselben gemeinsam aufgebauten Zustand\. Zähle Aufbau und Abbau und vergleiche die Lebensdauer dieses Zustands mit dem direkten Lauf der gesamten Datei\. Vergleiche die ausgeführten Dateien, die einzelnen nativen Meldungen und den Gesamtausgang jeder gelisteten Auswahl mit dem direkten Aufruf desselben SDK\. Eine ungewählte dritte Datei schreibt bei Ausführung einen Marker\. Er bleibt aus\. Ein Einzelfehler darf die bestandene Meldung derselben Datei nicht verdecken\.
107. **Lokale Android\-Tests in Kotlin und Java auf der Linux\-JVM prüfen \(V3\)\.** Ein unverändertes Android\-Gradle\-Projekt enthält lokale Unit\-Tests in Kotlin und Java, gleich benannte Auswahlen in zwei Modulen oder Varianten sowie eine instrumentierte Testsuite\. Der Adapter listet die lokalen Auswahlen unterscheidbar\. Ein Batch führt die Teilmenge für das gewählte Modul und die Variante über den Wrapper auf Linux aus\. Sowohl ein erfolgreicher als auch ein absichtlich fehlschlagender Fall entsprechen dem direkten lokalen Gradle\-Test\. Die instrumentierte Suite wird nicht gestartet\. Im Prüfumfeld sind weder Gerät noch Emulator angeschlossen\. Verwende denselben qualifizierten Testnamen in zwei getrennt adressierbaren Modul\- oder Variantenkontexten\. Wähle jeden für sich und prüfe den tatsächlich ausgeführten lokalen Gradle\-Task, den wirksamen Wrapper, das JDK und die Android\-SDK\-Komponenten gegen das gebundene Profil\. Gleiche die Einzelresultate der gewählten Kotlin\- und Java\-Tests mit dem nativen Bericht des jeweiligen Laufs ab\. Prüfe anhand der ausgeführten Tasks, dass der andere Kontext und die instrumentierte Suite wegen dieser Auswahl keinen Test starten\.
108. **Startfreigaben vor dem nächsten Takt und während der Suche\.** Melde bei jeweils 10 und 100 ms Suchbudget einmal den Slot und einmal die passende Arbeit zuletzt\. Das zweite Ereignis liegt vor dem nächsten Prüftimer mitten in einer nachweislich laufenden Hintergrundrunde\. Der Server sendet die erste zulässige Freigabe vor Timer und Rundenende\. Ein Gegenlauf wechselt die Plangeneration\. Eine verspätete Verbesserung darf den neuen Plan nicht ersetzen\. Ohne Arbeit zeigt die Ablaufspur blockierendes Warten ohne periodische Freigabeversuche\. Trenne Frist und Plangeneration in zwei Gegenproben\. Bleibt die Generation gleich, darf eine erst nach dem Suchbudget bereitgestellte Verbesserung den Plan nicht ersetzen\. Kommt sie rechtzeitig, aber für eine inzwischen überholte Generation, gilt dasselbe\. Verwende als Positivkontrolle eine rechtzeitige, tatsächlich kürzere Lösung für die aktuelle Generation\. Verfolge die Übernahme und das Ziel der nächsten Freigabe\. Das Budget umfasst auch Vorbereitung und Gültigkeitsprüfung\. Instrumentiere für eine Serie gewöhnlicher Freigaben nach dem einmaligen Aufbau die Zugriffe auf Planungswerte, die Aktualisierungen der Startwarteschlange und die dauerhafte Versuchsbuchung getrennt\. Ändere einen einzelnen Schätzwert bei weiterhin gültigen übrigen Einträgen\. Der nächste Start verwendet den aktualisierten RAM\-Stand\. Eine Gesamtsortierung oder ein SQLite\-Lesezugriff für Planungswerte je gewöhnlichem Start würde das Orakel verletzen\. Die erforderliche dauerhafte Buchung bleibt überprüfbar\. Öffne eine bestehende Datenbank mit mehreren tausend abgeschlossenen Buchungen und erledigten Einheiten erneut\. Prüfe mit den SQLite\-Schrittzählern, dass die laufende Platzabfrage und die Suche nach Wiederaufnahmen die Historie überspringen\. Kontrolliere die aktive Belegung, den aktuellen Wartegrund, die wiederaufzunehmende Einheit und den unveränderten Altbestand\.
109. **Ausgefallenen Runner unabhängig wiederverbinden\.** Ein unerreichbarer registrierter Host befindet sich in einer kontrollierten Wiederholungsfrist\. Auf einem zweiten geeigneten freien Host startet ein wartender Test vor Fristablauf\. Nach Wiederverbindung wird die Eignung des ersten Hosts geprüft, offene Arbeit läuft weiter\. Die Ereignisspur trennt die beiden Wege\. Melde den ersten Host wieder erreichbar, während sein einziger Slot noch auf bestätigte Bereinigung wartet\. Ordne ihm bis zur geprüften Freigabe keine Arbeit zu\. Sobald der Slot freigegeben ist, übernimmt er einen passenden wartenden Test\. Der zweite Host arbeitet während beider Phasen weiter\. Beobachte auch die SSH\-Verbindung des zurückkehrenden Hosts\. Ein erneuter Verbindungsversuch mit einem vom registrierten Wert abweichenden Hostschlüssel bleibt ohne Arbeitsübertragung\. Nach erfolgreichem Neuaufbau verwenden weitere Lieferungen dieselbe bestätigte Verbindung\. Der unabhängige Host erhält während der Wiederholungsfrist seine eigene zulässige Freigabe\.
110. **Schreibthread, Commit und Wiederzustellung unter Last prüfen\.** Halte einen SQLite\-Commit für ein Ergebnis gezielt auf\. Eine unabhängige zulässige Startfreigabe kann währenddessen erfolgen\. Ein fehlendes Pflichtartefakt, ein fehlgeschlagener Commit und ein Neustart vor Commit lassen das ACK ausstehen\. Nach dauerhaftem Commit und verlorenem ACK bestätigt die Wiederzustellung genau das gespeicherte Ergebnis\. Vergleiche rusqlite und die native SQLite\-Referenz bei gleicher Dauerhaftigkeit, Transaktionsgrenze, vorbereiteten Anweisungen und realen Kurztests anhand beider Zeiten aus SP\-18\.02\. Unterbrich zusätzlich die externe Dateiablage vor der dauerhaften Veröffentlichung, nach der Veröffentlichung vor dem Commit und nach dem Commit vor dem ACK\. Nach Wiederanlauf und wiederholter Zustellung ist jeder bestätigte Inhalt unter dem gespeicherten Verweis vollständig lesbar\. Ein paralleler Bereinigungslauf erhält laufende Lieferungen und festgeschriebene Inhalte\. Ein abweichender Zweitupload überschreibt keine bestätigten Bytes\. Liefere in getrennten Fehlerfällen eine unbekannte Versuchs\-ID, einen ungültigen Abschlussstatus und Pflichtbytes mit falscher Inhaltsprüfsumme\. Prüfe je Fall das ausbleibende Erfolgs\-ACK und das Fehlen eines neu verwertbaren Ergebnisses\. Sende die gültige Lieferung mit vollständigen Pflichtdaten erneut, verliere das ACK und wiederhole die Zustellung\. Nach dem Wiederanlauf ist genau ein logisches Ergebnis mit den bestätigten Bytes vorhanden\. Verfolge Schreibthread, Verbindung und Wiederverwendung der vorbereiteten Anweisungen für zwei Ergebnislieferungen\. Ordne jeder Lieferung Versuchs\-ID, dauerhaften Commit und Einzel\-ACK zu\. Eine zweite, bereits vollständige Lieferung darf bestätigt werden, während beim ersten Versuch noch Pflichtbytes fehlen\. Trenne dieses Warten auf Nutzbytes von einer tatsächlich angehaltenen Schreibtransaktion\. Nach Neustart vergleiche gespeicherten Status, Anzahl der Ergebnisse und Originalbytes vor und nach einer identischen sowie einer abweichenden Wiederzustellung\. Die identische Lieferung erhält erneut das bestehende ACK\. Die abweichende Lieferung meldet einen Konflikt, erhält kein Erfolgs\-ACK und lässt Status, Zuordnung und Originalbytes unverändert\. Für den Leistungsvergleich beider SQLite\-Anbindungen werte sowohl die reale Batchdauer als auch die p99\-Startlatenz nach der Paarregel aus SP\-18\.01 aus\. Halte den Runner\-Schreiber für 5, 15 und 60 Sekunden durch eine zweite SQLite\-Verbindung auf\. Prüfe getrennt den Ausfall von Schreiber und Steuerungsserver nach lokaler Ergebnissicherung\. Je Versuch müssen genau ein Teststart, eine dauerhafte Zuordnung und eine passende Freigabe nach Aufhebung der Sperre nachweisbar sein\. Verliere das erste Einzel\-ACK eines automatischen Bündels nach Commit bei laufendem zweitem Mitglied\. Prüfe nach Neustart die identische Wiederzustellung\. Es bleiben genau ein Ergebnis und eine wirksame Zeitmessung\. Das zweite Mitglied beendet seine eigene Ausführung\. Ein widersprüchlicher Inhalt wird zurückgewiesen\.
111. **Greedy\-Zuordnung und begrenzte lokale Verbesserung prüfen\.** Nutze identische Hostzeitmatrizen mit Vorbelegung, Eignung und einer Pflichtgruppe\. Prüfe auf kleinen Instanzen die zulässigen Zuteilungen durch vollständige Aufzählung\. Bei 30\.000 Einheiten protokolliere Zeit bis zum ersten gültigen Plan und Aufwand für einzelne Freimeldungen\. Die Spur enthält keine Gesamtsortierung und keine Datenbankabfrage der Planungswerte pro Start\. Miss jede lokale Runde von der Auswahl bis zur rechtzeitigen Übernahme\. Vergleiche Greedy allein und Greedy mit lokaler Verbesserung bei ausgewählten tatsächlich ausgeführten Batches\. Criterion erfasst die Pfadkosten, Proptest prüft Slotlimit, gültige Generation und eindeutige Startfreigabe bei variierten Ereignisfolgen\. Trenne bei den kleinen Matrizen Zulässigkeit, exaktes Optimum und Ergebnis der Heuristik in der Ausgabe\. Verwende zusätzlich A=\(2,4\), B=\(3,6\), C=\(4,5\) bei einem freien Slot je Host ohne Zusatzkosten\. Die zulässige Belegung B und C auf Host 1, A auf Host 2 dauert 7 Minuten\. Die Aufzählung ergibt 5 Minuten für A und B auf Host 1, C auf Host 2\. Biete an der Übernahmegrenze gezielt beide Pläne an\. Eine echte, rechtzeitige Verbesserung derselben Generation ersetzt den 7\-Minuten\-Plan\. In getrennten Läufen bleiben ein schlechterer, ein besserer verspäteter und ein besserer überholter Vorschlag ohne Wirkung\. Nutze eine kontrollierte Uhr für Auswahl bis Bereitstellung\. Ein nach 11 ms bereiter Vorschlag überschreitet das Standardbudget von 10 ms und liegt bei eingestellten 100 ms innerhalb der Frist\. Die reguläre Startfreigabe bleibt aus dem gültigen Plan möglich\. Für diese Matrix bewertet der Übernahmetest die gezielt angebotenen Pläne\. Der Vergleichslauf protokolliert separat die von der Heuristik selbst gefundene Lösung\. Trenne in der Belegungsspur einen auslaufenden fremden Batch, eine gültige Reservierung und einen Slot mit ausstehendem Rücktransport oder Cleanup von den freigegebenen geeigneten Slots\. Zähle Initialaufbau, gezielte Indexänderung und gewöhnliche Entnahme getrennt\. Unterscheide SQLite\-Abfragen für Planwerte von der dauerhaften Versuchsbuchung\. Weise Criterion und Proptest im Entwicklungsaufbau nach und prüfe den normalen Abhängigkeitsbaum des ausgelieferten Dienstes auf beide Werkzeuge\.
112. **Bedienbaren Monitor bei großen Batches und langsamen Lesern prüfen\.** Öffne und schließe den echten Monitor an einem ohne Root laufenden Dienst mit 30\.000 Testeinheiten\. Prüfe den sofortigen konsistenten Erststand, begrenzte sichtbare Details und einen Zustandswechsel am regulär mitlesenden Client mit der nächsten 500\-ms\-Ausgabe\. Verzögere dann den Leser über mehrere Takte bis zum Rückstau\. Speicher und Warteschlange bleiben begrenzt, nach dem Aufholen erscheint der aktuelle Stand\. Tastatur und Scrollen reagieren auch zwischen Ausgaben\. Eine Prioritätsänderung nimmt den autorisierten CLI\-Pfad, ein Schreibversuch auf dem Statuskanal ändert keinen Batch\. Prüfe Starts und dauerhafte Abschlüsse auch nach Trennen des Clients\. Lass einen zweiten, regulär mitlesenden Client verbunden, während der erste bei vollem Ausgabepuffer blockiert bleibt\. Protokolliere vor dem Freigeben oder Trennen des langsamen Lesers eine neue Startfreigabe, einen dauerhaften Ergebnis\-Commit und das zugehörige ACK\. Erzeuge mehrere für den zweiten Client sichtbare Änderungen innerhalb eines 500\-ms\-Takts\. Nach dem Erststand erhält er höchstens ein Bild je Ausgabetakt und bis zur nächsten vorgesehenen Ausgabe den jüngsten Stand\. Batch, Fokus, Fortschrittszähler und angeforderte sichtbare Slotdetails gehören in jedem Bild zur selben Zustandsversion\. Der langsame Client darf Zwischenstände überspringen und muss nach dem Aufholen ebenfalls den aktuellen Stand sehen\. Prüfe nach einem Schreibversuch auf dem Statuskanal den unveränderten Prioritätswert\. Nach erfolgreicher Bedienaktion auf dem autorisierten Steuerpfad müssen bestätigte Batch\-ID und neuer Wert im nächsten vorgesehenen Bild übereinstimmen\. Beobachte die Batch\-Zeilen für den Fokus und einen bereits arbeitenden Nachfolger mit ihren jeweiligen IDs, Prioritäten, Status und Fortschrittszählern\. Halte ein Serverbild fest und bediene den Monitor vor dem nächsten Ausgabetakt\. Scrollen und Ansichtswechsel verwenden den zuletzt empfangenen Stand\. Vergleiche die veränderten Bildschirmzellen mit einem unveränderten Wiederholungsbild\. Weise im Produktbuild den separaten Rust\-Monitor mit Ratatui und Crossterm nach\. Prüfe nach dem Beenden und erneuten Öffnen des separaten Monitorprozesses, dass dieselbe Dienstinstanz und derselbe laufende Auftrag weiterarbeiten\. Prüfe ohne verbundenen Client und bei einem blockierten Empfänger einer großen Detailseite, dass ein unabhängiger SQLite\-Schreiber Änderungen dauerhaft speichern und bei sonst freier Datenbank einen vollständigen Checkpoint mit Kürzung des WAL abschließen kann\. Übersicht und Detailseite müssen zum selben Stand gehören\. Verbinde einen passiven Leser, der nur das erste Bild liest\. Prüfe an einem frischen Runner über mehrere Ausgabeintervalle, dass keine fortlaufenden Ressourcenabfragen entstehen\. Ein weiterer Leser muss parallel aktuelle Ressourcen und sichtbare Seiten abrufen können\. Nach der Pause muss der erste Leser weiterarbeiten können\. Lies vier aufeinanderfolgende Aktualisierungen der Batchübersicht\. Prüfe fortschreitende Versionsnummern ohne neue SSH\-Ressourcenabfrage und nach dem Wechsel zur Hostansicht wieder aktuelle Werte\. Ändere den Steuerungszustand nach dem Erstaufbau ohne Leser und anschließend bei einem verbundenen Leser, der keine weiteren Bilder anfordert\. Prüfe über mehrere Takte, dass die Bildversion jeweils unverändert bleibt\. Der erste Abruf nach der Pause muss den geänderten Stand liefern\. Ein weiterer Abruf muss auch bei unverändertem Steuerungszustand fortschreiten\.
113. **Startlatenz und Batchdauer mit dem Produkt messen\.** Führe wiederholt denselben Batch mit 1\.500 kurzen Pytest\-Fällen und drei vorbereiteten lokalen Runner\-Prozessen aus\. Erfasse auf der Serveruhr beide Grenzen aus SP\-18\.02 und prüfe sie mit einer verzögerten Pflichtdatei\. Weise pro Vergleich die Einzelwerte, p50, p95 und p99 der Freigaben sowie vollständige Batchdauern und ihre Streuung aus\. Für das Linux\-Standardprofil gilt pro lokalem Referenzbatch mit 30 Gruppen zu je 50 Tests das Ziel p99 unter 600 ms\. Zähle pro Gruppe eine Startfreigabe\. Bei 30 Freigaben entspricht p99 nach der Rangregel dem größten Einzelwert\. Werte ungerundete Nanosekunden aus\. Ab 600 ms ist das Ziel für den betreffenden Batch verfehlt\. Berichte Grenzwert, Höchstwert, Zahl der Referenzbatches, Anzahl der Verfehlungen und Gesamtbefund getrennt von den verbindlichen Paarvergleichen\. Prüfe separat über reale SSH\-Hosts und leite einen Transportgrenzwert erst aus deren Produktmessung ab\. Vergleiche in wechselnder Reihenfolge den geschlossenen Monitor, den echten 500\-ms\-Monitor und einen langsamen Leser\. Beide Leistungsmaße bleiben bei korrekten Ergebnissen innerhalb der Wiederholstreuung gleich gut oder besser\. Bestimme Referenztoleranzen und paarweise Differenzen nach SP\-18\.01\. Eine kontrollierte Stichprobe von 100 Freigaben mit den Latenzen 1 bis 100 µs ergibt p95 = 95 µs und p99 = 99 µs\. Ein regulärer Testfehler liefert eine messbare Batchdauer\. Ein Abbruch und ein Wechsel der Server\-Uhrdomäne zwischen Eingang und Ergebnis erscheinen mit ihrem Grund getrennt von den vollständigen Messreihen\. Lass in zwei kontrollierten Durchläufen einmal den bereinigten Slot und einmal die startbare Arbeit zuerst bekannt werden\. Für die Startlatenz zählt jeweils die Zeit vom späteren dieser beiden Serverereignisse bis zum Absenden der Freigabe\. Ein endgültiger Infrastrukturfehler und ein fehlender Messendpunkt werden jeweils mit ihrem Grund außerhalb der vollständigen Batchzeiten ausgewiesen\. Halte während eines normalen Kurztest\-Batches für den betroffenen Versuch eine Pflichtbestätigung zurück\. Die Batchdauer folgt ihrem dauerhaften Abschluss\. Eine unabhängige zulässige Startfreigabe kann währenddessen aus dem gültigen Plan erfolgen\. Protokolliere in einer Kontrollphase ohne startbare Arbeit und ohne fällige Frist das blockierende Warten des Dispatchers und seine Reaktion auf neu startbare Arbeit\. Vergleiche die beiden Kennzahlen je Monitorvariante mit ihren eigenen, vorab aus mindestens fünf Referenzpaaren bestimmten Toleranzen\. Zeige für den Auswerter einen Grenzfall gleich der Toleranz und einen Fall mit Überschreitung nur der p99\-Toleranz\. Der zweite Fall verfehlt das Vergleichsziel auch bei günstiger Batchdauer\. Werte Messungen über echte SSH\-Hosts sowie die ungruppierte Diagnose getrennt aus\. Für diese Messungen gilt die lokale Zielzeit nicht\. Für die Releaseprüfung sind je Variante 15 Referenzpaare und anschließend 15 Vergleichspaare in wechselnder Reihenfolge vorab festgelegt\. Alle 60 Einzelmessungen je Variante gehen in die Auswertung ein\. Fehlende Messungen sperren die Freigabe\. Die getrennten Toleranzen und die Medianregel nach SP\-18\.01 bleiben unverändert\. Ab der Paketabnahme von v1\.1\.0 sperrt bereits ein einziger verfehlter lokaler Referenzbatch die Freigabe\. Der Messbericht bleibt erhalten\. Prüfe sechs Startfreigaben mit drei Runnern zu je einem Slot anhand der getrennten Rückgaben nach Testermittlung, zwei Profilprüfungen und Testausführung\. Prüfe zusätzlich auf einem Runner mit zwei unterscheidbaren Slots, dass ein bei Batchannahme bereits freier Slot ab der Annahme zählt\. Ordne die Ereignisse nach Batch, Host, Worker, Uhr und Sendereihenfolge zu\. Der Beginn muss auf die Nanosekunde genau dem späteren der beiden Zeitpunkte entsprechen\. Fehlende, mehrdeutige oder fremde Zeitmarken dürfen die Kontrolle nicht bestehen\.
114. **Hashdurchläufe und Snapshot\-Wiederverwendung zählen\.** Übertrage veränderte und wiederkehrende Snapshots mit bekanntem SHA\-256 und bekannter Länge\. Beobachte auf Sender und Empfänger das Hashen im Nutzdatenstrom ohne zusätzlichen vollständigen Leselauf\. Manipulierte oder unvollständige Inhalte bleiben unveröffentlicht\. Mehrere Tests desselben geprüften Snapshots verwenden sein vorhandenes Manifest\. Ein veränderter Codeinhalt führt zu neuer Testidentität und nur fehlende Inhalte werden übertragen\. Bei einer erneuten Einreichung beobachte eine neue Ausführung und Bestätigung\. Ordne die beiden Hashpfade der tatsächlich verwendeten RustCrypto\-Implementierung sha2 zu\. Zähle beim störungsfreien Transfer die gelesenen und gehashten Nutzbytes je Endpunkt einschließlich der Zahl vollständiger Durchläufe\. Variiere getrennt einen verkürzten Inhalt und eine gleich lange Lieferung mit falschem SHA\-256\. Ein paralleler Leser kann bis zur vollständigen Prüfung nur den bisherigen gültigen Stand verwenden\. Berichte eine begründete Nachprüfung nach Unterbrechung gesondert\. Ändere bei gleicher Node\-ID allein ein Hilfsmodul und prüfe neues Manifest, eigene Test\-ID und ausschließlich die fehlenden Nutzbytes\. Erzeuge zusätzlich 100\.000 Freigaben zu einem großen unveränderten Manifest\. Zähle genau einen Manifestinhalt und prüfe die rekonstruierte Identität\. Erfasse Datenbankgröße und die unveränderte Summe der Laufzeiten\.
115. **Kosten von Protokoll und CLI am Kurztestpfad prüfen\.** Reiche mit einem CLI\-Aufruf viele kurze reale Tests ein\. Instrumentiere das Parsen der CLI und die Kodierung der kleinen Start\- und ACK\-Nachrichten\. clap läuft einmal für den Aufruf, Server und Pytest\-Adapter lesen und schreiben die vereinbarten Nachrichten in Rust mit Serde und serde\_json\. Ein großes Artefakt erscheint ausschließlich auf dem Datenkanal\. Vergleiche die Bibliotheksvariante gepaart mit einer funktional gleichen Referenz auf beiden Leistungsmaßen\. Prüfe am ausgelieferten Build, dass Criterion und Proptest nur in Entwicklungstests vorkommen\. Erfasse die Zahl der CLI\-Auswertungen über den gesamten Aufruf und ordne Start, Abschluss und ACK anhand der drei Kennungen zu\. Prüfe den getrennten Datenstrom am Inhalt eines großen Artefakts\. Bestimme vor dem Vergleich die Toleranz jeder Leistungskennzahl aus mindestens fünf Referenzpaaren\. Führe mindestens fünf Variantenpaare in wechselnder Reihenfolge bei gleichen Last\- und Cachebedingungen durch\. Eine bessere Batchdauer bei zu hoher p99\-Startlatenz oder bei abweichendem Ergebnis genügt nicht\. Prüfe die beiden Entwicklungsabhängigkeiten im wirksamen Abhängigkeitsbaum des Produktbuilds\. Lies unmittelbar nach der Rückkehr von <code>batch wait</code> für jeden erfolgreichen Messlauf die vollständigen Zeitbelege der gewerteten Versuche\. Kein Messlauf darf einen fehlenden Endpunkt durch eine geschätzte Zeit oder den Rückkehrzeitpunkt der CLI ersetzen\.
116. **Ausgeliefertes Standardprofil und seine Laufzeit prüfen\.** Baue die ShardPacer\-Rust\-Programme mit dem normalen Release\-Aufruf und gesperrtem Abhängigkeitsstand\. Prüfe an den wirksamen Optionen und am Publish\-Protokoll opt\-level 3, ThinLTO, 16 Codegen\-Einheiten und ausgeschaltete inkrementelle Kompilierung\. Verfolge das gebaute Artefakt bis zum Release\-Entwurf\. Verwende genau dessen Binärdateien für den Kurztest aus AK\-113 und prüfe gleiche Ergebnisse und Pflichtartefakte\. Für die Einordnung des Standardprofils vergleiche gepaarte Läufe mit dem unveränderten Cargo\-Release\-Profil bei identischem Quellstand, Lockfile, Toolchain, Ziel, Eingaben und Last\. Halte reale Batchdauer und p99\-Startlatenz fest, die Bauzeit separat\. Vergleiche die Inhaltsdigests von fertigem Programm, entpacktem Releaseprogramm und tatsächlich gemessenem Programm\. Eine Gegenprobe mit demselben Profilnamen und abweichender wirksamer Zahl der Codegen\-Einheiten scheitert an der Optionsprüfung\. Eine ausgewechselte Binärdatei scheitert am Inhaltsvergleich\. Beurteile Batchdauer und p99\-Startlatenz mit ihren eigenen Messgrenzen\. Das abschließende Pflicht\-ACK gehört zur gemessenen Batchdauer\.
117. **Wahlprofil in der Bauanleitung und CPU\-Basis des Standardbuilds prüfen\.** Lies Workspace\-Manifest, Bauanleitung und Release\-Job\. Der dokumentierte Eigenbau wählt release\-max mit FatLTO und einer Codegen\-Einheit, die Standardveröffentlichung wählt release\. Die Anleitung benennt den ungetesteten Status, und dieser Abnahmefall verlangt für release\-max weder Ausführung noch Leistungsnachweis\. Prüfe an der Buildkonfiguration beider Profile die portable Zielbasis\. Starte die ausgelieferten Standardbinärdateien auf der erklärten Mindest\-CPU oder unter einem entsprechenden CPU\-Modell\. Ein unverändertes Testprojekt protokolliert seine eigene Buildumgebung und erhält keine von ShardPacer gesetzten Profil\- oder CPU\-Overrides\. Prüfe die Vererbung und Überschreibungen des Wahlprofils am Manifest\. Für die portable Zielbasis wird das Standardprogramm ausgeführt\. Protokolliere bei einem eingereichten Testprojekt einen eigens gesetzten Compilerparameter und vergleiche ihn mit dem direkten Aufruf\. Die Profil\- und CPU\-Optionen des ShardPacer\-Builds dürfen die Optionen des Auftrags nicht ersetzen oder ergänzen\.
118. **Release mit Lizenzpflichten ohne Quellcodepflicht prüfen\.** Führe den Release\-Workflow für einen Test\-Tag mit einer direkten und einer nur transitiv ausgelieferten Beispielkomponente aus\. Die gewählten Lizenzen erfordern Lizenztexte, Urhebervermerke und im Prüffall eine mitgelieferte NOTICE\-Datei, jedoch keine Quellbereitstellung\. Vergleiche die erwarteten Volltexte und Vermerke mit den heruntergeladenen Anhängen sowie mit den Paketen, in denen eine Beilage verlangt wird\. Eine reine, nicht mitgelieferte Entwicklungsabhängigkeit löst keine Beilage aus\. Zum veröffentlichten Tag gibt es keinen vom Worker hochgeladenen Quellcode\-Anhang\. Die automatisch erzeugten GitHub\-Tagarchive zählen bei dieser Prüfung getrennt\. Führe die Veröffentlichungsprobe am isolierten Test\-Tag mit den für den Linux\-Kandidaten gebauten Binärdateien aus und vergleiche deren Inhaltsdigests\. So kann der Worker auch die Empfängeransicht prüfen, bevor das eigentliche Produktrelease freigegeben wird\.
119. **Pflichtquellen und Wiederholung des Release\-Jobs prüfen\.** Verwende ein getrennt mitgeliefertes, lokal geändertes Beispielprogramm, dessen Lizenz im Prüffall den entsprechenden Quellstand samt Bauanweisungen verlangt\. Prüfe die aus dem Release heruntergeladenen Quellen gegen Version, Änderungen und die erforderlichen Builddateien des ausgelieferten Programms\. Ein unbeteiligtes Nutzertest\-Repository und andere von der Pflicht nicht erfasste Quellen erscheinen nicht im zusätzlichen Anhang\. Lasse einmal eine Pflichtdatei fehlen und unterbrich einmal den Upload\. Das Release bleibt jeweils ein Entwurf\. Nach Wiederholung enthält genau ein Release für denselben Tag alle passenden Lizenz\- und Quellunterlagen ohne doppelte oder veraltete Anhänge\. Prüfe die V1\-Freigabe in einer isolierten Veröffentlichung mit kontrollierten Prüfdaten für zwei unterschiedlich gebaute Kandidaten\. Stelle 116 als bestanden bezeichnete Fälle bereit, davon 115 mit Nachweisen des Zielkandidaten und einen ausschließlich mit Nachweis des anderen Builds\. Bei identischen Fall\- und Laufkennungen und sonst erfüllten Bedingungen muss der Worker den betroffenen Fall ausweisen und den Entwurf unveröffentlicht lassen\. Wiederhole die Probe mit einem fehlenden und einem fehlgeschlagenen Pflichtnachweis\. In der Positivkontrolle werden alle 116 Fälle durch denselben Zielkandidaten belegt und die übrigen Freigabebedingungen sind erfüllt\. Erst dann darf die isolierte Veröffentlichung gelingen\. Nach Abschluss von 15\.C verwendet der Produkt\-Tag die tatsächlich gelaufenen Abnahmen einschließlich AK\-118 und AK\-119\. Löse die Freigabe mit dem echten gemeinsamen Implementierungsplan auf\. Obwohl die späteren Adapter und ihre Abnahmen noch ausstehen dürfen, umfasst die V1\-Prüfung genau ihre 170 Anforderungen, 116 verschiedene Abnahmefälle und die sechs zugehörigen Fachbereiche\. In einer getrennten Gegenprobe fehlt genau ein V1\-Teilschritt\. Auch dann bleibt der Produkt\-Tag gesperrt\.
120. **Verlorene Startantwort und verspätete Freigabe\.** Zwei geeignete Runner stehen bereit\. Unterbrich in getrennten Durchläufen die Verbindung zum ersten Runner vor beziehungsweise nach der dauerhaften Annahme der Freigabe für eine nicht wiederholbare Einheit\. Verzögere die Antwort und wechsle die Plangeneration\. Spiele die alte Nachricht vor und nach einem Neustart von Runner und Server erneut ein\. Ein dauerhafter Zähler im Prüfprozess weist insgesamt höchstens einen tatsächlichen Start nach\. Bei bestätigter Ausführung ist es genau einer\. Im ersten Durchlauf bestätigt der alte Runner den Entzug der unbenutzten Freigabe\. Danach führt der zweite Runner die Einheit genau einmal aus\. Im zweiten Durchlauf liefert der ursprüngliche Runner seinen bereits gestarteten Versuch bis zum Ergebnis\. Der Prozesszähler des zweiten Runners bleibt für diese Einheit bei null\. Ein unklarer Ausgang bleibt sichtbar\. Ein anderer zulässiger Test desselben Batches kann während des Abgleichs starten\. In einer Gegenprobe darf ein sicher wiederholbarer Versuch mit neuer ID erst nach bestätigtem Prozessende erneut laufen, wenn der Adapter parallele Ausführung ausschließt\. Halte im zweiten Durchlauf den einzigen noch benötigten Start von Batch A unbestätigt\. Batch B wartet mit niedrigerer Priorität und hat startbare Arbeit auf einem freien geeigneten Runner\. Solange allein die unbestätigte Meldung vorliegt, bleibt die Endphase von A geschlossen und B erhält keine Startfreigabe\. Bestätige anschließend den laufenden letzten Versuch und stelle die übrigen Endphasenbedingungen her\. B erhält den freien Slot, während A weiterläuft\. Gib dem Adapter zusätzlich einen für diese Einheit ungeeigneten, rechnerisch schnelleren Runner vor\. Seine Startzahl bleibt in allen Varianten null\. Prüfe die Ablehnung der veralteten Freigabe nach bestätigtem Entzug und die nächste Zuteilung nach der aktualisierten Plangeneration\. Unterscheide nicht wiederholbare, nur nach Prozessende wiederholbare und bereits auf einem anderen Slot erlaubte unabhängige Arbeit anhand ihrer tatsächlichen Startzähler\. Beende den Agenten nach dauerhafter Annahme vor Prozessstart\. Prüfe Einzelstart und Gruppe sowie eine noch laufende Übergabe, verspätete Supervisoren, unterbrochene Bereinigung und erneute Zustellung\. Nach eindeutigem Nichtstart darf der Runner die alte Belegung erst nach Entzug und Bereinigung freigeben\. Kein Mitglied der alten Belegung startet danach\. Für die neu zugeteilte Arbeit gibt es genau einen Start\. Ein tatsächlich gestarteter Prozess bleibt geschützt\.
121. **Hilfe auf drei Ebenen lesen\.** Rufe ohne laufenden Dienst shardpacer \-\-help, clean \-h und clean timings \-\-help auf\. Vergleiche Aufbau, Farbrollen und jeweils einschlägige Angaben mit der im CLI\-Kapitel verlinkten Version\. Die Haupthilfe führt zu clean, die Gruppenhilfe zu timings und die Einzelhilfe erklärt Zweck, Syntax, Optionen, Wirkungen, Exitcodes und ein ausführbares ShardPacer\-Beispiel\. Prüfe dieselben Informationen im Farbterminal, mit \-\-no\-color, mit gesetztem NO\_COLOR und in einer Pipe\. Die drei farblosen Ausgaben enthalten keine ANSI\-Steuerzeichen\. Alle Hilfeaufrufe enden mit 0 und lösen keine Bereinigung aus\.
122. **Laufzeiten und Testergebnisse unabhängig auswählen\.** Verteile zwei exakte Testidentitäten über zwei Batches und Runner\. Ergänze einen geänderten Codestand mit derselben Node\-ID, ein zweites Repository und Daten genau am UTC\-Stichtag\. Prüfe Vorschau und JSON gegen bekannte Treffer\. Wende clean timings mit kombinierten Filtern an\. Nur die gewählten Lernproben verschwinden, der Hostfaktor folgt den übrigen gemeinsamen Proben, der Grenzfall und die Ergebnisse bleiben erhalten\. Wiederhole eine alte Lieferung und lerne anschließend aus einem neuen Batch\. Prüfe auf frischem Bestand clean tests je Batch, je Test\-ID und mit \-\-runner\. Bereits bestätigte Details werden als bereinigt gemeldet, andere Versuche, Laufzeiten, Einreichbindung, batch wait und Testdateien bleiben erhalten\. Prüfe auf getrennten Kopien \-\-all für jede Datenart, eine leere Treffermenge und Exitcode 2 bei fehlender Auswahl, ungültiger Zeit, \-\-all mit Filter oder Testfilter für clean cache\.
123. **Bereinigung auf mehreren Speicherorten fortsetzen\.** Erzeuge zentrale und entfernte Cacheobjekte mit exklusiven und gemeinsamen Referenzen\. Halte einen Runner offline, reserviere einen Snapshot und halte die Quittung für eine Pflichtdatei zurück\. Vergleiche clean cache \-\-runner und die Repo\-/Zeitfilter mit einem bekannten Inventar\. Starte die globale Bereinigung, verliere die Antwort, wiederhole dieselbe Request\-ID und starte den Dienst neu\. Status und JSON weisen jeden Speicherort aus\. Neue Daten und zwischenzeitlich benötigte Objekte bleiben erhalten\. Der wiederkehrende, identitätsgeprüfte Runner entfernt nur freigegebene Altbestände\. Die einzige ausstehende Lieferung, externes Verzeichnis und Arbeitsbereich eines laufenden Versuchs bleiben intakt\. Die ID mit abweichender Auswahl wird abgewiesen\. Ein tatsächlich fehlgeschlagener Standort bleibt im Status sichtbar\. Prüfe für clean database die Vorschau, die Zielauswahl je Runner und für alle Standorte sowie den Abschluss über clean status\. Vergleiche vor und nach der Kompaktierung alle fachlichen Daten\. Aktive Aufträge und fehlender Platz verhindern VACUUM\.
124. **Vollständigen Reset über Standortgrenzen prüfen\.** Befülle die verwalteten Datenspeicher auf Steuerungshost und zwei Runnern einschließlich Kalibrierung, Hostregistrierung und Versandrest\. Prüfe die wirkungslose Vorschau sowie Exitcode 2 bei fehlendem \-\-all oder zusätzlichen Bereichsfiltern\. Ein offener Batch oder ein unquittiertes Ergebnis sperrt \-\-apply\. Starte im Leerlauf, trenne einen Runner und den anfragenden Client\. Neue Einreichungen bleiben gesperrt\. Der Status weist den offenen Standort auch nach Neustart aus\. Nach Wiederverbindung sind alle verwalteten Altbestände einschließlich des Runners ohne aktive Belegung entfernt\. Nur die minimale Abschlussquittung bleibt für die Wiederholung abrufbar\. Wiederhole denselben Auftrag nach verlorener Antwort und spiele eine alte Lieferung ein\. Die neue Generation bleibt leer und kann wieder neue Arbeit annehmen\. Persönliche SSH\-Dateien, installierte Programme und ein externes Repository bleiben bytegleich\.
125. **Upgrade und Bestätigung\.** Öffne eine private Bestandskopie zweimal mit der ausgelieferten SQLite\-Bibliothek ab 3\.51\.3\. Prüfe Version, Lizenzinhalt, quick\_check, Integrität, Ergebnisse und Quittungen nach Neustart\. Vergleiche Einzel\- und 32er\-Gruppen unter synchronous=FULL\. Simuliere Abbruch vor und nach Commit\. Es gibt weder verfrühtes ACK noch eine erfundene Commitzeit\.
126. **WAL nur im Leerlauf verkleinern\.** Prüfe 8 MiB und mehr als 8 MiB, je mit wartendem Auftrag, Batch, Ermittlung, Reservierung, Kalibrierung und Lieferung\. Nur im Leerlauf ist ein Versuch erlaubt\. Aktiver Leser liefert BUSY ohne Sperrwartezeit\. Prüfe normale Sperrbehandlung danach, 0 B im nächsten freien Leerlauf ohne Folgeschreiben, Zeit einer neu eintreffenden Anfrage und unveränderte Ergebnisse auch nach Neustart\.
127. **Einzelzuteilung bei 30\.000 Tests\.** Zähle Abrufe und Dekodierungen der Gesamtliste nach erster Vorbereitung\. Bei Einzelzuteilungen bleiben beide Zähler konstant\. Prüfe Neustart, Prioritätswechsel, Abbruch und einen belegten Slot\. Vergleiche Startlatenzen und Batchdauer bei identischem Bestand\.
128. **Kompakte Startdaten gegen Vollnachweis\.** Vergleiche bei großem Manifest Einzel\-, Parameter\-, Gruppen\-, Lern\- und Kopienfälle mit beiden Abfragen\. Gleiche Entscheidungen bei Wiederholung, falschem Schlüssel oder Selektor, Abbruch, Fail\-fast, Neustart und Prioritätswechsel\. Prüfe exportierbares Manifest\. Die kompakte Variante benötigt weniger Zeit\. AK\-110 bleibt erfüllt\.
129. **Rechte und Isolation\.** Starte zwei Versuche unter umask 0002 und 0022 ohne SpecRoad\-Abhängigkeit\. Prüfe Elternverzeichnis und 0700 für Home, Cache und temporäre Daten unmittelbar bei Erstellung\. Cache und Status lassen sich schreiben und lesen\. Fremde Versuchsdaten bleiben unsichtbar und /tmp bleibt unverändert\. Dokumentiere ergänzend den Ausgang der 17 Cache\- und 11 Statusfälle aus dem fünften Dauertest\.
130. **Stabiler Schlüssel und exakter Snapshot\.** Ändere getrennt Commit, Testcode, Produktcode, Fixture und Hilfsdatei\. Bei gleicher Quelle, Adapter und voller Node\-ID bleibt der Laufzeitschlüssel gleich\. Ein geändertes Manifest ändert die Ausführungsidentität\. Prüfe geänderte Quelle, Adapter, Pfad, Klasse, Name und Parameter\-ID einzeln auf neue Schlüssel\. Erzeuge Feldgrenzenkonflikt, Mehrdeutigkeit und Digestkonflikt\. Kein fremder Messwert und kein altes Ergebnis darf übernommen werden\.
131. **Vergleichbare und abweichende Umgebung\.** Installiere dasselbe Paketprofil in zwei Pfaden mit abweichenden Startpfaden und flüchtigen Metadaten\. Die jüngste Zeit bleibt nutzbar\. Andere Interpreter\-, Plugin\-, Abhängigkeits\- oder Leistungsprofile trennen Reihen\. Prüfe unabhängig davon die vollständige Ausführungsvalidierung und einen manipulierten Snapshot\. Prüfe die Wiederverwendung des Snapshot\-Bytecodes und vergleichbarer Messungen über reguläre Batches mit unabhängig gewählten Hash\-Startwerten\. Vergleiche bei der Kalibrierung den gespeicherten Startwert aller Kandidaten mit vier, sechs und acht Workern\. Er bleibt über die Reihe konstant\.
132. **Einmaliger Kaltstart ohne Altdaten\.** Starte mit alten Zeiten, Faktoren und Lernständen\. Prüfe null übernommene Werte auch nach verspäteter Altlieferung\. Bisherige Ergebnisse bleiben lesbar\. Ein neuer Versuch liefert einen Wert\. Neustart, späteres Update und ein anderer Commit mit gleicher Node\-ID finden genau diesen Wert\.
133. **Jüngste gültige Messung gewinnt\.** Neunmal 1 s, dann 61 s ergibt 61 s\. Nach 4 s gilt 4 s\. Liefere den älteren Versuch verspätet und erneut\. Ein früher Fehler, Teilwert und eine Schätzung verdrängen 4 s nicht\. Eine andere Hostreihe bleibt unabhängig\. Die Historie zeigt auch Fehler und Einzelwerte\.
134. **Hostfaktor aus aktuellen Paaren\.** Miss A mit 10 s und B erst mit 8 s, dann 12 s\. Der Quotient beträgt 1,2\. Ergänze zwei gemeinsame Tests mit Quotienten 2 und 9\. Der Faktor ist 12,2 geteilt durch 3\. Null im Nenner wird ausgelassen, null im Zähler bleibt gültig\. Prüfe das Entfernen gewählter Zeitdaten und eine wiederholte Lieferung\.
135. **Planen bei lückenhafter Abdeckung\.** Auf vier geeigneten Hosts genügt A mit 60 s\. Der Langläufer tritt sofort in den Plan ein, auch vor vielen Unbekannten\. B misst später 40 s, A danach 55 s\. C und D bleiben offen\. Prüfe neuen Runner, Vorrang eines dringenderen Batches und wechselnde Zielhosts über mehrere Aufträge\. Pro Test und Batch nur ein Erstlauf\.
136. **Schätzung ohne Hostfaktor\.** Ohne lokalen Wert und ohne belastbaren Faktor ergibt die jüngste vergleichbare Fremdmessung von 60 s eine markierte Planprognose von 60 s\. Mit Faktor 1,5 ergeben sich 90 s, eine eigene Messung ersetzt die Schätzung\. Beim abgebrochenen Lernlauf ohne Faktor bleibt der Befund zensiert\. Keine fiktive Hostabdeckung\.
137. **Geteiltes Manifest\.** Vergleiche 1, 100 und 1\.000 Tests mit demselben großen Snapshot\. Instrumentiere Controller und Runner getrennt\. Ein geprüftes Manifest und ein gemeinsamer Hashpräfix je Prozess und Snapshot genügen\. Vergleiche Identitätsbytes mit der Einzelberechnung, nachgewiesene Inhalte, Spitzenverbrauch und Startzeit auch mit Kopien\.
138. **Große Artefaktzuordnung\.** Starte 1\.000 lange parametrisierte Node\-IDs mit echtem Pytest und getrennten Artefaktzielen\. Nur der Dateipfad wird übergeben\. Schreibversuche auf die Zuordnung scheitern, falsche Zuordnungen verhindern den Start\. Prüfe vollständige Zuordnung, Einzelbestätigung und Bereinigung auch bei Abbruch\. Kein E2BIG\.
139. **Grenzen der Bündelbildung\.** Prüfe bei 30 s und 1\.000 Tests mit je 10 s, 100 ms und 20 ms Bündel mit 3, 300 und 1\.000 Tests\. Prüfe Obergrenze 175, 60 s mit 100 ms, Einzelmodus 1 und ungültige Werte\. 1\.001 als Obergrenze ist ungültig\. Zeit und Anzahl lassen sich unabhängig ändern\.
140. **Unabhängige und verpflichtende Aufrufe\.** Vergleiche unbekannten und überlangen ersten Test, unpassenden Nachfolger und leere Warteschlange\. Keiner wartet aufs Auffüllen\. Prüfe gemessene Tests mit Fixtures, Plugins und Parametern, verschiedene Batches, Snapshots, Umgebungen, Isolation, Pflichtgruppe und \-\-single\-session\. Eine Grenze trennt keine zwingende Einheit\.
141. **Gebündelte Sitzung und Kosten\.** Führe passende Einzeltests aus mehreren Transportblöcken in einem Pytest\-Prozess aus\. Zähle Vorbereitung, Python\-Start, Importe und Collection einmal je Aufruf\. Prüfe getrennte Zeiten, Status, Artefakte und ACKs bei einem fehlschlagenden Mitglied und bei Wiederzustellung\.
142. **Reale Zeitgrenze\.** Sechs Tests sind mit je 5 s bei 30 s geplant\. Nach realen 18 s und 14 s werden vier offene Mitglieder neu verplant\. Prüfe genau 30 s sowie einen längeren laufenden Test ohne Abbruch\. Die ersten Ergebnisse bleiben bestätigt\. Zwingende Gruppen enden regulär\.
143. **Freigabe an der Testgrenze\.** Wechsle die Priorität vor dem zweiten Test\. Prüfe Abbruch, verlorene Bestätigung und Wiederverbindung getrennt\. Es gibt keine doppelte Freigabe und keinen Verlust erster Ergebnisse\. Vor Übernahme des offenen Rests durch einen anderen Worker sind alte Freigaben eindeutig zurückgenommen\.
144. **Automatische und manuelle Sitzungsprüfung\.** Prüfe Dienststart, Live\-Registrierung, Slot\-Erhöhung und runner check\. Verzögere die Prüfung und ändere die Slots erneut\. Pro Runner läuft höchstens eine Prüfung\. Alte Resultate werden verworfen\. Reguläre Zuteilungen warten nicht\. Kein sudo, keine geänderte SSH\-Konfiguration und keine zurückbleibende Prüfsitzung\.
145. **Sitzungsgrenze und Warnung\.** Mit 16 Workern und zehn Sitzungen einschließlich Steuerung warnt der Controller unterhalb des Richtwerts 36 in Runners, CLI und Protokoll und empfiehlt MaxSessions 64\. Prüfe automatische Ausweichverbindung, eindeutige Ablehnung, mindestens 36 Sitzungen, Folgemessung, Timeout und falschen Hostschlüssel\. Unknown bezeichnet Unklarheit\. Ein Identitätsfehler verhindert den Zugriff\.
146. **Ablehnungen korrekt zuordnen\.** Erzeuge sieben bestätigte Ablehnungen im Betrieb mit sieben erfolgreichen Ausweichanmeldungen und eine abgewiesene Prüfanfrage\. Wiederhole die Meldungen und starte neu\. Prüfe sieben Betriebsfälle und einen Prüffall in SQLite, runner check und Monitor samt UTC\-Zeiten\. Trenne zwei Hosts, zwei Batches und einen nicht zuordenbaren Fall\. Ein Anmeldefehler erhöht keinen Zähler\.
147. **Sperre und Neustart der Statistik\.** Blockiere Statistikschreiben, beobachte Rückstand und fasse Warnungen zusammen\. Fordere bei noch nicht speicherbarem Rückstand einen Stopp an\. Prüfe die Ablehnung, die Erreichbarkeit des Controllers und die unveränderten Zähler\. Hebe die Sperre auf und wiederhole den Stopp\. Nach geordnetem Neustart ist jeder Vorfall genau einmal gespeichert\. Prüfe fehlende Netzwerkadressen, Schlüssel und Rohprotokolle\. Start und ACK warten auf keine Statistiktransaktion\. Zähle Schreibaufträge unter Last\.
148. **Englisch und Schnittstellen\.** Öffne unter deutscher Locale jede Ansicht, jeden Dialog, Leerzustände, eigene Fehler und die Hilfe aller Befehle und Optionen\. Gleiche mit der englischen README ab\. Originalmeldungen, Pfade, Namen und IDs bleiben erhalten\. Vergleiche JSON\-Schlüssel, Datentypen und Exitcodes\.
149. **Rundung ohne Datenverlust\.** Vergleiche 0, fehlende Werte, alle dezimalen und binären Schwellen und alle Zeitwechsel\. Aus 59\.999 s wird 1 min\. Prüfe 3\.31 GB, 7\.56 GiB, Hostfaktor und Prozentwerte ohne Endnullen\. Bei gleich gerundeten Werten unterscheiden sich Sortierung und Reserveprüfung weiterhin nach Rohwert\. Prüfe Ortszeit\.
150. **Navigation und Platz\.** Prüfe auf 80 × 24 und 140 × 40 Zeichen alle vier Reiter mit Tab, t, r, Klick, Enter und Esc\. Kein Rahmen\. Mindestens 16 einzeilige Listeneinträge bei 80 × 24\. Nach Neuordnung bleiben Auswahl anhand der ID, Batch, Sortierung, Filter und Scrollposition pro Ansicht erhalten\. Alle Angaben sind erreichbar\.
151. **Farben und Bedienbarkeit\.** Prüfe Status und Auswahl in hellen und dunklen Terminals, 16 und 256 Farben sowie ohne Farben, mit NO\_COLOR und \-\-no\-color\. Roter Fehler bleibt bei Auswahl erkennbar, auch im Menü\. Prüfe die verbindliche Palette, Text, Symbole, Kontrast, fehlende Blinkeffekte und Tastaturbedienung\.
152. **Globale Testliste\.** Lade mindestens 30\.000 Tests mit Wiederholungen und Kopien\. Vergleiche Zeilenzahl und Phasensummen\. Hole den längsten Test von der letzten Seite nach oben, filtere frische Fehler und parametrisierte Namen\. Prüfe jede Sortierspalte in beide Richtungen mit Gleichstand, unbekannten Zeiten am Ende und richtigen Trefferzahlen\.
153. **Testdetails und Bündelzähler\.** Zeige exakte und wiederverwendete Laufzeiten, verschiedene Runner, Teilwerte, fehlende Daten, Kopie und Fehler im Teardown nach bestandenem Call\. Vergleiche 37 / 254, tatsächliche Prozessstarts, Wiederholung und vermiedene Starts gegen die Spur\. Ermittlung und Pflichtgruppen verfälschen die Einsparung nicht\.
154. **Runner und WAL ablesen\.** Sortiere freie Platte aufsteigend\. Vergleiche alle Ressourcen, Reserven, Übertragung, Kalibrierung, SSH\-Zähler und letzte Bestätigung mit Rohdaten\. Eine große WAL mit aktuellem Checkpoint bleibt neutral\. Prüfe fehlenden Messwert, stockenden Fortschritt und knappe Reserve\. Der Monitor führt keine Schreib\- oder Wartungsoperationen aus\.
155. **Funktionsvergleich und Live\-Last\.** Vergleiche jeden Eintrag der Übernahmeliste aus v1\.0\.6 an identischen Zuständen\. Prüfe Batches, History, Gründe, Listen, Details und Aktionen unter Live\-Last alle 500 ms\. Miss das erste Laden von 30\.000 vollständig vermessenen Tests gesondert\. Eine kurze einmalige Verzögerung dabei ist zulässig\. Prüfe danach den regelmäßigen Takt auch bei einem zweiten verbundenen Monitor\. Keine Vollabfrage je Bild\. Vergleiche bei gleichem Bestand P99 und Batchdauer mit und ohne Monitor\.
156. **Kandidat für v1\.6\.0\.** Gleiche alle 235 Abnahmefälle mit der Paketprüfung ab\. Prüfe alle 63 ursprünglichen Teilschritte, die 48 für v1\.0\.7, die 39 des Plans SP\-1\.2\.0, die 39 des Plans SP\-1\.3\.0, die 39 des Plans SP\-1\.4\.0, die 15 des Plans SP\-1\.5\.0 mit Nachtrag 151\.C und die 15 des Plans SP\-1\.6\.0, die 305 Anforderungen und sechs Fachbereiche\. Wiederhole AK\-100 bis AK\-107 und AK\-157 bis AK\-235 am GitHub\-Paket einschließlich der großen Übertragungen und ihrer Wiederaufnahme\. Prüfe alle anwendbaren Fälle am unveränderten Kandidaten, W/R/C\-Abschluss, Versionsgleichheit, Standalone\-Betrieb, Lizenzunterlagen, vollständige strikte SpecRoad\-Prüfung mit sechs Jobs und Freigabeentscheidung\. Fehlende Nachweise, Versionsabweichung oder gescheiterte Abnahme sperren die Veröffentlichung\. Beziehe die Gegenproben zu SP\-R\-01, SP\-R\-02 und SP\-R\-03 in die Paketprüfung ein\. Eine offene oder unzureichend belegte Risikoentscheidung bleibt sichtbar\. Vergleiche v1\.6\.0 und v1\.5\.1 am selben Testbestand mit leerer und gelernter Historie\. Wiederhole AK\-08, AK\-16, AK\-20, AK\-26 und AK\-131 einschließlich der neuen Pytest\-Gegenproben am Paket\. Dokumentiere die Messwerte und jede auf diesen Tag begrenzte Entscheidung getrennt von den technischen Nachweisen\. Prüfe vor dem ersten Schreibzugriff den Zielnamen, die Repository\-ID und die öffentliche Sichtbarkeit\. Spiele auch einen Fork, ein archiviertes oder privates Repository, einen fremden Tag und einen abweichenden Commit ein\. In jedem Negativfall unterbleibt das Anlegen des Entwurfs\. Prüfe bei gleichzeitig vorhandenen Entwürfen für v1\.5\.1 und v1\.6\.0 beide Reihenfolgen\. Die Wiederaufnahme darf ausschließlich den passenden Entwurf verwenden\. Ein Nachweis für v1\.2\.0, v1\.2\.1, v1\.3\.0, v1\.4\.0, v1\.5\.0 oder v1\.5\.1 darf weder die Veröffentlichung von v1\.6\.0 noch die Fortsetzung nach dem Release auslösen\. Prüfe einen sauberen Fast\-Forward von main, eine Wiederaufnahme bei bereits gleichem Commit und die Sperre bei fremden Änderungen\. Bestätige vor dem Veröffentlichen die Commit\-Gleichheit von dev, main und Tag und danach Anhänge samt Prüfsummen und signiertem APT\-Angebot\.
157. **Gradle\-Konfiguration respektieren\.** Ermittle Kotlin\- und Java\-Methoden bei ausdrücklich eingeschaltetem und bei ausgeschaltetem Konfigurationscache\. Prüfe an beiden Aufrufen, dass kein Gegenargument die Vorgabe überschreibt\. Vergleiche die gewählten Namen und Ergebnisse mit dem direkten Task und fordere bei Wiederholung frische Berichte\. Ein gescheiterter Gradle\-Aufruf bleibt ein Fehler\.
158. **SDK\-Unterversion exakt binden\.** Prüfe 37 und 37\.1 mit unterscheidbaren Bibliotheken\. Vergleiche den eingebundenen Pfad und die Kennung bei beiden Aufrufen\. Eine fehlende Unterversion, leere Segmente, Pfadbestandteile oder ein ausgetauschtes android\.jar führen zur Ablehnung ohne Rückfall auf 37\.
159. **Ein installiertes Android\-NDK bereitstellen\.** Verwende ein SDK mit zwei NDK\-Revisionen\. Nur die gewählte ist lesbar\. Ein Schreibversuch, ein ausbrechender Link, falsche Versionsdaten, Austausch und eine fehlende Revision führen zu keinem erfolgreichen Ersatz oder Download\. Wiederhole ohne NDK\-Vorgabe\.
160. **CMake\-Konfiguration aus dem Profil verwenden\.** Aktiviere die Tests eines unveränderten Projekts über eine boolesche Definition und über ein Preset\. Vergleiche Registrierung und Teilmenge mit dem nativen Aufruf\. Prüfe Standardprofil, unbekanntes Preset, doppelte Schlüssel, geschützte Optionen, versuchten Pfadausbruch und abweichende Optionen beim Start\.
161. **Flutter\-Dateien ohne VM\-Fälle ausweisen\.** Kombiniere eine reguläre, eine leere und eine plattformfremde Datei\. Prüfe den nativen Leerbefund mit Exit 79, vollständigem erfolgreichem Abschluss und null sichtbaren Fällen\. Vergleiche die sichtbaren Fälle mit dem direkten Lauf\. Prüfe zusätzlich ausschließlich leere Dateien, echten Fehler, fehlenden Abschluss, sichtbaren Skip und widersprüchlichen Exitcode\. Ein rein leerer Batch behält die Diagnose und Exitcode 2 auch nach einem Neustart\. Bei ausschließlich sichtbaren Skips ohne Fehler bleibt der Batch\-Exitcode 0\. Beide Fälle bleiben ohne Lernzeit\.
162. **Pytest\-Konfiguration über Teilaufrufe erhalten\.** Ermittle aus der Wurzel und starte eine Teilmenge in einem Unterordner mit konkurrierender Konfiguration\. Vergleiche Optionen, Marker, Fehlergrenze und IDs mit der Gesamtermittlung\. Prüfe auch einen Lauf ohne Konfigurationsdatei, einen anderen Runner\-Pfad und eine unzulässige Datei außerhalb des Snapshots\.
163. **Cargo\-Beispiele und Formatierungswerkzeuge berücksichtigen\.** Lasse einen Integrationstest ein gebautes Beispiel verwenden und die beiden Formatierungswege prüfen\. Vergleiche mit cargo test \-\-workspace \-\-no\-run und der direkten Harness\-Liste\. Prüfe, dass ein reines Beispiel keine zusätzliche Test\-ID erzeugt, ein fehlerhaftes Beispiel den Build scheitern lässt und eine Toolchain ohne optionale Programme weiterhin ein einfaches Projekt ausführt\.
164. **Benötigte Buildwerkzeuge vor der Verteilung prüfen\.** Vergleiche ein funktionierendes Profil mit fehlendem Zusatzwerkzeug, inkompatiblem Assembler und gewechseltem Compiler\. Die erste Zuteilung verwendet nur geprüfte Profile\. Prüfe die nachvollziehbare Werkzeugdiagnose und ein erfolgreiches Profil ohne Coverage\-Bedarf\.
165. **Kontrollierte Git\-Revisionsdaten für Builds\.** Vergleiche git rev\-parse HEAD und die Kurzform im Build mit der verifizierten Quelle\. Lege in der Quelle einen privaten Remote, einen Hook und eine fremde Referenz an\. Nichts davon ist verfügbar oder wird ausgeführt\. Prüfe Standard ohne Freigabe, Schreibschutz, abweichenden Snapshot und fehlende Revision\. Prüfe Ermittlung und Ausführung mit und ohne \-\-git\-revision in derselben Umgebung\. Wechsle zwischen zwei aufgelösten Commits\. Prüfe, dass ein Auftrag mit derselben Anfragekennung und geänderter Freigabe nicht als identische Wiederholung gilt\.
166. **Native Pytest\-Ausgänge in der Ergebnisbilanz unterscheiden\.** Vergleiche pass, skip, xfail, xpass, striktes xpass sowie Setup\-, Test\- und Teardownfehler mit dem direkten Pytest\-Lauf\. Prüfe Einzelstatus, Grund, Summen, Batch\-Exitcode und Lernbestand auch nach Wiederanlauf\. Ein striktes xpass bleibt ein Fehler\.
167. **Geeignete Runner bei Profilkonflikten auswählen\.** Stelle einen ungeeigneten und einen geeigneten Runner bereit\. Prüfe Ermittlung und Einzelstart genau einmal auf dem geeigneten Runner, eine leere Eignungsmenge ohne Endlosschleife und eine geänderte Registrierung\. Wiederhole mit verlorenem Start\-ACK und einem fehlgeschlagenen Test ohne verdeckten Ersatzlauf\.
168. **Mehrere Android\-Module gemeinsam einreichen\.** Ermittle zwei Module mit gleichnamigen Methoden und unterschiedlichen Varianten\. Vergleiche die Vereinigung der direkten Listen und die Ergebnisse einer modulübergreifenden Teilmenge\. Prüfe Doppelangabe, fehlenden zweiten Task, eine fehlerhafte Methode, Grenzen der Profile und ein altes Einzelmodulprofil\. Prüfe auch die umgekehrte Reihenfolge derselben Paare, eine gemischte Schreibweise und eine leere Liste\. Vergleiche den vollständigen Task im Ergebnis mit der Auswahl und stelle sicher, dass eine fehlende Task\-Ausgabe keinen unvollständigen Batch erzeugt\.
169. **Große Pytest\-Auswahlen innerhalb einer Datei filtern\.** Vergleiche bei 1\.000 ausgewählten Parametern in einer größeren Datei den Filter mit direkter Auswahl\. Prüfe jede ID und ihre Phasen genau einmal, Sonderzeichen, umgekehrte Reihenfolge, fehlende und doppelte IDs, Plugin\-Abwahl und Dateigrenzen\. Messe die Ermittlung beider Varianten getrennt\. Ein Widerspruch darf keinen fremden Test starten\. Prüfe auch die Grenze von 127 zu 128 Fällen sowie unterschiedliche Sitzungen\. Bei einer Abwahl, einem ausgetauschten Fall oder einer Duplizierung darf kein Test aus der widersprüchlichen Auswahl starten\. Prüfe eine späte Plugin\-Abwahl auch am Ende von pytest\_collection\_finish\. Sowohl die direkte als auch die gefilterte gebundene Auswahl müssen nach der letzten Abwahl und vor der Ausführung vollständig geprüft sein\.
170. **Weitere eindeutige Parameter zum Lernen verwenden\.** Vergleiche identische verschachtelte Dictionaries über zwei Prozesse, dann geänderte Schlüsseltypen, Werte und Reihenfolgen\. Prüfe boolesche Werte gegen Zahlen, Bytes gegen Text und uneindeutige Objekte innerhalb der Struktur\. Nur eindeutig gleiche Parameter teilen bei sonst gleicher Identität die jüngste Lernzeit\. Prüfe Zyklen, zu große Strukturen, abgeleitete Klassen und mehrfach referenzierte Teilwerte\. Nicht eindeutig abbildbare Parameter bleiben ausführbar und liefern keine wiederverwendbare Lernzeit\.
171. **Lernvorrang bei drohender Überlast begrenzen\.** Vergleiche mit fest vorgegebenen Laufzeiten einen bereits belasteten langsamen und einen freien schnellen Runner\. Der vermeidbare lange Nachlauf entfällt\. Bei späterer Entlastung erhält der langsame Runner wieder Lernarbeit\. Prüfe auch unbekannte Geschwindigkeiten, nur einen verfügbaren Runner, Prioritätswechsel und genau einen Erstlauf\. Prüfe die Grenze und ihre Überschreitung, bereits laufende Arbeit und wartende Einheiten\. Bei bloß vorläufiger Schätzung, ausdrücklicher Nachmessung oder fehlender Alternative muss eine Zuteilung weiterhin möglich sein\.
172. **Unvermessene Parameter optional bündeln\.** Vergleiche den Standard mit aktivierter Option, Anzahlgrenze eins und mehreren Fällen derselben und verschiedener Funktionen\. Prüfe Abbruch, Prioritätswechsel, unerwartet langen ersten Fall, Pflichtgruppe und Einzelisolation\. Bereits bestätigte Fälle laufen nicht zweimal, nur der sicher freigegebene Rest wird neu verteilt\. Prüfe die persistente Einstellung bundle\_unmeasured\_parameters, parallele freie Slots, Ausführungen in verschiedenen Dateien, Abbruch, Einzelwiederholung und Wiederanlauf bei verlorenem ACK\.
173. **Start, Ermittlung und Ausführung getrennt messen\.** Verwende einen Einzeltest, ein Bündel mit mehreren Fällen, zwei überlappende Aufrufe und eine abgebrochene Ermittlung\. Vergleiche die Phasengrenzen mit vorgegebenen monotonen Zeitpunkten\. Prüfe unvollständige Messung, Anzeige, Rohdaten und einmalige Zählung gemeinsamer Kosten ohne Veränderung der gelernten Einzelzeiten\. Prüfe batch show und \-\-json bei aus\- und eingeschaltetem Profiling\. Vergleiche die anfängliche Ermittlung getrennt von den Startkosten der Ausführungsprozesse\. Prüfe Wiederzustellung nach fehlendem ACK sowie fehlende Zeitpunkte, eine gemessene Null und die Kompatibilität mit alten Datensätzen\.
174. **Bewusste Auslassungen in CTest und Android anzeigen\.** Vergleiche regulären Erfolg, deaktivierten Fall, SKIP\_RETURN\_CODE, SKIP\_REGULAR\_EXPRESSION, fehlendes Programm und übersprungene JVM\-Methode mit den nativen Berichten\. Prüfe Status, Detail, Summen, Batch\-Ausgang und fehlende Lernzeit auch nach erneutem Lesen und bei einem fehlgeschlagenen Fixture\.
175. **Leere CTest\-Ermittlung erklären\.** Vergleiche eine gültige leere Liste mit einem Projekt, das erst nach expliziter Definition oder Preset Tests registriert\. Prüfe beide CLI\-Wege, fehlerhaftes CMake, beschädigte Listen und eine absichtlich ausgeschlossene Auswahl\. Keine erfundenen Testfälle oder stillen Wiederholungen\. Bei test list bleiben Exitcode 0 und die leere Selektorliste erhalten\. Prüfe getrennte Ausgabekanäle und diagnosis im JSON\. Bei batch submit \-\-all werden Exitcode 2 und keine Batch\-ID erwartet\.
176. **Infrastrukturfehler bis zur Ausgabe verfolgen\.** Erzeuge einen Buildabbruch mit zwei betroffenen Runnern, fehlendem Testbericht und prüfbaren Ausgaben\. Prüfe Abruf über die reguläre CLI, Gruppierung ohne Doppelzählung nach Wiederzustellung und Neustart sowie die Anzeige ohne Artefakt\. Trenne mehrere Ursachen und prüfe das Entfernen vertraulicher Angaben\.
177. **Nachlauf bei vorzeitigem Batchende zeigen\.** Provoziere einen frühen Infrastrukturfehler neben laufenden Versuchen\. Prüfe den ersten Ausgang, die Zahlen der Versuche und Plätze, eine verspätete Lieferung, Mehrfachzustellung, Neustart und den endgültigen Leerlauf\. Der Fehler bleibt erhalten und kein neuer Test des beendeten Batches startet\.
178. **Build\- und Compilerfehler hervorheben\.** Prüfe Compilerfehler mit Warnungen davor, nachlaufende Gradle\-Zusammenfassung und fehlendes XML, ANSI\-Sequenzen und lange Zeilen\. Vergleiche mit erfolgreichem Build ohne Bericht und unverändertem nativen Testfehler\. Verifiziere die Ausgabe ohne Zugangsdaten\.
179. **Gedrosselte Abhängigkeitsabrufe erkennen\.** Simuliere ein fehlgeschlagenes Auflösen mit HTTP 429 und einer nachfolgenden Dateimeldung\. Prüfe die Reihenfolge, die Abhängigkeit und den Cachehinweis\. Vergleiche mit Zeilennummer 429, 404, Timeout und einem Test mit 429 im Namen\. Es gibt keinen zusätzlichen Start\.
180. **Android\-Komponenten präzise abgleichen\.** Prüfe fehlende und abweichende Plattform einschließlich Unterversion, Build Tools und NDK bei Ermittlung und Ausführung\. Kontrolliere die konkreten Werte sowie die Diagnose bei unbekannter Sollversion\. Ein kompatibles Profil funktioniert unverändert\.
181. **Fehlende optionale Rust\-Werkzeuge nennen\.** Vergleiche fehlendes rustfmt und cargo\-fmt mit installierter Komponente und einem Projekt ohne Formatiererbedarf\. Prüfe gewöhnlichen Compilerfehler und unbekanntes Programm als Gegenproben\. Kein ungefragtes Nachinstallieren\.
182. **Wiederkehrende Pytest\-Fehler als Sitzungshinweis nutzen\.** Vergleiche zwei getrennte Aufrufe mit identischem Setup\-Fehler mit einem gemeinsamen Aufruf\. Prüfe einzelne Fehler, verschiedene Dateien, unterschiedliche Ursachen und wiederholte Übermittlung\. Der Hinweis startet keinen Test und ändert keinen Ausgang\. Bei einem gleichlautenden Fehler mit Hinweis auf eine fehlende Sandbox\-Fähigkeit darf keine geänderte Sitzungsaufteilung vorgeschlagen werden\.
183. **Tatsächliche JUnit\-Ausgabe je Gradle\-Task lesen\.** Prüfe Standardpfad, verlegtes Build\-Verzeichnis, abweichendes Task\-Ziel und zwei Module mit gleichnamigen Methoden\. Prüfe alte, fehlende, fremde und mehrdeutige Berichte sowie Pfadausbruch und symbolische Links\. Vergleiche Ermittlung und Teilmengen mit Gradle\.
184. **Verifiziertes Commit\-Objekt optional bereitstellen\.** Prüfe einen Leser für HEAD, einen Objektleser sowie einen eindeutigen, fehlenden und mehrdeutigen Branch\. Vergleiche ID\- und Objektmodus\. Weise ein fremdes oder verändertes Objekt und WORKTREE ab\. Prüfe Schreibschutz und Abwesenheit weiterer Objekte und lokaler Konfiguration\. Prüfe bei test list und batch submit die Kombination aus \-\-git\-revision und \-\-git\-commit\-object sowie die Ablehnung der Erweiterung ohne \-\-git\-revision\. Prüfe bei gleicher Commit\-ID nach Änderung der lokalen Branchnamen die neue Zuordnung und den unveränderten ursprünglichen Snapshot\.
185. **Vorbereitete Maven\-Testbibliotheken gezielt einbinden\.** Führe eine JVM\-Auswahl ohne Netz mit ausschließlich lokal verfügbarer Testabhängigkeit aus\. Prüfe fehlendes Artefakt, geänderten Bestand, ausbrechenden Link, geschützte Vorlage und zwei parallele Aufträge\. Ohne Profilangabe wird kein Benutzerbestand übernommen\. Vergleiche bei gesetztem gradle\_user\_home und maven\_repository die Ergebnisse mit einem direkten Gradle\-Aufruf im Offline\-Modus\. Änderungen in einer privaten Ansicht dürfen in keiner anderen und im Original sichtbar werden\.
186. **Erfolgreiche Profile außerhalb des Repositories wiederverwenden\.** Speichere nach erfolgreichem Lauf eine Konfiguration und verwende sie für einen weiteren Stand\. Vergleiche effektive Auswahl und Werkzeuge\. Prüfe ungültige Namen, Kollision, fehlgeschlagenen Auftrag, geänderte Voraussetzungen und widersprüchliche Optionen\. Das Repository bleibt unverändert\. Prüfe batch save\-profile und batch profile über einen Neustart hinweg\. Vergleiche test list und batch submit mit \-\-profile beim Wechsel des Commits und bei fehlender Umgebung\. Prüfe getrennte Ausgabekanäle und profile im JSON\. Prüfe die Ablehnung von \-\-profile zusammen mit \-\-env, \-\-adapter oder Git\-Optionen\. Parallelkopien brauchen in jedem neuen Auftrag eine ausdrückliche Freigabe\.
187. **Kompatible JVM\-Methoden desselben Tasks bündeln\.** Vergleiche Einzelaufrufe und Bündel mit gemischten Ausgängen\. Miss Anzahl der Gradle\-Starts, Vorbereitungszeit und Batchdauer bei identischer Auswahl\. Belege weniger Starts für kompatible Methoden\. Prüfe Modulgrenzen, Abbruch, fehlende oder doppelte Einträge, Neustart und Ergebniswiederholung\. Vergleiche bei zwei Methoden den ersten Einzelstart je Methode mit dem zweiten Auftrag\. Prüfe getrennte Zeitwerte einschließlich null, die Anzahl gemeinsamer Starts und die Grenzen der Prognose\. Verwirf unvollständige oder widersprüchliche Ausgaben vor der Bestätigung eines Testergebnisses\. Prüfe zusätzlich einen Abbruch über ein anderes Mitglied als den Anführer, die anschließende Slotfreigabe und die Ablehnung einer veränderten Wiederzustellung\. Prüfe beim Abbruch des automatisch gebündelten Aufrufs auch den gespeicherten Exitcode 4 und das Ausbleiben eines Wiederholungsversuchs\.
188. **Android\-Auswahl auf Wunsch gemeinsam ausführen\.** Vergleiche Vollauswahl und Teilmenge über zwei kompatible Tasks mit direktem Gradle\. Prüfe genau einen Ausführungsaufruf und die exakten Methoden einschließlich Skip und Fehler\. Vergleiche Zeit und Startanzahl\. Prüfe inkompatible Profile, Abbruch und unvollständiges XML ohne falschen Erfolg\. Prüfe auch einen ausdrücklich gewählten Aufruf bei bundle\_max\_tests 1, die Anzeige im Auftragskopf und die Übernahme der gewählten Sitzungsart aus einem erfolgreichen Profil nach einem Neustart\. Prüfe mit Cargo als Gegenprobe die Ablehnung von \-\-single\-session vor der Batch\-Annahme mit Exitcode 2 und einem Hinweis auf Pytest und Android JVM\. Die Option \-\-group bleibt auf Pytest beschränkt\. Prüfe für die gemeinsame Ausführung den Prozessabbruch, einen Batch\-Abbruch vor verspäteten Einzelresultaten und das Fehlen eines Task\-Berichts trotz Prozesscode 0\. Kontrolliere nach dem Neustart den ursprünglichen Exitcode, die vollständige Freigabe und das Ausbleiben einer Ersatzsitzung\. Weise doppelte oder verkürzte Freigaben vor der Reservierung zurück\.
189. **Reihenfolge im automatischen Pytest\-Aufruf\.** Plane den später ermittelten Fall wegen seiner Dauer zuerst ein\. Vergleiche einen lesenden und einen schreibenden Fall aus zwei Modulen in einer gemeinsamen Sitzung mit direktem Pytest\. Prüfe abweichende Namenssortierung, Bündelgrenze, Unterbrechung, Fortsetzung, Zuordnung der Zeiten und einen echten Fehlschlag ohne verdeckte Wiederholung\.
190. **Ergebnisverweise beim Löschen indizieren\.** Öffne eine neue und eine befüllte ältere Datenbank ohne Index je zweimal\. Prüfe genau einen passenden Index, unveränderte Ergebnisse und intakte Fremdschlüssel\. EXPLAIN QUERY PLAN für das Löschen aus results muss winners per Index suchen\. Miss Schreibkosten und zusätzlichen Speicher\.
191. **Große Rücksetzungen sicher fortsetzen\.** Vergleiche bei rund 240\.000 Ergebnissen die Löschreihenfolgen mit Index auf gleichartigen Kopien\. Miss Runner, Dateibereinigung und Controller getrennt\. Prüfe clean reset \-\-all \-\-apply, Abbruch nach den Quittungen, Wiederanlauf, completed, leere Tabellen, foreign\_key\_check und die Sperre bei aktiver Arbeit\. Unterbrich dazu den Controller nach dem Entfernen der Hostschlüsseldatei vor dem Commit\. Prüfe, dass die bestätigte Runner\-Quittung unverändert bleibt und keine neue Kapazitätsprüfung für den abgemeldeten Runner startet\.
192. **Vollständig ermittelte Gradle\-Aufgabe ungefiltert starten\.** Vergleiche eine ignorierte JUnit\-Basisklasse, eine normale Klasse und eine ignorierte Methode mit direktem Gradle\. Prüfe mehrere Tasks mit gleichen Namen, gleich große abweichende Mengen, verkleinerte Auswahl, explizite Vollmenge, Profilauswahl und automatisches Bündel anhand der tatsächlichen Aufrufe und Einzelergebnisse\.
193. **Abweichungen im JUnit\-Bericht erklären\.** Erzeuge gültige Berichte und jeweils fehlende, zusätzliche, ausgetauschte oder doppelte Einträge bei erfolgreichem Gradle\-Prozess\. Prüfe Aufgabenbezug, Mengen, begrenzte Namen, englische CLI und maschinenlesbare Diagnose sowie ausbleibende Teilbestätigungen\.
194. **Gemeinsame Fehler beim Klassenstart erkennen\.** Simuliere mehrere Methoden, Wiederholungen derselben Klasse und mehrere Klassen mit fehlgeschlagenem Start\. Unterscheide einen Abruffehler mit HTTP 429 von einer allgemeinen IOException und einem erfolgreichen Metadatenabruf\. Erfinde weder Status noch Paketursache\.
195. **Gemeinsame Maven\-Abruffehler zusammenfassen\.** Verteile identische Ursachen über mehrere Tests und Runner, wiederhole einen Versuch und variiere Version und Status\. Prüfe die getrennten Summen, den englischen Hinweis und den unveränderten Zugriff auf Einzelbefunde\. Prüfe auch unvollständige Meldungen\.
196. **Gradle\-Downloads und vorbereitete Ablagen erklären\.** Prüfe echte Downloadzeilen mit vertraulichen URL\-Teilen, bloße Versionsangaben, wiederholte Abrufe und vorbereitete Profile\. Kontrolliere die Hinweise in beiden Konfigurationen und die Abwesenheit vollständiger URLs, Tokens und zusätzlicher Dateifreigaben\.
197. **Fehlende Git\-Daten beim Build unterscheiden\.** Prüfe fehlendes Git\-Verzeichnis, fehlenden Commit\-Inhalt und unabhängigen Buildfehler\. Kontrolliere die englischen Hinweise, das unveränderte Profil und die unveränderte Isolation des Repositories\.
198. **Auslösende Compilerwarnung bei Fehlerbehandlung anzeigen\.** Mische SDK\-Meldungen und Warnungen mehrerer Aufgaben mit einem Abbruch wegen \-Werror\. Prüfe Aufgabe, Datei, Zeile, erste passende Warnung sowie Fälle ohne Zuordnung und ohne Warnungsabbruch\.
199. **Diagnosewege in der englischen Hilfe zeigen\.** Prüfe die fünf Unterbefehle mit \-\-help und die Beispiele anhand des CLI\-Parsers\. Vergleiche Text und JSON für einen fehlgeschlagenen Versuch, eine Zusammenfassung und eine leere CTest\-Auswahl\. Prüfe unveränderte Exitcodes\.
200. **Lerneignung einer Laufzeit erklären\.** Vergleiche verwertbare, undurchsichtige, übersprungene, unvollständige und historische Messungen in Text und JSON\. Prüfe unbekannte Gründe ohne Rückschluss allein aus der Dauer und unveränderte gespeicherte Werte\.
201. **Lernversuche und neue Runner\-Zeiten trennen\.** Bestätige neue, wiederholte und nicht verwertbare Ergebnisse mit Wiederzustellung und späterer Überschreibung\. Prüfe den ursprünglichen Zuwachs auch nach Neustart, Ausschlussgründe, fehlende Historie und die unveränderte Anzahl der Starts\.
202. **Gemeldete Nullzeiten von fehlenden Zeiten trennen\.** Vergleiche Berichte mit null, positiver, fehlender und ungültiger Dauer\. Ersetze eine positive Zeit durch eine bestätigte Null\. Prüfe Einzelansicht, Summen, Sortierung und Verhalten bei der Faktorschätzung ohne Division durch null\.
203. **Weitere eindeutig vergleichbare Pytest\-Parameter erkennen\.** Vergleiche unabhängige Python\-Prozesse mit identischen und veränderten Werten und Typen sowie namensgleichen Objekten\. Prüfe Kollisionsfälle, Zyklen, nicht vertrauenswürdige Zugriffsmethoden und die bisherigen Grenzwerte\. Gib nur nachweislich eindeutige Formen frei und zähle den messbaren Gewinn\.
204. **Lernchancen bei gleichwertiger Belegung prüfen\.** Vergleiche mit und ohne Tausch bei zwei geeigneten Runnern\. Erfasse tatsächliche Endzeit und neu gelernte Paare\. Prüfe fehlende Zeiten, blockierte Slots, Profile, Überlast, fehlende Prognose und sich verschlechternde Endzeit\. Bei unklarem Nutzen bleibt die bestehende Auswahl erhalten\.
205. **Gemeinsame Sitzungen vergleichbar messen\.** Vergleiche mehrere Läufe derselben Auswahl auf passenden Runnern\. Variiere Vorlauf und Bestätigungsdauer\. Prüfe fehlende Werte und unvereinbare Uhren\. Vergleiche Prognose und tatsächliche Endzeit\. Behalte die bisherige Platzierung bei fehlender Verbesserung\.
206. **CTest\-Vorbereitung und Nutzzeit trennen\.** Vergleiche mehrere kurze CTest\-Fälle mit Einzelbuilds und gemeinsamer Vorbereitung im passenden isolierten Build\. Prüfe Reihenfolge, Dateien, Fixture\-Abhängigkeiten, parallele Belegungen, Abbruch, Auswahl und Ergebnisabgleich\. Bei abweichendem Verhalten oder fehlendem Zeitgewinn bleibt die Einzelausführung\.
207. **Cargo\-Builds und Testlaufzeiten trennen\.** Vergleiche kurze unabhängige Tests mit getrennten Builds und einer verifizierten Vorbereitung je kompatibler Umgebung\. Variiere Snapshot, Werkzeugkette, Profil und Arbeitsdateien\. Prüfe getrennte Verzeichnisse, exakte Selektoren, Fehler, Einzelergebnisse und Endzeiten\. Behalte bei Zweifeln den bisherigen Buildpfad bei\.
208. **Speicher\- und Berechtigungsfehler unterscheiden\.** Prüfe bei einer Runner\-Schreiboperation ausdrücklich gemeldeten Speichermangel, einen Fehler beim Anlegen eines Namensraums mit demselben Fehlercode, eine Zugriffsverweigerung und eine isolierte Fehlernummer\. Nur der erste Fall meldet Speicherplatzmangel\. Prüfe getrennte Ausgänge von Test und Infrastruktur\.
209. **Fehlende Programme und Bibliotheken benennen\.** Prüfe Programm, Bibliothek und Importfehler mit synthetischen Testausgaben\. Gegenproben sind eine fehlende Nutzdatei, vertrauliche Werte, Steuerzeichen und ein abgeschnittener Name\. Das Diagnoseergebnis verrät keine vertraulichen Nutzdaten\. Prüfe mit pytest ein fehlendes Programm über subprocess, eine gleichnamige fehlende Eingabedatei und eine fehlende Bibliothek über ctypes\. Ohne passenden Aufrufkontext unterbleibt die Programmzuordnung\. Prüfe abweichendes Arbeitsverzeichnis, gekürzte und vertrauliche Angaben\.
210. **Belegte Ursachen vor Vermutungen anzeigen\.** Prüfe wiederkehrende gleichlautende Fehler aus getrennten Sitzungen mit Bezug auf eine Sandbox sowie einen gewöhnlichen wiederkehrenden Setup\-Fehler\. Nur im zweiten Fall darf eine gemeinsame Sitzung vorgeschlagen werden\. Ein allgemeiner Hinweis auf eine Sandbox beweist keine bestimmte Systemrichtlinie\. Prüfe bei einer gemeinsamen pytest\-Sitzung ohne eigene Standardausgabe und Fehlerausgabe den Verweis auf attempt show und den dort gespeicherten Fehler\. Ein Sandbox\-Hinweis nennt die optionale Isolationsprüfung\.
211. **Gleiche Fehler zusammenfassen\.** Vergleiche gleichartige Fehler, unterschiedliche Ursachen, unbekannte oder abgeschnittene Gründe und die mehrfache Zustellung eines Ergebnisses\. Prüfe die Zahl unterschiedlicher logischer Tests und die Verweise auf die zugehörigen Versuche\. Je Gruppe ist ein sicherer Testname erkennbar, soweit vorhanden\. Prüfe verschiedene Fehler mit gleichem Kurztext, sensible Testparameter und ungeeignete Namen\. Der Beispielname beeinflusst die Gruppierung nicht\.
212. **Fehler nach Runner zuordnen\.** Erzeuge denselben Fehler auf zwei Runnern und eine andere Ursache auf nur einem\. Gleiche die Summen mit den bestätigten Einzelresultaten ab\. Prüfe einen fehlenden Hostbezug ohne vorgetäuschte Zuordnung\.
213. **Diagnose im englischen Monitor\.** Öffne die Diagnose eines Batches, wechsle den Auftrag und prüfe einen erfolgreichen sowie einen noch laufenden Batch\. Prüfe knappe Terminalbreite, englische Hilfetexte und die Rückkehr zur vorherigen Ansicht\. Der normale Takt löst keine zusätzliche Protokollauswertung aus\. Prüfe Beispielnamen und die konkrete Isolationsprüfung im gemeinsamen Diagnosetext von Monitor und CLI\. Parameterwerte bleiben verborgen\.
214. **Wirksame Isolation auf Wunsch prüfen\.** Prüfe eine funktionierende äußere Isolation, eine nicht verfügbare optionale Verschachtelung und einen fehlenden oder unklaren Nachweis\. Die Probe ändert weder Sicherheitsregeln noch Sitzungsrechte und bleibt außerhalb der regulären Teststarts\.
215. **Testumgebung vor dem Auftrag prüfen\.** Prüfe verfügbare und fehlende Programme, Bibliotheken, eine fehlende Python\-Umgebung, ungültige Eingaben und eine nicht erreichbare Gegenstelle\. Es entstehen keine Aufträge oder Laufzeitproben\. Angegebene Programme und Bibliotheken werden nicht als Nutzcode ausgeführt\.
216. **Batchdiagnose über CLI und JSON\.** Vergleiche Text und JSON mit den vorhandenen Ergebnissen eines erfolgreichen, laufenden, fehlgeschlagenen und unbekannten Auftrags\. Prüfe eine nachträgliche Bereinigung\. Es wird kein neuer Versuch gestartet und keine fehlende Information erfunden\. Gleiche optionale Beispielnamen mit der Textanzeige ab\. Prüfe bei leeren Logs die Verweisung auf das gespeicherte Ergebnis über stderr sowie unveränderte Hash\- und Längenangaben bei \-\-json\.
217. **Fehlgeschlagene Fälle gezielt erneut einreichen\.** Prüfe erfolgreiche, übersprungene und fehlgeschlagene Tests zusammen\. Vergleiche Vorschau und neuen Auftrag\. Verifiziere die ursprünglichen Ergebnisse, Wiederanlauf und identische Anfragekennung\. Prüfe laufende, bereinigte, leere und unteilbare Aufträge sowie unpassende Quellstände\. Niemals still auf alle Tests erweitern\. Wechsle bei identischem Quellstand das Pytest\-Profil\. Die Vorschau bleibt verfügbar\. Die Einreichung meldet die abweichende Umgebung und verweist auf batch submit\. Prüfe, dass kein Batch entsteht, die alten Ergebnisse unverändert bleiben und derselbe Schlüssel mit dem ursprünglichen Profil wieder funktioniert\.
218. **Gradle\-Projekte ohne Android ausführen\.** Führe ein Java\-Projekt mit der Standardaufgabe und ein Kotlin\-Projekt mit expliziter Modulaufgabe über test list und batch submit auf einem Runner ohne Android\-SDK aus\. Vergleiche die Auswahl und jeden Status mit dem direkten Gradle\-Aufruf\. Der Snapshot bleibt unverändert\.
219. **Gradle\-Aufgaben und Methoden eindeutig binden\.** Verteile zwei Module mit derselben Testmethode\. Wähle eine davon einzeln und prüfe, dass nur sie läuft\. Prüfe ungültige oder doppelte Aufgaben, geändertes JDK und Wrapper, vertauschte Profile und fehlendes Android\-SDK\. Kein fremder Test darf als erfolgreich gelten\.
220. **JVM\-Auswahl mit JUnit\-Berichten abgleichen\.** Vergleiche reguläre, fehlschlagende, ignorierte und parametrisierte Fälle mit Gradle\. Prüfe abweichende Berichtsorte, doppelte, zusätzliche, veraltete oder fehlende Fälle und Buildfehler\. Auch bei erfolgreichem Gradle\-Prozess bleibt ein gemeldeter Testfehler sichtbar\.
221. **Gradle\-Sitzungen und Filter bewahren\.** Belege einen gemeinsamen Aufruf über zwei Module mit \-\-all und mit expliziten Selektoren\. Prüfe Auswahländerung, Teilfehler und Abbruch\. Bestätige Einzelzeiten und dauerhafte Ergebnisse ohne doppelte Verbuchung der gemeinsamen Aufrufzeit\.
222. **Beispiel und Ausnahme in der JVM\-Diagnose\.** Prüfe vier Fehler in drei Gruppen einschließlich einer eingebetteten Ausnahme und zweier gleicher Vergleiche\. Prüfe lange oder sensible Namen, Steuerzeichen, leere Logs und Altbestände\. Die Gruppen bleiben unverändert und die Anzeige deutet keine unbelegte Ursache an\.
223. **Go\-Pakete als Einheit planen\.** Vergleiche zwei gleichnamige Pakete in verschiedenen Verzeichnissen, ein Paket ohne Testdateien und ein externes Testpaket mit go test\. Prüfe Vollauswahl und gezielte Auswahl\. TestMain läuft einmal pro Paketaufruf\. Kein Untertest wird zur Ermittlung ausgeführt\.
224. **Go\-Ergebnisse aus echten Läufen erfassen\.** Wiederhole einen Testbestand mit warmem Cache\. Belege zwei echte Durchläufe\. Prüfe parallele und dynamisch erzeugte Untertests, übersprungene Fälle und einen Fehler\. Vergleiche die Ereignisse und Paketdauer mit go test \-json \-count=1\.
225. **Go\-Buildfehler und unvollständige Läufe erkennen\.** Erzeuge einen Modulfehler, einen Compilerfehler, einen fehlgeschlagenen Test, einen vorzeitigen Prozessabbruch und einen unvollständigen Ereignisstrom\. Kontrolliere Status, Diagnose, Protokoll und Laufzeitdatenbank\. Ein fehlgeschlagenes Paket bleibt einzeln auswählbar\.
226. **Go\-Werkzeuge und Modulabhängigkeiten binden\.** Prüfe einen regulären Modulbuild und ein Vendor\-Projekt\. Entziehe eine Abhängigkeit im Offlinebetrieb und tausche die Toolchain aus\. Prüfe die Ablehnung vor einem falschen Start und vergleiche Cache und Originaldateien vor und nach dem Lauf\.
227. **Node\-Projekte unverändert vorbereiten\.** Prüfe gültige Projekte mit jedem der drei Paketmanager und ein Projekt mit vorbereiteten Abhängigkeiten\. Widersprüchliche Lockdateien ohne eindeutige Vorgabe, fehlende Tools und unpassende Versionen müssen eine Diagnose erzeugen\. Weder das Test\-Repository noch der geteilte Cache wird verändert\.
228. **Vitest\-Dateien ermitteln und auswählen\.** Vergleiche die ermittelte Dateiliste mit Vitest für JavaScript und TypeScript\. Prüfe ausgeschlossene Dateien, Leerzeichen, doppelte Dateinamen in verschiedenen Verzeichnissen und Ausbruchsversuche über Links oder relative Pfade\.
229. **Vitest ohne Beobachtungsmodus ausführen\.** Wähle eine von zwei Dateien mit überlappenden Pfaden\. Vergleiche Setup, Teardown und alle tatsächlich ausgeführten Fälle mit dem direkten Lauf\. Der Prozess endet selbstständig\. Ein zusätzlicher oder fehlender Dateibericht verhindert die Erfolgsmeldung\.
230. **Vitest\-Berichte vollständig auswerten\.** Prüfe Erfolg, Fehler, reine Überspringungen, fehlschlagende Hooks, zusätzliche Konsolenausgabe und fehlendes oder beschädigtes JSON\. Prüfe, dass nur die gemessene Dateidauer einmal ins Laufzeitlernen eingeht und ein fehlender Messwert erkennbar bleibt\.
231. **Node\-Testumgebungen auseinanderhalten\.** Starte zwei voneinander getrennte Belegungen desselben Snapshots\. Prüfe einen Werkzeugwechsel zwischen Ermittlung und Ausführung sowie eine erneute Einreichung mit fremdem Adapter\. Keine Belegung überschreibt fremde Ergebnisse oder die vorbereitete Umgebung\.
232. **Jest\-Dateien mit Projektkonfiguration ermitteln\.** Vergleiche die Dateiliste mit Jest \-\-listTests und prüfe konfigurierte Transformationen, ignorierte Pfade, mehrere Projektwurzeln und mehrdeutige Dateien\. Eine nicht eindeutig verteilbare Auswahl muss vor der Annahme erklärt werden\.
233. **Jest\-Dateien mit exakten Pfaden starten\.** Prüfe Pfade mit Leerzeichen, Klammern und regulären Ausdruckszeichen sowie zwei gleichnamige Dateien\. Vergleiche den Lauf mit Jest \-\-runTestsByPath \-\-runInBand\. Eine fehlerhafte Datei darf keine zusätzliche Auswahl oder automatische Vollwiederholung auslösen\.
234. **Jest\-Ausgänge je Datei bestätigen\.** Prüfe bestandene, fehlgeschlagene, übersprungene und vorgemerkte Fälle, einen fehlerhaften Suite\-Start, einen Teardown\-Fehler, fehlende Berichte und Signale\. Bestätige die Dateizeit nur einmal, auch bei erneuter Ergebnislieferung\.
235. **Neue Adapter im normalen Batchbetrieb nutzen\.** Prüfe für alle vier Adapter test list, batch submit, Ergebnissicht, Wiederholung einer fehlerhaften Einheit, Abbruch, Controller\-Neustart nach Ergebnislieferung und ein unzulässiges Optionspaar\. Vergleiche bestehende Profile und gespeicherte Aufträge aus v1\.5\.1\. Prüfe die englische Hilfe und README\.

text\_direction: auto

<a id="artifact-53502d5345432d3041424737304152383259504e344539514d3636473241433830"></a>

## Ziele, Begriffe, Schnittstelle und Umsetzungsrisiken

<a id="artifact-53502d424c4f434b2d314a52433945434a4d37474a344b5a57535639465756524e504a"></a>

| Artifact | ID | Ziel | Zweck | Woran wir es erkennen |
| --- | --- | --- | --- | --- |
| <a id="artifact-53502d474f414c2d373535433332374a58355a4256544e5957473530414652503954"></a>SP\-GOAL\-755C327JX5ZBVTNYWG50AFRP9T | \[text\_direction=auto\] SP\-Z\-01 | \[text\_direction=auto\] Ein Testauftrag hat Vorrang | \[text\_direction=auto\] Der führende offene Batch erhält die nächsten geeigneten freien Ressourcen nach der aktuellen Rangfolge\. | \[text\_direction=auto\] Eine Prioritätsänderung wirkt ab der nächsten Startfreigabe\. Ein freier Host beginnt den Nachfolger, sobald die Endphasenregel es zulässt\. |
| <a id="artifact-53502d474f414c2d35304d433539385941484339534533303945484d365233325a41"></a>SP\-GOAL\-50MC598YAHC9SE309EHM6R32ZA | \[text\_direction=auto\] SP\-Z\-02 | \[text\_direction=auto\] Laufzeiten über mehrere Batches lernen | \[text\_direction=auto\] Wiederkehrende Aufträge liefern für identische Tests vergleichbare Laufzeiten auf unterschiedlichen geeigneten Runnern\. | \[text\_direction=auto\] Bei offenen Lernzielen ergeben N reguläre Einreichungen auf N verfügbaren geeigneten Hosts N Hostmessungen mit je einem Erstlauf und einem eigenen Batch\-Ergebnis\. |
| <a id="artifact-53502d474f414c2d32315354314d33584d46545a5251333339333954484148315745"></a>SP\-GOAL\-21ST1M3XMFTZRQ33939THAH1WE | \[text\_direction=auto\] SP\-Z\-03 | \[text\_direction=auto\] Früheste dauerhafte Fertigstellung | \[text\_direction=auto\] Der Scheduler soll die Zeit bis zur letzten dauerhaften Pflichtbestätigung des vorrangigen Auftrags minimieren\. | \[text\_direction=auto\] Die Abnahme vergleicht Zuordnungen anhand der Batch\-Gesamtdauer einschließlich Rücktransport\. Eine Endkopie erhält nur bei einer früher erwarteten Pflichtbestätigung den Vorzug\. |

<a id="artifact-53502d424c4f434b2d3030474b39423745374d3056545a503539595936394d304e5431"></a>

| Artifact | ID | Begriff | Bedeutung |
| --- | --- | --- | --- |
| <a id="artifact-53502d5445524d2d355a4d564a335a373941545a3134584d4e4847445646324b4141"></a>SP\-TERM\-5ZMVJ3Z79ATZ14XMNHGDVF2KAA | \[language=de\-DE, text\_direction=auto\] SP\-B\-01 | \[language=de\-DE, text\_direction=auto\] Batch | \[language=de\-DE, text\_direction=auto\] Ein angenommener Test\- oder ab Version 3 auch Rechenauftrag mit eigener Kennung, aufgelöstem Codestand, Umgebung, Auswahl und live änderbarer Priorität\. Eine neue Einreichung mit neuer Request\-ID ergibt einen eigenen Auftrag\. |
| <a id="artifact-53502d5445524d2d3432334e445735463539364e413838365a41573652413351334b"></a>SP\-TERM\-423NDW5F596NA886ZAW6RA3Q3K | \[language=de\-DE, text\_direction=auto\] SP\-B\-02 | \[language=de\-DE, text\_direction=auto\] Ausführungseinheit | \[language=de\-DE, text\_direction=auto\] Der Adapter führt einen unabhängigen Test, einen zusammengehörigen Verbund in festgelegter Reihenfolge oder ab Version 3 einen Skriptprozess als eine zuteilbare Einheit auf einem Runner aus\. Bei Pytest bleibt der Verbund in demselben Pytest\-Aufruf\. |
| <a id="artifact-53502d5445524d2d3754323256543644455a35464535445835313454525a30335958"></a>SP\-TERM\-7T22VT6DEZ5FE5DX514TRZ03YX | \[language=de\-DE, text\_direction=auto\] SP\-B\-03 | \[language=de\-DE, text\_direction=auto\] Endphase | \[language=de\-DE, text\_direction=auto\] Phase eines offenen Batches, in der jede noch benötigte selbstständig zuteilbare Einheit bereits läuft oder ihre Pflichtdaten zur dauerhaften Übernahme vorliegen\. |
| <a id="artifact-53502d5445524d2d344d54434654454b564d5058345950354e574551424d335a3553"></a>SP\-TERM\-4MTCFTEKVMPX4YP5NWEQBM3Z5S | \[language=de\-DE, text\_direction=auto\] SP\-B\-04 | \[language=de\-DE, text\_direction=auto\] Versuchsbestätigung \(ACK\) | \[language=de\-DE, text\_direction=auto\] Dauerhafte Bestätigung des Servers für die inhaltsgleiche, vollständige Übernahme der zum Abschlussstatus eines einzelnen Versuchs gehörenden Daten\. |
| <a id="artifact-53502d5445524d2d354b423845375731423359395044415a3835354142324b474632"></a>SP\-TERM\-5KB8E7W1B3Y9PDAZ855AB2KGF2 | \[language=de\-DE, text\_direction=auto\] SP\-B\-05 | \[language=de\-DE, text\_direction=auto\] Logisches Testergebnis | \[language=de\-DE, text\_direction=auto\] Einmalig übernommener verwertbarer Ausgang mit seinen Pflichtartefakten für genau einen Test in einem Batch\. In Version 1 liefert ihn der Pytest\-Adapter\. Mehrere Versuche können zu demselben logischen Test gehören\. |
| <a id="artifact-53502d5445524d2d31365041565746524d365956513333504d513642513234545a34"></a>SP\-TERM\-16PAVWFRM6YVQ33PMQ6BQ24TZ4 | \[language=de\-DE, text\_direction=auto\] SP\-B\-06 | \[language=de\-DE, text\_direction=auto\] Lernvorrang | \[language=de\-DE, text\_direction=auto\] Präferenz für einen geeigneten Runner mit fehlender vergleichbarer Laufzeit beim ohnehin nötigen Erstlauf\. Bekannte lange Tests bleiben ab der ersten gültigen Messung im Plan\. |

<a id="artifact-53502d424c4f434b2d314b585058534e3643573150374d31364b504134454e35514352"></a>

| Artifact | ID | Verbindung | Vertrag |
| --- | --- | --- | --- |
| <a id="artifact-53502d4946432d31435057325437574a46573738375253364d43423147545a5431"></a>SP\-IFC\-1CPW2T7WJFW787RS6MCB1GTZT1 | \[text\_direction=auto\] SP\-S\-01 | \[text\_direction=auto\] Rust\-Steuerungsserver ↔ Testadapter | \[text\_direction=auto\] Version 1, UTF\-8\-JSON Lines über bestätigtes SSH\. Start, Versuchsabschluss und ACK verwenden Batch\-, Test\- und Versuchs\-ID\. Die Startfreigabe bindet zusätzlich Zielhost und Belegungs\-ID\. Ein collection\_error vor Annahme trägt Collection\-ID, Snapshot, Ursprung und Diagnose\. |

<a id="artifact-53502d424c4f434b2d324a3646354a5731354441315650415035384841395451504745"></a>

| Artifact | ID | Risiko | Auslöser | Mögliche Folge |
| --- | --- | --- | --- | --- |
| <a id="artifact-53502d5249534b2d32324a3952565048595a38364144525841455a4a4b524e44364b"></a>SP\-RISK\-22J9RVPHYZ86ADRXAEZJKRND6K | \[text\_direction=auto\] SP\-R\-01 | \[text\_direction=auto\] Doppelstart durch konkurrierende Freigaben | \[text\_direction=auto\] Abmeldung, Vorladung, Wiederverbindung und Slotmeldung können sich mit einem neuen Startrecht überschneiden\. Ein Agent kann nach der dauerhaften Annahme ausfallen, bevor der überwachende Prozess den Teststart übernimmt\. | \[text\_direction=auto\] Ein abgemeldeter Host startet weiter oder zwei Prozesse verbrauchen dasselbe Kopienrecht\. Bei ungeklärtem Start kann ein belegter Slot trotz ausgebliebener Ausführung über mehrere Neustarts gesperrt bleiben\. |
| <a id="artifact-53502d5249534b2d344243324d304d33574533573434464e4742574e48424e394348"></a>SP\-RISK\-4BC2M0M3WE3W44FNGBWNHBN9CH | \[text\_direction=auto\] SP\-R\-02 | \[text\_direction=auto\] Verlorenes ACK nach dauerhafter Speicherung | \[text\_direction=auto\] Ein Runner verliert die Verbindung zwischen Speicherung und Empfang der Einzelbestätigung\. | \[text\_direction=auto\] Ein logischer Test zählt doppelt, ein Ergebnis fehlt oder der Slot bleibt belegt\. |
| <a id="artifact-53502d5249534b2d314d423839515033574446344e344b505256413556484848474d"></a>SP\-RISK\-1MB89QP3WDF4N4KPRVA5VHHHGM | \[text\_direction=auto\] SP\-R\-03 | \[text\_direction=auto\] Kalibrierlimit bleibt nach Abbruch aktiv | \[text\_direction=auto\] Bei einem temporären Kandidatenlimit oberhalb des Dauerlimits endet die Messreihe ungeplant\. | \[text\_direction=auto\] Der Host startet regulär zu viele Worker oder bleibt für Batches gesperrt\. |

text\_direction: auto

<a id="artifact-53502d5345432d30575a575859454a4448393648395a303658324330593539514b"></a>

## Offene Implementierungsentscheidungen

text\_direction: auto

<a id="artifact-53502d424c4f434b2d3633434a54444b5a46365056313554443939515136505653374d"></a>

Festgelegt sind der Rust\-Scheduler mit hostbewusster Greedy\-Zuordnung, lokaler Verbesserung und Ready\-Queue, ein vorrangiger Batch mit vorgezogenem Start des Nachfolgers auf freien Ressourcen in der Endphase, live änderbare Batch\-Prioritäten und die ergebnisbezogene Kopiengrenze je Host\. Die Berechnung verwendet vergleichbare Hostlaufzeiten und reale Kapazitätsgrenzen\. Die Reihenfolge für Bereitstellung, Ergebnisbestätigung und Slot\-Freigabe ist verbindlich\.

Die Datenbankwahl ist entschieden \(SP\-ISS\-02\)\. Der Steuerungsserver verwendet SQLite 3\. In Schritt 01\.R wird der Wiederanlauf des implementierten Dienstes geprüft\. \(SP\-02\.01\)

Der Hostfaktor ist entschieden \(SP\-ISS\-03, SP\-DEC\-02\)\. Ein gemeinsamer Vergleichstest genügt\. Je Test zählen nur die neuesten gültigen Zeiten beider Hosts\. Jeder Test liefert einen Quotienten, und alle Quotienten zählen im arithmetischen Mittel gleich\. Die Streuung bleibt unberücksichtigt\. \(SP\-09\.06 · SP\-09\.07\)

Die Monitoranzeige ist entschieden \(SP\-ISS\-05, SP\-DEC\-03\)\. Sie zeigt bei berechenbarer ETA zum Beispiel „Estimated finish 15:10“ und „12 min remaining“, ohne Prognosespanne\. \(SP\-13\.08\)

Das Rechenbudget der lokalen Planverbesserung ist entschieden \(SP\-ISS\-04, SP\-DEC\-04\)\. Jede Hintergrundrunde hat standardmäßig 10 ms\. Der Betreiber kann den Wert über <code>optimizer_time_budget</code> ändern\. Freie Worker entnehmen zulässige Arbeit sofort aus dem gültigen Plan\. \(SP\-10\.04 · SP\-10\.05\)

Alle fünf erfassten Fragen sind entschieden\. Der Nachrichtenvertrag ist festgelegt \(SP\-ISS\-01, SP\-DEC\-05\)\. Start, Versuchsabschluss und dauerhafte Einzelbestätigung verwenden versionierte JSON Lines über SSH\. Bei einer fehlgeschlagenen Collection vor der Annahme identifizieren Collection\-ID und Snapshot die Diagnose\. Beide Endpunkte verarbeiten die Nachrichten in Rust mit Serde und serde\_json\. Schritt 01\.R prüft den Vertrag am Server, Schritt 05\.R die Wiederzustellung mit dem Pytest\-Adapter\. \(SP\-03\.15\)

**SP\-DEC\-06 · Linux\-Produktumfang und Reihenfolge der Testadapter\.** Version 1 unterstützt Python\-Tests mit Pytest auf Linux und legt den gemeinsamen Adaptervertrag fest\. In Version 2 kommt Rust über Cargo auf Linux als weiterer produktiver Adapter hinzu\. Android\- und macOS\-Integrationstests, Geräte\- und Simulatorverwaltung und eine plattformübergreifende Testmatrix sind für diese beiden Versionen nicht eingeplant\. Damit lässt sich die Verteilung mit vorhandenen Pytest\-Projekten abnehmen\. Spätere Testwerkzeuge können dieselben Regeln zur Verteilung und Ergebnisübernahme verwenden\. \(SP\-02\.11 · SP\-03 · SP\-03\.17 · SP\-03\.18 · SP\-15\.19\)

**SP\-DEC\-07 · Vier zusätzliche Auftragsarten für Version 3 auf Linux\.** Version 3 umfasst Skriptaufträge mit großen Ein\- und Ausgaben im vorhandenen Code\-Cache, CTest für C/C\+\+, Flutter\-Unit\- und Widget\-Tests sowie lokale Kotlin\- und Java\-Tests für Android\-Projekte\. Alle vier nutzen Linux\-Runner\. Android\-Gerätetests, mobile Integrationstests und macOS\-Runner liegen außerhalb dieses Umfangs\. Die lokalen Testwerkzeuge und Skripte können dieselbe Zuteilung, Datenübertragung und dauerhafte Ergebnisbestätigung nutzen\. \(SP\-15\.20 · SP\-06\.06 · SP\-03\.20 · SP\-03\.21 · SP\-03\.22\)

**SP\-DEC\-08 · Geschwindigkeit und Bibliothekswahl\.** Bei gleicher Korrektheit entscheiden die reale Batchdauer und die Startlatenz\. Mehr RAM ist innerhalb der Ressourcenbudgets zulässig\. Eine einfach integrierbare Open\-Source\-Bibliothek erhält bei praktisch gleicher Leistung Vorrang\. Gepaarte Kurztestläufe machen Zusatzkosten pro Test und Schwankungen der Batchdauer sichtbar\. Das lokale Referenzprofil erhält einen ersten Zielwert\. Ein belastbarer SSH\-Grenzwert folgt aus Messungen am implementierten Transport\. \(SP\-18 · SP\-18\.01 · SP\-18\.02 · SP\-17\.05\)

**SP\-DEC\-09 · Hostbewusstes Greedy und lokale Suche in Rust\.** ShardPacer implementiert Greedy und gezielte lokale Verschiebungen und Tausche selbst in Rust\. Aries und OR\-Tools CP\-SAT entfallen als Produktabhängigkeiten und als Voraussetzung für die Entwicklungstests\. In Phase 0 lag für 30\.000 modellierte Aufgaben nach median 1,98 ms ein gültiger Greedy\-Plan vor\. Bei zwölf real ausgeführten Pytest\-Tests war die mediane Batchdauer mit Greedy am kürzesten\. Kleine Referenzmatrizen lassen sich durch vollständige Aufzählung prüfen\. Die archivierten Solververgleiche bleiben als Begründung in Phase 0\. \(SP\-10\.02 · SP\-10\.04 · SP\-10\.05 · SP\-10\.08 · SP\-17\.05 · SP\-18\.03\)

**SP\-DEC\-10 · Bibliotheken für Speicherung, Transport und Bedienung\.** Die Rust\-Komponenten verwenden rusqlite, Serde mit serde\_json und RustCrypto sha2 an den festgelegten Schnittstellen\. clap läuft im Client, Ratatui und Crossterm im Monitor, Criterion und Proptest ausschließlich in der Entwicklung\. Die Vorstudie maß den SQLite\-Schreibthread mit der C\-Schnittstelle, das Hashen im Datenstrom sowie den Statuskanal mit einem Leser\. Die Produktabnahme prüft das Rust\-Binding, das JSON\-Protokoll sowie den echten Monitor unter Last und erhält die dauerhafte Einzelbestätigung\. \(SP\-02\.12 · SP\-03\.15 · SP\-04\.08 · SP\-13\.09 · SP\-13\.10 · SP\-13\.11 · SP\-13\.12 · SP\-15\.12 · SP\-18\.03\)

**SP\-DEC\-11 · Standardprofil und freiwilliger stärker optimierter Eigenbau\.** Das Standardprofil verwendet Stufe 3, ThinLTO und 16 Codegen\-Einheiten\. Das ausdrücklich wählbare Profil release\-max verwendet FatLTO und eine Codegen\-Einheit\. Beide sind auf die gemeinsame Ziel\-CPU ausgelegt\. ThinLTO erlaubt Optimierung über Crate\-Grenzen bei geringerem Linkaufwand als FatLTO\. Mehrere Codegen\-Einheiten erlauben parallele Codegenerierung\. Welche Variante auf einen realen Batch wirkt, hängt von seiner Last ab\. Die Produktabnahme misst die ausgelieferten Standardbinärdateien\. Das Wahlprofil ist zunächst ungetestet, seine Laufzeitwirkung ungemessen\. \(SP\-18\.04 · SP\-18\.05 · SP\-18\.06\)

Der Bearbeitungsstand jeder Implementierungsentscheidung steht in ihrem SpecRoad\-Issue\. Die offene Liste zeigt Issues mit Status <code>open</code> oder <code>in_progress</code>\. Jeder Eintrag hat eine verantwortliche Rolle und Abschlusskriterien\. Der zugehörige Arbeitsschritt verweist auf das Issue\.

<a id="artifact-53502d424c4f434b2d365757364548304d37364d534243374b5a5a4a57525241433839"></a>

No matching artifacts\.

text\_direction: auto

<a id="artifact-53502d5345432d35423158564d395945363743395a51455a434141433148304441"></a>

## Anforderungsregister

text\_direction: auto

<a id="artifact-53502d5345432d3043324448535a57514638354859504b3737453943365739505a"></a>

### Allgemeine Anforderungen

text\_direction: auto

<a id="artifact-53502d424c4f434b2d3133304d3339585738483130394542584d504735544a39525042"></a>

- SP\-01 · Ein Testaufruf im Fokus
- SP\-01\.01 · Getrennte Testaufrufe
- SP\-01\.02 · Eigene Priorität je Batch
- SP\-01\.03 · Gleichstand und Eingangsfolge
- SP\-01\.04 · Priorität im Betrieb ändern
- SP\-01\.05 · Begonnene Arbeit beim Fokuswechsel
- SP\-01\.06 · Unterbrochenen Batch fortsetzen
- SP\-01\.07 · Alte Startfreigaben verwerfen
- SP\-01\.08 · Blockierten Fokus beibehalten
- SP\-01\.09 · Freie Ressourcen am Batch\-Ende an den nächsten Batch vergeben
- SP\-01\.10 · Ungewissen Start nach Verbindungsverlust abgleichen
- SP\-18 · Batchdauer als Geschwindigkeitsziel
- SP\-18\.01 · Bei Gleichstand die leicht einbindbare Open\-Source\-Bibliothek wählen
- SP\-18\.02 · Startlatenz und Batchdauer gemeinsam messen
- SP\-18\.03 · Leistungs\- und Eigenschaftstests als Entwicklungsabhängigkeiten führen
- SP\-18\.04 · Ausgewogenes Compilerprofil als Release\-Vorgabe verwenden
- SP\-18\.05 · Stärkere Compileroptimierung für den Eigenbau anbieten
- SP\-18\.06 · Portable CPU\-Basis für ShardPacer\-Binärdateien wahren
- SP\-19 · Lizenzunterlagen und erforderliche Quellen mit jedem GitHub\-Release veröffentlichen
- SP\-18\.07 · Releaseumfang auf dem geprüften Paket nachweisen

text\_direction: auto

<a id="artifact-53502d5345432d3256425a564b52333934354a43353642465734505a424b595738"></a>

### Steuerungsserver und Bedienung

text\_direction: auto

<a id="artifact-53502d424c4f434b2d3644434e47463642524851374844393250594341394b41394331"></a>

- SP\-02 · Ein zentraler Steuerungsserver
- SP\-02\.01 · Dauerhafte Steuerungsdaten in SQLite 3
- SP\-02\.02 · Unbeaufsichtigte SSH\-Anmeldung
- SP\-02\.03 · Registrierten SSH\-Hostschlüssel prüfen
- SP\-02\.04 · SSH\-Verbindungen wiederverwenden
- SP\-02\.05 · Gemeinsames Slotlimit eines Hosts
- SP\-02\.06 · Slotlimit im Betrieb senken
- SP\-02\.07 · Steuerungshost als Runner
- SP\-02\.08 · Produktkomponenten in Rust
- SP\-02\.09 · Runner während eines laufenden Batches hinzufügen
- SP\-02\.10 · Runner geordnet aus der Verteilung nehmen
- SP\-02\.11 · Linux als Plattform für Steuerung und Runner
- SP\-02\.12 · Ergebnisse auf eigenem SQLite\-Schreibthread dauerhaft bestätigen
- SP\-02\.13 · Steuerung unabhängig vom Terminal als Benutzerdienst betreiben
- SP\-14 · Kalibrierung ausdrücklich starten
- SP\-14\.01 · Vergleichbare Kalibrierläufe
- SP\-14\.02 · Vollständige Wanduhrdauer messen
- SP\-14\.03 · Schnellste gültige Workerzahl übernehmen
- SP\-14\.04 · Zielhost für eine Kalibrierreihe reservieren
- SP\-14\.05 · Dauerlimit erst nach erfolgreicher Kalibrierung ändern
- SP\-15 · Vollständig skriptbare Kommandozeile
- SP\-15\.01 · Steuerungsdienst per CLI betreiben
- SP\-15\.02 · Batch\-Priorität per CLI bedienen
- SP\-15\.03 · Runner per CLI verwalten
- SP\-15\.04 · Testauswahl vollständig und skalierbar übergeben
- SP\-15\.05 · Nur vollständige, nichtleere Aufrufe annehmen
- SP\-15\.06 · Einreichung mit Request\-ID wiederholen
- SP\-15\.07 · Abweichenden Auftrag unter gleicher Request\-ID ablehnen
- SP\-15\.08 · Batch\-ID nach dauerhafter Annahme ausgeben
- SP\-15\.09 · Ersten dauerhaften Batch\-Endzustand erhalten
- SP\-15\.10 · Unterbrochenes Warten wiederaufnehmen
- SP\-15\.11 · Neue Starts nach Batch\-Ende sperren
- SP\-15\.12 · Hilfe und maschinenlesbare Ausgabe
- SP\-15\.13 · Exitcodes unterscheiden
- SP\-15\.14 · Ergebnisse und Versuchshistorie abrufen
- SP\-15\.15 · Konfiguration per CLI verwalten
- SP\-15\.16 · Kalibrierung per CLI bedienen
- SP\-15\.17 · Optionale Testgruppen beim Einreichen angeben
- SP\-15\.18 · Gesamte Testauswahl als einen Pytest\-Aufruf einreichen
- SP\-15\.19 · Testadapter beim Einreichen auswählen \(V2\)
- SP\-15\.20 · Skriptauftrag mit externer Beschreibung einreichen \(V3\)
- SP\-15\.21 · Umfang einer Bereinigung auswählen
- SP\-15\.22 · Verteilte Bereinigung nachvollziehen
- SP\-15\.23 · Gesamten verwalteten Bestand zurücksetzen
- SP\-02\.14 · Korrigiertes SQLite mitliefern
- SP\-02\.15 · WAL einmal im Leerlauf verkleinern
- SP\-02\.16 · Wartung bei belegter Datenbank verschieben
- SP\-02\.17 · Pytest\-Grenzen mit kompakten Startdaten prüfen
- SP\-15\.24 · Zahl und Zeit für automatische Bündel einstellen
- SP\-02\.18 · SSH\-Kapazität automatisch prüfen
- SP\-02\.19 · Wiederverwendete Sitzungen messen
- SP\-02\.20 · Zu geringe Sitzungskapazität melden
- SP\-02\.21 · Bestätigte Sitzungsablehnungen einmal zählen
- SP\-02\.22 · SSH\-Zähler dauerhaft und getrennt speichern
- SP\-02\.23 · SSH\-Zähler ohne Verzögerung nachführen
- SP\-15\.25 · Sitzungsstatistik getrennt anzeigen
- SP\-15\.26 · Bedienoberflächen vollständig auf Englisch ausgeben
- SP\-15\.27 · Größen und Zeiten passend formatieren
- SP\-02\.24 · Benötigte Buildwerkzeuge vor der Verteilung prüfen
- SP\-02\.25 · Geeignete Runner bei Profilkonflikten auswählen
- SP\-15\.28 · Erfolgreiche Profile außerhalb des Repositories wiederverwenden
- SP\-15\.29 · Ergebnisverweise beim Löschen indizieren
- SP\-15\.30 · Große Rücksetzungen sicher fortsetzen
- SP\-15\.31 · Diagnosewege in der englischen Hilfe zeigen
- SP\-02\.26 · Wirksame Isolation auf Wunsch prüfen
- SP\-15\.32 · Testumgebung vor dem Auftrag prüfen
- SP\-15\.33 · Batchdiagnose über CLI und JSON
- SP\-15\.34 · Fehlgeschlagene Fälle gezielt erneut einreichen
- SP\-15\.35 · Beispiel und Ausnahme in der JVM\-Diagnose

text\_direction: auto

<a id="artifact-53502d5345432d30325a4d4b4546483241324a4631544536324547375632464d54"></a>

### Testausführung und Isolation

text\_direction: auto

<a id="artifact-53502d424c4f434b2d37423236574b5245443654563438315145374e585a44374b424d"></a>

- SP\-03 · Unterstützte Pytest\-Versionen
- SP\-03\.01 · Python\-Umgebung an Fingerprint binden
- SP\-03\.02 · Geprüfte Umgebungen wiederverwenden
- SP\-03\.03 · Snapshot und Testauswahl binden
- SP\-03\.04 · Parametrisierte Tests eindeutig zuordnen
- SP\-03\.05 · Pytest ohne xdist verteilen
- SP\-03\.06 · Pytest\-Ausgänge einzeln melden
- SP\-03\.07 · Ergebnis bis zum Fixture\-Abbau vorläufig halten
- SP\-03\.08 · Gemeinsame Session freigeben
- SP\-03\.09 · Unteilbare Fixture\-Verbünde
- SP\-03\.10 · Plugin\-Auswahl je Snapshot
- SP\-03\.11 · Eignung und sichere Wiederholung melden
- SP\-03\.12 · Unveränderte Pytest\-Repositories ausführen
- SP\-03\.13 · Eine Testgruppe in einem Pytest\-Aufruf ausführen
- SP\-03\.14 · Pytest\-Tests standardmäßig einzeln verteilen
- SP\-03\.15 · Versionierte Nachrichten zwischen Server und Pytest\-Adapter
- SP\-03\.16 · Fehler bei der Ermittlung der Testauswahl melden
- SP\-03\.17 · Testwerkzeuge über einen gemeinsamen Adaptervertrag anbinden
- SP\-03\.18 · Rust\-Tests mit Cargo auf Linux ausführen \(V2\)
- SP\-03\.19 · Skriptprozess in der deklarierten Linux\-Umgebung ausführen \(V3\)
- SP\-03\.20 · Registrierte C/C\+\+\-Tests mit CTest ausführen \(V3\)
- SP\-03\.21 · Flutter\-Unit\- und Widget\-Tests auf Linux ausführen \(V3\)
- SP\-03\.22 · Lokale Kotlin\- und Java\-Tests für Android auf der JVM ausführen \(V3\)
- SP\-07 · Isolierte Schreibumgebung je Versuch
- SP\-07\.01 · Schreibisolation vor Start nachweisen
- SP\-07\.02 · Versuchsschreibdaten zurücksetzen
- SP\-07\.03 · Slot erst nach ACK und Cleanup freigeben
- SP\-07\.04 · Wiederanlauf des Runners
- SP\-07\.05 · Fehlgeschlagene Bereinigung sperrt den Worker
- SP\-07\.06 · Mindestfreiraum vor neuen Starts prüfen
- SP\-07\.07 · Aktive Arbeitsbereiche bei Platzmangel schützen
- SP\-07\.08 · Tatsächlichen Platzmangel melden
- SP\-07\.09 · Eingaben, Arbeitsbereich und Ergebnisse des Skripts trennen \(V3\)
- SP\-07\.10 · Private Versuchsverzeichnisse mit 0700 anlegen
- SP\-07\.11 · Artefaktzuordnung per Datei übertragen
- SP\-03\.23 · Ein Pytest\-Aufruf je automatischem Bündel
- SP\-03\.24 · Bündel an sicheren Grenzen neu planen
- SP\-03\.25 · Gradle\-Konfiguration respektieren
- SP\-03\.26 · SDK\-Unterversion exakt binden
- SP\-03\.27 · Ein installiertes Android\-NDK bereitstellen
- SP\-03\.28 · CMake\-Konfiguration aus dem Profil verwenden
- SP\-03\.29 · Flutter\-Dateien ohne VM\-Fälle ausweisen
- SP\-03\.30 · Pytest\-Konfiguration über Teilaufrufe erhalten
- SP\-03\.31 · Cargo\-Beispiele und Formatierungswerkzeuge berücksichtigen
- SP\-03\.32 · Kontrollierte Git\-Revisionsdaten für Builds
- SP\-03\.33 · Native Pytest\-Ausgänge in der Ergebnisbilanz unterscheiden
- SP\-03\.34 · Mehrere Android\-Module gemeinsam einreichen
- SP\-03\.35 · Große Pytest\-Auswahlen innerhalb einer Datei filtern
- SP\-03\.36 · Bewusste Auslassungen in CTest und Android anzeigen
- SP\-03\.37 · Leere CTest\-Ermittlung erklären
- SP\-03\.38 · Build\- und Compilerfehler hervorheben
- SP\-03\.39 · Gedrosselte Abhängigkeitsabrufe erkennen
- SP\-03\.40 · Android\-Komponenten präzise abgleichen
- SP\-03\.41 · Fehlende optionale Rust\-Werkzeuge nennen
- SP\-03\.42 · Wiederkehrende Pytest\-Fehler als Sitzungshinweis nutzen
- SP\-03\.43 · Tatsächliche JUnit\-Ausgabe je Gradle\-Task lesen
- SP\-03\.44 · Verifiziertes Commit\-Objekt optional bereitstellen
- SP\-03\.45 · Vorbereitete Maven\-Testbibliotheken gezielt einbinden
- SP\-03\.46 · Reihenfolge im automatischen Pytest\-Aufruf
- SP\-03\.47 · Vollständig ermittelte Gradle\-Aufgabe ungefiltert starten
- SP\-03\.48 · Abweichungen im JUnit\-Bericht erklären
- SP\-03\.49 · Fehlende Git\-Daten beim Build unterscheiden
- SP\-03\.50 · Auslösende Compilerwarnung bei Fehlerbehandlung anzeigen
- SP\-03\.51 · Speicher\- und Berechtigungsfehler unterscheiden
- SP\-03\.52 · Fehlende Programme und Bibliotheken benennen
- SP\-03\.53 · Belegte Ursachen vor Vermutungen anzeigen
- SP\-03\.54 · Gradle\-Projekte ohne Android ausführen
- SP\-03\.55 · Gradle\-Aufgaben und Methoden eindeutig binden
- SP\-03\.56 · JVM\-Auswahl mit JUnit\-Berichten abgleichen
- SP\-03\.57 · Gradle\-Sitzungen und Filter bewahren
- SP\-03\.58 · Go\-Pakete als Einheit planen
- SP\-03\.59 · Go\-Ergebnisse aus echten Läufen erfassen
- SP\-03\.60 · Go\-Buildfehler und unvollständige Läufe erkennen
- SP\-03\.61 · Go\-Werkzeuge und Modulabhängigkeiten binden
- SP\-03\.62 · Node\-Projekte unverändert vorbereiten
- SP\-03\.63 · Vitest\-Dateien ermitteln und auswählen
- SP\-03\.64 · Vitest ohne Beobachtungsmodus ausführen
- SP\-03\.65 · Vitest\-Berichte vollständig auswerten
- SP\-03\.66 · Node\-Testumgebungen auseinanderhalten
- SP\-03\.67 · Jest\-Dateien mit Projektkonfiguration ermitteln
- SP\-03\.68 · Jest\-Dateien mit exakten Pfaden starten
- SP\-03\.69 · Jest\-Ausgänge je Datei bestätigen
- SP\-03\.70 · Neue Adapter im normalen Batchbetrieb nutzen

text\_direction: auto

<a id="artifact-53502d5345432d30564a52545a545a4a5242473541375738454459584439303154"></a>

### Übertragung und Caches

text\_direction: auto

<a id="artifact-53502d424c4f434b2d3030363546364451305452474339364a30324851364245575956"></a>

- SP\-04 · Manifest je Transportblock
- SP\-04\.01 · SSH\-Datenstrom sicher bereitstellen
- SP\-04\.02 · Teilbare Blöcke begrenzen
- SP\-04\.03 · Einzelresultate im Block erhalten
- SP\-04\.04 · Teilbearbeitete Blöcke fortsetzen
- SP\-04\.05 · Startgrenze gruppierter Arbeit
- SP\-04\.06 · Gigabyte\-Dateien mit begrenztem Speicher streamen \(V3\)
- SP\-04\.07 · Unterbrochene Dateiübertragungen verifiziert fortsetzen \(V3\)
- SP\-04\.08 · SHA\-256 während der Dateiübertragung prüfen
- SP\-05 · Ein SSH\-Vorpuffer je Runner\-Host
- SP\-05\.01 · Bereitstellung erst nach Worker\-Zuteilung
- SP\-05\.02 · Hostweites RAM\-Budget beim Vorladen
- SP\-05\.03 · Vorpuffer vor Verwendung prüfen
- SP\-05\.04 · Transport und Vorbereitung getrennt messen
- SP\-06 · Gemeinsamer schreibgeschützter Disk\-Snapshot
- SP\-06\.01 · Keine ShardPacer\-Größenobergrenze auf Disk
- SP\-06\.02 · Snapshots atomar veröffentlichen
- SP\-06\.03 · Nur fehlende Inhaltsobjekte übertragen
- SP\-06\.04 · Aktive Referenzen vor Löschung schützen
- SP\-06\.05 · Unbenutzte Cache\-Inhalte verdrängen
- SP\-06\.06 · Code\-Cache für Eingaben und abgeschlossene Ausgaben gemeinsam nutzen \(V3\)
- SP\-06\.07 · Geprüftes Code\-Manifest pro unveränderlichem Snapshot wiederverwenden
- SP\-06\.08 · Entbehrliche lokale und entfernte Cache\-Daten freigeben
- SP\-08 · Snapshot\-Bytecode an seinen Ursprung binden
- SP\-08\.01 · Bytecode\-Schreibregeln des Snapshots einhalten
- SP\-08\.02 · Bytecode atomar veröffentlichen
- SP\-08\.03 · Assertion\-Rewriting korrekt wiederverwenden
- SP\-06\.09 · Manifest und gemeinsamen Hashzustand teilen

text\_direction: auto

<a id="artifact-53502d5345432d3756545350434d4d5653454d4b344150324234465a5047415335"></a>

### Lernen und Scheduling

text\_direction: auto

<a id="artifact-53502d424c4f434b2d36504141474342395045484254544b324538515a5233455a5032"></a>

- SP\-09 · Lernabdeckung je Test und geeignetem Host
- SP\-09\.01 · Fehlende Runner\-Messungen bei der Zuteilung bevorzugen
- SP\-09\.02 · Ein Erstlauf je Test und Batch
- SP\-09\.03 · Reguläre Arbeit während des Lernens
- SP\-09\.04 · Messung und Ergebnis dem richtigen Lauf zuordnen
- SP\-09\.05 · Zeitgrenze für extrem langsame Lernversuche
- SP\-09\.06 · Schätzung aus vergleichbaren Hostmessungen
- SP\-09\.07 · Abbruch ohne belastbaren Hostfaktor
- SP\-09\.08 · Lernvorrang nach einem Zeitabbruch aussetzen
- SP\-10 · Früheste dauerhafte Fertigstellung anstreben
- SP\-10\.01 · Tatsächliche freie Kapazität bestimmen
- SP\-10\.02 · Hostbewusste Greedy\-Zuordnung
- SP\-10\.03 · Cache bei vergleichbaren Laufzeiten berücksichtigen
- SP\-10\.04 · Restplan in begrenzter Zeit verbessern
- SP\-10\.05 · Freie Slots aus gültiger Ready\-Queue belegen
- SP\-10\.06 · Restplan ereignisgesteuert neu bewerten
- SP\-10\.07 · Nachschub nach erwarteter Laufzeit bemessen
- SP\-10\.08 · Startfähige Arbeit beim auslösenden Ereignis freigeben
- SP\-10\.09 · Wiederholungsfristen auf den betroffenen Runner begrenzen
- SP\-12 · Höchstens eine zusätzliche Kopie je anderem Host
- SP\-12\.01 · Kopien nur für den letzten noch laufenden Test
- SP\-12\.02 · Zielhost für eine Kopie zulassen
- SP\-12\.03 · Früheres dauerhaftes Ergebnis prognostizieren
- SP\-12\.04 · Kopienrecht atomar reservieren
- SP\-12\.05 · Kopienrecht über Wiederanläufe erhalten
- SP\-12\.06 · Original und Kopien logisch einmal zählen
- SP\-12\.07 · Verbleibende Kopien sicher beenden
- SP\-10\.10 · Testauswahl bei Einzelzuteilungen wiederverwenden
- SP\-10\.11 · Ab einer Messung auf die früheste Fertigstellung planen
- SP\-09\.09 · Fehlende Hostlaufzeit für die Planung schätzen
- SP\-10\.12 · Bündel aus dem Plan des Workers bilden
- SP\-10\.13 · Gemeinsam ausführbare Tests abgrenzen
- SP\-09\.10 · Weitere eindeutige Parameter zum Lernen verwenden
- SP\-09\.11 · Lernvorrang bei drohender Überlast begrenzen
- SP\-10\.14 · Unvermessene Parameter optional bündeln
- SP\-10\.15 · Kompatible JVM\-Methoden desselben Tasks bündeln
- SP\-10\.16 · Android\-Auswahl auf Wunsch gemeinsam ausführen
- SP\-09\.12 · Lerneignung einer Laufzeit erklären
- SP\-09\.13 · Lernversuche und neue Runner\-Zeiten trennen
- SP\-09\.14 · Weitere eindeutig vergleichbare Pytest\-Parameter erkennen
- SP\-09\.15 · Lernchancen bei gleichwertiger Belegung prüfen

text\_direction: auto

<a id="artifact-53502d5345432d32363532434d4430375041353532395a4d4b4b52395735465748"></a>

### Ergebnisse, Messdaten und Monitor

text\_direction: auto

<a id="artifact-53502d424c4f434b2d32595a544236355a44313843335a304e3430563531535151355a"></a>

- SP\-11 · Dauerhafte Einzelbestätigung
- SP\-11\.01 · Ergebnisrücktransport begrenzen
- SP\-11\.02 · Inhaltsbindung vor Ergebnisübernahme prüfen
- SP\-11\.03 · Ausstehende Pflichtartefakte kennzeichnen
- SP\-11\.04 · Identische Wiederanlieferung bestätigen
- SP\-11\.05 · Abweichende Wiederanlieferung als Konflikt behandeln
- SP\-11\.06 · Späte Versuchsdaten zuordnen
- SP\-11\.07 · Versuchsbestätigung und logischen Testabschluss unterscheiden
- SP\-11\.08 · Prozess\-Exitcode und Pflichtausgaben bestätigen \(V3\)
- SP\-11\.09 · Gespeicherte Testdaten gezielt entfernen
- SP\-13 · Endzeit und Restdauer anzeigen
- SP\-13\.01 · Prognose bei Zustandsänderung aktualisieren
- SP\-13\.02 · ETA bis zum letzten Pflichtresultat berechnen
- SP\-13\.03 · Unbestimmte ETA erklären
- SP\-13\.04 · Fokus im Monitor sichtbar machen
- SP\-13\.05 · Nützliche Auslastung und Leerlauf erklären
- SP\-13\.06 · Versuchs\- und Lernfortschritt anzeigen
- SP\-13\.07 · Runner\-Ressourcen im Monitor darstellen
- SP\-13\.08 · Prognoseunsicherheit kennzeichnen
- SP\-13\.09 · Konsistenten RAM\-Status über einen lesenden Unix\-Socket anbieten
- SP\-13\.10 · Statusänderungen alle 500 ms bündeln
- SP\-13\.11 · Terminalansicht in einem eigenen Rust\-Prozess zeichnen
- SP\-13\.12 · Monitoraktionen über den regulären Steuerbefehl ausführen
- SP\-17 · Jeden Versuch eindeutig protokollieren
- SP\-17\.01 · Batch und Codequelle unterscheiden
- SP\-17\.02 · Messqualitäten unterscheiden
- SP\-17\.03 · Herkunft von Schätzungen erhalten
- SP\-17\.04 · Vergleichbarkeit historischer Messungen prüfen
- SP\-17\.05 · Planungswerte im Arbeitsspeicher führen
- SP\-17\.06 · Testidentität über Batches und Codestände sichern
- SP\-17\.07 · Phasen eines Versuchs korrelieren
- SP\-17\.08 · Identität eines Skriptauftrags über Batches sichern \(V3\)
- SP\-17\.09 · Laufzeithistorie gezielt verwerfen
- SP\-11\.10 · Dauerhafte Bestätigung unter Wartung erhalten
- SP\-17\.10 · Stabilen Laufzeitschlüssel bilden
- SP\-17\.11 · Planungsdaten und Ausführungsnachweise trennen
- SP\-17\.12 · Vergleichbare Umgebungen erkennen
- SP\-17\.13 · Neue Messhistorie einmal leer beginnen
- SP\-17\.14 · Jüngste gültige Laufzeit je Host verwenden
- SP\-17\.15 · Ungeeignete Messungen aus der Prognose heraushalten
- SP\-13\.13 · Rohwerte trotz gerundeter Anzeige erhalten
- SP\-13\.14 · Vier Hauptansichten mit eigenem Zustand
- SP\-13\.15 · Rahmen durch klare Gliederung ersetzen
- SP\-13\.16 · Farben und Symbole durchgängig verwenden
- SP\-13\.17 · Alle Tests des Batches als Liste zeigen
- SP\-13\.18 · Vor dem Seitenwechsel filtern und sortieren
- SP\-13\.19 · Messhistorie, Versuche und Fehler aufschlüsseln
- SP\-13\.20 · Bündel und vermiedene Prozessstarts anzeigen
- SP\-13\.21 · Runner und Datenbanken vergleichen
- SP\-13\.22 · WAL\-Größe und Rückstand auseinanderhalten
- SP\-13\.23 · Alle Monitorfunktionen im Live\-Betrieb erhalten
- SP\-13\.24 · Start, Ermittlung und Ausführung getrennt messen
- SP\-13\.25 · Infrastrukturfehler bis zur Ausgabe verfolgen
- SP\-13\.26 · Nachlauf bei vorzeitigem Batchende zeigen
- SP\-13\.27 · Gemeinsame Fehler beim Klassenstart erkennen
- SP\-13\.28 · Gemeinsame Maven\-Abruffehler zusammenfassen
- SP\-13\.29 · Gradle\-Downloads und vorbereitete Ablagen erklären
- SP\-13\.30 · Gemeldete Nullzeiten von fehlenden Zeiten trennen
- SP\-13\.31 · Gemeinsame Sitzungen vergleichbar messen
- SP\-13\.32 · CTest\-Vorbereitung und Nutzzeit trennen
- SP\-13\.33 · Cargo\-Builds und Testlaufzeiten trennen
- SP\-13\.34 · Gleiche Fehler zusammenfassen
- SP\-13\.35 · Fehler nach Runner zuordnen
- SP\-13\.36 · Diagnose im englischen Monitor

