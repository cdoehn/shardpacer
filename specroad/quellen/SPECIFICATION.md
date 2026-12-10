# ShardPacer – Spezifikation

**Stand 09.12.2026.** ShardPacer verteilt in Version 1 Batches mit Python-Tests nach ihrer live änderbaren Batch-Priorität auf geeignete Linux-Runner. Die verbindliche Implementierungssprache für ShardPacer ist Rust. Seine Pytest-Anbindung verwendet die Python-Laufzeit und Pytest der gebundenen Testumgebung, um die eingereichten Tests auszuführen. Diese Spezifikation legt Ausführung, Laufzeitmessung, Ergebnisbestätigung und Produktabnahme fest.

**Erste Version.** Steuerungshost und Runner verwenden Linux. Der in Rust implementierte Scheduler verteilt die Tests der zur Ausführung zugelassenen Batches über bestehende SSH-Verbindungen. Je Host dienen ein verifizierter Disk-Code-Cache und passende Python-Umgebungen mehreren Workern. Der Runner kann einen Transportblock in den Prozess-RAM vorladen. Jeder Versuch schreibt seine Testdateien in einen isolierten Disk-Arbeitsbereich ohne Größenbegrenzung durch ShardPacer. Für den letzten offenen Test auf einem langsamen Host ist höchstens eine zusätzliche Beschleunigungskopie je anderem geeigneten Host zulässig. ([SP-02.08](#sp-02-08) · [SP-06.01](#sp-06-01) · [SP-07](#sp-07) · [SP-12](#sp-12) · [SP-02.11](#sp-02-11) · [SP-03.17](#sp-03-17))

Der unterstützte Testaufruf in V1 ist Pytest. Auch ein gemischtes Repository kann seine vorhandenen Python-Tests einreichen. Android- und macOS-Integrationstests, Geräte, Emulatoren und eine Testmatrix für mehrere Zielplattformen liegen außerhalb des V1-Umfangs. ([SP-03](#sp-03) · [SP-02.11](#sp-02-11))

Zur ersten Version gehört die vollständige Kommandozeile `shardpacer` für Bedienung, Verwaltung und CI-Betrieb. [CLI-Befehle und Beispiele](#kommandozeile-cli) ([SP-15](#sp-15))

**Produktversionen.** Version 1 umfasst Linux und Pytest. In Version 2 kommt mit Cargo der zweite produktive Testadapter hinzu. Ein gemischtes Repository kann ab V2 je Batch mit dem gewählten Adapter getestet werden. Version 3 ergänzt Skriptaufträge mit großen Datensätzen sowie CTest, Flutter-Unit- und Widget-Tests und lokale Kotlin-/Java-Tests für Android. Die Werkzeuge zum Bauen und Ausführen stammen aus der jeweiligen Linux-Umgebung. ([SP-02.11](#sp-02-11) · [SP-03.17](#sp-03-17) · [SP-03.18](#sp-03-18) · [SP-15.19](#sp-15-19))

<a id="sp-v-01"></a>
**SP-V-01 · Version 1.** Python-Tests mit Pytest auf Linux verteilen und den gemeinsamen Adaptervertrag abnehmen. Für die Freigabe müssen alle 164 V1-Anforderungen vollständig umgesetzt und die 45 W/R/C-Teilschritte 01 bis 15 abgeschlossen sein. Alle 112 von diesen R-Schritten verantworteten Produktabnahmen (AK-01 bis AK-99 und AK-108 bis AK-120) müssen am selben identifizierten Linux-Releasekandidaten bestanden sein. Zu jedem Fall gehören Laufkennung, Ergebnis und zum Kandidaten passende Nachweise. Das schließt die Release- und Lizenzprüfungen ein. Fehlende, veraltete oder fehlgeschlagene Nachweise halten die Freigabe offen. Der Release-Worker prüft die gespeicherte SpecRoad-Freigaberegel vor der Veröffentlichung.

<a id="sp-v-02"></a>
**SP-V-02 · Version 2.** Python-Tests weiterhin unterstützen und zusätzlich Rust-Unit- und Integrationstests mit Cargo auf Linux verteilen.

<a id="sp-v-03"></a>
**SP-V-03 · Version 3.** Auf Linux zusätzlich Skriptaufträge mit Ein- und Ausgaben im Gigabytebereich über den gemeinsamen Disk-Code-Cache, C/C++-Tests mit CTest, Flutter-Unit- und Widget-Tests sowie lokale Kotlin- und Java-Tests für Android-Projekte auf der JVM ausführen.

## Geschwindigkeit von der Einreichung bis zum letzten Ergebnis

Entscheidend ist die verstrichene Zeit vom Eingang des Auftrags bis zur dauerhaften Bestätigung des letzten Pflichtresultats mit seinen Artefakten. Bei gleicher Korrektheit darf der Dienst mehr RAM nutzen, wenn dadurch der Batch früher fertig wird. Er misst auch, wie schnell er einen bekannten freien Slot mit bereits startbarer Arbeit versorgt. Beide Zeiten bestimmen, ob sich eine Änderung im Betrieb lohnt. ([SP-18](#sp-18) · [SP-18.01](#sp-18-01) · [SP-18.02](#sp-18-02))

Der Rust-Scheduler erstellt den ersten Plan selbst mit hostbewusstem Greedy. Während eine Hintergrundrunde einzelne ungestartete Aufgaben verschiebt oder tauscht, können Worker sofort aus dem gültigen Plan starten. Vorbereitete Warteschlangen, Laufzeitschätzungen im RAM und der eigene SQLite-Schreibthread halten die Wege zur Startfreigabe kurz. ([SP-10.02](#sp-10-02) · [SP-10.04](#sp-10-04) · [SP-10.08](#sp-10-08) · [SP-10.09](#sp-10-09) · [SP-17.05](#sp-17-05) · [SP-02.12](#sp-02-12))

Der Monitor erhält seine Ansicht vom laufenden Linux-Dienst über einen lokalen Unix-Socket. Änderungen erscheinen beim mitlesenden Client im 500-ms-Takt. Die Kommandozeile, das Zeichnen im Terminal und die Entwicklungswerkzeuge liegen außerhalb der Zuteilung. Die Dateiprüfung läuft direkt im SSH-Datenstrom. ([SP-02.13](#sp-02-13) · [SP-13.09](#sp-13-09) · [SP-13.10](#sp-13-10) · [SP-13.11](#sp-13-11) · [SP-04.08](#sp-04-08) · [SP-18.03](#sp-18-03))

Die [Vorabmessungen aus Phase 0](../../phase0/ergebnisse/20261209-vorabmessungen/Auswertung.html) begründen diese Auswahl. Sie trennen modellierte Planqualität, tatsächliche Batchdauer, SQLite-Schreibpfad, Monitor-Statuskanal und Dateitransfer. Die Abnahme verwendet den implementierten Dienst und seine echten Adapter.

## Release-Build und Lizenzunterlagen

**Vorgabe für Linux.** Der reguläre Build von ShardPacer verwendet `cargo build --locked --release`. Optimierungsstufe 3 richtet den Build auf Ausführungsgeschwindigkeit aus. ThinLTO optimiert über Crate-Grenzen hinweg. 16 Codegen-Einheiten erlauben parallele Compilerarbeit innerhalb einer Crate. Das Profil ist der gewählte Kompromiss zwischen Laufzeit und Bauzeit. Gemessen werden die tatsächliche Batchdauer und die Startlatenz des ausgelieferten Programms. ([SP-18.04](#sp-18-04) · [SP-18.02](#sp-18-02))

```toml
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

**Freiwilliger stärker optimierter Eigenbau.** Mit `cargo build --locked --profile release-max` kann der Nutzer FatLTO und eine Codegen-Einheit je Crate wählen. Das kann die Bauzeit verlängern. Dieses Profil ist zunächst ungetestet. Ein Laufzeitgewinn am Produkt ist offen. Beide Profile verwenden die portable CPU-Basis ihres Linux-Ziels. Wer für einen bestimmten Rechner ausdrücklich target-cpu=native wählt, bindet diesen Eigenbau an dessen CPU-Merkmale. Die Einstellungen gelten den ShardPacer-Binärdateien. Ein eingereichtes Test- oder Buildprojekt behält seine eigenen Compileroptionen. ([SP-18.05](#sp-18-05) · [SP-18.06](#sp-18-06))

**Veröffentlichung auf GitHub.** Ein Release-Worker in GitHub Actions bereitet für den jeweiligen Git-Tag die auszuliefernden Pakete und die zugehörigen Lizenzunterlagen als Release-Anhänge vor. Er berücksichtigt die tatsächlich enthaltenen Komponenten, Versionen, Features und gewählten Lizenzvarianten. Lizenzvolltexte sowie erforderliche Urheber- und NOTICE-Hinweise sind für die Empfänger mit der Version abrufbar. Ein gesonderter Quellcode-Anhang entsteht genau dann, wenn für einen enthaltenen Bestandteil eine Pflicht zur Bereitstellung von Quellen besteht. Er enthält den von dieser Pflicht erfassten Stand, einschließlich erforderlicher lokaler Änderungen und Bauanweisungen. GitHub erzeugt für jeden Tag eigene ZIP- und Tar-Downloads des Repositorys. Der Worker gleicht die ausgelieferten Pakete mit ihrer versionsgebundenen Lizenzzuordnung ab. Bei ungeklärtem Umfang oder fehlenden Pflichtdateien bleibt der Entwurf unveröffentlicht. ([SP-19](#sp-19))

## Version 3 · Rechenaufträge und Testadapter auf Linux

Ein Skriptauftrag beschreibt einen ausführbaren Prozess mit Code, Eingaben und erwarteten Ausgaben. Ein unverändertes Skript kann seine vorhandenen Kommandozeilenargumente verwenden. Zum Beispiel nimmt `shardpacer batch submit --repo solver --snapshot HEAD --env solver-linux --adapter script --job-from auftrag.json` diese externe Auftragsdatei entgegen. ([SP-15.20](#sp-15-20) · [SP-03.19](#sp-03-19))

```json
{
  "version": 1,
  "argv": ["{code}/run.sh", "--mesh", "{inputs}/mesh.dat", "--out", "{results}/model.bin"],
  "inputs": {"mesh.dat": {"file": "data/mesh.dat"}},
  "required_results": ["model.bin"]
}
```

Der Client löst relative Quelldateien neben der Auftragsdatei auf, bei stdin relativ zum Aufrufverzeichnis. Als Alternative zu `{"file":"data/mesh.dat"}` akzeptiert ein Eingabename `{"sha256":"<64 Hexziffern>"}` für einen zugänglichen, bestätigten Inhalt. Der Adapter übergibt die Argumente einzeln. Code und Eingaben sind schreibgeschützt, im privaten Arbeitsverzeichnis darf das Skript Zwischendaten erzeugen. Das Ergebnisverzeichnis enthält die einzusammelnden Dateien. Der Prozess meldet seinen Ausgang mit dem Exitcode. Bei fachlichem Fehlschlag liefert `batch wait` den Wert 1. `attempt show` erhält den ursprünglichen Prozess-Exitcode und nennt fehlende Pflichtausgaben. Über `attempt artifacts` und `artifact get` kann der Aufrufer bestätigte Ergebnisse auflisten und als Dateien abrufen. ([SP-07.09](#sp-07-09) · [SP-11.08](#sp-11-08) · [SP-17.08](#sp-17-08))

Beim ersten Lauf gelangen fehlende Eingabebytes in den bestehenden Disk-Code-Cache des Runners. Nach dem Lauf veröffentlicht er die abgeschlossenen Ergebnisdateien dort als geprüfte Objekte. Der Steuerungshost bestätigt einen erfolgreichen Auftrag erst nach dauerhafter Übernahme aller Pflichtausgaben. Ein späterer Auftrag kann dieselben Bytes als Eingabe referenzieren. Ein Cache-Treffer spart die Datenübertragung. Der neue Auftrag wird ausgeführt und erhält sein eigenes Ergebnis. Für große Dateien gelten derselbe Pfad und dieselbe Bestätigung. ([SP-04.06](#sp-04-06) · [SP-04.07](#sp-04-07) · [SP-06.06](#sp-06-06) · [SP-11.08](#sp-11-08))

Für C/C++ wählt `--adapter ctest` registrierte CTest-Tests, für Flutter wählt `--adapter flutter` Unit- und Widget-Tests. `--adapter android-jvm` führt lokale Kotlin- und Java-Tests des gewählten Android-Moduls und der Buildvariante auf der Linux-JVM aus. Die Auswahl erfolgt mit `test list` und `batch submit`. Bei CTest erhält der Adapter die native Fixture-Ausführung, Reihenfolge und Ressourcensperren auch bei einer Teilmenge. Jedes Werkzeug nutzt die passende Linux-Umgebung. Pytest bleibt der Standardadapter. ([SP-03.20](#sp-03-20) · [SP-03.21](#sp-03-21) · [SP-03.22](#sp-03-22))

## Ziel

ShardPacer ist ein eigenständiger Scheduler für verteilte Aufgaben. Ein **Batch** ist ein einzelner Auftrag für einen bestimmten Codestand und eine Laufzeitumgebung. Bei Testaufträgen umfasst er die eingereichte Sammlung von Tests. Ab Version 3 kann er auch einen beschriebenen Rechenprozess mit seinen Eingaben und Pflichtausgaben enthalten. **Jeder Batch hat eine eigene, während des Betriebs änderbare Priorität.** Der zentrale Server verteilt die Tests des vorrangigen Batches so, dass sein letztes erforderliches Ergebnis möglichst früh dauerhaft vorliegt. In seiner Endphase beginnen bereits frei werdende geeignete Worker mit dem nächsten Batch. Bereits laufende Versuche eines zuvor aktiven Batches dürfen beim Fokuswechsel geordnet auslaufen. Der einzige Produktadapter in Version 1 unterstützt **Pytest ab Version 9.0.0** (unterstützte Hauptversion 9.x). ShardPacer erhält Produktcode, Testcode und die auszuführende Testauswahl und führt die Python-Tests auf geeigneten Hosts aus. **Rust übernimmt das Scheduling und die gesamte Verteilung; pytest-xdist ist keine Abhängigkeit.** Der Scheduler plant die Einheiten des gewählten Adapters. Version 2 nutzt diesen Vertrag für Rust-Tests, Version 3 auch für die zusätzlichen Testwerkzeuge und Skriptprozesse. ([SP-01](#sp-01) · [SP-01.09](#sp-01-09) · [SP-02](#sp-02) · [SP-03](#sp-03) · [SP-03.05](#sp-03-05))

ShardPacer verfolgt drei aufeinander aufbauende Ziele:

1. **Ein Testauftrag hat Vorrang.** Der offene, zugelassene Batch mit der höchsten Priorität wird zuerst bedient. Bei Gleichstand behält der führende Batch den Fokus, andernfalls entscheidet die ursprüngliche Eingangsfolge. Am Ende des führenden Auftrags können freie Ressourcen schon Tests des nächsten Auftrags ausführen. ([SP-01](#sp-01) · [SP-01.03](#sp-01-03) · [SP-01.09](#sp-01-09) · [SP-Z-01](#sp-z-01))
2. **Laufzeiten über mehrere Batches lernen.** Für einen eingereichten Test nutzt der Scheduler dessen ohnehin erforderliche Ausführung zur Messung. Bei einem späteren Auftreten mit derselben Testidentität bevorzugt er einen geeigneten Runner, auf dem noch ein vergleichbarer Messwert fehlt und der Lernvorrang offen ist. Die Abdeckung wächst mit den Aufträgen, in denen der Test tatsächlich vorkommt. ([SP-09](#sp-09) · [SP-09.02](#sp-09-02) · [SP-17.06](#sp-17-06) · [SP-Z-02](#sp-z-02))
3. **Früheste dauerhafte Fertigstellung.** Bei jeder Zuteilung berücksichtigt der Scheduler die verbleibende Arbeit, gemessene Hostlaufzeiten und freie Kapazitäten. Er gleicht die Restlast geeigneter Worker aus. Begrenzte Ergebnisübertragungen und Rückstaukontrolle schützen Server und Runner bei vielen gleichzeitigen Abschlüssen. ([SP-10](#sp-10) · [SP-Z-03](#sp-z-03))

Das Ziel „alle ausgelastet und möglichst gleichzeitig fertig“ bezieht sich auf die **nützliche Arbeit der beteiligten geeigneten Worker und Hosts am aktiven Testaufruf**. Es verbindet einen möglichst kleinen spätesten Abschluss (Makespan) mit geringer vermeidbarer Leerlaufzeit und ausgewogenen prognostizierten Restlasten. Es ist keine Garantie exakt identischer Endzeiten: Unteilbare Tests, Laufzeitunsicherheit, Eignung, Abhängigkeiten und Ressourcenlimits bleiben maßgeblich. Künstliches Warten oder nutzlose Zusatzarbeit nur für eine gleichzeitige Endanzeige ist unzulässig. ([SP-01.08](#sp-01-08) · [SP-10](#sp-10) · [SP-10.06](#sp-10-06) · [SP-13.05](#sp-13-05))

## Priorität und Ausführung eines Batches

**Entscheidung vom 06.12.2026.** Der Server vergibt den Fokus an den vorrangigen Batch anhand seiner aktuellen Priorität. In dessen Endphase ist die vorgezogene Ausführung des nächsten Batches zulässig. Ob Aufträge denselben Codestand oder dasselbe Repository verwenden, hat auf ihre Reihenfolge keinen Einfluss. ([SP-01](#sp-01) · [SP-01.02](#sp-01-02) · [SP-01.03](#sp-01-03))

1. **Ein Testauftrag.** Bei der Annahme erhält die eingereichte Sammlung von Tests eine eigene `batch_id`. Der Auftrag bindet Testauswahl, optionale Testgruppen, Codequelle, aufgelösten Snapshot und Umgebung. Zwei eigenständige Aufrufe mit identischen Eingaben bleiben getrennt. ([SP-01.01](#sp-01-01) · [SP-17](#sp-17))
2. **Priorität je Batch.** Bei der Annahme speichert der Server `batch_priority` für genau diesen Batch. Der Wert ist eine ganze Zahl, standardmäßig **0**. Größere Werte haben Vorrang. Auch Aufträge mit identischen Tests können unterschiedliche Prioritäten haben. ([SP-01.02](#sp-01-02))
3. **Auswahl des aktiven Batches.** Der Server vergleicht alle zugelassenen offenen Batches anhand ihrer aktuellen Priorität. Hat der bereits aktive Batch die höchste Priorität, bleibt er im Fokus. Unter den übrigen gleichrangigen Spitzenkandidaten gewinnt der mit der ältesten ursprünglichen Eingangsfolge. Ein zurückgestellter Batch behält seine Eingangsfolge. Gibt es keinen zugelassenen offenen Batch, bleibt der Fokus leer. ([SP-01](#sp-01) · [SP-01.03](#sp-01-03))
4. **Priorität live ändern.** Ein Bediener kann die Priorität eines offenen Batches anhand seiner Batch-ID erhöhen oder senken. Der Server speichert den bestätigten Wert, bewertet den Fokus sofort neu und aktualisiert Warteschlange und Prognosen. Ab dem Wechsel haben neue Tests des nun vorrangigen Batches den ersten Zugriff auf freie geeignete Worker. Laufende Tests brauchen dafür keinen Neustart. ([SP-01.04](#sp-01-04))
5. **Begonnene Arbeit geordnet behandeln:** Ein Prioritätswechsel allein bricht laufende Tests nicht ab und setzt keine Ergebnisse zurück. Begonnene Versuche laufen unter den bisherigen Fehler-, Abbruch-, Ergebnis- und Bereinigungsregeln aus. Bereits begonnene, nachgewiesen nicht unterbrechbare Fixture-/Session-Gruppen dürfen nur bis zu ihrer sicheren Gruppengrenze weiterlaufen; diese Grenze und ihre Auswirkung auf den Wechsel werden angezeigt. Andere noch nicht begonnene Tests eines bereits übertragenen Blocks bleiben zurückgestellt. Laufende Versuche unterschiedlicher Batches bleiben einzeln zugeordnet. Neue Startfreigaben folgen der aktuellen Rangfolge und der Regel für die Endphase. ([SP-01.05](#sp-01-05) · [SP-04.05](#sp-04-05))
6. **Restarbeit erhalten:** Abgeschlossene Ergebnisse und Messungen des zurückgestellten Batches bleiben gültig, soweit ihre bisherigen Bindungen gelten. Noch offene Tests, Lernbedarf und bereits begonnene Versuche bleiben eindeutig zugeordnet. Wenn dieser Batch erneut eine Startfreigabe erhält, werden nur seine noch erforderlichen Versuche geplant; erfolgreiche logische Tests werden nicht allein wegen des Fokuswechsels wiederholt. ([SP-01.06](#sp-01-06))
7. **Alte Reservierungen und Prefetch binden den Fokus nicht:** Noch nicht begonnene Zuteilungen und Vorladeaufträge tragen eine Plan-/Fokusgeneration. Nach einem Wechsel dürfen veraltete Aufträge keinen neuen Teststart auslösen. Nicht benötigte Vorpuffer werden sicher freigegeben oder nachvollziehbar zurückgestellt, ohne den aktiven Batch zu behindern; verifizierte Code-Cache-Inhalte dürfen bestehen bleiben. Für eine bereits versandte Freigabe mit unbekanntem Ausgang klärt der Server zuerst die Belegung gemäß [SP-01.10](#sp-01-10). Vor einer neuen Startfreigabe werden Rangfolge, gegebenenfalls Endphase aller vorrangigen Batches, Planstand, Eignung und reale freie Kapazität erneut geprüft. ([SP-01.07](#sp-01-07))
8. **Versuchsarten je freiem Slot.** Der Scheduler prüft je zugelassenem Batch in Rangfolge geeignete Lernarbeit, reguläre Pflichtarbeit und eine mögliche Beschleunigungskopie des letzten Tests. Den nächsten Batch berücksichtigt er auf diesem Slot, sobald alle vorrangigen offenen Batches in der Endphase liegen und den Slot dafür nicht sinnvoll einsetzen können. Bereits gestartete Versuche zählen bis zur tatsächlichen Freigabe als belegt. ([SP-09.01](#sp-09-01) · [SP-12](#sp-12) · [SP-01.09](#sp-01-09))
9. **Freie Ressourcen am Batch-Ende.** Die Endphase beginnt, wenn alle noch benötigten selbstständig zuteilbaren Einheiten laufen oder ihre Pflichtdaten auf die dauerhafte Übernahme warten. Spätere Mitglieder eines tatsächlich gestarteten unteilbaren Verbunds sind gebunden. Eine reine Reservierung oder Vorladung zählt weiterhin als wartende Arbeit. Ein freier, bereinigter Slot startet sofort geeignete Tests des nächsten Batches nach der aktuellen Rangfolge, wenn er den vorrangigen Batch nicht weiter beschleunigen kann. Das gilt auch bei mehreren noch laufenden Tests und während der letzten Ergebnisübertragung. Jede Zuteilung prüft die tatsächlichen Slot-, RAM-, Disk- und Transfergrenzen. Vor der Endphase bleibt ein blockierter vorrangiger Auftrag im Fokus. Wird wieder Pflichtarbeit dieses Auftrags startbar, hat sie bei der nächsten Freigabe Vorrang. Bereits gestartete Tests des Nachfolgers laufen bis zur sicheren Grenze. Jeder Batch erreicht seinen eigenen dauerhaften Endzustand. ([SP-01.08](#sp-01-08) · [SP-01.09](#sp-01-09) · [SP-10.05](#sp-10-05) · [SP-12.01](#sp-12-01))
10. **Nachvollziehbarkeit.** CLI, API und Monitor zeigen Batch-ID, aktuelle Priorität, vorrangigen Batch, bereits mitlaufende Nachfolger, Wartegründe und Fokuswechsel mit Auslöser. Änderungen über CLI und Monitor gelten für die angegebene Batch-ID. Bei mehreren bestätigten Änderungen gilt der zuletzt gespeicherte Wert. Auslaufende Versuche bleiben dem Auftrag zugeordnet, der sie gestartet hat. ([SP-01.04](#sp-01-04) · [SP-13.04](#sp-13-04))

**Beispiel.** Jeder dieser Aufträge hat seine eigene Priorität. Eine Live-Erhöhung von B über A gibt B den ersten Zugriff auf neue Zuteilungen. Bei der bestehenden Rangfolge A vor B gilt folgender Ablauf. Die letzten beiden Tests des vorrangigen Batches A laufen auf H1 und H2. H3 hat seine Ergebnisse übertragen, aufgeräumt und einen freien Slot. Auf H3 startet ein Test des nächsten Batches B, während A weiterläuft. Ist später nur noch ein Test von A offen und kann eine zulässige Kopie auf einem frei werdenden Host A früher fertigstellen, bekommt diese Kopie dort Vorrang. ([SP-01.09](#sp-01-09) · [SP-12](#sp-12))

## Ausführungsmodell der ersten Version

Für die erste Version gelten vier Entscheidungen.

1. **Wiederkehrende Einrichtung vermeiden.** Worker lesen denselben verifizierten Disk-Snapshot. Sie verwenden passende Python-Umgebungen und bestehende SSH-Verbindungen erneut. Ein belegter Slot kann kompatible Tests desselben Batches und Snapshots aus mehreren Transportblöcken in einem Pytest-Aufruf bearbeiten. Jeder Test behält seine Startfreigabe, Versuchsdaten und Einzelbestätigung. ([SP-03.08](#sp-03-08) · [SP-06](#sp-06))
2. **Nach erwarteter Dauer verteilen.** Der Rust-Scheduler plant bekannte Laufzeiten vor und berücksichtigt vermiedene Prozessstarts, Importe und Collection. Bei veränderter Geschwindigkeit kann ein geeigneter Slot noch unbegonnene Arbeit nachfordern. Maßgeblich ist die Zeit bis zur dauerhaften Bestätigung des letzten Pflichtresultats. ([SP-10.02](#sp-10-02) · [SP-10.06](#sp-10-06) · [SP-10.07](#sp-10-07))
3. **Übertragung begrenzen.** Rust lädt je Host höchstens einen kommenden Block als Bytes und Manifest vor. Der Runner übernimmt die Lieferung nach Zuteilung. Bei einem neuen Aufruf bereitet er Snapshot und Python-Umgebung vor. Eine passende laufende Sitzung verwendet nach bestätigter Übernahme ihren geprüften Zustand weiter. Ergebnisse und Pflichtartefakte werden mit begrenzter Parallelität übertragen und je Versuch dauerhaft bestätigt. ([SP-02.04](#sp-02-04) · [SP-05](#sp-05))
4. **Am Batch-Ende auf anderen Hosts mitrechnen.** Läuft nur noch der letzte benötigte Test auf einem langsamen Host, darf jeder andere geeignete, voraussichtlich früher fertige Host höchstens eine zusätzliche Kopie dieses Tests übernehmen. [Beschleunigungskopien für den letzten offenen Test](#beschleunigungskopien-für-den-letzten-offenen-test) ([SP-12](#sp-12))

## Server und Runner

- Der zentrale Steuerungsserver verwendet **SQLite 3** auf dem Steuerungshost. Dort speichert er Versuche, Ergebnisse, Artefaktzuordnungen, Bestätigungszustände und Laufzeitmessungen dauerhaft. ([SP-02.01](#sp-02-01))
- Der Server nimmt jeden Batch direkt an, speichert dessen Priorität und bestimmt die Rangfolge für Zuteilungen einschließlich des vorgezogenen Starts in der Endphase. Er berücksichtigt die belegten Slots aller Aufträge und speichert Ergebnisse und Messwerte dauerhaft. ([SP-01](#sp-01) · [SP-01.02](#sp-01-02) · [SP-02](#sp-02))
- Ein geeigneter Linux-Rechner kann unabhängig vom Hardwaremodell als Runner registriert werden. Sein SSH-Ziel muss erreichbar sein und das Zielkonto den öffentlichen Schlüssel des Steuerungsservers zulassen. Der Server initiiert jede Verbindung per SSH-Public-Key-Authentifizierung ohne interaktive Eingabe und prüft den registrierten Hostschlüssel. Passwort- und interaktive Anmeldung sind ausgeschlossen. ([SP-02.02](#sp-02-02) · [SP-02.03](#sp-02-03) · [SP-02.11](#sp-02-11))
- Ein während des Betriebs neu registrierter Runner kann sofort am laufenden Batch mitarbeiten. Nach erfolgreicher SSH-Anmeldung und Hostschlüsselprüfung berücksichtigt der Scheduler seine freien, geeigneten Slots bei der nächsten Zuteilung. Bestehende Versuche laufen weiter. ([SP-02.09](#sp-02-09))

Bei bestätigtem `runner remove` geht der bisherige Host in den Zustand `draining`. Seine laufende Sitzung darf einen begonnenen Verbund zu Ende führen. Neue unabhängige Starts bleiben gesperrt. Der Host behält die Rechte zur Nachlieferung und Bereinigung unter seinen bisherigen Kennungen, auch bei Wiederverbindung. `runner show` meldet den Übergang zu `abgemeldet` nach der letzten geprüften Freigabe. Ein wiederholtes Abmelden bestätigt den aktuellen Zustand. ([SP-02.10](#sp-02-10) · [SP-15.03](#sp-15-03))
- Der Server verwendet authentifizierte SSH-Verbindungen je Runner wieder. Während Tests laufen, darf er pro Host **einen** kommenden Testblock in einen eigenen, begrenzten Prozess-RAM-Puffer übertragen. Erst mit der Zuteilung an einen freien, bereinigten Worker oder der bestätigten Übernahme durch eine passende Session an sicherer Grenze darf der Runner den Vorpuffer verwenden. ([SP-02.04](#sp-02-04) · [SP-05](#sp-05))
- Bei freiem, bereinigtem und zugeteiltem Worker schreibt der Runner temporäre Arbeitsdateien direkt aus dem SSH-Datenstrom an ihre Zielpfade im isolierten Disk-Arbeitsbereich. Fehlende unveränderliche Objekte veröffentlicht er nach der Inhaltsprüfung im gemeinsamen Disk-Code-Cache. ([SP-04.01](#sp-04-01) · [SP-05.01](#sp-05-01))
- Pro Runner-Host ist die Anzahl gleichzeitig nutzbarer Worker-Slots konfigurierbar. Das Limit gilt gemeinsam für alle Batches und umfasst zusätzliche Lern- und Beschleunigungsversuche. Bestätigte Änderungen wirken live. Während einer reservierten Kalibrierreihe meldet `runner set-slots` den Konflikt mit der aktiven Kalibrier-ID. Beim Absenken laufen bestehende Aufgaben regulär aus, während neue Starts warten, bis unter dem neuen Limit wieder Kapazität frei ist. ([SP-02.05](#sp-02-05) · [SP-02.06](#sp-02-06))
- Der Server-Host kann über SSH, etwa über localhost, als gewöhnlicher Runner registriert werden. Er verwendet denselben Ausführungscode und dieselben Regeln für Kapazität, Messung und Bereinigung. ([SP-02.07](#sp-02-07))
- **Rust ist die verbindliche Implementierungssprache für den gesamten ShardPacer-Produktcode.** Das umfasst die Testadapter und den ShardPacer-Code, der die Pytest-Hooks anbindet. Der Runner stellt den Rust-Adapter bereit. Python, Pytest und die vom eingereichten Repository benötigten Plugins und Fixtures gehören zur Testumgebung. ([SP-02.08](#sp-02-08))

## Kommandozeile (CLI)

Alle Bedien- und Verwaltungsaufgaben müssen mit `shardpacer` aus einer Shell oder einem CI-Job ohne interaktives Terminal ausführbar sein. Auf dem Steuerungshost startet `shardpacer server start` den zentralen Dienst. Clientbefehle verwenden das konfigurierte Serverziel oder die globale Option `--server ZIEL`. Mehrere Clients greifen auf dieselbe Warteschlange, dieselben Batch-Prioritäten und Ergebnisse zu. Mit `shardpacer monitor` lässt sich zusätzlich die Live-TUI öffnen. ([SP-02](#sp-02) · [SP-15](#sp-15) · [SP-15.01](#sp-15-01))

### Befehle

| Aufgabe | Befehle nach `shardpacer` | Verhalten |
|---|---|---|
| Steuerungsdienst betreiben | `server start`, `server status`, `server stop` | Dienst starten, Erreichbarkeit prüfen und geordnet beenden. Angenommene Aufrufe und bestätigte Ergebnisse bleiben beim Wiederanlauf zugeordnet. ([SP-15.01](#sp-15-01)) |
| Batch-Priorität ändern | `batch set-priority BATCH WERT` | Den ganzzahligen Wert eines offenen Batches live ändern. Der Server bestätigt die Speicherung und bewertet den Fokus sofort neu. ([SP-01.04](#sp-01-04) · [SP-15.02](#sp-15-02)) |
| Runner verwalten | `runner add HOST --ssh ZIEL --slots N`, `runner list`, `runner show HOST`, `runner check HOST`, `runner set-slots HOST N`, `runner remove HOST` | SSH-Ziel und Slots registrieren, Verbindung und Hostschlüssel vom Steuerungshost aus prüfen, Belegung und Sperrgründe anzeigen. Ein neu aufgenommener, geprüfter Runner kann bereits Tests des laufenden Batches übernehmen. Bestätigte Slotänderungen wirken live. Bei reservierter Kalibrierung zeigt die CLI den Konflikt. Die Abmeldung bestätigt draining und sperrt auch Folgefreigaben in offenen Sessions. Laufende Versuche, ausstehende Bestätigungen und Bereinigung werden geordnet abgeschlossen. ([SP-02.06](#sp-02-06) · [SP-02.09](#sp-02-09) · [SP-02.10](#sp-02-10) · [SP-15.03](#sp-15-03)) |
| Tests auswählen und einreichen | `test list --repo REPO --snapshot STAND --env UMGEBUNG`, `batch submit --repo REPO --snapshot STAND --env UMGEBUNG [--priority WERT] AUSWAHL [GRUPPEN] [--single-session]` | Der Adapter listet die Pytest-Node-IDs des gewählten Stands auf. Bei der Annahme bindet der Server den Batch an Codequelle, aufgelösten Snapshot, Umgebung, Auswahl und optionale Testgruppen. Mit `--priority` setzt der Aufrufer die Anfangspriorität (Standard 0). ([SP-01.02](#sp-01-02) · [SP-03.04](#sp-03-04) · [SP-15.04](#sp-15-04) · [SP-15.17](#sp-15-17) · [SP-15.18](#sp-15-18)) |
| Warteschlange und Batches bedienen | `status`, `batch list [--repo REPO]`, `batch show BATCH`, `batch tests BATCH`, `batch wait BATCH`, `batch cancel BATCH` | Priorität je Batch, Fokus, Wartegründe, Fortschritt, ETA und Einzelteststatus abfragen. Auf Abschluss warten oder einen ausgewählten Batch ausdrücklich abbrechen. ([SP-15.09](#sp-15-09) · [SP-15.11](#sp-15-11)) |
| Live-Monitor öffnen | `monitor` | Öffnet die interaktive TUI. Skripte lesen Fokus, Wartegründe und Belegung mit `shardpacer --json status`. ([SP-15.12](#sp-15-12)) |
| Ergebnisse, Versuche und Artefakte abrufen | `batch results BATCH [--test TEST]`, `batch attempts BATCH [--test TEST]`, `attempt show VERSUCH`, `attempt logs VERSUCH`, `attempt artifacts VERSUCH`, `artifact get ARTEFAKT --output DATEI` | Logisches Testergebnis und einzelne Versuche mit Host, Zweck, Phasenzeiten und Bestätigungsstand anzeigen. Artefakte anhand der aufgelisteten Kennung herunterladen. ([SP-15.14](#sp-15-14)) |
| Laufzeiten abfragen | `timing list --repo REPO [--test TEST] [--runner HOST]`, `timing remeasure --repo REPO --test-id TEST-ID --runner HOST --env UMGEBUNG` | Laufzeithistorie und Lernabdeckung anzeigen. Die Nachmessung öffnet einmalig den Lernvorrang für einen später eingereichten Erstlauf. Messungen, Schätzungen und Teilmessungen tragen ihren jeweiligen Qualitätszustand. ([SP-15.14](#sp-15-14) · [SP-09.08](#sp-09-08)) |
| Workerzahl kalibrieren | `calibration run HOST --repo REPO --snapshot STAND --env UMGEBUNG --tests-from DATEI --workers LISTE`, `calibration list`, `calibration show ID`, `calibration cancel ID` | Kalibrierung für denselben Testsatz mit den angegebenen Workerzahlen, etwa `4,6,8`, starten. Unter der zurückgegebenen Kalibrier-ID lässt sich die Reihe geordnet abbrechen. Unter derselben ID sind die Dauern je Kandidat und der gespeicherte Grenzwert abrufbar. ([SP-15.16](#sp-15-16) · [SP-14.05](#sp-14-05)) |
| Einstellungen verwalten | `config list`, `config get SCHLÜSSEL`, `config set SCHLÜSSEL WERT` | Gültige Einstellungen und wirksame Werte ausgeben. Dienstweite Werte gelten am angegebenen Server. Runnerspezifische Werte werden mit `--runner HOST` adressiert. Die Priorität eines Auftrags wird über seine Batch-ID geändert. Der Server prüft Wert und Geltungsbereich und bestätigt die Änderung. ([SP-15.15](#sp-15-15)) |

### Einreichen und im Skript auf den Abschluss warten

Für Testadapter erwartet `batch submit` eine von drei Auswahlformen. Der Skriptadapter verwendet ab V3 `--job-from`. `--all` wählt die vollständige Testsuite des Snapshots. Mit dem wiederholbaren `--test KENNUNG` lassen sich einzelne Tests angeben. `--tests-from DATEI` liest eine UTF-8-Liste mit einer unveränderten Auswahlkennung des Adapters pro Zeile. Bei Pytest ist das die vollständige Node-ID. `--tests-from -` liest dasselbe Format von der Standardeingabe. Die Textausgabe von `test list` liefert dieses Zeilenformat. So lassen sich auch Aufrufe mit Zehntausenden Tests ohne einzelne Shell-Argumente pro Test einreichen. Der Server gibt den Batch erst frei, wenn Auswahl und optionale Gruppenvorgaben vollständig übermittelt und geprüft sind. Ergibt die vollständig eingelesene oder per Collection aufgelöste Auswahl null Tests, weist der Server den Aufruf mit Exitcode 2 ab. Es entsteht kein startbarer Batch. ([SP-15.04](#sp-15-04) · [SP-15.05](#sp-15-05))

**Adapterwahl ab Version 2.** Für ein Cargo-Projekt wählen `shardpacer test list --adapter cargo` und `shardpacer batch submit --adapter cargo` den Rust-Adapter mit den üblichen Angaben zu Codequelle, Snapshot und Umgebung. Der Aufrufer kann die gelisteten Auswahlkennungen weiterreichen. Paket, Testziel und vollständiger Testname unterscheiden gleichnamige Tests. Für die Vorbereitung und Laufzeitmessungen zählt die passende Kombination aus Codestand, Toolchain, Zielarchitektur und Buildkonfiguration. Ohne Adapteroption gilt auch in V2 Pytest. ([SP-03.18](#sp-03-18) · [SP-15.19](#sp-15-19) · [SP-17.06](#sp-17-06))

Ab V3 wählen test list und batch submit zusätzlich ctest, flutter oder android-jvm. Ein Skriptauftrag verwendet batch submit --adapter script --job-from mit einer externen Prozessbeschreibung. ([SP-03.20](#sp-03-20) · [SP-03.21](#sp-03-21) · [SP-03.22](#sp-03-22) · [SP-15.20](#sp-15-20))

Bei `--all` erhält die Ermittlung eine `collection_id`. Scheitert ein Modul oder Plugin vor der Batchannahme, liefert `submit` für die abgewiesene Auswahl Exitcode 2 und die Collection-Diagnose. Auch bereits gefundene Tests werden verworfen. Ein angegebener Request-Schlüssel bleibt für einen korrigierten Auftrag frei. Eine bereits gebundene identische Einreichung liefert weiterhin den zuvor angenommenen Batch. ([SP-03.16](#sp-03-16) · [SP-15.05](#sp-15-05) · [SP-15.06](#sp-15-06))

**Optionale Testgruppen.** Bei Pytest kann zu jeder der drei Auswahlformen `--group NODE-ID [NODE-ID ...]` wiederholt werden. Jede Option bildet eine Gruppe. Jede Node-ID ist ein eigenes Argument. Für viele Gruppen liest `--groups-from DATEI` ein UTF-8-JSON-Array aus nichtleeren Arrays vollständiger Node-IDs. Die Datei darf außerhalb des Checkouts liegen. Ihre Inhalte und direkt angegebene Gruppen ergänzen sich. Ohne Gruppenoptionen und ohne `--single-session` gilt die normale Verteilung. ([SP-15.17](#sp-15-17) · [SP-03.14](#sp-03-14))

**Gesamte Auswahl zusammen ausführen.** `--single-session` bindet die gewählte Sammlung an einen regulären Pytest-Aufruf. Das gilt für `--all`, `--test` und `--tests-from`, auch über mehrere Transportlieferungen. Zusätzliche Gruppenangaben werden wie üblich validiert. Der Schalter ist Teil des Auftragsvergleichs für die Request-ID. Zwei Tests mit gemeinsam genutzten Daten in einem externen Dienst können so zusammen laufen. `shardpacer batch submit --repo demo --snapshot HEAD --env pytests --all --single-session`. ([SP-15.18](#sp-15-18) · [SP-03.13](#sp-03-13))

**Beispiel.** `shardpacer batch submit --repo demo --snapshot HEAD --env pytests --all --group tests/test_flow.py::test_a tests/test_flow.py::test_b` wählt die ganze Suite. A und B laufen in einem Pytest-Aufruf. Ein unabhängiger Test C bleibt frei verteilbar. ([SP-03.13](#sp-03-13) · [SP-15.17](#sp-15-17))

Ein Gruppenmitglied muss bereits zur gewählten Auswahl gehören. Überschneidungen werden zu einer Gruppe vereinigt, jeder ausgewählte Test wird dabei einmal als logischer Test eingeplant. Für die Request-ID vergleicht der Server die so zusammengefassten Benutzervorgaben sowie den Wert von --single-session. Gleichwertige Gruppen vergleicht er unabhängig von der Schreibweise, dem Dateipfad und der Reihenfolge der Gruppenangaben. Die Ausführungsreihenfolge bestimmt die reguläre Pytest-Collection der Auswahl. Ungültige Angaben werden mit Exitcode 2 vor der Annahme abgewiesen. ([SP-15.05](#sp-15-05) · [SP-15.06](#sp-15-06) · [SP-15.07](#sp-15-07) · [SP-15.17](#sp-15-17))

Nach dauerhaft bestätigter Annahme gibt `batch submit` im Textmodus allein die Batch-ID aus. Mit `--json` steht sie im Feld `batch_id`. Der Client kehrt zurück und der Batch läuft unabhängig weiter. Ein Skript kann bei der Einreichung `--request-id SCHLÜSSEL` mitgeben. Der Server bindet den Schlüssel je angegebener Codequelle atomar an den vollständig angenommenen Auftrag und dessen Batch-ID. Auch bei zwei gleichzeitigen identischen Einreichungen entsteht genau ein Batch. Bei einer Wiederholung vergleicht der Server die eingereichten Auftragsdaten einschließlich Snapshot-Angabe, Umgebung, Auswahl, zusammengefasster Gruppenvorgaben, Wert von --single-session und ursprünglicher Einreichpriorität (Standard 0). Eine identische Wiederholung behält den inzwischen live eingestellten Wert bei. Für einen passenden Auftrag liefert er die bestehende Batch-ID mit dem ursprünglich aufgelösten Snapshot und der gebundenen Auswahl. Das gilt auch, wenn der angegebene Branch inzwischen einen anderen Stand hat. Abweichende Auftragsdaten meldet er mit Exitcode 2 als Konflikt. Neue, eigenständige Aufrufe dürfen dieselben Tests enthalten. ([SP-15.06](#sp-15-06) · [SP-15.07](#sp-15-07) · [SP-15.08](#sp-15-08))

`batch wait` liefert den dauerhaft gespeicherten Endzustand. Beim regulären Abschluss speichert der Server mit dem letzten erforderlichen verwertbaren Ergebnis und seinen Pflichtartefakten im selben Transaktionsschritt den Ausgang nach Adapterregeln (Exitcode 0 oder 1). Bei einem bestätigten `batch cancel` speichert er den Abbruch (4). Ist ein noch erforderliches Ergebnis nach einem nachgewiesenen Infrastrukturfehler endgültig unerreichbar und erlaubt der Adapter keine sichere Fortsetzung, speichert er den Infrastrukturfehler samt Grund (3). Vorübergehender Verlust der Verbindung, fehlender Fokus, belegte Slots oder ausstehende Bestätigung halten den Batch offen. Ein Verbindungsfehler des wartenden Clients kann lokal Exitcode 3 liefern und verändert den Batchzustand nicht. ([SP-15.09](#sp-15-09) · [SP-15.10](#sp-15-10) · [SP-15.13](#sp-15-13))

Der Server ordnet konkurrierende Abschluss-, Abbruch- und Fehlerereignisse eindeutig. Der erste dauerhaft festgeschriebene Endzustand bleibt auch nach Neustart verbindlich. Mit diesem Übergang endet die Freigabe neuer Starts. Bereits begonnene Versuche laufen bis zur sicheren Grenze. Der Server bestätigt ihre Pflichtdaten weiterhin je Versuch und führt späte Meldungen in der Historie. Ausstehende und nie gestartete Tests bleiben als solche erkennbar. Ihr fehlendes Ergebnis verzögert weder einen bestätigten Abbruch noch einen endgültigen Infrastrukturfehler. Wer nur das lokale Warten unterbricht, kann sich mit derselben Batch-ID erneut verbinden. ([SP-11.06](#sp-11-06) · [SP-15.09](#sp-15-09) · [SP-15.10](#sp-15-10) · [SP-15.11](#sp-15-11))

Beispiel für einen Codestand im Repository `specroad` und eine Testliste in `tests.txt`.

```sh
batch_id=$(shardpacer batch submit --repo specroad --snapshot ff304e1e --env apply1 --priority 5 --tests-from tests.txt)
shardpacer batch set-priority "$batch_id" 10
shardpacer batch wait "$batch_id"
shardpacer --json batch results "$batch_id"
```

### Ausgabe und Exitcodes

`shardpacer --help` und die Hilfe jeder Befehlsgruppe und jedes Unterbefehls beschreiben Syntax, Optionen und Beispiele. `shardpacer --version` nennt die Clientversion. Steuerbefehle und Datenabfragen bieten mit der globalen Option `--json` eine dokumentierte, maschinenlesbare Antwort mit stabilen Feldnamen und IDs. Nutzdaten gehen an die Standardausgabe, Diagnosen an die Standardfehlerausgabe. Eine heruntergeladene Artefaktdatei enthält die Originalbytes. ([SP-15.12](#sp-15-12))

| Exitcode | Bedeutung ([SP-15.13](#sp-15-13)) |
|---|---|
| `0` | Befehl erfolgreich. Bei `submit` ist der Batch angenommen, bei `wait` ist er nach den Regeln des Adapters erfolgreich abgeschlossen. |
| `1` | `batch wait` meldet einen regulär abgeschlossenen Batch mit Testfehlern oder ab V3 mit fachlichem Skriptfehler. Den ursprünglichen Prozess-Exitcode liefert `attempt show`. Das Abrufen dieser Ergebnisse mit `batch results` ist eine erfolgreiche Abfrage. |
| `2` | Ungültiger Aufruf oder abgewiesene Eingabe, etwa eine unbekannte ID, ein unzulässiger Konfigurationswert oder ein Schlüsselkonflikt. |
| `3` | Der Befehl scheitert an einem Verbindungs-, Server- oder Infrastrukturfehler, oder `batch wait` meldet einen endgültigen Infrastrukturfehler des Batches. |
| `4` | `batch wait` meldet einen vom Server bestätigten Batch-Abbruch. |

## Pytest-Unterstützung und Ausführungsarchitektur (verbindlich)

Der Adapter liefert stabile Aufgabenidentitäten, übernimmt Vorbereitung, Ausführung und Abbau und meldet Ergebnisse mit Phasenzeiten. Je Aufgabe gibt er zulässige Runner, sichere Wiederholbarkeit und Zulässigkeit paralleler Ausführungen an. Diese Angaben steuern Lernversuche, die Beschleunigung des letzten offenen Tests und erforderliche Wiederholungen nach bestätigten Infrastrukturfehlern. ([SP-03.06](#sp-03-06) · [SP-03.11](#sp-03-11))

**Grenze zwischen Planung und Testwerkzeug.** Der Scheduler plant mit den Einheiten und Eigenschaften des Adapters. Auswahlkennungen bleiben für ihn undurchsichtig. Der in Rust implementierte Pytest-Adapter interpretiert Node-IDs, Fixture-Lebensdauern und Pytest-spezifische Ausgänge. Er erfasst die Ereignisse der tatsächlichen Pytest-Sitzung. Der Runner darf für ihn Python-Umgebungen und Bytecode bereitstellen. Er übergibt die für Gruppen, sichere Wiederholung und Einzelbestätigung benötigten Informationen in gemeinsamer Form. Ein späterer Adapter für ein lokal auf Linux ausführbares Werkzeug kann sein Testprogramm selbst vorbereiten und denselben Vertrag verwenden. Die V1-Abnahme prüft diese Grenze mit einem Testdouble. V2 nutzt sie für den produktiven Cargo-Adapter. V3 nutzt den Vertrag für Skriptprozesse, CTest, Flutter-Unit- und Widget-Tests und lokale Android-JVM-Tests. ([SP-03.17](#sp-03-17) · [SP-03.11](#sp-03-11) · [SP-03.15](#sp-03-15))

**Unveränderter Checkout.** Ein regulär auf einem geeigneten Runner ausführbares Pytest-Repository kann unmittelbar aus seinem Snapshot eingereicht werden. Für die erste Version gelten Python ab 3.10 und Pytest ab 9.0.0 bis ausschließlich 10.0.0. Vorhandene Konfiguration, Plugins, Fixtures und normale Laufzeitvoraussetzungen wie eine benötigte Datenbank gelten wie beim direkten Pytest-Aufruf. Der Adapter wird durch die Runner-Umgebung bereitgestellt. Testautoren müssen weder ShardPacer-Dateien einchecken noch Tests markieren, umschreiben oder zu Gruppen erklären. ([SP-03](#sp-03) · [SP-03.12](#sp-03-12))

**Nachrichten zwischen Server und Adapter.** Server und Rust-Adapter lesen und schreiben die Steuer- und Ergebnismeldungen mit Serde und serde_json als versionierte JSON Lines über SSH. Start, Versuchsabschluss und dauerhafte Einzelbestätigung beziehen sich auf dieselbe Batch-, Test- und Versuchs-ID. Testausgaben und Artefaktinhalte werden getrennt von den Protokollzeilen übertragen. ([SP-03.15](#sp-03-15))

**Diagnose vor der Annahme.** Der Nachrichtentyp `collection_error` enthält `version`, `type`, `collection_id`, `snapshot_id`, `origin` (Modulpfad oder Plugin) und `diagnostic` (Pytest-Diagnose). Test- und Versuchs-ID entfallen für diese Nachricht. Die CLI kann die Diagnose damit unmittelbar der fehlgeschlagenen Einreichung zuordnen. ([SP-03.15](#sp-03-15) · [SP-03.16](#sp-03-16))

1. **Unterstützte Versionen:** Die erste ShardPacer-Pytest-Integration unterstützt **`pytest >=9.0.0,<10.0.0`**, Mindestversion **9.0.0**. Stand 02.12.2026 ist **9.2.0** eine veröffentlichte Version und die **Referenzversion für Entwicklung und Integrationstests**; die untere Grenze 9.0.0 und die zugelassene 9.x-Reihe sind vor der Implementierungsabnahme gegen reale Testsuiten zu verifizieren. Pytest 9.x benötigt Python **3.10 oder neuer**. Ältere Pytest-Hauptversionen werden durch diese Erstfassung ausdrücklich nicht zugesichert. Eine spätere Erweiterung des Versionsbereichs bedarf eines Kompatibilitätstests und einer Spezifikationsänderung. ([SP-03](#sp-03))
2. **Umgebung prüfen und wiederverwenden.** Der Runner prüft vor dem Start Interpreter, ABI, Plattform, Pytest, Abhängigkeiten und benötigte Plugins. Ein Fingerprint einschließlich Paketversionen und Inhaltsprüfsummen bezeichnet die isolierte Umgebung. Ein Treffer verwendet die geprüfte Umgebung unmittelbar. Bei einem Miss baut der Runner die passende Umgebung isoliert auf und veröffentlicht sie erst nach erfolgreicher Prüfung. Parallel genutzte Umgebungen sind gegen Löschung gesperrt. Der Versuch speichert den tatsächlich verwendeten Fingerprint. Eine nicht erfüllbare Anforderung liefert eine verständliche Diagnose. ([SP-03.01](#sp-03-01) · [SP-03.02](#sp-03-02))
3. **Eingaben:** ShardPacer erhält einen definierten Stand des **Produktcodes**, den dazugehörigen **Testcode**, relevante Konfigurationen (`pyproject.toml`, `pytest.ini`, `conftest.py` usw.), einen Abhängigkeits-/Umgebungsverweis und eine Testauswahl (einzelne Tests oder mehrere Tests). Der Code-Stand wird für einen Batch eindeutig versioniert bzw. per Inhalts-Hash identifiziert. ([SP-03.03](#sp-03-03))
4. **Testermittlung und Identität.** Pytest liefert pro ausgewähltem Test eine Node-ID für genau diese Ausführung. Für den batchübergreifenden Vergleich liefert der Adapter zusätzlich die stabile Codequelle, den repositoryrelativen Testpfad, den logischen Sammlungs- und Funktionspfad sowie die typisierten Parameter mit tatsächlichem Wert oder nachweislich stabiler inhaltsgebundener Kennung. Der Server bindet diese Merkmale an den vollständigen Produkt- und Testcodestand. ([SP-03.03](#sp-03-03) · [SP-03.04](#sp-03-04) · [SP-17.06](#sp-17-06))
5. **Keine zweite Verteilungsinstanz:** **pytest-xdist wird nicht für Scheduling oder Verteilung verwendet und ist keine benötigte Laufzeitabhängigkeit** von ShardPacer. Der Rust-Scheduler entscheidet selbst, welcher Host/Worker welche Tests und Testgruppen erhält, einschließlich Lernen, spekulativer Versuche, Kapazitätsgrenzen und Replanungen. Der Pytest-Aufruf erfolgt auf dem Zielhost lokal, z. B. über `python -m pytest` mit gezielt ausgewählten Node-IDs. Pytest führt weiterhin Testfunktionen, Fixtures, Parametrisierung, Setup, Call und Teardown aus. Eine zwingend xdist-spezifische Ausführungssemantik, die der Adapter nicht erhalten kann, meldet er konkret. ShardPacer verlangt dafür keine Änderung am Checkout. ([SP-02.08](#sp-02-08) · [SP-03.05](#sp-03-05))
6. **Strukturierte Rückmeldungen.** Der Adapter meldet je Test und Versuch Node-ID, Ausgang, Fehlerdetails, Setup-/Call-/Teardown-Phasen, Laufzeiten und Log-/Artefaktreferenzen. Subtests, Skip, XFail, XPass sowie Setup-, Teardown- und Collection-Fehler sind jeweils zuordenbar. Der Server erhält die Einzelresultate auch bei einer gemeinsamen Session oder einer teilweise bearbeiteten Gruppe. Solange ein für den Testausgang erforderlicher Teardown aussteht, bleibt die Meldung vorläufig. Der Adapter ordnet auch einen Fehler beim gemeinsamen Fixture-Abbau den betroffenen Ergebnissen gemäß der Referenzausführung zu. ([SP-03.06](#sp-03-06) · [SP-03.07](#sp-03-07))
7. **Kompatible Sessions.** Der Adapter kennzeichnet, welche Tests eine frische Pytest-Session gemeinsam nutzen können, welche Fixture-Verbünde zusammen ausgeführt werden müssen und welche Tests einen eigenen Prozess benötigen. ShardPacer verwendet Gruppen für die nachweislich kompatiblen Tests. Voraussetzung sind die korrekte Lebensdauer der Fixtures sowie ein überprüfbar sauberer Zustand an jeder zulässigen Testgrenze. Unabhängig verteilbare Tests ohne Gruppenvorgabe dürfen einzeln starten. Für vorgegebene oder fachlich notwendige Gruppen gelten die nachstehenden Regeln zum gemeinsamen Aufruf. Erfordert die Fixture-Semantik einen unteilbaren Verbund, muss dieser als Ganzes sicher isolierbar sein. Andernfalls meldet der Adapter die fehlende Eignung auf diesem Runner vor dem Start. Eine unteilbare Gruppe darf nur an ihrer sicheren Grenze unterbrochen werden. Ein Transportblock kann mehrere getrennte Sessions enthalten. Umgekehrt kann ein Slot im selben Pytest-Aufruf kompatible Arbeit desselben Batches, Snapshots und Umgebungsfingerprints aus einem Folgeblock übernehmen. Vor jedem unabhängigen Test bzw. zu Beginn eines zwingend gemeinsamen Verbunds holt er die aktuelle Serverfreigabe ein. Wiederholte Aufrufe von `pytest.main()` in einem langlebigen Prozess sind kein Ausführungsmodus. ([SP-03.07](#sp-03-07) · [SP-03.08](#sp-03-08) · [SP-03.09](#sp-03-09))
8. **Plugin-Auswahl.** Ein geprüftes Testprofil lädt alle benötigten Plugins und Fixtures explizit und kann Autoload abschalten. Fehlt ein solcher Nachweis, gelten die Plugin-Einstellungen des Snapshots. Die Assertion-Introspektion bleibt Teil des Ergebnisvertrags. ([SP-03.10](#sp-03-10))

**Gemeinsamer Aufruf.** Explizite Gruppen und zwingende Fixture- oder Sitzungsverbünde werden bei Überschneidung vereinigt. Die Gruppe belegt einen Slot bis zum sicheren Gruppenende. Ihre Mitglieder teilen einen Pytest-Prozess, ihre reguläre Reihenfolge und den für die Session benötigten Zustand. Lernläufe, Kopien und Wiederholungen dürfen kein gruppengebundenes Mitglied einzeln starten. Unbeteiligte Tests bleiben nach Batch-Rangfolge verteilbar. Ist die gemeinsame Ausführung auf einem Runner nachweislich unvereinbar mit der nötigen Umgebung oder Isolation, meldet der Adapter dort den Grund vor dem Start. ([SP-03.09](#sp-03-09) · [SP-03.11](#sp-03-11) · [SP-03.13](#sp-03-13))

**Teilbarkeit im Normalfall.** Der Scheduler darf gewöhnliche Tests von Anfang an einzeln auf geeignete Runner verteilen. Fehlende Gruppenangaben oder ein bisher unbekanntes Repository begründen keine serielle Ausführung. Ein konkreter Grund für einen Verbund ist etwa ein dem Adapter bekannter veränderlicher Zustand, den mehrere Tests in derselben Session benötigen. Eine Session-Fixture allein belegt diese Abhängigkeit noch nicht. Bleibt bei einem solchen konkreten Befund die Grenze des Verbunds offen, führt der Adapter die ursprüngliche Auswahl als einen regulären Aufruf aus und meldet den Grund. ([SP-03.14](#sp-03-14))

Eine für Pytest unsichtbare fachliche Abhängigkeit kann zum Beispiel bestehen, wenn ein Test Datensätze in einer externen Datenbank erzeugt und ein zweiter Test diese voraussetzt. Für diesen Batch kann der Aufrufer die gesamte Auswahl mit `--single-session` binden. Ohne Vorgabe bleibt die Standardverteilung einzelner Tests mit dem beschriebenen Rückfall bei einem konkreten Befund bestehen. ([SP-03.12](#sp-03-12) · [SP-03.14](#sp-03-14) · [SP-15.18](#sp-15-18))

**Dokumentationsgrundlage (Stand 02.12.2026):** [Pytest-Versionshistorie](https://docs.pytest.org/en/stable/changelog.html), [Python-Kompatibilität](https://docs.pytest.org/en/stable/backwards-compatibility.html), [Pytest-Aufruf und Hinweis zu `pytest.main`](https://docs.pytest.org/en/stable/how-to/usage.html), [Fixture-Lebenszyklen](https://docs.pytest.org/en/stable/how-to/fixtures.html). Die Festlegung der Mindestversion ist eine **ShardPacer-Produktentscheidung**, keine technische Mindestanforderung für das Ausführen einzelner Tests mit Pytest allgemein.

## Blockweise Übertragung von Testgruppen (verbindlich)

**Ziel.** Der Server bündelt Dateien und Testlisten in übertragbaren Blöcken, um SSH-, Paketierungs- und Startzeiten zu verringern. Status und Messwerte bleiben je Test zuordenbar. Der Scheduler teilt Arbeit an den zulässigen Ausführungsgrenzen zu. Eine Pytest-Gruppe bleibt auch über mehrere Transportstücke eine Ausführungseinheit. ([SP-04](#sp-04) · [SP-03.13](#sp-03-13))

1. **Blockbildung.** Ein Block besitzt Block-ID, Repository-/Snapshot-ID, Adapterkennung, die ausgewählten Einheitenkennungen (bei Pytest die Node-IDs), Umgebungsverweis und ein Manifest mit Dateipfaden, Inhalts-Hashes und Größen. Rust bildet Blöcke für denselben Zielhost anhand der erwarteten Laufzeit, Paketgröße, vorhandener Inhalte, Fixture-Grenzen und noch verteilbarer Arbeit. Auch bei kleinen Restmengen sollen geeignete Slots sinnvoll ausgelastet werden. ([SP-04](#sp-04))
2. **Produkt- und Testcode.** Das Manifest referenziert die unveränderlichen Inhalte im gemeinsamen Disk-Code-Cache des Zielhosts. Über SSH werden nur fehlende Inhaltsobjekte übertragen. Mehrere Revisionen und Repositories können denselben Host und identische verifizierte Objekte nutzen. Die Bindung an den konkreten Snapshot und die passende Adapterumgebung gilt für jeden Versuch. ([SP-06](#sp-06) · [SP-06.02](#sp-06-02) · [SP-06.03](#sp-06-03))
3. **SSH-Transport und Worker-Vorbereitung.** Beim Vorladen empfängt Rust Bytes und Manifest im begrenzten Host-RAM-Puffer. Ein freier, bereinigter Worker oder eine bereits gebundene Session an sicherer Grenze erhält die Zuteilung. Erst dann prüft und veröffentlicht der Runner die fehlenden Snapshot-Objekte. Bereits geprüfte Snapshot-Inhalte und die gültige Collection einer passenden Session bleiben nutzbar. Er entpackt die Arbeitsdateien aus dem Puffer oder direkt aus dem SSH-Strom in den Disk-Arbeitsbereich. Darauf folgt die Python-/Pytest-Vorbereitung. Der Datenstrom wird stückweise mit Flusskontrolle verarbeitet. Archivpfade und Symlinks dürfen Schreibzugriffe ausschließlich innerhalb des zugewiesenen Bereichs erlauben. ([SP-04.01](#sp-04-01) · [SP-05.01](#sp-05-01))
4. **Blöcke nach Platzbedarf aufteilen.** Überschreitet ein teilbarer Block die konfigurierte Paketgröße oder reicht der tatsächlich freie Platz für seine Bereitstellung nicht aus, bildet der Dispatcher kleinere Blöcke unter Beachtung der Fixture- und Sitzungsgrenzen. Bereits vorhandene Snapshot-Objekte werden gemeinsam gelesen und benötigen beim Bereitstellen keinen zusätzlichen Platz. ([SP-04.02](#sp-04-02)) Die Paketgrenzen beschränken den Transport. Eine kompatible Sitzung kann nach erneuter Freigabe den nächsten Block auf demselben Slot übernehmen. ([SP-03.08](#sp-03-08))
5. **Ausführung und Einzelmessungen:** Ein empfangener Block stellt Dateien und die Liste der geplanten Tests bereit. Der Rust-Runner kontrolliert die Ausführung und gibt den im Block enthaltenen Tests weiterhin **einzeln nachweisbare** Status, Zeiten und Ergebnisse. Wo die Isolation es zulässt, darf eine gemeinsame Pytest-Session den Python-Startoverhead reduzieren. Andernfalls reduziert die Blockübertragung nur den Transport-/Vorbereitungs-Overhead, während einzeln verteilbare Tests separat gestartet werden. Der Server darf Gruppenzeiten nicht mit individuellen Testlaufzeiten verwechseln; Paketierungs-, SSH-, Entpack-, Python-Start- und Teardown-Zeiten bleiben gesondert messbar. ([SP-04.03](#sp-04-03))
6. **Inkrementelle Verteilung.** Blockgrenzen erhalten die Möglichkeit, noch nicht begonnene Ausführungseinheiten bei geänderter Laufzeit, Kapazität oder Batch-Priorität neu zuzuordnen. Je Host kann während der Ausführung ein kommender Block im SSH-Puffer liegen. Bei Planwechsel wird seine Bindung erneut geprüft. Bei Teilbearbeitung werden bestätigte Einzelresultate übernommen. Für offene Tests wird vor einem neuen Versuch der tatsächliche Stand des alten Versuchs abgeglichen. ([SP-04.04](#sp-04-04) · [SP-05.03](#sp-05-03))
7. **Nachschub und Transportgrenzen.** Testzahl und Nutzbytes begrenzen jedes Transportpaket. Für die Zuteilung bemisst der Scheduler den Nachschub nach erwarteter Restdauer, freien geeigneten Slots und Aufwand für Start, Collection und Nachforderung. Ein konfigurierter Zeitrichtwert ergänzt diese Berechnung. Ohne vergleichbare Messdaten bleibt teilbare Arbeit in kleinen Einheiten für weitere Slots nachforderbar. Pflichtgruppen bleiben ganz. Der Scheduler zeichnet die Kosten getrennt von den individuellen Testzeiten auf. ([SP-04.02](#sp-04-02) · [SP-10.07](#sp-10-07))
8. **Keine Veränderung des Sicherheitsvertrags:** In den Blöcken dürfen keine Dateien anderer Batches unkontrolliert verbleiben. Vor jedem separaten Testversuch beziehungsweise vor jeder als sicher gemeinsam ausgeführten Testgruppe ist eine saubere schreibbare Umgebung sicherzustellen; der Runner setzt die versuchseigenen Schreibpfade nach Einzelbestätigung zurück. Der für einen vorgegebenen oder fachlich notwendigen Pytest-Aufruf benötigte Fixture- und Sitzungszustand bleibt in dessen isoliertem Arbeitsbereich bis zur sicheren Gruppengrenze erhalten. Können Gruppen- und Fixture-Semantik oder diese Isolation nicht gleichzeitig erfüllt werden, hat **Isolation Vorrang**, auch wenn dies den erhofften Startzeitgewinn reduziert. ([SP-03.08](#sp-03-08) · [SP-03.09](#sp-03-09) · [SP-07.02](#sp-07-02))
9. **Blockgrenzen und Startfreigabe.** Jeder neu disponierte Block enthält ausschließlich Tests einer Batch-ID. Ein Block des Nachfolgers ist in der Endphase zulässig. Direkt vor jedem unabhängigen Test bzw. zu Beginn der zwingend gemeinsamen Gruppe prüft der Server Rangfolge, Batch, Slot und Plan-/Fokusgeneration. Das gilt an jeder sicheren Startgrenze auch nach einer Nachforderung in der bestehenden Belegung. Erhält ein anderer Batch Vorrang auf diesem Slot, endet die Sitzung an der sicheren Grenze. Der andere Batch beginnt nach den ausstehenden Einzelbestätigungen und dem geprüften Cleanup mit eigener Belegung und frischer Sitzung. Fehlt für die laufende Sitzung zulässiger Nachschub, schließt der Runner sie ebenfalls ab und gibt den Slot nach denselben Regeln frei. Nach Prioritätswechsel oder erneut startbarer Pflichtarbeit beim Vorgänger erhalten vorgemerkte Tests eine neue Prüfung. Begonnene, nachgewiesen nicht unterbrechbare Gruppen dürfen bis zur sicheren Grenze auslaufen. ([SP-01.07](#sp-01-07) · [SP-01.09](#sp-01-09) · [SP-04.05](#sp-04-05))

**Datenfluss:**

```text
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

## Asynchrones Vorausladen von Testblöcken

1. **Ein kommender Block je Host.** Rust darf während laufender Tests einen Block aus fehlenden Bytes und Manifest in gewöhnlichen Prozess-RAM übertragen. Eine Reservierung zählt ab Beginn der Übertragung bis zur Übergabe an einen zugeteilten Worker oder bis zum sicheren Verwerfen. Alle Slots eines Hosts teilen diese eine Vorlademöglichkeit. Ein Block, den ein Worker bereits übernommen hat, gilt als in Bearbeitung. ([SP-05](#sp-05))
2. **Zustände und Reihenfolge.** Es gilt `planned → transferring → buffered_in_host_ram → worker_assigned → materializing_workspace → python_preparation → running → result_pending → durable_ack → cleanup → done`. Diese Zustandsfolge beschreibt eine neue Belegung. Bei einer Nachforderung prüft der Server an der sicheren Grenze die aktuelle Belegungs-ID und die Bindung der Session. Der Runner übernimmt erst nach der Zuteilung die neue Lieferung. Gültige Collection und Sitzung werden weiterverwendet. Bis zur zulässigen Übergabe liegen ausschließlich Transportbytes und Manifest im Puffer. Snapshot-Validierung, Entpacken, Veröffentlichung im Code-Cache, Imports, Collection und Fixtures beginnen erst nach der Zuteilung. ([SP-05.01](#sp-05-01))
3. **Rückstau.** Das hostweite RAM-Budget begrenzt die Vorladebytes. Bei belegtem Puffer oder überschrittenem Budget wartet der nächste Vortransport. Ein freier Worker kann regulär direkt über SSH beliefert werden. Steuerdaten, laufende Versuche und notwendiger Ergebnisrücktransport haben Vorrang. ([SP-05.02](#sp-05-02))
4. **Bindung und Fehler.** Der Runner prüft Batch, Fokus-/Plangeneration, Block und Snapshot vor der Verwendung. Überholte oder unvollständige Puffer werden verworfen. Ein Verbindungsabbruch und eine erneute Zustellung können keine doppelte Startfreigabe auslösen. ([SP-05.03](#sp-05-03))
5. **Messung.** `prefetch_started` und `prefetch_buffered` erfassen Transferzeit, Nutzbytes und Pufferbelegung. `workspace_materialized`, `python_preparation_started`, `python_preparation_finished` und `test_started` erfassen die Schritte nach Zuteilung. Die ETA rechnet mit der verbleibenden Bereitstellungszeit. ([SP-05.04](#sp-05-04))

## Gemeinsamer Disk-Code-Cache und isolierte Arbeitsbereiche

ShardPacer setzt für Arbeitsbereiche und Disk-Code-Cache keine Größenobergrenze. Jeder Versuch kann in seinem eigenen Arbeitsbereich den tatsächlich verfügbaren Platz des Dateisystems nutzen. ([SP-06.01](#sp-06-01))

Ab Version 3 verwendet ShardPacer denselben Disk-Code-Cache für Eingabedateien und fertig geschriebene Ergebnisse. Ein bereits bestätigtes Objekt kann ein Folgeauftrag direkt als Eingabe angeben. ([SP-06.06](#sp-06-06) · [SP-04.06](#sp-04-06) · [SP-04.07](#sp-04-07))

| Bereich | Inhalt und Lebensdauer |
|---|---|
| SSH-Vorpuffer im Prozess-RAM | Bytes und Manifest eines kommenden Blocks je Host bis zur Übernahme oder zum Verwerfen. |
| Persistenter Disk-Code-Cache je Host | Verifizierte, unveränderliche Snapshots aus Produktcode, Testcode und Konfiguration sowie gezielt freigegebener Snapshot-Bytecode. Alle Worker lesen denselben Snapshot schreibgeschützt. Der reguläre Betriebssystem-Dateicache kann häufig gelesene Seiten im RAM halten. ([SP-06](#sp-06)) |
| Temporärer Worker-Arbeitsbereich | Frischer, isolierter Schreibbereich auf Disk je Versuch. Der Runner ordnet Arbeitsverzeichnis, temporäre Dateien, Test-Home und schreibbare Test-Caches diesem Bereich zu. ([SP-07](#sp-07)) |

Der Runner bindet jeden Snapshot an Codequelle, Revision und Inhaltsmanifest. Er veröffentlicht nur vollständig geprüfte Objekte atomar. Parallele Leser sehen eine vollständige Version. Ein erneuter Versuch mit unverändertem Stand fordert nur fehlende Objekte über SSH an. Aktive Referenzen schützen die benötigten Objekte vor Löschung, auch bei konkurrierender Cache-Pflege und beim Wiederanlauf. ([SP-06.02](#sp-06-02) · [SP-06.03](#sp-06-03) · [SP-06.04](#sp-06-04))

Fehlt auf dem Datenträger Platz für einen neuen Start oder für neue Cache-Inhalte, entfernt der Runner nachweislich ungenutzte, rekonstruierbare ShardPacer-Objekte in der Reihenfolge ihrer letzten Nutzung. Er prüft nach jeder Löschung den freien Platz. Reicht er für neue Inhalte weiterhin nicht aus, wartet deren Aufnahme. Die Bereinigung eines Versuchs entfernt seine Schreibdaten und verwaiste Puffer. Andere aktive Versuche behalten ihre Referenzen. Die isolierten, geprüften Python-Umgebungen haben eine eigene Versionsbindung und denselben Schutz während der Nutzung. ([SP-03.02](#sp-03-02) · [SP-06.04](#sp-06-04) · [SP-06.05](#sp-06-05))

Im Monitor erscheinen die Belegung des Disk-Code-Caches, der freie Platz auf dem Datenträger, Treffer, Misses, eingesparte Übertragungen, Verdrängungen und gepinnte Snapshots je Host. Für die RAM-Budgetierung zählen der Vorpuffer und der tatsächliche beziehungsweise erwartete Speicherbedarf der Prozesse. Ladezeit und übertragene Bytes fließen in die Prognose der Bereitstellungsdauer ein. ([SP-13.07](#sp-13-07))

## Gezielte Wiederverwendung von Python-Bytecode

1. **Auswahl.** Die geprüfte Python-Umgebung verwendet die regulären Bytecode-Pfade für Standardbibliothek und installierte Pakete. Die zusätzliche Cache-Verwaltung beschränkt sich auf freigegebene Produkt- und Testmodule im Disk-Code-Cache. Der Runner respektiert die Bytecode-Schreibverbote des Snapshots. Die optionale Wiederverwendung von Pytests Assertion-Rewriting-Bytecode setzt einen nachgewiesenen Treffer bei korrekter Assertion-Ausgabe voraus. ([SP-08](#sp-08) · [SP-08.01](#sp-08-01) · [SP-08.03](#sp-08-03))
2. **Bindung.** Für einen Treffer müssen Quellinhalt, Snapshot, Quellpfadzuordnung, Python-Implementierung, Cache-Tag, Optimierungsmodus und relevante Umgebung passen. Für umgeschriebene Module gehören Pytest-Version, Rewriting-Konfiguration und erforderliche Plugins zum Schlüssel. Bei einem beschädigten Eintrag oder unklarer Zuordnung verwendet Python die Quelle. Die normale Python-Validierung bleibt wirksam. ([SP-08](#sp-08) · [SP-08.03](#sp-08-03))
3. **Schreibgrenzen.** Der Worker liest den Snapshot schreibgeschützt. Soweit die Konfiguration des Snapshots das Schreiben erlaubt, entstehen neue `.pyc` während der Ausführung zunächst isoliert. Ausschließlich der Runner darf ein geprüftes Objekt atomar veröffentlichen. Bei parallelen Importen bleibt die veröffentlichte Version vollständig. Temporäre oder verworfene Artefakte verschwinden mit dem Versuch. ([SP-08.01](#sp-08-01) · [SP-08.02](#sp-08-02))
4. **Nachweis.** Der Monitor unterscheidet Snapshot-Bytecode-Belegung, tatsächliche Treffer, Misses und Neukompilierungen von eingesparten SSH-Übertragungen. Nach Versions- oder Pfadwechsel prüft der Adapter die Zuordnung erneut. [Pytest-Dokumentation zum Assertion-Rewriting](https://docs.pytest.org/en/stable/how-to/assert.html#assertion-introspection-details) ([SP-08.03](#sp-08-03) · [SP-13.07](#sp-13-07))

## Manuelle Worker-Kalibrierung (separates Feature)

- ShardPacer bietet eine **eigenständige, explizit startbare Kalibrierfunktion** für einen ausgewählten Host. Sie ist vom regulären Scheduler getrennt; während normaler Batches findet **keine automatische Workerzahl-Nachregelung** statt. ([SP-14](#sp-14))
- Eingaben sind (a) eine **konkrete Testliste** und (b) eine **frei konfigurierbare Liste zu erprobender Workerzahlen**, z. B. `4, 6, 8, 10, 12`. Die Werte müssen auf dem Zielhost zulässig sein. ([SP-14.01](#sp-14-01))
- Für **jede** Workerzahl wird **dieselbe vollständige Testliste** auf dem gewählten Host ausgeführt. Maßzahl ist die tatsächlich gemessene **Wanduhr-Gesamtdauer des vollständig abgeschlossenen Test-Batches**, einschließlich der in der Kalibrierung relevanten Phasen. Es gibt **keine festen Fünf-/Zehn-Minuten-Fenster** und keine anteiligen Schätzungen laufender Tests. ([SP-14.02](#sp-14-02))
- Die Konfiguration mit der **kürzesten gültig gemessenen Gesamtdauer** gewinnt. Bei gleicher gemessener Bestzeit entscheidet die kleinere Workerzahl. Ohne gültigen Kandidaten bleibt das Dauerlimit bestehen. ShardPacer zeigt je Workerzahl Dauer und Ergebnis der Kalibrierung an und speichert den gewählten Worker-Grenzwert für den Host. Nicht vergleichbare oder fehlgeschlagene Kalibrierläufe werden nicht stillschweigend als gültige Messungen gewertet. ([SP-14.03](#sp-14-03))
- Eine Kalibrierung verändert nicht während regulärer Testläufe selbsttätig die Workerzahl. Falls zu einem späteren Zeitpunkt eine erneute Kalibrierung gewünscht ist, wird sie wiederum ausdrücklich gestartet. ([SP-14](#sp-14))
- Für jede verglichene Workerzahl verwendet die Kalibrierung dieselbe Testliste, dieselbe Python-Umgebung und vergleichbare Disk- und Cachebedingungen. ([SP-14.01](#sp-14-01))

Die Reservierung stoppt neue reguläre Starts auf dem ausgewählten Host. Noch laufende Arbeit, Rückübertragung und Cleanup erhalten Zeit zum Auslaufen. Während der Reihe kann jeder administrativ und technisch zulässige Kandidat auch oberhalb des bisherigen Dauerlimits geprüft werden. Der Server zeigt Dauerlimit und temporäres Kandidatenlimit getrennt. Eine zweite Reihe oder eine gleichzeitige manuelle Limitänderung auf demselben Host wird mit Exitcode 2 und der aktiven Kalibrier-ID zurückgewiesen. `calibration cancel ID` und eine Hostabmeldung beenden die Reihe geordnet. Nach einem Neustart bleiben Reservierung und bestätigter Ausgang erhalten. ([SP-14.04](#sp-14-04) · [SP-14.05](#sp-14-05) · [SP-02.10](#sp-02-10))

## Begriffe, Identitäten und Messdaten

- Das **Repository** bezeichnet die Codequelle. Der aufgelöste Snapshot identifiziert den Stand für Ausführung, Messdaten und Cache. Die Quelle kann bei der Einreichung direkt angegeben werden. ([SP-17.01](#sp-17-01))
- Ein **Batch** ist ein einzelner Auftrag. Für Testadapter bindet er die ausgewählte Testsammlung, für den Skriptadapter ab V3 einen beschriebenen Prozess samt Ein- und Ausgaben. Er hat eine `batch_id`, eine eigene `batch_priority` und eine serverseitige Eingangsfolge. Eine konkrete Ausführung eines Tests auf einem Worker ist ein **Versuch**. ([SP-01.01](#sp-01-01) · [SP-01.02](#sp-01-02) · [SP-17](#sp-17) · [SP-17.01](#sp-17-01))
- Der **vorrangige Batch** ist der offene Auftrag mit dem ersten Zugriff auf freie Kapazität (Fokus). In seiner **Endphase** sind alle noch erforderlichen Ausführungseinheiten tatsächlich begonnen oder ihre Pflichtdaten warten auf dauerhafte Übernahme. Dann kann ein **nachfolgender Batch** geeignete freie Ressourcen nutzen und dabei selbst Fortschritt oder seinen Abschluss erreichen. Zurückgestellte Batches behalten ihre Ergebnisse und ihre Eingangsfolge. ([SP-01](#sp-01) · [SP-01.06](#sp-01-06) · [SP-01.09](#sp-01-09))
- Ein **Host** kann mehrere Worker-Slots haben. Die Lernabdeckung wird je **Test und geeignetem Host** erfasst; der Scheduler verplant die konkrete Kapazität je **Worker-Slot**. Soweit die Slots eines Hosts in ihrer Leistungsfähigkeit erheblich differieren, muss die Leistungsidentität entsprechend feiner abgebildet werden. ([SP-09](#sp-09) · [SP-17.04](#sp-17-04))
- Jeder Versuch hat eine eigene `attempt_id` und den Zweck `learning` (Hostmessung), `regular` (reguläre Bearbeitung) oder `speculative` (Beschleunigungskopie des letzten offenen Tests). Alle Versuche belegen reale Worker-Slots. Die Beschleunigungsgrenze bezieht sich auf die stabile `host_id` des Rechners über alle seine Worker und SSH-Verbindungen hinweg. ([SP-02.05](#sp-02-05) · [SP-17](#sp-17))
- Der Adapter meldet Ausgang, Aufbauzeit, Ausführungszeit und Abbauzeit getrennt. Der Server persistiert je Versuch Batch, Test, Host, Worker, Zweck, Ergebnis, Zeitstempel, Phasenzeiten und Abbruchgrund. Aufrufer können Status, Ergebnisse und Messwerte nach Batch und Aufgabe abfragen. ([SP-17](#sp-17))
- Laufzeitwerte haben ausdrücklich unterschiedliche Qualitätszustände: `measured` (vollständig tatsächlich gemessen), `estimated` (aus anderen Messungen geschätzt) und `incomplete/censored` (abgebrochen, nur eine untere Schranke beziehungsweise Teilmessung bekannt). Ein geschätzter Wert darf niemals stillschweigend wie ein Messwert behandelt werden. ([SP-13.08](#sp-13-08) · [SP-17.02](#sp-17-02))
- Schätzungen enthalten Herkunft, verwendeten Referenzhost und Referenzwert, Geschwindigkeitsfaktor, Stichprobengrundlage sowie die bekannte minimale verstrichene Laufzeit. Ein späterer vollständiger Messwert kann die Schätzung ersetzen; die Historie bleibt nachvollziehbar. ([SP-17.03](#sp-17-03))
- Der Rust-Scheduler hält die für die aktuelle Planung relevanten Laufzeitschätzungen je Aufgabe und Runner im Arbeitsspeicher. Die Freimeldung aktualisiert nur betroffene Einträge der Ready-Queue und des Laufzeitindex. ([SP-17.05](#sp-17-05))
- Die SQLite-Laufzeithistorie verwendet die batchübergreifende `test_id`, die stabile Runner- beziehungsweise Leistungsidentität und den relevanten Umgebungsfingerprint. Jeder Messdatensatz verweist auf Batch-ID und Versuchs-ID. Die wiederholte Übermittlung desselben Versuchs ergibt genau einen Messwert. Bei geänderten Laufbedingungen bleiben die Daten unterscheidbar. ([SP-17](#sp-17) · [SP-17.04](#sp-17-04) · [SP-17.06](#sp-17-06))
- **Identitätsnachweis.** Der Server bildet eine versionierte, kanonisch serialisierte Identitätsbeschreibung aus stabiler Codequelle, Adapterkennung, vollständigem Code-Manifest, logischem Testpfad und Parametern. Das Manifest enthält relative Pfade und Inhaltsdigests des gesamten eingereichten Produkt- und Testcodes einschließlich Fixtures, Hilfsmodulen und ausführbarer Testkonfiguration. Ein SHA-256-Digest dient als Suchschlüssel. Vor der Wiederverwendung müssen die strukturierte Beschreibung und das gebundene Inhaltsmanifest übereinstimmen. Batch-ID, Checkout-Verzeichnis und Commit-Metadaten gehören nicht zum Schlüssel. Bei mehrdeutiger Zuordnung oder einem Digestkonflikt führt der Server das aktuelle Vorkommen separat aus und speichert den Grund. Neue oder historische Einträge ohne belastbaren Identitätsnachweis zählen nicht zur Abdeckung einer anderen Test-ID. ([SP-03.04](#sp-03-04) · [SP-17.04](#sp-17-04) · [SP-17.06](#sp-17-06))

**Ablaufspur und Batchdauer.** Bei eingeschalteter Ablaufspur erfasst ShardPacer für die jeweilige Phase monotone Start- und Endzeitpunkte sowie die zugehörigen Kennungen `batch_id`, `snapshot_id`, `test_id`, `attempt_id`, `host_id`, `worker_id` und `block_id`. Die Phasen heißen `collect`, `cache_lookup`, `transfer`, `materialize`, `python_start`, `import`, `setup`, `call`, `teardown`, `result_upload`, `result_durable_ack` und `cleanup`. Prioritätsänderungen, Fokuswechsel und Startfreigaben tragen die aktuelle Batch-Priorität sowie Plan- und Fokusgeneration. Soweit verfügbar erfasst ein Ereignis Bytezahlen, Disk-Cache-Treffer oder -Fehlschlag und Workerzahl. Die Spur enthält ausschließlich Betriebsmetadaten. Geheimnisse, Testdateiinhalte und SSH-Schlüssel sind ausgeschlossen. Die Batchdauer wird innerhalb derselben monotonen Uhrdomäne des Servers gemessen. Nicht vergleichbare Intervalle und vorzeitig beendete Batches werden mit Grund separat ausgewiesen. Spätere Lernbestätigungen und Slotfreigaben haben eigene Zeitstempel. ([SP-17.07](#sp-17-07))

## Lernphase über wiederkehrende Batches

1. **Die eingereichte Ausführung nutzen.** Bei der Zuteilung prüft der Scheduler die Messhistorie der exakten Test-ID. Ein für den Batch erforderlicher Lauf kann zugleich das Ergebnis und einen neuen Runner-Messwert liefern. Ein früheres Ergebnis erfüllt keinen neu eingereichten Auftrag. Neue Tests können innerhalb des zugelassenen Batches früh starten. ([SP-09](#sp-09) · [SP-09.01](#sp-09-01) · [SP-09.02](#sp-09-02))
2. **Runner wechseln.** Unter den freien, geeigneten Runnern bevorzugt der Server für die eingereichte Ausführung einen mit fehlender vergleichbarer Laufzeit und offenem Lernvorrang. Bereits für gleichzeitige Batches reservierte Test-Runner-Kombinationen berücksichtigt er bei der Wahl, damit diese möglichst verschiedene Lücken schließen. Ist nur ein bereits vermessener Runner frei und geeignet, darf der Test dort starten. Andere fehlende Kombinationen bleiben für spätere Aufträge offen. ([SP-09](#sp-09) · [SP-09.01](#sp-09-01) · [SP-17.04](#sp-17-04))
3. **Ein Lauf je Test und Batch zum Lernen.** Der Server disponiert den für diesen Batch erforderlichen Test unter `(batch_id, test_id)` einmal als Erstversuch. Weitere freie Runner erhalten andere zulässige Arbeit. Die Vervollständigung der Laufzeitdatenbank löst weder parallele noch spätere Wiederholungen desselben Tests innerhalb dieses Batches aus. Erlaubte Infrastrukturwiederholungen und eine zeitlich vorteilhafte Kopie des letzten Tests haben ihren eigenen Auslöser und Versuchszweck. ([SP-09.02](#sp-09-02) · [SP-03.11](#sp-03-11) · [SP-12](#sp-12))
4. **Unterschiedliche Tests können parallel laufen.** Während ein Test einen neuen Runner vermisst, darf ein anderer Test desselben oder eines zur Überlappung zugelassenen Batches auf einem freien geeigneten Worker starten. Slotlimits, Datenübertragung und Cleanup gelten über alle Versuche. ([SP-09.03](#sp-09-03) · [SP-01.09](#sp-01-09))
5. **Laufzeiten zuordnen.** Der eingereichte Versuch liefert genau seinem Batch ein Ergebnis und der Test-ID eine Hostmessung. Gleichzeitige Aufträge mit derselben Test-ID haben eigene Versuche und Bestätigungen. Ein bereits vorliegendes Ergebnis aus einem anderen Batch beendet den aktuellen Lauf nicht. ([SP-09.04](#sp-09-04) · [SP-17](#sp-17) · [SP-17.06](#sp-17-06))
6. **Ergebnis einmal übernehmen.** Das erste vollständig verwertbare, einschließlich seiner Pflichtartefakte dauerhaft gespeicherte Ergebnis erfüllt den logischen Test innerhalb seines Batches. Falls eine erlaubte Fehlerwiederholung oder Endkopie weitere Daten liefert, bleiben Versuchszweck, Messwert und etwaige Abweichungen einzeln nachvollziehbar. ([SP-09.02](#sp-09-02) · [SP-11](#sp-11) · [SP-12.06](#sp-12-06))
7. **Nach der Lernabdeckung optimieren.** Sind alle für diese Test-ID offenen Lernziele vermessen oder vorübergehend ausgesetzt, wählt der Scheduler bei späteren Einreichungen nach der prognostizierten Fertigstellung. Ein tatsächlicher Lauf kann den Messwert seines Runners aktualisieren. Schätzungen und Teilmessungen bleiben als solche erkennbar. ([SP-09](#sp-09) · [SP-17.02](#sp-17-02))

Die Wahl eines noch nicht vermessenen oder neu konfigurierten Runners kann den betreffenden Auftrag verlängern. Sie erzeugt keinen zusätzlichen Teststart zur Datensammlung. Rangfolge, reale Kapazität und Eignung des Runners gelten auch beim Lernen. Ein bestätigter Zeitabbruch setzt den Lernvorrang nach [SP-09.08](#sp-09-08) aus. ([SP-09.01](#sp-09-01) · [SP-09.02](#sp-09-02))

## Sonderregel: extrem langsame Lernversuche abbrechen und schätzen

Bei einem Lernversuch für Test `t` auf einem langsamen Host `h_slow` wird geprüft, ob derselbe Test auf einem nachgewiesenen schnelleren geeigneten Host `h_fast` bereits vollständig gemessen wurde. ([SP-09.05](#sp-09-05))

- Konfigurierbarer Schwellwert `learning_excess_timeout`: **Standard 30 Minuten**. ([SP-09.05](#sp-09-05))
- Erreicht die **verstrichene Laufzeit** des Lernversuchs mindestens `gemessene_Laufzeit(t, h_fast) + learning_excess_timeout`, prüft der Scheduler, ob das logische Ergebnis in diesem Batch bereits dauerhaft vorliegt oder für diesen Batch ein konkreter, nach Adapterregeln sicherer Ersatzweg verfügbar ist. Nur dann bricht er den Lernversuch kontrolliert ab. Ist er die einzige sichere Möglichkeit für das noch fehlende Ergebnis, läuft er weiter. Der Worker wird nach dauerhafter Bestätigung seines Abbruchstatus und geprüftem Cleanup der zugehörigen Belegung frei. ([SP-09.05](#sp-09-05))
- Für zwei Runner genügt ein anderer Test mit identischer Test-ID und vollständigen, vergleichbaren Messungen auf beiden Runnern. Für jeden solchen Test teilt der Scheduler die mittlere gemessene Laufzeit auf dem Zielrunner durch die mittlere gemessene Laufzeit auf dem Referenzrunner. In den Hostfaktor geht jeder definierte Quotient genau einmal und gleichgewichtet ein. Der Hostfaktor ist das arithmetische Mittel dieser Quotienten. Die Streuung bleibt unberücksichtigt. Es zählen nur vollständige Messungen. Bei einer mittleren Referenzlaufzeit von null ist der Quotient für diesen Test undefiniert. ([SP-09.06](#sp-09-06) · [SP-17.04](#sp-17-04))
- Geschätzte Gesamtlaufzeit: `estimate(t,h_slow) = max(elapsed(t,h_slow), measured(t,h_fast) * factor(h_slow,h_fast))`. Die Schätzung kann nie kleiner sein als die bereits wirklich verstrichene Zeit. ([SP-09.06](#sp-09-06) · [SP-17.03](#sp-17-03))
- Der Eintrag wird mit `estimated` markiert. Die abgebrochene Ausführung und die gesicherte untere Laufzeitgrenze bleiben separat gespeichert. Die Schätzung darf nicht als voll vermessen ausgegeben werden. ([SP-09.06](#sp-09-06) · [SP-17.02](#sp-17-02))
- Fehlt ein gültiges Vergleichspaar, bleibt der kontrolliert abgebrochene Versuch mit der verstrichenen Laufzeit als Untergrenze gespeichert. Bis eine Schätzung oder eine echte Messung vorliegt, steht in der Historie nur der Eintrag `incomplete/censored`. ([SP-09.07](#sp-09-07))
- Die 30-Minuten-Regel gilt ausdrücklich für das zeitaufwendige Vervollständigen der Messdaten. Sie darf ein bereits benötigtes reguläres Batch-Ergebnis nicht ohne Ersatzstrategie beseitigen. ([SP-09.07](#sp-09-07))

Nach einem bestätigten Zeitabbruch setzt der Scheduler den automatischen Lernvorrang für genau diese Test-ID, Leistungsidentität und Umgebung aus. Das gilt auch bei fehlendem Hostfaktor und über einen Neustart hinweg. Reguläre Einsätze sind weiter möglich. Eine geänderte Identität eröffnet einen neuen Vergleich. `timing remeasure` merkt die Nachmessung für den nächsten geeigneten, ohnehin eingereichten Erstlauf vor. Wiederholte Anforderung vor dessen Start ergibt eine Vormerkung. Erst der tatsächliche Lernstart verbraucht sie. ([SP-09.08](#sp-09-08))

**Beispiel:** Ein Test benötigt auf einem schnellen Host 120 Minuten. Ein Lernversuch auf dem langsameren Host läuft noch. Liegt das Ergebnis für den aktuellen Batch bereits dauerhaft vor, wird der Lernversuch bei 150 Minuten (`120 + 30`) abgebrochen. Ein einziger anderer Test mit 10 Minuten auf dem Referenzrunner und 20 Minuten auf dem Zielrunner ergibt den Faktor 2. Die Schätzung für den abgebrochenen Versuch beträgt 240 Minuten.

## Optimierungsziel nach der Lernplanung

Nach Auswahl des aktiven Batches anhand der Batch-Prioritäten behandelt der Scheduler die Zuordnung seiner unabhängigen Tests zu unterschiedlich schnellen Workern als Variante des **Unrelated Parallel Machine Scheduling (`R||Cmax`)**, sobald verwertbare Laufzeitwerte vorliegen. Die Endphase wird je Slot separat geprüft. Der Folgebatch erhält einen eigenen Restplan für die ihm verfügbaren Ressourcen. Für Test `t` und Worker `w` bezeichnet `p[t,w]` die prognostizierte Dauer einschließlich relevanter Aufbau-, Ausführungs- und Abbauanteile; `x[t,w]` ist 1 bei Zuordnung, sonst 0. ([SP-10](#sp-10))

Für den aktiven Batch im vereinfachten Fall ohne zusätzliche Reihenfolge- oder Kommunikationsabhängigkeiten gilt:

```text
minimize T
subject to:
    sum_w x[t,w] = 1                 für jeden noch regulär auszuführenden Test t
    sum_t p[t,w] * x[t,w] <= T       für jeden Worker-Slot w
    x[t,w] = 0                       für ungeeignete Kombinationen
    x[t,w] ∈ {0,1}
```

Mehrere Slots auf demselben Host bleiben durch die Host-Kapazität begrenzt. Bereits laufende Versuche einschließlich auslaufender Arbeit zuvor aktiver Batches, Wartezeiten, Datenübertragung, nicht parallelsichere Tests und gegenseitige Leistungsbeeinflussung sind im realen Scheduler zusätzlich zu berücksichtigen. Die Batch-Priorität ordnet die offenen Aufträge. Beginnt ein nachfolgender Batch bereits in der Endphase seines Vorgängers, zählt seine tatsächliche Belegung im gemeinsamen Kapazitätsmodell. Ergebnisse und Restpläne bleiben batchweise getrennt. ([SP-10.01](#sp-10-01))

Der Scheduler minimiert `C_max`, den Zeitpunkt der dauerhaften serverseitigen Bestätigung des letzten Pflichtresultats einschließlich seiner Pflichtartefakte. Unter vergleichbar schnellen Plänen bevorzugt er hohe nützliche Auslastung und ausgeglichene Restlasten. Tatsächliche Warteschlangen, Transfer und Ergebnisbestätigung fließen in die ETA ein. ([SP-10](#sp-10))

## Scheduling mit hostbewusster Zuordnung und Ready-Queue

1. **Fokus und feste Belegung ermitteln.** Der Rust-Scheduler berücksichtigt Batch-Priorität, Eingangsfolge, Host-Eignung und die aktuelle Kapazität. Laufende Versuche aller Batches, noch unbestätigte Rücktransfers, Bereinigung und gültige Reservierungen zählen zur belegten Kapazität. Er plant zuerst die ohnehin erforderlichen Erstläufe auf möglichst noch nicht vermessenen, geeigneten Runnern des auf dem jeweiligen Slot zugelassenen Batches. ([SP-10.01](#sp-10-01))
2. **Greedy zuordnen.** Die eigene Rust-Heuristik bevorzugt Aufgaben mit nur einem geeigneten Runner oder einem großen Zeitunterschied zwischen den zwei günstigsten Runnern. Für jede Einheit vergleicht sie die prognostizierten Abschlusszeiten unter der bereits zugeteilten Last. Sie wählt die Zuordnung mit günstigem prognostiziertem spätesten Abschluss, einschließlich Bereitstellung, Ausführung und dauerhafter Bestätigung. In die Vorverteilung gehen Prozessstart, Importe, Collection und die Kosten weiterer Nachforderungen ein. Bei gleich frühem oder früherem erwartetem Abschluss darf der Scheduler Tests eines Moduls auf demselben Slot vorsehen. Der Modulpfad allein erzeugt keine Pflichtgruppe. Cache-Treffer und fehlende Transferbytes dürfen bei vergleichbarer Laufzeit die Wahl beeinflussen. Sie überstimmen weder Eignung noch Fokus oder Lernpflicht. ([SP-10.02](#sp-10-02) · [SP-10.03](#sp-10-03))
3. **Restplan lokal verbessern.** Der Scheduler wählt wenige geeignete ungestartete Aufgaben und verschiebt oder tauscht sie im Hintergrund. Auswahl, Vorbereitung, Suche, Prüfung und Übernahme liegen zusammen innerhalb des einstellbaren Zeitbudgets `optimizer_time_budget` (Standard 10 ms je Runde). Bei jeder Zuteilung aktualisiert er den Restplan und die Reservierungen. Längere geeignete Aufgaben können zuerst starten, soweit dies zum Plan und zu den Fixture-Grenzen passt. ([SP-10.04](#sp-10-04))
4. **Freie Slots aus der Ready-Queue belegen.** Ein gültiger Plan stellt sofort startbare Aufgaben in einer priorisierten Queue bereit. Vor jeder Freigabe prüft der Scheduler die aktuelle Freigabe für Batch und Slot einschließlich Rangfolge, Endphase und Plangeneration, Eignung, Slot- und RAM-Kapazität sowie bestätigtes Cleanup. Ein belegter Slot kann an einer sicheren Testgrenze kompatible Folgearbeit anfordern. Die bestehende Belegungs-ID bleibt bis zur tatsächlichen Freigabe belegt. Die Nachforderung durchläuft dieselbe Prüfung der Startrangfolge. Aufwendigere Planverbesserungen laufen getrennt vom Startpfad. Ihr Ergebnis darf nur für einen weiterhin aktuellen Zustand übernommen werden. ([SP-10.05](#sp-10-05))
5. **Auf Änderungen reagieren.** Neue Ergebnisse, veränderte Restzeiten, Limits, Fokuswechsel und freie Slots lösen eine inkrementelle Neubewertung aus. Weicht die gemessene von der erwarteten Geschwindigkeit ab, vergleicht der Scheduler die Vorverteilung mit der Übernahme noch unbegonnener Einheiten durch einen geeigneten nachfordernden Slot. Ergibt diese einen früheren dauerhaften Batchabschluss, kann der Server eine Vormerkung atomar verschieben. Wurde die Startfreigabe schon versandt, wartet ihre Neuvergabe auf den Abgleich nach [SP-01.10](#sp-01-10). Ein bereits laufender Versuch bleibt auf seinem Slot. ([SP-10.07](#sp-10-07)) Bei einem letzten offenen Test prüft der Scheduler die Kopienregel. Bleiben in der Endphase Ressourcen frei, starten darauf Tests des nächsten Batches. Bei vielen gleichzeitigen Abschlüssen begrenzen Übertragungsparallelität und Rückstau die tatsächliche Last. ([SP-10.06](#sp-10-06))

### Pseudocode für Planung und Ergebnisübernahme

```text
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
    refresh_ready_queue_incrementally(state, initial_plan=host_aware_greedy, learning_first=prefer_only_open_or_explicit_learning_targets)
    improve_selected_unstarted_moves_and_swaps_in_background(state.generation, deadline_including_selection_and_publish)
    size_refills_by_remaining_time_and_setup_collection_request_costs_or_small_unknown_units()
    form_bounded_transport_blocks_per_admitted_batch()
    prefetch_bytes_if_host_buffer_free(max_upcoming_blocks_per_host=1)
    for slot in eligible_slots_or_refill_boundaries_excluding_draining_and_calibration_hosts():
        for batch in open_batches_by_current_priority_and_tie_order(state):
            if bound_session_must_yield_to_admitted_work(slot, batch):
                finish_session_and_release_after_all_ACKs_and_verified_cleanup(slot)
                break  # bestätigte Freigabe löst eine neue Zuteilung aus
            move_unissued_reservations_or_request_fence_for_delivered_grants(batch, slot)
            if grant_once_for_current_occupancy_if_eligible(batch, slot, state.generation, unit=independent_test_or_indivisible_group):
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
        factor = arithmetic_mean_of_runtime_ratios_for_shared_measured_tests(
                     attempt.host, reference.host)
        if factor.comparison_test_count >= 1:
            estimate = max(attempt.elapsed, reference.duration * factor)
            persist_estimate_with_provenance(attempt, estimate, factor)
        else:
            persist_censored_lower_bound(attempt, attempt.elapsed)
        persist_suspended_learning_preference_with_durable_abort_ack()
        release_after_ack_and_verified_cleanup_then_replan()
```

## Ergebnisübertragung und dauerhafte Einzelbestätigung

Ergebnisse, Logs und Pflichtartefakte fließen asynchron über die bestehenden SSH-Verbindungen. Ein konfiguriertes Limit beschränkt die Zahl ausstehender Übertragungen. Erreicht der Empfänger sein Limit, hält der Runner weitere Sendungen zurück und schützt die zugehörigen Daten. Andere verfügbare Slots können unter ihren eigenen Kapazitätsgrenzen weiterarbeiten. ([SP-11.01](#sp-11-01))

Bei großen Dateien in Version 3 laufen die Daten stückweise über den Datenkanal. Der Prozessausgang und die vollständige dauerhafte Übernahme seiner Pflichtausgaben sind getrennt erkennbar. ([SP-04.06](#sp-04-06) · [SP-04.07](#sp-04-07) · [SP-11.08](#sp-11-08))

Der Server prüft pro Versuch die Identität, den Abschlussstatus, die Vollständigkeit seiner statusabhängigen Pflichtdaten und deren Inhaltsprüfsummen. Extern abgelegte Pflichtdateien veröffentlicht er zuerst vollständig, unveränderlich und absturzfest auf dem Steuerungshost. Danach übernimmt er die Ergebnisreferenzen und bei einem verwertbaren Ausgang die einmalige Zuordnung zum logischen Test atomar. **Jeder Versuch erhält sein eigenes dauerhaftes ACK**, sobald seine Pflichtdaten gesichert sind. Die Bestätigung wartet auf keinen anderen Versuch. Vorab sichtbare Metadaten kennzeichnen ausstehende Pflichtdaten. Optionale Artefakte dürfen bei ausdrücklicher Kennzeichnung separat eintreffen. Auch bei einem bereits beendeten Batch bleiben nachgelieferte Versuchsdaten ihrer ursprünglichen Belegung zugeordnet. Die Bestätigung ändert den festgeschriebenen Batch-Ausgang nicht. ([SP-02.01](#sp-02-01) · [SP-11](#sp-11) · [SP-11.02](#sp-11-02) · [SP-11.03](#sp-11-03) · [SP-11.06](#sp-11-06)) Ein Abbruch oder Infrastrukturfehler trägt Grund, Phase und die für diesen Status festgelegten Nachweise. Ihre dauerhafte Aufnahme wird je Versuch quittiert. Der Batch wartet weiter auf seine noch erforderlichen verwertbaren Testergebnisse, solange er offen ist. ([SP-11](#sp-11) · [SP-11.07](#sp-11-07))

Geht eine Verbindung nach Speicherung und vor Bestätigung verloren, liefert der Runner dieselbe `attempt_id` samt Inhaltsbindung erneut. Der Server prüft die bereits gespeicherten Daten und bestätigt die bestehende Aufnahme. Abweichendes Ergebnis oder abweichende Pflichtartefakt-Hashes unter derselben Versuchs-ID meldet der Server als Konflikt. Die erste gespeicherte Lieferung bleibt maßgeblich. Eine positive Bestätigung gilt ausschließlich für ihre Inhaltsbindung. Der Runner gibt einen Slot erst nach Einzelbestätigung und geprüftem Cleanup frei. Die logische Fertigstellung eines regulären Batches kann deshalb vor der Freigabe seiner letzten belegten Slots liegen. ([SP-07.03](#sp-07-03) · [SP-11](#sp-11) · [SP-11.04](#sp-11-04) · [SP-11.05](#sp-11-05))

## Beschleunigungskopien für den letzten offenen Test

**Auslöser.** In einem für diesen Slot nach der Rangfolge zugelassenen Batch fehlt genau **ein** logisches Testergebnis. Alle anderen benötigten Ergebnisse und Pflichtartefakte sind dauerhaft bestätigt. Auf dem Ursprungshost läuft für diesen letzten Test noch die eigentliche Ausführung. Ein wartender Test, ein bereits beendeter Test mit ausstehendem Upload oder reiner Cleanup erfüllen die Bedingung nicht. ([SP-12.01](#sp-12-01))

**Zielhost wählen.** Der Adapter muss die isolierte parallele Einzelausführung dieses Tests zulassen. Ein unteilbarer Fixture-Verbund kann dafür nicht als Gruppe wiederholt werden. Der Zielhost benötigt einen freien, bereinigten Slot, freie Ressourcen und eine passende Umgebung. Ein bereits laufender oder reservierter Versuch desselben Tests auf dem Zielhost hat Vorrang. Vorrangige geeignete Lernarbeit wird berücksichtigt. Mit vergleichbaren Laufzeitdaten muss die prognostizierte Zeit **ab jetzt** bis zum dauerhaften Ergebnis auf dem Zielhost kürzer sein als die erwartete Restzeit bis zum dauerhaften Ergebnis des Originals. In diese Rechnung gehen Bereitstellung, Transfer, Start, Ausführung und Ergebnisbestätigung ein. Bei unzureichender Grundlage läuft der Ausgangsversuch weiter. ([SP-03.11](#sp-03-11) · [SP-12.02](#sp-12-02) · [SP-12.03](#sp-12-03))

**Feste Grenze je Host.** Der Ursprungshost führt das Original aus. **Jeder andere geeignete Host darf für diesen letzten Test in diesem Batch höchstens eine zusätzliche Beschleunigungskopie starten.** Die Grenze gilt über alle Slots und über die gesamte Laufzeit dieses Testaufrufs. Mehrere verschiedene Zielhosts dürfen gleichzeitig je eine Kopie übernehmen. Ein normal laufendes Original wird zur Beschleunigung weder abgebrochen noch auf einen anderen Host verlagert. ([SP-12](#sp-12) · [SP-12.07](#sp-12-07))

**Einmal reservieren und starten.** Der Server reserviert Slot und Kopienrecht atomar mit dem Schlüssel `(batch_id, test_id, host_id)` und einer eindeutigen `attempt_id`. Die Startfreigabe prüft Rangfolge, Freigabe des Batches auf diesem Slot, Planstand, letzten offenen Test, weiterhin laufendes Original, erwartete Zeitersparnis und freie Kapazität gemeinsam. Sie wird mit konkurrierenden Ergebnisübernahmen und Fokuswechseln in eine eindeutige Reihenfolge gebracht. Konkurrierende Slotmeldungen, Wiederverbindung, Dienstneustart oder ein späterer Fokuswechsel erneuern das Kopienrecht nicht. Ein vor dem Start nachweislich verworfener Auftrag kann freigegeben werden. Bei unklarem Startstatus wird dieselbe Versuchs-ID mit dem Runner abgeglichen. Der Runner behandelt wiederholte Zustellungen idempotent. Eine bereits gestartete Kopie verbraucht das Kopienrecht dieses Zielhosts, auch wenn sie fehlschlägt. ([SP-12.04](#sp-12-04) · [SP-12.05](#sp-12-05))

**Ein Ergebnis zählen.** Das erste verwertbare, dauerhaft bestätigte Testergebnis von Original oder Kopie schließt den logischen Test genau einmal ab. Auch ein regulär festgestellter Testfehler ist ein Testergebnis. Infrastrukturabbrüche und unvollständige Übertragungen erfüllen den Test nicht. Weitere vollständige Ausgänge werden dem jeweiligen Versuch zugeordnet, Abweichungen bleiben sichtbar. Ausstehende Kopieraufträge werden aufgehoben. Redundante bereits laufende Versuche werden an einer sicheren Grenze beendet oder laufen geordnet aus. Teilmessungen werden als `incomplete/censored` erfasst. Für jeden gestarteten Versuch werden Ergebnis oder Abbruchstatus, bestätigte Datenübernahme und Cleanup getrennt erfasst. Lernversuche dürfen nach ihren Lernregeln weiter messen. ([SP-12.06](#sp-12-06) · [SP-12.07](#sp-12-07))

**Beispiel mit drei Hosts.** Der letzte Test läuft langsam auf A. B und C haben je mehrere freie Slots und würden das Ergebnis jeweils früher liefern. B darf eine Kopie starten, C ebenfalls eine. Auf A, B und C laufen damit höchstens drei Versuche dieses Tests zur Ergebnisbeschaffung. Sobald einer ein verwertbares Ergebnis dauerhaft abgeliefert hat, zählt der Batch genau einen Testabschluss.

Der Server unterscheidet den eingereichten Erstlauf, eine zulässige Beschleunigungskopie des letzten Tests und eine vom Adapter erlaubte Infrastrukturwiederholung. Ein Erstlauf kann eine noch fehlende Hostmessung liefern. Die Datenbankabdeckung allein begründet keinen weiteren Versuch in diesem Batch. ([SP-09.02](#sp-09-02) · [SP-12](#sp-12) · [SP-17](#sp-17))

## Endzeitprognose und Monitor

- ShardPacer muss für jeden offenen Batch mit berechenbarer Prognose eine **voraussichtliche Fertigstellungsuhrzeit** sowie eine erwartete verbleibende Dauer anzeigen (z. B. „voraussichtlich gegen 09:42 Uhr“). Die Prognose wird bei jeder neuen Zuteilungsrunde, neuen Messungen, Abschluss von Aufgaben, Start/Abbruch von Versuchen, Prioritätsänderungen, Fokuswechseln, Änderung von Kapazitäten und Neubewertung von Wartezeiten aktualisiert. ([SP-13](#sp-13) · [SP-13.01](#sp-13-01))
- Die Prognose reicht bis zur dauerhaften Speicherung des letzten noch erforderlichen logischen Ergebnisses samt Pflichtartefakten. Lernarbeit, Transfer, Fixture-Abbau und Slot-Bereinigung gehen insoweit ein, wie sie diesen Zeitpunkt verzögern. Für danach noch belegte Slots zeigt der Monitor den Nachlauf gesondert. Bei berechenbarer Prognose erscheint genau eine voraussichtliche Enduhrzeit ohne Zeitspanne. Das gilt bei wenigen und bei vielen Messungen. ([SP-13.02](#sp-13-02) · [SP-13.08](#sp-13-08))
- Der Rust-Monitor empfängt über den lokalen Unix-Socket den aktuellen RAM-Stand des Dienstes. Ratatui und Crossterm verarbeiten die Terminaleingabe unabhängig von den gebündelten 500-ms-Ausgaben. Die Hauptansicht zeigt je Batch dessen ID, aktuelle Priorität, Status und Fortschritt, einschließlich wartender und abgeschlossener Batches. Sie kann auch das Herkunftsrepository des jeweiligen Batches anzeigen. Solange zugelassene offene Aufrufe vorliegen, ist der vorrangige Batch als Fokus markiert; andernfalls wird kein aktiver Batch angezeigt. Vorzeitig gestartete Nachfolger, zurückgestellte Arbeit und auslaufende Versuche sind mit ihrer jeweiligen Batch-ID erkennbar. Der Bediener kann die Priorität des ausgewählten Batches live ändern. Der Monitor zeigt den bestätigten Wert und einen daraus folgenden Fokuswechsel. ([SP-13.04](#sp-13-04))
- Die ETA wartender Batches berücksichtigt die Rangfolge und die prognostizierten Freigaben einzelner Ressourcen. Bereits laufende Tests eines Nachfolgers zählen als dessen aktive Bearbeitung. Die ETA des Nachfolgers darf vor der ETA des Vorgängers liegen. Sie ist eine Prognose unter den aktuellen Prioritäten und Kapazitäten, keine Zusage bei späteren Änderungen. Kann der Server die Restdauer des aktiven oder eines wartenden Batches nicht abschätzen, liefert er für Uhrzeit und Restdauer jeweils `null` samt Wartegrund. Der Monitor zeigt diesen Grund. Sobald wieder eine Prognose möglich ist, erscheinen beide Zeitwerte. ([SP-13.01](#sp-13-01) · [SP-13.03](#sp-13-03))
- Für den aktiven Batch zeigt der Monitor die nützliche Worker-Auslastung, begründete Leerlaufzeiten und die erwarteten letzten Arbeitsabschlüsse der beteiligten Worker/Hosts. Damit ist erkennbar, ob die erneute Verteilung verbleibende Arbeit ausgleicht oder ein Langläufer das Ende bestimmt. Auslaufende fremde Batch-Arbeit wird bei Kapazität und Prognose gesondert berücksichtigt. ([SP-13.05](#sp-13-05))
- Die Versuchsansicht zeigt den Lernfortschritt je Test und Host getrennt vom logischen Batch-Fortschritt. Beim letzten offenen Test zeigt sie Ursprungshost, erwartete Restzeit, mögliche frühere Ziel-ETA, je Zielhost reservierte oder gestartete Kopie, Versuchsstatus und den Ursprung des dauerhaft übernommenen Ergebnisses. Ein gesperrter Versuch oder ein belegter Slot erhält einen nachvollziehbaren Wartegrund. ([SP-13.06](#sp-13-06))
- Die Runner-Übersicht zeigt je Host Slots, RAM-Budget, freien Platz auf dem Datenträger, Belegung des Disk-Code-Caches, Treffer/Misses, eingesparte SSH-Bytes, Verdrängungen und gepinnte Snapshots. Für Snapshot-Bytecode erscheinen Belegung, Treffer/Misses und Neukompilierungen separat. SSH-Vorpuffer, temporäre Disk-Arbeitsbereiche und tatsächliche Rückübertragungswarteschlangen sind einzeln erkennbar. ([SP-13.07](#sp-13-07))

## Vollständige Isolation und Bereinigung der Testumgebung (verbindlich)

**Ziel und Invariante.** Testprozesse dürfen ausschließlich in ihren isolierten Arbeitsbereich schreiben. Nach jedem Versuch beseitigt der Runner dessen Schreibdaten und temporäre Ressourcen und prüft die Rücksetzung. Diese Regel gilt für reguläre Versuche, Lernmessungen, Beschleunigungskopien und manuelle Kalibrierung, auch nach Fehler, Platzmangel, Abbruch oder Wiederanlauf. Dauerhaft verwaltet der Runner die verifizierten Disk-Snapshots, freigegebenen Snapshot-Bytecode und geprüften Python-Umgebungen. Sie sind für Testprozesse schreibgeschützt. ([SP-07](#sp-07))

1. **Isolierte, vergängliche Umgebung.** Jeder Versuch erhält im eigenen Disk-Arbeitsbereich frische, eindeutig zugeordnete Schreibpfade für Arbeitsverzeichnis, temporäre Daten, Test-Home, Caches, Artefakte und erzeugte Konfiguration. Der Adapter bindet auch die temporären Pfade von Python, Pytest und Kindprozessen an diesen Bereich. Auch absolute Pfade und Unterprozesse unterliegen der Schreibisolation. Geeignet sind etwa Container-/Mount-Namespaces mit schreibgeschützter Basis und kurzlebigem Overlay. Innerhalb eines gemeinsamen Pytest-Aufrufs bleibt benötigter Fixture-, Prozess- und Dateizustand im isolierten Gruppenarbeitsbereich bis zur sicheren Grenze erhalten. Pflichtdaten bleiben je Versuch getrennt. An der sicheren Gruppengrenze wird auch der gemeinsame Zustand zurückgesetzt. ([SP-07](#sp-07) · [SP-07.02](#sp-07-02))
2. **Kein unkontrollierter Schreibzugriff auf den Host.** Host-Dateien außerhalb der isolierten Testumgebung dürfen weder überschrieben noch gelöscht werden. Benötigt ein Test absichtlich Schreibzugriff auf solche dauerhaften Hostpfade, ist dieser Test in dieser Betriebsart **nicht sicher ausführbar**, solange keine nachweislich vollständige Snapshot-/Rollback-Isolation bereitsteht. Bloßes Löschen des Arbeitsverzeichnisses würde den ursprünglichen Hostzustand **nicht** garantieren. Tests dürfen keine persistenten unkontrollierten Nebenprozesse oder freigegebenen Schreib-Mounts hinterlassen. ([SP-07.01](#sp-07-01))
3. **Abschlussreihenfolge.** Jede Zuteilung bindet Host und Slot an eine über Wiederanläufe eindeutige Belegungs-ID. Bei einem Einzelstart gehört der Belegung ein Versuch, bei einer gemeinsamen Session gehören ihr die tatsächlich gestarteten Versuche an. Der Runner beendet an der zulässigen Grenze die zugehörigen Restprozesse. Nach dem dauerhaften Einzel-ACK entfernt und prüft er die versuchseigenen Schreibdaten. An der sicheren Gruppengrenze entfernt und prüft er zusätzlich den gemeinsamen Fixture- und Sitzungszustand. Die Freigabe vergleicht die gemeldete Belegungs-ID atomar mit der aktuellen. Erst wenn die Belegung noch übereinstimmt, alle gestarteten Versuche einzeln bestätigt sind und die vollständige Rücksetzung geprüft ist, wird der Slot erneut zuteilbar. Eine verspätete oder doppelte Freigabe lässt eine spätere Belegung bestehen. Gemeinsam genutzte, schreibgeschützte Disk-Objekte und einem anderen Auftrag zugeordnete Vorpuffer behalten ihre Bindung. ([SP-07.02](#sp-07-02) · [SP-07.03](#sp-07-03))
4. **Dauerhafte Datenhaltung.** Laufzeitdatenbank, Ergebnisse, Schätzwerte, Eignung, Versuchshistorie und Bereinigungsstatus gehören auf den Server. Der Runner verwaltet seine verifizierten Basisobjekte, geschützte Daten bis zum Server-ACK und die für sichere Wiederanlieferung, Start-Deduplizierung und Bereinigung nötigen Zustandsdaten. ([SP-02.01](#sp-02-01))
5. **Wiederanlauf.** Nach Absturz, Verbindungsverlust oder abgebrochenem Cleanup gleicht der Runner eigene Startaufträge und Versuchsverzeichnisse mit dem Server ab. Er übernimmt oder beendet identifizierte Restprozesse kontrolliert und stellt unbestätigte Pflichtdaten erneut zu. Erst wenn Prozesse beendet und erforderliche Daten quittiert sind, darf er verwaiste Bereiche bereinigen. Aktive Versuche und fremde Dateien sind geschützt. ([SP-07.04](#sp-07-04))
6. **Cleanup-Fehler sind sichtbare Fehler.** Schlägt die vollständige Rücksetzung fehl, wird dies als eigener Status `cleanup_failed` protokolliert und im Server und in der TUI angezeigt. Der betroffene Worker darf keine weiteren Tests starten, bis eine sichere Wiederherstellung und Überprüfung erfolgt ist; bei fehlendem Isolationsnachweis wird der Host beziehungsweise betroffene Slot als nicht verfügbar markiert. Eine bloß teilweise Bereinigung darf nicht als erfolgreich gelten. ([SP-07.05](#sp-07-05))
7. **Freier Platz vor neuen Starts.** Vor einem neuen Start prüft der Runner den freien Platz auf dem Dateisystem seiner Arbeitsverzeichnisse. Liegt er unter `runner_min_free_disk_space`, bereinigt der Runner zur Löschung freigegebene verwaiste oder unvollständig bereinigte Umgebungen, die älteste zuerst. Nach jeder Löschung prüft er den freien Platz erneut. Bleibt er unter der Schwelle, pausiert der Runner neue Starts und die TUI zeigt den Grund. Laufende Versuche können den verfügbaren Platz weiter nutzen. Aktive Arbeitsbereiche und Daten mit ausstehender Serverbestätigung bleiben geschützt. Scheitert ein Schreibzugriff beim Bereitstellen oder Ausführen tatsächlich an Platzmangel, meldet der Runner den Dateisystemfehler mit Versuchs-ID und Phase. Ein sicherer Neuversuch setzt ausreichend freien Platz voraus. ([SP-07.06](#sp-07-06) · [SP-07.07](#sp-07-07) · [SP-07.08](#sp-07-08))
8. **Messung und Scheduling.** Die Phasenzeiten unterscheiden Testlauf, Ergebnisübertragung und Cleanup. Die für einen neuen Versuch verfügbare Kapazität wird erst nach bestätigter Freigabe der vorherigen Umgebung berücksichtigt. Der Scheduler darf weder einen noch laufenden Test noch einen nicht bereinigten Slot als verfügbar zählen. ([SP-07.03](#sp-07-03) · [SP-10.01](#sp-10-01))

**Ablauf eines Einzelversuchs (Implementierungsleitlinie).** Eine gemeinsame Session meldet die Freigabe ihrer Belegung nach den oben genannten Gruppenregeln.

```text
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

Der Rücksetzungsanspruch ist **technisch nur für vollständig isolierte Schreibzugriffe garantierbar**. ShardPacer muss daher den Testzugriff entsprechend beschränken oder eine echte Rollback-Umgebung einsetzen; ein unisolierter beliebiger Testprozess mit Schreibrechten auf dem Host lässt sich nicht verlässlich allein durch nachträgliches Aufräumen rückgängig machen. ([SP-07.01](#sp-07-01))

## Konfiguration

| Parameter | Funktion | Ausgangswert / Vorgabe |
|---|---|---|
| `batch_priority` | Eigene Priorität des Batches, bei der Einreichung gesetzt und für diesen Auftrag live änderbar | ganze Zahl, Standard **0**. Größere Werte zuerst. Bei gleicher höchster Priorität bleibt der aktive Batch im Fokus, sonst entscheidet die ursprüngliche Eingangsfolge. ([SP-01.02](#sp-01-02) · [SP-01.03](#sp-01-03) · [SP-01.04](#sp-01-04)) |
| `profiling_enabled` | Strukturierte Ablaufspur für Server und Runner | bei Bedarf aktivierbar, erfasst ausschließlich Betriebsmetadaten ([SP-17.07](#sp-17-07)) |
| `profiling_run_id` | Kennung für die Zuordnung der Ablaufspur | je aufgezeichnetem Lauf eindeutig ([SP-17.07](#sp-17-07)) |
| `pytest_plugin_autoload_opt` | Im geprüften Testprofil erforderliche Plugins explizit laden | bei unbekannter Verträglichkeit gelten die Plugin-Einstellungen des Snapshots ([SP-03.10](#sp-03-10)) |
| `cache_aware_assignment_opt` | Erwartete Kosten der Bereitstellung aus dem Disk-Code-Cache bei vergleichbaren Hostlaufzeiten als nachrangiges Auswahlkriterium verwenden | nur mit geeigneten Messwerten, nach Fokus, Eignung und Lernabdeckung ([SP-10.02](#sp-10-02) · [SP-10.03](#sp-10-03)) |
| `learning_excess_timeout` | Toleranz über der gemessenen Referenzlaufzeit, bis ein zu langsamer Lernversuch abgebrochen wird | **30 Minuten** (konfigurierbar) ([SP-09.05](#sp-09-05)) |
| `optimizer_time_budget` | Rechenzeitbudget für lokale Verschiebungen und Tausche im Hintergrund | 10 ms je Hintergrundrunde als Standard, einstellbar. Freie Worker starten sofort aus dem gültigen Plan ([SP-10.04](#sp-10-04)) |
| `transfer_concurrency_limit` | Maximale Zahl gleichzeitig ausstehender Ergebnisübertragungen mit Einzelbestätigung | konfigurierbar, Rückstau bei Erreichen der Grenze ([SP-11.01](#sp-11-01)) |
| `prefetch_enabled` | **Nur SSH-Testblockübertragung** während laufender Tests in einen getrennten Host-RAM-Puffer; Worker-Bereitstellung und Python-Preparation folgen erst nach Freigabe | **ein** (verbindlich unterstützt) ([SP-05](#sp-05)) |
| `prefetch_host_ram_budget` | Maximale Nutzbytes im Vorpuffer eines Hosts für den einen kommenden Block | global konfigurierbar, hostweites RAM-Sicherheitslimit beachten ([SP-05.02](#sp-05-02)) |
| `runner_worker_slots` | Gleichzeitig nutzbare Slots pro Host; gemeinsames Limit für alle Batch- und Versuchstypen | Dauerlimit je Host, während einer exklusiven Kalibrierung zeitweilig der zulässige Kandidat ([SP-02.05](#sp-02-05)) |
| `runner_min_free_disk_space` | Untergrenze freien Speicherplatzes auf dem Dateisystem der Arbeitsverzeichnisse vor neuen Starts | je Runner konfigurierbar, z. B. **10 GB** ([SP-07.06](#sp-07-06)) |
| `calibration_worker_counts` | Bei manueller Kalibrierung zu testende Workerzahlen | vom Benutzer übergebene zulässige Kandidaten, auch oberhalb des aktuellen Dauerlimits ([SP-14.01](#sp-14-01)) |
| `calibration_test_list` | Bei manueller Kalibrierung für jeden Kandidaten identische Testliste | vom Benutzer übergebene Liste ([SP-14.01](#sp-14-01)) |
| `pytest_version_range` | Versionen, die der erste Pytest-Adapter aktiv unterstützt; nicht unterstützte Versionen werden vor dem Start diagnostiziert | **`>=9.0.0,<10.0.0`**, Referenzversion 9.2.0 (02.12.2026) ([SP-03](#sp-03)) |
| `pytest_python_executable` | Python-Interpreter in der reproduzierbaren Testumgebung des jeweiligen Hosts | pro Host/Umgebung zu konfigurieren; **Python >=3.10** ([SP-03.01](#sp-03-01)) |
| `test_block_max_tests` | Maximale Zahl logisch getrennter Pytest-Tests in einem Übertragungsblock | konfigurierbar; Startwert bei Implementierung festzulegen ([SP-04.02](#sp-04-02)) |
| `test_block_max_bytes` | Maximale Größe eines Blocks für die SSH-Übertragung | konfigurierbar, beim Vorladen gilt zusätzlich das RAM-Budget des Hosts ([SP-04.02](#sp-04-02)) |
| `test_block_target_duration` | Zusätzlicher Zeitrichtwert für eine Transportlieferung | optional konfigurierbar. Ohne Vorgabe bemisst der Scheduler den Nachschub aus Restdauer und Zuteilungskosten ([SP-04.02](#sp-04-02) · [SP-10.07](#sp-10-07)) |
| `test_block_shared_pytest_session` | Fortführung einer für den Batch, Snapshot und Umgebungsfingerprint freigegebenen Pytest-Session über Transportblöcke | bei kompatibler Arbeit und früherem erwartetem Abschluss verwenden. Einzelstarts und zwingende gemeinsame Gruppen behalten ihre Freigabegrenzen ([SP-03.08](#sp-03-08) · [SP-01.07](#sp-01-07)) |

Zwei Obergrenzen gelten unabhängig von der Anzahl der Worker-Slots. Ein Host hat höchstens einen kommenden Prefetch-Block. Für den letzten offenen Test eines Batches erlaubt jeder andere geeignete Zielhost höchstens eine zusätzliche Beschleunigungskopie. ([SP-05](#sp-05) · [SP-12](#sp-12))

## Akzeptanzkriterien und Testszenarien

1. Für N geeignete freie Hosts und N aufeinanderfolgende Batches mit derselben nachgewiesenen Test-ID liefert jeder Batch genau einen Erstlauf und sein eigenes Ergebnis. Ohne Kopienvorteil, Fehler oder Zeitabbruch liegen danach N echte Hostmessungen vor. Die Produktabnahme verwendet drei reale Hosts und drei Batches. Ein vierter Batch nutzt die Historie und startet einmal. Der Scheduler-Test spielt denselben Ablauf separat mit fünf simulierten Hosts durch. Bei zwei überlappenden Batches bevorzugen die Erstläufe unterschiedliche geeignete unvermessene Hosts, soweit parallele Ausführung sicher ist.
2. Ein Runner darf reguläre Tests starten, während der Erstlauf eines anderen Tests zur Messung auf einem anderen Runner noch läuft. Die Lernphase blockiert den Batch nicht global.
3. Liegt für einen Test eine gültige Referenzmessung von 120 Minuten vor, bricht der Scheduler den langsamen Lernversuch bei 30 Minuten Toleranz nach 150 Minuten ab, sofern das aktuelle Batch-Ergebnis gesichert oder ein sicherer Ersatzweg verfügbar ist. Ein einziger anderer Test mit gemessenen Laufzeiten von 10 Minuten auf dem Referenzrunner und 20 Minuten auf dem Zielrunner ergibt Faktor 2 und die Schätzung 240 Minuten mit Status `estimated`. Bei einem Faktor von 1 bleibt die Schätzung bei den bereits verstrichenen 150 Minuten. Drei Vergleichstests mit je 10 Sekunden auf dem Referenzrunner und 10, 20 und 90 Sekunden auf dem Zielrunner ergeben aus 1, 2 und 9 den Faktor 4. Liegen für den ersten Test auf dem Zielrunner stattdessen zwei vollständige Läufe mit 8 und 12 Sekunden vor, bleibt sein Beitrag 1 und der Hostfaktor 4. Nach Bestätigung des Abbruchstatus und abgeschlossener Bereinigung wird der Worker frei. Im Gegenfall liegt nur eine historische Referenz vor und dieser Versuch ist die einzige sichere Möglichkeit für das aktuelle Batch-Ergebnis. Er läuft über die Schwelle hinaus weiter.
4. Nach einem zulässigen Abbruch ohne gemeinsamen vollständig gemessenen Vergleichstest bleibt nur die verstrichene Laufzeit als Untergrenze mit Status `incomplete/censored`. Dasselbe gilt, wenn alle Kandidaten lediglich geschätzt, unvollständig, verschiedenen Test-IDs zugeordnet oder wegen einer mittleren Referenzlaufzeit von null nicht teilbar sind.
5. Eine optimierte Zuordnung muss in dem Beispiel A=(8,9), B=(7,100), C=(7,100) Minuten auf zwei Hosts die 14-Minuten-Lösung (A auf Host 2; B und C auf Host 1) finden können, statt alle drei Tests 22 Minuten auf Host 1 laufen zu lassen.
6. Enden viele kurze Tests gleichzeitig, belegt der Scheduler freie geeignete Slots aus der gültigen Ready-Queue. Beim Erreichen des Übertragungslimits wird echter Rückstau sichtbar. Jeder Versuch wird einzeln bestätigt, sobald seine Pflichtdaten dauerhaft gespeichert sind.
7. Geänderte Testlaufzeiten, Worker-Limits oder Warteschlangen aktualisieren den Restplan und die ETA. Bei einem gesunden laufenden Versuch kann eine günstigere Prognose auf einem anderen Host ausschließlich die Regel für den letzten offenen Test auslösen. Ist bei fehlender zulässiger Kapazität keine Restdauer bestimmbar, liefern die Zeitfelder null und die Anzeige nennt den Grund. Nach Rückkehr eines geeigneten Slots und bei vorhandenen Laufzeitdaten erscheinen Uhrzeit und Restdauer wieder.
8. Gemessene, geschätzte und nur teilweise beobachtete Laufzeiten dürfen in Datenbank, API und TUI nicht verwechselt werden. Bei vorgegebener Zeit 14:58 Uhr und prognostizierten 12 Minuten Restdauer zeigt der Monitor sowohl mit einem als auch mit vielen passenden Messwerten „voraussichtlich gegen 15:10 Uhr“ und „noch 12 Minuten“. Es erscheint genau eine Enduhrzeit ohne Spanne. Fehlt bei unbekannter Wartezeit eine ETA, bleiben beide Zeitfelder leer und der Monitor nennt den Wartegrund.
9. Reguläre Versuche, gleichzeitige Messungen verschiedener Testaufträge, Beschleunigungskopien und auslaufende Arbeit zählen gegen die wirklichen Slot- und Ressourcenlimits. Mehrere freie Slots desselben Zielhosts erlauben für den letzten Test dieses Batches insgesamt nur eine Beschleunigungskopie.
10. Mit einer Testliste und Workerzahlen `4, 6, 8` führt die manuelle Kalibrierung jeden Test für jeden Kandidaten vollständig aus, vergleicht die gemessenen Batchdauern und speichert die beste zulässige Workerzahl, ohne reguläre Batch-Workerzahlen automatisch nachzuregeln.
11. Auch auf einem Host mit speicherbasiertem System-Temp liegen die schreibbaren Testpfade auf Disk. Temporärdateien von Python, Pytest und Kindprozessen bleiben im isolierten Arbeitsbereich des Versuchs. Bei ausreichend freiem Platz schreibt ein Test dort erfolgreich eine Datei, die größer als `test_block_max_bytes` ist.
12. Meldet das Dateisystem des Arbeitsbereichs beim Schreiben tatsächlich Platzmangel (`ENOSPC`), erfasst der Runner Versuchs-ID, Phase und Fehler. Er schützt ausstehende Pflichtdaten bis zur Bestätigung und gibt den Slot nach geprüfter Bereinigung frei. Bei einem sicher wiederholbaren Test setzt eine neue Zuteilung ausreichend verfügbaren Platz voraus.
13. Nach Ergebnisbestätigung und Cleanup eines erfolgreichen, fehlgeschlagenen oder abgebrochenen Versuchs sind seine temporären Dateien, Caches, Verzeichnisse und Schreibschichten entfernt. Verifizierte Disk-Snapshots, gezielt freigegebene `.pyc` aus dem Snapshot und geprüfte Python-Umgebungen bleiben für weitere Versuche verfügbar.
14. Ein auf Disk ausgeführter Test, der viele Dateien schreibt, hinterlässt nach Abschluss keinen persistierten Test-Arbeitsbereich; 100 solcher Tests dürfen den Datenträger nicht mit Testresten zunehmend füllen. Der nächste Test sieht keine Dateien der vorherigen Testumgebung.
15. Bei Unterprozess-Resten, Cleanup-Fehler, Runner-Absturz oder Wiederanlauf werden ShardPacer-eigene verwaiste Bereiche sicher erkannt und entfernt. Bei fehlendem Nachweis vollständiger Rücksetzung bleibt der betreffende Worker gesperrt und der Zustand `cleanup_failed` ist sichtbar. Nach bestätigter Freigabe von A wird derselbe Slot B zugeteilt. Eine doppelte Freigabemeldung für A nach Wiederanlauf lässt B belegt und löst keinen weiteren Start aus.
16. Ein Test versucht, außerhalb seiner isolierten Testumgebung eine Host-Datei zu ändern. ShardPacer verhindert den Schreibzugriff oder führt den Test nur in einer nachweisbar rücksetzbaren isolierten Umgebung aus; eine fremde Host-Datei darf durch Cleanup nicht gelöscht werden.
17. Testergebnisse und Laufzeiten sind nach bestätigter zentraler Speicherung auch dann verfügbar, wenn auf dem Runner sämtliche testbezogenen Dateien und temporären Übertragungspuffer entfernt wurden.
18. Ergebnisse, Messwerte, Logs und Pflichtartefakte werden aus dem isolierten Arbeitsbereich mit begrenzten Puffern übertragen. Nach Verbindungsabbruch kann der Runner unbestätigte Daten unter derselben Versuchs-ID erneut liefern. Das Löschen des Arbeitsbereichs setzt das dauerhafte Server-ACK voraus. Nach verlorenem ACK erhält eine inhaltsgleiche Wiederholung die Bestätigung der ursprünglichen Speicherung. Eine abweichende Pflichtdatei unter derselben Versuchs-ID ergibt einen Konflikt. Es gibt dafür kein Erfolgs-ACK. Gespeichertes Ergebnis, Artefakthash und Anzahl der logischen Abschlüsse bleiben gleich.
19. Ein fehlerhaftes Archiv mit Pfadbestandteilen wie `../` oder auf außen liegende Pfade verweisenden Symlinks darf beim Streaming-Entpacken keine Host-Dateien außerhalb der isolierten Testumgebung überschreiben.

20. Auf einem kompatiblen Runner kann ShardPacer mit Pytest 9.x (Mindestversion 9.0.0, Referenzversion 9.2.0) einen einzeln ausgewählten Test ausführen. Eine zu alte Pytest-Version wird vorab verständlich abgelehnt; verwendete Python- und Pytest-Versionen werden gespeichert.
21. Der Rust-Scheduler funktioniert **ohne pytest-xdist**. Ein Test-Repository mit mehreren pytest-Dateien und parametrisierten Tests wird über Collection in einzelne Node-IDs zerlegt und ohne konkurrierenden Python-Verteilungsscheduler ausgeführt.
22. Bei Übertragung einer Testgruppe mit Produktcode und beispielsweise 20 geeigneten Pytest-Tests entsteht ein manifestierter gemeinsamer Transportblock. Der Zielhost empfängt benötigte gemeinsame unveränderliche Dateien nicht 20-mal; trotzdem werden **20 einzelne Testidentitäten, Statusmeldungen und Laufzeitmessungen** erfasst.
23. Ein Fehler innerhalb eines Blocks lässt die Ergebnisse bereits abgeschlossener Tests bestehen. Nach einem Verbindungsabbruch und Neuanschluss liefert der Runner unbestätigte Ergebnisse erneut unter derselben Versuchs-ID. Erst der Abgleich über laufende und abgeschlossene Arbeit kann für einen weiterhin offenen und sicher wiederholbaren Test einen neuen Versuch freigeben.
24. Ein teilbarer Sammelblock überschreitet die konfigurierte Paketgröße. Der Dispatcher bildet kleinere Blöcke, erhält unteilbare Fixture-Verbünde und prüft den Platzbedarf der schreibbaren Arbeitsdateien getrennt von bereits vorhandenen Snapshot-Objekten.
25. Eine Pytest-Gruppe mit gemeinsam benötigter `module`-/`session`-Fixture durchläuft auf demselben Slot den vereinbarten Aufbau und Abbau. Ein erstes Einzel-ACK gibt den Slot noch nicht frei. Erst nach allen Einzelbestätigungen, Gruppenabbau und geprüftem Cleanup kann dort neue Arbeit starten. Unabhängige Tests ohne Freigabe für eine gemeinsame Session laufen separat. Kann ein zwingend unteilbarer Verbund auf dem Runner nicht sicher isoliert werden, meldet der Adapter die fehlende Eignung und startet dort kein Gruppenmitglied. Ein gezielt fehlschlagender Fixture-Abbau erzeugt denselben zugeordneten Fehler wie direkter Pytest und kein vorzeitig bestätigtes Erfolgsergebnis.
26. Die Messdaten unterscheiden nachweisbar **Block-Paketierung, SSH-Streaming, Entpacken, Pytest-Start, Testphasen, Ergebnisübertragung und Bereinigung**. Eine Block-Gesamtdauer ersetzt keine individuelle Testlaufzeit. Bei aktivierter Ablaufspur lassen sich überlappende Phasen an den zugehörigen Kennungen und monotonen lokalen Intervallen nachvollziehen. Fokusereignisse tragen Priorität und Generationen. Der Test prüft die Zeitdifferenz auf der Serveruhr und die Beschränkung auf Betriebsmetadaten.
27. Bei direkter Übertragung für eine neue Worker-Belegung werden Arbeitsdateien aus dem SSH-Strom unmittelbar im isolierten Disk-Bereich bereitgestellt. Beim Vorladen empfängt zuerst der Host-RAM-Puffer den Block. In beiden Fällen belegt die Ablaufspur die Bereitstellung ohne zusätzliche vollständige Paketdatei auf Disk sowie die anschließende Python-Vorbereitung.

28. Während auf einem Host alle Worker Tests ausführen und der Folgeblock eine neue Belegung benötigt, startet ShardPacer den SSH-Prefetch des nächsten Testblocks **nur in den separaten Host-RAM-Puffer**. Kein aktives Worker-Dateisystem wird verändert, und kein Python-Preparation-Code wird ausgeführt. Erst wenn ein Worker vollständig bereinigt und frei ist, wird der Block dort bereitgestellt und Python bereitet die Tests vor. Ein erneuter vollständiger SSH-Transfer ist dann nicht nötig; die Python-Vorbereitungszeit bleibt bestehen.
29. Ist ein Prefetch für eine neue Worker-Belegung abgeschlossen, werden bis zur Freigabe eines passenden Workers **keine Python-Importe, Fixtures oder Test-Setup-Schritte** gestartet. Der Rust-Runner verwaltet ausschließlich die Pufferbytes und das Manifest. Erst nach Materialisierung im Testarbeitsbereich beginnt der Rust-Adapter mit der Vorbereitung in der gebundenen Pytest-Umgebung.
30. Zwei freie Übertragungskanäle oder mehrere belegte Worker eines Hosts können zusammen höchstens einen kommenden Block in Übertragung oder im Vorpuffer haben. Ist der Puffer voll, greift Rückstau.
31. Bei Änderung der Host-Zuordnung oder bei Crash darf ein veralteter, unvollständiger oder falschem Code-Snapshot zugeordneter Block nicht ausgeführt werden. Überflüssige Vorpuffer werden sicher gelöscht und die Änderungen in der ETA berücksichtigt.
32. Zwei Worker eines Hosts lesen denselben verifizierten Snapshot direkt aus dem gemeinsamen Disk-Code-Cache. Beide schreiben in getrennte Disk-Arbeitsbereiche. Die referenzierten Quellen werden hostweit nur einmal bereitgestellt.
33. Sind auf demselben Host mehrere Repositorys und unterschiedliche Revisionen registriert, wird jede ausgewählte Test-Node-ID nachweislich mit ihrer korrekten Produkt-/Testcode-/Konfigurationsversion ausgeführt. Ein vorhandener falscher Snapshot zählt niemals als Cache-Treffer.
34. Fehlt auf dem Datenträger Platz für einen neuen Snapshot, verdrängt der Runner ausschließlich ungenutzte, rekonstruierbare ShardPacer-Objekte aus dem Code-Cache. Reicht der Platz danach weiterhin nicht aus, meldet er Rückstau. Laufende Tests behalten Zugriff auf ihre Version.
35. Nach konkurrierender Bereitstellung derselben Revision sehen beide Worker einen vollständigen, geprüften Snapshot. Nach einem abgebrochenen Transfer akzeptiert der Runner nur Objekte, deren Manifest und Inhaltsprüfung gültig sind.
36. Beim Wiederholen eines Tests verkürzt ein Treffer im persistenten Disk-Code-Cache die Bereitstellung. Über SSH werden anhand des Manifests ausschließlich fehlende Inhaltsobjekte nachgefordert.
37. Nach dem Einzel-ACK entfernt der Runner die Schreibdateien, Overlays und Transportreste des bestätigten Versuchs. In einer freigegebenen gemeinsamen Session bleibt der benötigte Fixture-Zustand bis zum sicheren Gruppenabbau verfügbar. Ein gültiger Vorpuffer für den Folgeblock und aktive schreibgeschützte Snapshots bleiben verwendbar. Bei niedrigem Disk-Freiraum löscht die Cache-Pflege ausschließlich ungenutzte, rekonstruierbare ShardPacer-Objekte. Eine fremde Datei bleibt unverändert.
38. Der Monitor zeigt je Host den freien Platz auf dem Datenträger, die Belegung des Disk-Code-Caches, Treffer und Misses, eingesparte SSH-Bytes, Verdrängungen und gepinnte Versionen. Für Snapshot-Bytecode, SSH-Vorpuffer und temporäre Disk-Arbeitsbereiche sind die jeweils zugehörigen Werte unterscheidbar.
39. Hostweiter Speicherdruck durch Testprozesse und SSH-Vorpuffer bremst weitere Starts. Sinkt der freie Platz während eines laufenden Versuchs unter `runner_min_free_disk_space`, kann der Versuch weiter schreiben. Bleibt der freie Platz nach der Bereinigung unter der Schwelle, warten neue Starts und der Monitor zeigt den Grund.

40. Die regulären Pfade für Standardbibliothek und installierte Pakete der geprüften Umgebung bleiben beim Aktivieren von Snapshot-Bytecode erhalten. Ein bereits importiertes Modul aus dem Snapshot liefert bei passenden Schlüsselwerten einen nachweislich verwendeten Cachetreffer.
41. Zwei Worker importieren nacheinander und parallel dasselbe Test-/Produktmodul mit identischer Snapshot- und Python-/Pytest-Umgebung. Der zweite kann validierten `.pyc`-Bytecode aus demselben Host-Cache nutzen; es entstehen weder beschädigte Concurrent-Write-Artefakte noch unkontrollierte Änderungen an schreibgeschützten Quellen.
42. Eine Änderung am Quelltext oder Wechsel der Python-Implementierung, des Bytecode-/Optimierungstags oder der relevanten Pytest-Assertion-Rewriting-Version führt zu einem Cache-Miss und korrekter Neucompilierung; inkompatibler Bytecode wird niemals ausgeführt.
43. Bei freigegebener Wiederverwendung des Assertion-Rewriting-Bytecodes bleiben Ausgang, Fehlerdetails und Assertion-Introspektion identisch. Bei einer geänderten Rewriting-Konfiguration greift die normale Quellverarbeitung.
44. Nach einem Lauf mit deaktiviertem Bytecode-Schreiben sind weder im schreibgeschützten Snapshot noch in der geprüften Python-Umgebung neue Testdateien entstanden. Für den Versuch temporär erzeugte Daten verschwinden bei der Bereinigung.
45. Während des SSH-Prefetch verwaltet Rust nur Bytes und Manifest. Bei einer neuen Belegung beginnen Snapshot-Prüfung, Veröffentlichung, Python-Imports, Bytecode-Erzeugung, Collection und Fixtures erst nach der Zuteilung eines freien, bereinigten Workers. Bei einer passenden bestehenden Belegung bleiben Folgebytes bis zur bestätigten Übernahme an der sicheren Grenze im Vorpuffer. Die bereits gültige Collection und die laufende Pytest-Session werden dabei weiterverwendet.

46. Der direkte Pytest-Lauf und der ShardPacer-Batch verwenden denselben Snapshot, dieselbe Umgebung und dieselbe Testauswahl mit gemeinsamen Fixtures. Auf den vorgesehenen Runnern stimmen Testidentitäten, Fixture-Semantik und Ausgänge überein. Alle erwarteten Pflichtartefakte sind mit korrektem Inhalt dauerhaft gespeichert. Ein nachfolgender Versuch findet einen bereinigten Arbeitsbereich vor.
47. Der Prüflauf protokolliert auf der Serveruhr den Batcheingang und die dauerhafte Bestätigung des letzten erforderlichen logischen Ergebnisses samt Pflichtartefakten. Die Differenz ergibt die angezeigte Batchdauer. Ein verzögertes Pflichtartefakt verschiebt den Abschluss. Ein später beendeter Lernversuch und die letzte Slotfreigabe erhalten eigene Zeitstempel. Eine unvollständige Messung bleibt als solche erkennbar.
48. Im isolierten Einzelprozess und in einer kompatiblen gemeinsamen Pytest-Sitzung stimmen die erwarteten Plugins, Fixtures, Node-IDs und Ergebnisse mit der Referenzausführung derselben Auswahl überein. Bei deaktiviertem Autoload sind die benötigten Plugins explizit geladen. Erfordert ein Test Isolation, lehnt ShardPacer die gemeinsame Sitzung für ihn ab.
49. Nach `prefetch_buffered` zeigt die Ablaufspur die Zuteilung eines freien Workers, dann die Rust-seitige Snapshot-Bereitstellung und anschließend Python-Preparation. Ein zwischenzeitlicher Fokuswechsel kann den gepufferten Auftrag vor seiner Verwendung verwerfen.
50. Bei vielen kurzen Tests auf mehreren Hosts bleiben die Lernprioritäten und die Zuordnung aller Ergebnisse korrekt, während der Scheduler freie Worker nachbelegt. Ohne Vorgabe gilt `optimizer_time_budget` von 10 ms. Im zweiten Lauf stellt der Betreiber 100 ms ein. Unter anhaltender Sucharbeit prüft eine kontrollierte Uhr beide Fristen und den vorzeitigen Abschluss bei erschöpfter Suche. Während der Hintergrundsuche startet ein freier geeigneter Worker sofort zulässige Arbeit aus dem gültigen Plan. Die Suche darf einen inzwischen überholten Planstand nicht übernehmen.
51. Ein Wechsel zwischen zwei Python-Umgebungen und zurück verwendet den passenden Fingerprint für Interpreter, ABI, Plattform, Wheels und Plugins. Eine intakte passende Umgebung wird ohne erneute Installation benutzt. Geänderte Quellen und beschädigter Snapshot-Bytecode führen zum Miss.
52. Ein Batch verarbeitet große Pflichtartefakte bei verzögerter Verbindung. Während ein Upload aussteht, kann der Server ein anderes vollständiges Ergebnis dauerhaft bestätigen. Nach SSH-Abbruch und Server-Neustart lässt sich die unterbrochene Lieferung fortsetzen oder erneut zustellen. Bis zur dauerhaften Bestätigung bleiben Arbeitsdaten geschützt und der Batch offen. Jedes Ergebnis und jedes Pflichtartefakt ist am Ende genau einmal richtig zugeordnet.
53. Bleibt ein Pflichtartefakt von Versuch A aus, darf der Server Versuch B mit vollständigen Pflichtdaten bereits dauerhaft bestätigen. Der Slot von A und seine Daten bleiben geschützt. Nach Wiederanlieferung erhält A sein eigenes ACK.

54. **Ein aktiver Testaufruf.** Zwei Batches A und B verwenden denselben Snapshot. Ein dritter Batch C kommt aus einem anderen Repository. Solange B noch startbare Pflichtarbeit außerhalb der Endphase hat, erhält bei A=0, B=10 und C=5 nur B neue reguläre Tests, Lernversuche und zulässige Kopien. In der Endphase von B darf C freie geeignete Slots übernehmen. Nach dem Abschluss von B hat C den Fokus. A behält seine Priorität 0.
55. **Gleichstand und Reihenfolge.** Für einen Batch ohne explizite Anfangspriorität ist 0 gespeichert. Bei gleicher höchster Priorität bleibt der aktive Batch im Fokus. Gehört der aktive Batch nicht zu den höchstpriorisierten offenen Aufträgen oder ist keiner aktiv, entscheidet deren ursprüngliche serverseitige Eingangsfolge. Das gilt auch bei unterschiedlichen Repositories.
56. **Priorität live erhöhen und senken.** A läuft mit Priorität 0. B und C mit derselben Codequelle warten ebenfalls bei 0. Der Bediener erhöht B anhand seiner ID auf 10. Die nächsten freien geeigneten Slots erhalten B. Nach der Absenkung von B auf −1 übernimmt A wieder. A und C behalten 0. Laufende Versuche behalten Ergebnisse und Cleanup-Verpflichtungen. Nach Dienstneustart sind alle drei zuletzt bestätigten Prioritäten abrufbar.
57. **Unterbrochenen Batch fortsetzen.** Nach der Rückkehr des Fokus zu A plant der Server nur dessen noch erforderliche Versuche. Bereits bestätigte Ergebnisse und Messdaten bleiben erhalten. Bei gleicher Priorität behält A seine frühere Eingangsfolge gegenüber C.
58. **Veraltete Pläne und Blöcke:** Ein alter Ready-Queue-Eintrag, eine Reservierung oder ein bereits vorab übertragener Block darf nach einem Fokuswechsel keine neue Arbeit des alten Batches starten. Parallel eintreffende Prioritätsänderungen und Startfreigaben werden mit eindeutiger Reihenfolge und Plan-/Fokusbindung behandelt. Nur nachweislich bereits begonnene, unteilbare Gruppen laufen bis zur sicheren Grenze aus.
59. **Erneut optimieren statt starr abarbeiten:** Während eines Batches ändern sich gemessene Hostlaufzeiten, ein Slot wird frei oder ein Host-Limit wird angepasst. Bei der nächsten Zuteilung verwendet der Scheduler den aktuellen Restplan, verteilt noch nicht begonnene Tests bei Bedarf neu und aktualisiert seine Prognosen. Ein alter Gesamtplan darf nicht ungeprüft weiter abgearbeitet werden.
60. **Auslastung und ausgewogene Endzeiten:** Auf unterschiedlich schnellen Hosts mit ausreichend unabhängigen geeigneten Tests vermeidet der Scheduler unnötigen Leerlauf und gleicht prognostizierte Restlasten anhand der Laufzeiten aus. Gleiche Testanzahlen, künstliches Warten oder nutzlose Kopien gelten nicht als Nachweis. In einer kontrollierten Gegenprobe haben zwei teilbare Restmengen dieselbe Testzahl und dieselben Transportgrenzen. Die Laufzeitdaten und Nachforderungskosten sind so gewählt, dass mehrere kurze Tests in den günstigen Zeitrahmen passen und ein langer ihn ausschöpft. Eine Nachforderung umfasst bei den kurzen Tests mehr Tests als bei den langen. Bei den langen Tests übernimmt der zweite freie Slot bereits Arbeit, während der erste noch läuft. Für voneinander unabhängige Tests desselben Moduls werden außerdem zwei Prognosen verglichen. Überwiegt die eingesparte Collection-Zeit, ist die gemeinsame Zuordnung zulässig. Erzielt die Verteilung auf zwei Slots einen früheren Batchabschluss, müssen beide Slots Arbeit erhalten.
61. **Begrenzte Arbeit und Blockaden:** Ist der vorrangige Batch vor seiner Endphase blockiert oder fehlen die erforderlichen Ressourcen, wird der Leerlauf-/Blockadegrund angezeigt. Die Warteschlange bleibt bis zur Aufhebung der Blockade, einer Prioritätsänderung oder dem nachgewiesenen Eintritt in die Endphase geordnet. Das Slotlimit gilt über alle Batches. Ein Bediener kann den Fokus über die Batch-Prioritäten ändern.
62. **Lernen, Cache und Ergebnisübernahme erhalten:** Wartender Lernbedarf oder ein warmer Cache eines anderen Batches überstimmt den Fokus nicht. Bereits laufende alte Lernversuche und Rücktransfers bleiben korrekt zugeordnet; fehlende Ergebnisbestätigung oder Cleanup gibt keinen Slot frei. Ein Fokuswechsel löscht keine gültigen Code-Cache-Inhalte oder serverseitigen Nachweise.
63. **Bedienung und Messnachweis.** CLI, API und Monitor zeigen Batch-Prioritäten und bei zugelassenen offenen Aufrufen den vorrangigen Batch und gegebenenfalls bereits laufende Nachfolger. Ist der letzte Batch beendet, melden alle drei einen leeren Fokus, auch wenn noch ein Slot aufräumt. Bei einem Fokuswechsel bleiben zurückgestellte Aufrufe und auslaufende Arbeit erkennbar. Die zur Laufzeit bedienbare Prioritätsänderung ist gespeichert und nachvollziehbar. Phasenmessungen binden Batch-ID, Batch-Priorität und Plan-/Fokusgeneration. Die tatsächliche Bearbeitungszeit des Nachfolgers beginnt mit seiner ersten Arbeit, auch vor Abschluss des vorrangigen Batches.

64. **Kopie nur am tatsächlichen Batch-Ende.** Sind noch zwei logische Testergebnisse offen, startet keine Beschleunigungskopie. Sobald nur noch der auf A laufende letzte Test fehlt, darf ein geeigneter, freier und voraussichtlich früher fertiger Host eine Kopie starten. Wartet der Server allein auf Pflichtartefakte oder Cleanup, entsteht keine neue Ausführung.
65. **Eine Kopie je anderem Host.** A führt das Original aus. B und C haben je vier freie Slots. Bei erfüllten Bedingungen können B und C gleichzeitig je eine Kopie starten. Weitere freie Slots auf A, B oder C erhalten keine zusätzliche Ausführung dieses Tests. Insgesamt laufen in diesem Beispiel höchstens drei ergebnisliefernde Versuche, und der Batch zählt genau einen Abschluss.
66. **Grenze bei Rennen und Wiederanlauf.** Zwei zeitgleiche Freimeldungen auf B, ein zweiter SSH-Zugang desselben Hosts, Wiederzustellung der Startnachricht und ein Neustart des Servers oder Runners führen zusammen zu höchstens einem tatsächlich gestarteten Kopienversuch auf B. Ein zurückgekehrter Batch erhält für B kein zweites Kopienrecht.
67. **Eignung und erwartete Zeitersparnis.** Eine ausgeschlossene Hostbindung, fehlende Parallelfreigabe, ein einzeln nicht reproduzierbarer Fixture-Zustand, belegte Slots oder eine ungünstige Ziel-ETA verhindern den Kopienstart. Ein langsames gesundes Original läuft weiter. Ein nachgewiesener Infrastrukturfehler kann einen sicheren regulären Neuversuch erlauben.
68. **Gleichzeitige Ergebnisse.** Treffen Original und Kopien fast gleichzeitig ein, übernimmt der Server das erste verwertbare, einschließlich Pflichtartefakten dauerhaft gespeicherte Ergebnis genau einmal. Auch ein gültig festgestellter Testfehler zählt. Ein späterer abweichender Ausgang ist samt Versuch sichtbar. Ein verlorenes ACK erzeugt weder einen zweiten logischen Abschluss noch einen weiteren Kopienstart.
69. **Fokus und Lernabdeckung.** Wechselt die Rangfolge nach Reservierung, aber vor Ausführungsbeginn, darf die veraltete Kopie nicht starten. Eine frühere Messung eines anderen Batches ersetzt kein Pflichtresultat im aktuellen Batch. Auch bei mehreren freien Hosts entsteht kein Zusatzversuch allein zur Messung. Tatsächlich vorteilhafte Endkopien und erforderliche Fehlerwiederholungen führen ihren jeweiligen Auslöser mit.

70. **Ein vollständiger CLI-Lauf.** Ein Skript startet den Dienst ohne TTY, registriert einen SSH-Runner, prüft die Verbindung und reicht einen Batch ein. Ein zweiter Client findet dieselbe Batch-ID, fragt Status und Versuche ab, wartet auf den Abschluss und lädt ein Pflichtartefakt bytegleich herunter. Nach geordnetem Serverneustart sind das Ergebnis und seine Zuordnung weiter abrufbar.
71. **Große Testlisten.** Zwei Aufrufe mit je 30.000 unterschiedlichen Node-IDs werden am selben Steuerungshost eingereicht, einer aus einer Datei und einer über Standardeingabe. Beide erhalten eigene Batch-IDs. Die per CLI zurückgelesenen Testauswahlen stimmen einschließlich parametrisierter IDs mit Leerzeichen mit der jeweiligen Eingabe überein. Beide Listen bleiben auch dann ihrer jeweiligen Batch-ID zugeordnet, wenn der zweite Auftrag bereits in der Endphase des ersten beginnt.
72. **Wiederholung nach Verbindungsabbruch.** Ein vorzeitig abgebrochener Upload hinterlässt keinen startbaren Teilbatch. Geht nach vollständiger Annahme die Antwort verloren, liefert die Wiederholung mit derselben Request-ID genau die ursprüngliche Batch-ID. Zwei gleichzeitige identische Einreichungen mit demselben Schlüssel erzeugen nur einen Batch. Nach einem Wechsel des ursprünglich angegebenen Branches verweist eine identische Wiederholung weiterhin auf den zuerst gebundenen Snapshot. Nach einer Live-Änderung der Batch-Priorität gibt eine identische Wiederholung die alte Batch-ID zurück und erhält den aktuellen Wert. Eine abweichende Einreichpriorität oder eine geänderte Auswahl unter demselben Schlüssel liefert Exitcode 2 und lässt den angenommenen Batch unverändert. Ein unabhängiger Aufruf mit neuer Request-ID erhält seine eigene Batch-ID. Eine vollständig übertragene leere Liste und ein erfolgreich aufgelöstes `--all` mit null Tests werden jeweils mit Exitcode 2 ohne startbaren Batch abgewiesen.
73. **Betrieb aus Skripten.** Ein Skript setzt die Priorität eines offenen Batches per `batch set-priority`. Monitor und zweiter CLI-Client zeigen den bestätigten Wert für genau diese Batch-ID. Eine Änderung der Runner-Slots ist dort ebenfalls sichtbar. Die manuell gestartete Kalibrierung liefert je Workerzahl ein abfragbares Ergebnis. Eine ungültige Konfigurationsänderung lässt den bisherigen Wert bestehen. Ein Skript fordert eine Nachmessung an und sieht die Vormerkung bis zum nächsten erforderlichen Erstlauf. Es bricht eine laufende Kalibrierung anhand ihrer ID ab und liest den Endstatus und das erhaltene Dauerlimit über einen zweiten Client.
74. **CI-Ergebnisse und Abbruch.** Ein Skript liest die JSON-Ausgabe und unterscheidet anhand der dokumentierten Exitcodes erfolgreiche Tests, Testfehler, ungültige Eingaben, Infrastrukturfehler und expliziten Batch-Abbruch. Nach Unterbrechen von `batch wait` läuft der Batch weiter. Ein ausdrücklich abgebrochener Batch schützt ausstehende Pflichtdaten bis zur Serverbestätigung. Treffen Abbruch und letztes Pflichtresultat in beiden Reihenfolgen ein, behalten erneutes Warten und Serverneustart den zuerst festgeschriebenen Ausgang bei. Ein vorübergehend blockierter Batch bleibt offen. Bei endgültigem Infrastrukturfehler ohne sichere Fortsetzung endet das Warten mit 3, auch wenn ein Test nie gestartet wurde. Nachgelieferte Versuchsdaten bleiben abrufbar, die ausgegebene Entscheidung bleibt bestehen.
75. **SSH-Identität und Runner-Betrieb.** Ein registrierter Runner akzeptiert eine unbeaufsichtigte Anmeldung mit dem freigegebenen Schlüssel. Bei abweichendem Hostschlüssel, Passwortpflicht oder interaktiver Rückfrage kommt keine Arbeitsübertragung zustande. Zwei weitere Übertragungen zum selben Runner verwenden die authentifizierte Verbindung wieder. Der über SSH als Runner registrierte Steuerungshost durchläuft dieselben Slot- und Bereinigungsprüfungen.
76. **SQLite 3 auf dem Steuerungshost.** Ein Versuch mit Ergebnis, Artefaktzuordnung, Bestätigung und Laufzeit wird über den Steuerungsserver gespeichert. Die lokale Datenbank ist als SQLite-3-Datenbank lesbar. Ein Dienstabbruch vor dem Commit hinterlässt keine Teilzuordnung. Nach einem Commit vor Auslieferung des ACK liefert die Dienstabfrage nach Neustart dieselben IDs und Laufzeiten, die identische Wiederanlieferung dieselbe Bestätigung.
77. **Nutzbarer Disk-Platz ohne Anwendungsquote.** Auf einem Testdateisystem mit ausreichendem Platz kann ein Versuch sein Arbeitsverzeichnis vergrößern und der Runner weitere geprüfte Objekte im gemeinsamen Cache veröffentlichen. Es greift keine ShardPacer-Größenobergrenze. In einem getrennten Lauf mit 10 GB eingestelltem Mindestfreiraum pausiert ein neuer Start beim Unterschreiten der Schwelle, während aktive Bereiche geschützt bleiben.
78. **Vergleichbarkeit nach Änderungen.** Zwei Batches mit derselben nachgewiesenen Test-ID können auf ihre gemeinsame Messhistorie zugreifen. Ändert sich der eingereichte Code, beginnt die neue Test-ID ohne Hostabdeckung. Bei geändertem Runner oder geänderter Umgebung entsteht eine getrennte Messreihe. Erheblich unterschiedlich schnelle Slots bleiben anhand ihrer Leistungsidentität unterscheidbar.
79. **Planungswerte für den Startpfad.** Bei gefüllter Laufzeithistorie lassen sich die für den aktuellen Plan verwendeten Test-Host-Schätzungen im Speicher des Rust-Schedulers beobachten. Ein freier Slot kann anhand des gültigen Plans bedient werden, ohne auf eine noch laufende lokale Planverbesserung warten zu müssen.

80. A hat Priorität 10, B Priorität 5 und C Priorität 0. Die letzten zwei Tests von A laufen auf H1 und H2. Auf dem freien, bereinigten H3 startet B schon vor der letzten dauerhaften Pflichtbestätigung von A. B darf vor A enden, beide Aufträge behalten ihre Ergebnisse und Endzustände. Eine laufende Bereinigung auf H3 verschiebt den Start bis zur Freigabe. Wird C vor der Freigabe höher als B priorisiert, startet C. Wird erneut Pflichtarbeit für A startbar, greift deren Vorrang ab der nächsten freien Ressource.

81. **Testidentität bei gleichem und geändertem Code.** Zwei getrennte Batches aus derselben Codequelle und zwei Checkout-Verzeichnissen führen denselben parametrisierten Test mit bytegleichem Codestand aus. Die Batch-IDs und Ergebnisse sind getrennt. Test-ID und Messhistorie stimmen überein. Bei unveränderter Node-ID werden anschließend einzeln der Testcode, eine Fixture, der Produktcode und eine andere mitgelieferte Codedatei geändert. Jeder geänderte Codestand erhält eine eigene Test-ID und beginnt ohne übernommenen Hostmesswert. Im ursprünglichen Stand liefern zwei unterschiedliche Parameterwerte trotz gleicher Anzeige verschiedene IDs. Bei nicht eindeutig serialisierbaren Parametern oder widersprüchlichem Identitätsnachweis werden keine Messhistorien zusammengeführt. Bei einem Wechsel des Runner- oder Python-Umgebungsfingerprints bleibt der Test mit identischem Code erkennbar, die Messreihen für die betroffenen Laufbedingungen bleiben getrennt.

82. **Runner im laufenden Batch zuschalten.** Der Testtreiber reicht einen Batch mit zwei unabhängigen Tests T1 und T2 ein. H1 ist der einzige registrierte Runner und hat einen Slot. T1 belegt ihn und wartet auf die Freigabe des Testtreibers. T2 ist startbereit. Während T1 läuft, registriert der Testtreiber H2 mit `shardpacer runner add H2 --ssh ZIEL --slots 1`. Nach erfolgreicher SSH-Anmeldung und Hostschlüsselprüfung muss T2 auf H2 starten, bevor der Testtreiber T1 freigibt. Die Versuchshistorie zeigt für T1 auf H1 und T2 auf H2 dieselbe Batch-ID und jeweils genau einen Start. Beide Pflichtresultate werden bestätigt. Der Steuerungsserver läuft dabei durchgehend ohne Neustart. In einer zweiten Ausführung mit abweichendem SSH-Hostschlüssel erhält H2 keine Startfreigabe. T1 läuft auf H1 weiter.

83. **Pytest-Repository ohne Anpassungen ausführen.** Ein unveränderter Checkout enthält gewöhnliche Pytest-Tests, eine parametrisierte Auswahl, eine vorhandene conftest.py und ein vom Repository benötigtes Plugin. Ein einfacher zweiter Checkout enthält nur ein Testmodul. Auf beiden vergleicht der Testtreiber den regulären Pytest-Aufruf mit `shardpacer batch submit --all` bei identischem Snapshot und gleicher Umgebung, jeweils an der unterstützten Pytest-Untergrenze und mit der Referenzversion. Die gesammelten Node-IDs, Einzelergebnisse einschließlich eines absichtlich fehlschlagenden Tests im ersten Checkout und der Batch-Ausgang entsprechen der Referenz. Vor und nach dem Auftrag stimmen die Eingabedateien byteweise überein. Kein Checkout enthält ShardPacer-Dateien, zusätzliche Marker oder Adapter-Hooks.

84. **Vorgegebene Gruppen und unabhängige Tests im selben Batch.** Eine unveränderte Suite enthält A, B, C und D. Der Testtreiber reicht alle vier Tests ein und gibt über die CLI die Gruppen B/A und B/D an. A, B und D erscheinen jeweils einmal in derselben Pytest-Session auf demselben Runner, mit identischer Prozesskennung, einmaligem Aufbau und Abbau der gemeinsamen Session-Fixture und derselben Reihenfolge wie im Referenzlauf. C läuft bei zwei freien geeigneten Hosts parallel auf dem anderen Runner. Auch bei einer Transportblockgrenze von einem Test bleibt die gemeinsame Session erhalten. Der Lauf über die externe Gruppendatei ergibt dieselbe Gruppierung und dieselben Einzelresultate. Ein zweiter Batch ohne Vorgabe erbt die Gruppierung des ersten nicht.

85. **Standardverteilung und begründete gemeinsame Ausführung.** Mit leerer Laufzeitdatenbank, ohne Gruppenoption und ohne ShardPacer-Metadaten führt der Testtreiber zwei unabhängige, startbereite Tests mit zwei geeigneten Hosts zu je einem freien Slot aus. Bei einem früheren Abschluss durch parallele Belegung überlappen sich die Versuche auf beiden Hosts. In einem zweiten unveränderten Checkout stellt ein reguläres Pytest-Plugin einen für die ganze Auswahl benötigten veränderlichen Sitzungszustand her. Dem Adapter ist diese Eigenschaft bekannt. Er meldet den konkreten Grund und führt die ursprüngliche Auswahl in einer Session aus. Reihenfolge laut Plugin, bis zum Gruppenende benötigte Schreibdaten, Fixture-Abbau und Einzelergebnisse entsprechen dem direkten Pytest-Aufruf. Nach den Einzelbestätigungen und dem Gruppenabbau ist der gemeinsame Schreibbereich bereinigt.

86. **Gruppenvorgaben vollständig und wiederholbar einreichen.** Eine Node-ID mit Leerzeichen, Komma und Parameterklammern erreicht die Gruppe über beide Eingabeformen unverändert. Ein unbekanntes oder außerhalb der Auswahl liegendes Mitglied, eine leere Gruppenvorgabe und eine unvollständige JSON-Datei führen zu Exitcode 2 ohne startbaren Teilbatch. Eine Wiederholung mit derselben Request-ID, Auswahl und gleichwertigen Gruppen über CLI oder Datei liefert dieselbe Batch-ID, auch nach Dienstneustart. Bei geänderten Gruppen liefert dieselbe Request-ID Exitcode 2. Der ursprüngliche Batch behält seine Gruppen.
87. Der Rust-Server sendet die Startfreigabe an den in Rust implementierten Pytest-Adapter. Dieser meldet den Abschluss eines echten Pytest-Versuchs zurück und verarbeitet das ACK des Servers. Die drei Nachrichten verwenden UTF-8-JSON der Version 1 mit genau einer Nachricht pro Zeile. Der Test liefert eine Nachricht in zwei Teilstücken und liefert mehrere Zeilen in einem Lesevorgang. Eine beim Verbindungsabbruch unvollständige Nachricht verändert den Zustand nicht. Eine unbekannte Version meldet einen Protokollfehler. Bricht die Verbindung nach dem dauerhaften Speichern und vor Empfang der Bestätigung ab, erhält die erneute Zustellung mit denselben Kennungen dieselbe Bestätigung. Ergebnis und Pflichtartefakte bleiben genau einmal zugeordnet.
88. **Eine Sitzung über drei Transportblöcke.** Auf einem geeigneten Slot erhält ein Batch zwölf kompatible unabhängige Tests desselben Moduls in drei Transportblöcken zu je vier. Die beiden Folgeblöcke werden nacheinander während der laufenden Sitzung angeboten. Ein Vergleichslauf startet Pytest einmal pro Block. Mit aktivierter Fortführung weist die Spur für alle drei Blöcke dieselbe Belegungs- und Sitzungskennung, genau einen Pytest-Start und vor jedem der zwölf Setups eine aktuelle Serverfreigabe nach. Node-IDs, Fixture-Lebensdauer, Subtests, Ausgänge und Pflichtartefakte stimmen mit einem normalen Pytest-Aufruf derselben Auswahl überein. Versuchseigene Schreibdaten sind zwischen unabhängigen Tests isoliert. Für beide Varianten werden Prozessstarts und die Zeit bis zum letzten dauerhaften Einzel-ACK erfasst. Ein zweiter Batch mit demselben Snapshot erhält nach allen ACKs und geprüftem Cleanup eine neue Sitzung.
89. **Nachforderung und Live-Priorität.** Ein kontrollierter Vergleich verwendet denselben Batch, dieselben Referenzzeiten und zwei geeignete Runner. Nach dem Start wird ein Runner gebremst. Auf ihm läuft ein Versuch, weitere unabhängige Tests sind dort bereits vorgemerkt. Der freie Runner fordert nach und startet mindestens einen dieser noch nicht begonnenen Tests. Der Quellrunner kann ihn mit der alten Zuteilung nicht mehr starten. Die Spur zeigt je Test genau einen regulären Start, den Verbleib des laufenden Versuchs auf seinem Slot und ein früheres letztes dauerhaftes Pflicht-ACK als bei eingefrorener Vorverteilung unter derselben Bremsung. In einem zweiten Durchlauf wird ein auf diesem Slot startbereiter anderer Batch vor der nächsten Startfreigabe höher priorisiert, während ein vorgegebener Verbund läuft. Der Verbund bleibt in Reihenfolge und Prozess zusammen. An der nächsten sicheren Grenze endet die alte Sitzung, der höher priorisierte Batch erhält nach bestätigter Slotfreigabe den nächsten Start in einer frischen Sitzung. Ein bereits vorgemerkter unabhängiger Test des alten Batches startet erst nach erneuter gültiger Freigabe.
90. **Vorrang einer zulässigen Endkopie vor dem Nachfolger.** A hat genau einen noch laufenden Test, B einen startbereiten Test. Auf einem zweiten geeigneten Host erhält eine zulässige Endkopie mit früherer prognostizierter Pflichtbestätigung den Slot vor B. In zwei unabhängigen Gegenproben ist das Kopienrecht auf dem Host schon verbraucht oder die Kopie würde später fertig. In beiden Fällen beginnt B auf dem freien Host. Die Vergabe bleibt bei zwei zeitgleichen Slotmeldungen und Wiederanlauf eindeutig.
91. **Endphase einer tatsächlich gestarteten Pflichtgruppe.** A besteht nur noch aus dem unteilbaren Verbund A1, A2, A3 auf H1. Ein Haltepunkt in A1 belegt, dass A2 und A3 noch nicht begonnen haben. Nach Start des Verbunds beginnt B auf dem freien H2 vor Freigabe von A1. Die drei Mitglieder bleiben im selben Prozess. In der Gegenprobe ist die Gruppe nur reserviert und vorgeladen, A ist vor Gruppenstart blockiert. H2 beginnt B erst nach tatsächlichem Start der Gruppe oder einer geänderten Rangfolge.
92. **Dauerhaftes ACK für Abbruch und Infrastrukturfehler.** Der echte Adapter meldet den kontrollierten Abbruch eines gestarteten Versuchs. Für das weiterhin benötigte Ergebnis lässt der Adapter einen Ersatzversuch zu. Nach dauerhafter Speicherung seines Status geht das erste ACK verloren. Der Runner liefert denselben Status mit derselben Versuchs-ID erneut. Nach Neustart bestätigt der Server denselben Inhalt erneut. Genau ein dauerhafter Versuchsabschluss ist gespeichert. Nach geprüftem Cleanup ist der Slot frei. Der logische Test steht bis zum verwertbaren Ersatzresultat aus. Dieselbe Prüfung mit bestätigtem Infrastrukturfehler liefert ein Fehler-ACK. Fehlt ein für den jeweiligen Status verpflichtender Nachweis, bleibt das ACK bis zur vollständigen Lieferung aus.
93. **Collection-Fehler vor Batchannahme.** Bei batch submit --all sammelt Pytest zunächst ein gültiges Modul ein und scheitert anschließend beim Laden eines zweiten Moduls oder seiner conftest.py. Die JSON-Diagnose nennt collection_error, Collection-ID, Snapshot, betroffenen Pfad und ursprüngliche Pytest-Diagnose. Der Einreichaufruf endet mit 2. Es gibt keine erfundene Test- oder Versuchs-ID, keinen startbaren Batch, keine Teststarts und keine belegte Request-ID. Ein Fehler vor der ersten Node-ID hat dieselbe Wirkung. Ein korrigierter Stand lässt sich danach mit dem zuvor ungebundenen Schlüssel einreichen.
94. **Gesamte Auswahl in einem Pytest-Aufruf.** In einem unveränderten Pytest-Checkout erzeugt ein Test einen Datensatz für einen späteren Test in einer externen Testdatenbank. Der Bediener reicht die Sammlung mit --single-session ein. Auch bei zwei freien Hosts und mehreren Transportblöcken laufen alle Mitglieder in genau einem Pytest-Prozess auf einem Host in Referenzreihenfolge. Ausgänge, Fixture-Abbau und Einzelergebnisse entsprechen direktem Pytest. Der Fall wiederholt die Prüfung mit --all, --test und --tests-from. Dieselbe Request-ID mit derselben Option liefert denselben Batch, eine geänderte Option ergibt Exitcode 2. Ein anderer Batch mit unabhängigen Tests verwendet ohne die Option die Standardverteilung.
95. **Runner während Session und Rückübertragung abmelden.** H1 hält eine offene Pytest-Session mit einem noch vorgemerkten unabhängigen Test. Der Bediener meldet H1 mit runner remove ab. Ein begonnener Test oder unteilbarer Verbund erreicht seine sichere Grenze, der vorgemerkte unabhängige Test startet auf H2. Zwischen Upload und ACK unterbricht der Treiber die Verbindung und startet den Steuerungsdienst neu. H1 darf unter seinen alten Kennungen nachliefern und aufräumen. Ein zweites remove ist idempotent. Der Status wechselt erst nach allen Einzel-ACKs und geprüftem Cleanup von draining auf abgemeldet. Keine spätere Freigabe oder Wiederverbindung löst auf H1 einen weiteren Start aus. Eine Gegenprobe hält die Antwort auf eine zuvor versandte Freigabe zurück. Der Host bleibt beim Abgleich in draining. Eine vor der Wiederverbindung nachweislich unbenutzte und gesperrte Freigabe löst auch bei verspäteter Zustellung keinen Start aus.
96. **Ausgesetzter Lernvorrang und ausdrückliche Nachmessung.** Ein erforderlicher Lernversuch auf H2 überschreitet mit sicherem Ersatzweg die Zeitschwelle. Nach bestätigtem Abbruch und Neustart wird bei erneutem identischen Batch ein freier noch ungemessener H3 vor H2 gewählt. Sind H1 und H3 bereits vermessen und schneller, erhält H2 keinen automatischen Lernvorrang. Ist allein H2 frei und geeignet, bleibt ein regulärer Start möglich. In unabhängigen Gegenproben mit demselben Ausgangsstand gilt Folgendes. Mit neuer Leistungsidentität wird H2 neu bewertet. Eine ausdrückliche Nachmessung für denselben Stand erzeugt bis zur nächsten passenden Einreichung null Starts und verbraucht die Freigabe bei genau einem erforderlichen Erstlauf. Geschätzte und unvollständige Werte bleiben getrennt von echten Messungen.
97. **Hostreservierung, Kandidatenlimit und Abbruch der Kalibrierung.** Das Dauerlimit von H1 beträgt vier. Bei der Kalibrieranforderung läuft dort noch reguläre Arbeit. Weitere reguläre Starts auf H1 warten während der Reservierung. Die Reihe beginnt erst, wenn der bereits belegte Slot nach Upload und Cleanup frei ist. Im reservierten Lauf sind nacheinander vier, sechs und acht zulässige Worker wirksam. Die Gesamtzeiten umfassen dieselbe vollständige Auswahl bis zum letzten Pflicht-ACK. H2 führt währenddessen reguläre Batches aus. Beim Abbruch während des Acht-Worker-Laufs, auch mit Dienstneustart, bleibt das Dauerlimit vier und die Reservierung endet erst nach dem Auslaufen. Eine zweite, erfolgreiche Reihe übernimmt genau einmal den gültigen Gewinner. Eine konkurrierende Änderung des Dauerlimits oder eine zweite Reihe für H1 überschreibt den laufenden Versuch nicht. Während der Reservierung ergeben set-slots und ein zweiter calibration run jeweils Exitcode 2 sowie die erste Kalibrier-ID. Direkt nach der Freigabe lässt sich das Dauerlimit erfolgreich ändern. Bei zwei identischen Gewinnerzeiten übernimmt die Reihe die kleinere Workerzahl, bei ausschließlich ungültigen Kandidaten das bisherige Dauerlimit.
98. **V1 mit Pytest auf Linux abnehmen.** Ein Linux-Steuerungshost nimmt über die reguläre CLI einen Batch für einen Linux-Runner an. Das unveränderte Beispielrepository enthält Python-Tests und zusätzliche C-Quelldateien. Der Batch benötigt keine ShardPacer-Datei und keine Adapteroption. Auswahl und Ausgänge stimmen mit dem direkten Pytest-Lauf auf demselben Stand überein. Die V1-Auslieferung führt genau einen produktiv verfügbaren Testadapter, die Rust-Anbindung an Pytest. Ordne im Releasepaket die ShardPacer-eigene Steuerung, die Adapterlogik und die Pytest-Hook-Anbindung ihren Rust-Quellen zu. Prüfe dabei auch beim Start erzeugten Hilfscode. Starte die unveränderten Tests mit deren regulären Plugins und Fixtures und vergleiche die gemeldeten Phasen und Ausgänge mit direktem Pytest. Ein Befund von eigenem, als Python-Code ausgeliefertem oder beim Start erzeugtem ShardPacer-Produktcode lässt diese Abnahme scheitern.
99. **Adaptergrenze mit frameworkfremden Auswahlkennungen prüfen.** Der Prüfaufbau speist dieselbe Linux-Scheduler-Implementierung einmal mit den Einheiten des Pytest-Adapters und einmal mit einem Testdouble. Beide melden dieselben Laufzeiten, Gruppengrenzen und geeigneten Slots. Das Testdouble verwendet Auswahlkennungen wie fall+7 und satz@2 und liefert über den gemeinsamen Vertrag ein Versuchsergebnis mit Pflichtartefakt zurück. In beiden Durchläufen stimmen Rangfolge, Belegung der Gruppe und Einzelbestätigung überein. Eine gleichlautende Auswahl auf demselben Codestand unter zwei verschiedenen Adapterkennungen ergibt zwei Testidentitäten. Die Abhängigkeitsprüfung des Scheduling-Moduls bestätigt, dass es weder Pytest-Node-IDs zerlegt noch Python zur Verteilungsentscheidung lädt. Das Testdouble gehört ausschließlich zum Prüfaufbau. Das Transportmanifest gibt die beiden adaptereigenen Kennungen unverändert zurück und weist den Adapter aus.
100. **Rust mit Cargo auf Linux ausführen und Pytest weiter bedienen (V2).** Ein unverändertes Cargo-Beispiel enthält einen Unit-Test und zwei gleichnamige Tests in unterschiedlichen Integrationstestzielen. Auf Linux listet test list --adapter cargo die drei Tests unterscheidbar auf. Ein Batch führt die gewählte Teilmenge auf geeigneten Runnern aus. Ein erfolgreicher und ein absichtlich fehlschlagender Rust-Test ergeben dieselben Ausgänge wie die entsprechende direkte Cargo-Ausführung und erhalten je eine dauerhafte Bestätigung. Nach Änderung am Quellcode entstehen neue Testidentitäten. Ein Fehler beim Erstellen der Testprogramme liefert eine Diagnose zum Snapshot und erzeugt keinen erfolgreich gemeldeten Test. In einem gemischten Repository führt eine Einreichung ohne Adapteroption weiterhin dessen Pytest-Auswahl aus. Ein Wechsel des Adapters bei sonst identischer Einreichung mit bereits gebundener Request-ID wird abgewiesen.
101. **Skript ohne Repository-Anpassung mit gebundenen Eingaben starten (V3).** Ein unveränderter Checkout enthält ein gewöhnliches Skript. Ein außerhalb liegender Deskriptor übergibt eine lokale Datei und eine bereits bekannte Objektreferenz. Dateieingabe und stdin ergeben dieselbe Auftragsspezifikation. Der Auftrag wartet sichtbar auf ein passendes Profil. Nach Registrierung eines passenden Linux-Runners erhält er seine Argumente unverändert einschließlich Leerzeichen, liest beide Eingaben schreibgeschützt, schreibt privat und liefert das deklarierte Ergebnis. Ungültige Version, Pfadausbruch oder fehlende Eingabe scheitern vor Annahme. Ein nach außen zeigender Ergebnislink scheitert bei der Übernahme. Neue Request-IDs lösen getrennte Ausführungen aus. Eine Änderung von Code, Argumenten, Profil oder Eingabebytes ändert jeweils die logische Identität. Eine bytegleiche Datei aus anderer Quelle behält sie. Ein geänderter Deskriptor unter derselben Request-ID wird abgewiesen.
102. **Exitcode, fehlende Ausgaben und sichere Wiederholung unterscheiden (V3).** Vier Skriptläufe liefern (a) Exitcode 0 mit allen Pflichtdateien, (b) Exitcode 0 mit fehlender Pflichtdatei, (c) Exitcode 7 mit Diagnose auf stderr und (d) einen durch den Runner abgebrochenen Prozess. Nur (a) endet nach bestätigter Übernahme der Dateien erfolgreich. (b) nennt den fehlenden Pfad, (c) erhält die 7 samt stdout/stderr, (d) den Infrastrukturgrund. Bei unklarem Start und unverändertem Standarddeskriptor bleibt die Zahl der tatsächlichen Starts eins. Ein zweiter freier Host startet ohne erklärte Parallel- und Wiederholbarkeit keine Endkopie. Bei (a) liefert batch wait 0, bei (b) und (c) jeweils 1. In (c) darf die für Erfolg deklarierte Datei fehlen. Der Abbruch in (d) ergibt für batch wait erst bei einem endgültigen Infrastrukturfehler 3. Ein zusätzlicher Gegenlauf mit verzögerter vorhandener Pflichtdatei und Prozess-Exitcode 0 bleibt bis zu ihrer dauerhaften Übernahme offen.
103. **Große Ein- und Ausgaben kalt und mit gefülltem Code-Cache übertragen (V3).** Bei ausreichend freiem Speicher oberhalb der eingestellten Reserve erhält ein Runner eine mindestens 5 GiB große, tatsächlich belegte Eingabedatei. Das Skript erzeugt mindestens 5 GiB andere Ergebnisbytes. Der kalte Lauf weist Nutzbytes in beiden Richtungen und übereinstimmende SHA-256-Referenzwerte nach. Steuerkanal und Transferpuffer werden beobachtet. Dateibytes bleiben im Datenkanal und die Pufferbelegung bleibt innerhalb des eingestellten Gesamtbudgets. Beim erneuten Batch auf demselben Host laufen die Berechnung und ihre Bestätigung erneut. Wenn Eingabe und Ausgabe jeweils denselben Inhalt wie im ersten Lauf haben und dieser auf beiden Seiten vorliegt, weist der Transferzähler null erneut gesendete Objektnutzbytes aus. Der Client lädt das bestätigte Ergebnis mit artifact get herunter und prüft dessen SHA-256. Ein Folgeauftrag liest es per Objektreferenz als Eingabe. Ergänze einen Lauf mit warmer Eingabe und einem neu erzeugten, anderen Ergebnis. Zähle nur fehlende Nutzbytes je Richtung. Erfasse bei kaltem und warmem Cache die CPU-Zeit auf beiden Seiten, die Wandzeit bis zum Schluss-ACK, den Nutzdatendurchsatz sowie gesendete Bytes für mindestens 5 GiB Eingabe und 5 GiB davon verschiedene Ausgabe.
104. **Großen Datentransfer nach Abbruch jenseits 4 GiB fortsetzen (V3).** Der Prüftreiber unterbricht einen Eingabetransfer und anschließend den Ergebnistransfer jeweils nach mehr als 4 GiB bestätigten Daten. Er beschädigt jeweils einen gespeicherten Teil. Nach Wiederverbindung sendet ShardPacer nur diesen und noch fehlende Teile nach. Vor vollständiger Gesamtprüfung bleibt das Objekt unsichtbar und ein Erfolg unbestätigt. Eine Cache-Bereinigung während des Rückstaus erhält aktive Eingaben und das ausstehende Ergebnis. Die Referenzprüfsummen stimmen, der Prozess wurde genau einmal gestartet und ein verlorenes Schluss-ACK erzeugt keinen weiteren Batchabschluss.
105. **CTest-Auswahl samt Abhängigkeiten gegen CTest prüfen (V3).** Ein unverändertes CMake-Beispiel registriert Tests aus C und C++, eine Fixture mit Aufbau und Abbau sowie ein einzelnes registriertes Programm mit mehreren internen Prüfungen. test list --adapter ctest und ein Batch mit Teilmenge verwenden die festgelegte Buildkonfiguration. Ergebnisse einschließlich eines fehlschlagenden Tests und die Ausführungsreihenfolge der Abhängigkeiten stimmen mit direktem CTest überein. Das registrierte Programm erscheint als eine Einheit. Ein Buildfehler ist mit Snapshot und Konfiguration sichtbar. Wähle nur den Fixture-Nutzer. Der native Vergleich fügt Aufbau und Abbau hinzu, ein nur über DEPENDS genannter sonstiger Test bleibt außerhalb der Auswahl. Ein zweiter Lauf mit zwei Nutzern zählt einen gemeinsamen Aufbau und Abbau und prüft am Ablaufprotokoll, dass Tests mit gleichem RESOURCE_LOCK nie gleichzeitig laufen. Prüfe bei fehlgeschlagenem Aufbau auch den nativen Ausgang der Nutzer und die Ausführung des Abbaus.
106. **Flutter-Unit- und Widget-Auswahl gegen flutter test prüfen (V3).** Ein gewöhnliches unverändertes Flutter-Projekt enthält getrennte Unit- und Widget-Testdateien, auch mit gleichnamigen Fällen. test list --adapter flutter unterscheidet die Dateien. Ein Batch mit Teilmenge führt mit dem gebundenen SDK mindestens einen Unit- und einen Widget-Test auf Linux ohne angeschlossenes Gerät aus. Ausgänge und Diagnose eines absichtlich gescheiterten Widget-Tests stimmen mit direktem flutter test überein. Keine Datei außerhalb der Auswahl wird gestartet.
107. **Lokale Android-Tests in Kotlin und Java auf der Linux-JVM prüfen (V3).** Ein unverändertes Android-Gradle-Projekt enthält lokale Unit-Tests in Kotlin und Java, gleich benannte Auswahlen in zwei Modulen oder Varianten sowie eine instrumentierte Testsuite. Der Adapter listet die lokalen Auswahlen unterscheidbar. Ein Batch führt die Teilmenge für das gewählte Modul und die Variante über den Wrapper auf Linux aus. Sowohl ein erfolgreicher als auch ein absichtlich fehlschlagender Fall entsprechen dem direkten lokalen Gradle-Test. Die instrumentierte Suite wird nicht gestartet. Im Prüfumfeld sind weder Gerät noch Emulator angeschlossen.
108. **Startfreigaben vor dem nächsten Takt und während der Suche.** Melde bei jeweils 10 und 100 ms Suchbudget einmal den Slot und einmal die passende Arbeit zuletzt. Das zweite Ereignis liegt vor dem nächsten Prüftimer mitten in einer nachweislich laufenden Hintergrundrunde. Der Server sendet die erste zulässige Freigabe vor Timer und Rundenende. Ein Gegenlauf wechselt die Plangeneration. Eine verspätete Verbesserung darf den neuen Plan nicht ersetzen. Ohne Arbeit zeigt die Ablaufspur blockierendes Warten ohne periodische Freigabeversuche.
109. **Ausgefallenen Runner unabhängig wiederverbinden.** Ein unerreichbarer registrierter Host befindet sich in einer kontrollierten Wiederholungsfrist. Auf einem zweiten geeigneten freien Host startet ein wartender Test vor Fristablauf. Nach Wiederverbindung wird die Eignung des ersten Hosts geprüft, offene Arbeit läuft weiter. Die Ereignisspur trennt die beiden Wege.
110. **Schreibthread, Commit und Wiederzustellung unter Last prüfen.** Halte einen SQLite-Commit für ein Ergebnis gezielt auf. Eine unabhängige zulässige Startfreigabe kann währenddessen erfolgen. Ein fehlendes Pflichtartefakt, ein fehlgeschlagener Commit und ein Neustart vor Commit lassen das ACK ausstehen. Nach dauerhaftem Commit und verlorenem ACK bestätigt die Wiederzustellung genau das gespeicherte Ergebnis. Vergleiche rusqlite und die native SQLite-Referenz bei gleicher Dauerhaftigkeit, Transaktionsgrenze, vorbereiteten Anweisungen und realen Kurztests anhand beider Zeiten aus SP-18.02. Unterbrich zusätzlich die externe Dateiablage vor der dauerhaften Veröffentlichung, nach der Veröffentlichung vor dem Commit und nach dem Commit vor dem ACK. Nach Wiederanlauf und wiederholter Zustellung ist jeder bestätigte Inhalt unter dem gespeicherten Verweis vollständig lesbar. Ein paralleler Bereinigungslauf erhält laufende Lieferungen und festgeschriebene Inhalte. Ein abweichender Zweitupload überschreibt keine bestätigten Bytes. Liefere in getrennten Fehlerfällen eine unbekannte Versuchs-ID, einen ungültigen Abschlussstatus und Pflichtbytes mit falscher Inhaltsprüfsumme. Prüfe je Fall das ausbleibende Erfolgs-ACK und das Fehlen eines neu verwertbaren Ergebnisses. Sende die gültige Lieferung mit vollständigen Pflichtdaten erneut, verliere das ACK und wiederhole die Zustellung. Nach dem Wiederanlauf ist genau ein logisches Ergebnis mit den bestätigten Bytes vorhanden.
111. **Greedy-Zuordnung und begrenzte lokale Verbesserung prüfen.** Nutze identische Hostzeitmatrizen mit Vorbelegung, Eignung und einer Pflichtgruppe. Prüfe auf kleinen Instanzen die zulässigen Zuteilungen durch vollständige Aufzählung. Bei 30.000 Einheiten protokolliere Zeit bis zum ersten gültigen Plan und Aufwand für einzelne Freimeldungen. Die Spur enthält keine Gesamtsortierung und keine Datenbankabfrage der Planungswerte pro Start. Miss jede lokale Runde von der Auswahl bis zur rechtzeitigen Übernahme. Vergleiche Greedy allein und Greedy mit lokaler Verbesserung bei ausgewählten tatsächlich ausgeführten Batches. Criterion erfasst die Pfadkosten, Proptest prüft Slotlimit, gültige Generation und eindeutige Startfreigabe bei variierten Ereignisfolgen.
112. **Bedienbaren Monitor bei großen Batches und langsamen Lesern prüfen.** Öffne und schließe den echten Monitor an einem ohne Root laufenden Dienst mit 30.000 Testeinheiten. Prüfe den sofortigen konsistenten Erststand, begrenzte sichtbare Details und einen Zustandswechsel am regulär mitlesenden Client mit der nächsten 500-ms-Ausgabe. Verzögere dann den Leser über mehrere Takte bis zum Rückstau. Speicher und Warteschlange bleiben begrenzt, nach dem Aufholen erscheint der aktuelle Stand. Tastatur und Scrollen reagieren auch zwischen Ausgaben. Eine Prioritätsänderung nimmt den autorisierten CLI-Pfad, ein Schreibversuch auf dem Statuskanal ändert keinen Batch. Prüfe Starts und dauerhafte Abschlüsse auch nach Trennen des Clients.
113. **Startlatenz und Batchdauer mit dem Produkt messen.** Führe wiederholt denselben Batch mit 1.500 kurzen Pytest-Fällen und drei vorbereiteten lokalen Runner-Prozessen aus. Erfasse auf der Serveruhr beide Grenzen aus SP-18.02 und prüfe sie mit einer verzögerten Pflichtdatei. Weise pro Vergleich die Einzelwerte, p50, p95 und p99 der Freigaben sowie vollständige Batchdauern und ihre Streuung aus. Erstes Vergleichsziel für genau diesen lokalen Aufbau ist p99 unter 1 ms. Prüfe separat über reale SSH-Hosts und leite einen Transportgrenzwert erst aus deren Produktmessung ab. Vergleiche in wechselnder Reihenfolge den geschlossenen Monitor, den echten 500-ms-Monitor und einen langsamen Leser. Beide Leistungsmaße bleiben bei korrekten Ergebnissen innerhalb der Wiederholstreuung gleich gut oder besser. Bestimme Referenztoleranzen und paarweise Differenzen nach SP-18.01. Eine kontrollierte Stichprobe von 100 Freigaben mit den Latenzen 1 bis 100 µs ergibt p95 = 95 µs und p99 = 99 µs. Ein regulärer Testfehler liefert eine messbare Batchdauer. Ein Abbruch und ein Wechsel der Server-Uhrdomäne zwischen Eingang und Ergebnis erscheinen mit ihrem Grund getrennt von den vollständigen Messreihen.
114. **Hashdurchläufe und Snapshot-Wiederverwendung zählen.** Übertrage veränderte und wiederkehrende Snapshots mit bekanntem SHA-256 und bekannter Länge. Beobachte auf Sender und Empfänger das Hashen im Nutzdatenstrom ohne zusätzlichen vollständigen Leselauf. Manipulierte oder unvollständige Inhalte bleiben unveröffentlicht. Mehrere Tests desselben geprüften Snapshots verwenden sein vorhandenes Manifest. Ein veränderter Codeinhalt führt zu neuer Testidentität und nur fehlende Inhalte werden übertragen. Bei einer erneuten Einreichung beobachte eine neue Ausführung und Bestätigung.
115. **Kosten von Protokoll und CLI am Kurztestpfad prüfen.** Reiche mit einem CLI-Aufruf viele kurze reale Tests ein. Instrumentiere das Parsen der CLI und die Kodierung der kleinen Start- und ACK-Nachrichten. clap läuft einmal für den Aufruf, Server und Pytest-Adapter lesen und schreiben die vereinbarten Nachrichten in Rust mit Serde und serde_json. Ein großes Artefakt erscheint ausschließlich auf dem Datenkanal. Vergleiche die Bibliotheksvariante gepaart mit einer funktional gleichen Referenz auf beiden Leistungsmaßen. Prüfe am ausgelieferten Build, dass Criterion und Proptest nur in Entwicklungstests vorkommen.
116. **Ausgeliefertes Standardprofil und seine Laufzeit prüfen.** Baue die ShardPacer-Rust-Programme mit dem normalen Release-Aufruf und gesperrtem Abhängigkeitsstand. Prüfe an den wirksamen Optionen und am Publish-Protokoll opt-level 3, ThinLTO, 16 Codegen-Einheiten und ausgeschaltete inkrementelle Kompilierung. Verfolge das gebaute Artefakt bis zum Release-Entwurf. Verwende genau dessen Binärdateien für den Kurztest aus AK-113 und prüfe gleiche Ergebnisse und Pflichtartefakte. Für die Einordnung des Standardprofils vergleiche gepaarte Läufe mit dem unveränderten Cargo-Release-Profil bei identischem Quellstand, Lockfile, Toolchain, Ziel, Eingaben und Last. Halte reale Batchdauer und p99-Startlatenz fest, die Bauzeit separat.
117. **Wahlprofil in der Bauanleitung und CPU-Basis des Standardbuilds prüfen.** Lies Workspace-Manifest, Bauanleitung und Release-Job. Der dokumentierte Eigenbau wählt release-max mit FatLTO und einer Codegen-Einheit, die Standardveröffentlichung wählt release. Die Anleitung benennt den ungetesteten Status, und dieser Abnahmefall verlangt für release-max weder Ausführung noch Leistungsnachweis. Prüfe an der Buildkonfiguration beider Profile die portable Zielbasis. Starte die ausgelieferten Standardbinärdateien auf der erklärten Mindest-CPU oder unter einem entsprechenden CPU-Modell. Ein unverändertes Testprojekt protokolliert seine eigene Buildumgebung und erhält keine von ShardPacer gesetzten Profil- oder CPU-Overrides.
118. **Release mit Lizenzpflichten ohne Quellcodepflicht prüfen.** Führe den Release-Workflow für einen Test-Tag mit einer direkten und einer nur transitiv ausgelieferten Beispielkomponente aus. Die gewählten Lizenzen erfordern Lizenztexte, Urhebervermerke und im Prüffall eine mitgelieferte NOTICE-Datei, jedoch keine Quellbereitstellung. Vergleiche die erwarteten Volltexte und Vermerke mit den heruntergeladenen Anhängen sowie mit den Paketen, in denen eine Beilage verlangt wird. Eine reine, nicht mitgelieferte Entwicklungsabhängigkeit löst keine Beilage aus. Zum veröffentlichten Tag gibt es keinen vom Worker hochgeladenen Quellcode-Anhang. Die automatisch erzeugten GitHub-Tagarchive zählen bei dieser Prüfung getrennt.
119. **Pflichtquellen und Wiederholung des Release-Jobs prüfen.** Verwende ein getrennt mitgeliefertes, lokal geändertes Beispielprogramm, dessen Lizenz im Prüffall den entsprechenden Quellstand samt Bauanweisungen verlangt. Prüfe die aus dem Release heruntergeladenen Quellen gegen Version, Änderungen und die erforderlichen Builddateien des ausgelieferten Programms. Ein unbeteiligtes Nutzertest-Repository und andere von der Pflicht nicht erfasste Quellen erscheinen nicht im zusätzlichen Anhang. Lasse einmal eine Pflichtdatei fehlen und unterbrich einmal den Upload. Das Release bleibt jeweils ein Entwurf. Nach Wiederholung enthält genau ein Release für denselben Tag alle passenden Lizenz- und Quellunterlagen ohne doppelte oder veraltete Anhänge.
120. **Verlorene Startantwort und verspätete Freigabe.** Zwei geeignete Runner stehen bereit. Unterbrich in getrennten Durchläufen die Verbindung zum ersten Runner vor beziehungsweise nach der dauerhaften Annahme der Freigabe für eine nicht wiederholbare Einheit. Verzögere die Antwort und wechsle die Plangeneration. Spiele die alte Nachricht vor und nach einem Neustart von Runner und Server erneut ein. Ein dauerhafter Zähler im Prüfprozess weist insgesamt höchstens einen tatsächlichen Start nach. Bei bestätigter Ausführung ist es genau einer. Im ersten Durchlauf bestätigt der alte Runner den Entzug der unbenutzten Freigabe. Danach führt der zweite Runner die Einheit genau einmal aus. Im zweiten Durchlauf liefert der ursprüngliche Runner seinen bereits gestarteten Versuch bis zum Ergebnis. Der Prozesszähler des zweiten Runners bleibt für diese Einheit bei null. Ein unklarer Ausgang bleibt sichtbar. Ein anderer zulässiger Test desselben Batches kann während des Abgleichs starten. In einer Gegenprobe darf ein sicher wiederholbarer Versuch mit neuer ID erst nach bestätigtem Prozessende erneut laufen, wenn der Adapter parallele Ausführung ausschließt. Halte im zweiten Durchlauf den einzigen noch benötigten Start von Batch A unbestätigt. Batch B wartet mit niedrigerer Priorität und hat startbare Arbeit auf einem freien geeigneten Runner. Solange allein die unbestätigte Meldung vorliegt, bleibt die Endphase von A geschlossen und B erhält keine Startfreigabe. Bestätige anschließend den laufenden letzten Versuch und stelle die übrigen Endphasenbedingungen her. B erhält den freien Slot, während A weiterläuft.

## Ziele, Begriffe, Schnittstelle und Umsetzungsrisiken

Die Register verbinden die Produktziele mit ihren Regeln, erläutern Fachbegriffe und benennen Risiken, deren Beherrschung die Produktabnahme prüfen soll.

### Produktziele

<a id="sp-z-01"></a>
**SP-Z-01 · Ein Testauftrag hat Vorrang.** Der führende offene Batch erhält die nächsten geeigneten freien Ressourcen nach der aktuellen Rangfolge. Eine Prioritätsänderung wirkt ab der nächsten Startfreigabe. Ein freier Host beginnt den Nachfolger, sobald die Endphasenregel es zulässt.

<a id="sp-z-02"></a>
**SP-Z-02 · Laufzeiten über mehrere Batches lernen.** Wiederkehrende Aufträge liefern für identische Tests vergleichbare Laufzeiten auf unterschiedlichen geeigneten Runnern. Bei offenen Lernzielen ergeben N reguläre Einreichungen auf N verfügbaren geeigneten Hosts N Hostmessungen mit je einem Erstlauf und einem eigenen Batch-Ergebnis.

<a id="sp-z-03"></a>
**SP-Z-03 · Früheste dauerhafte Fertigstellung.** Der Scheduler soll die Zeit bis zur letzten dauerhaften Pflichtbestätigung des vorrangigen Auftrags minimieren. Die Abnahme vergleicht Zuordnungen anhand der Batch-Gesamtdauer einschließlich Rücktransport. Eine Endkopie erhält nur bei einer früher erwarteten Pflichtbestätigung den Vorzug.

### Fachbegriffe

<a id="sp-b-01"></a>
**SP-B-01 · Batch.** Ein angenommener Test- oder ab Version 3 auch Rechenauftrag mit eigener Kennung, aufgelöstem Codestand, Umgebung, Auswahl und live änderbarer Priorität. Eine neue Einreichung mit neuer Request-ID ergibt einen eigenen Auftrag.

<a id="sp-b-02"></a>
**SP-B-02 · Ausführungseinheit.** Der Adapter führt einen unabhängigen Test, einen zusammengehörigen Verbund in festgelegter Reihenfolge oder ab Version 3 einen Skriptprozess als eine zuteilbare Einheit auf einem Runner aus. Bei Pytest bleibt der Verbund in demselben Pytest-Aufruf.

<a id="sp-b-03"></a>
**SP-B-03 · Endphase.** Phase eines offenen Batches, in der jede noch benötigte selbstständig zuteilbare Einheit bereits läuft oder ihre Pflichtdaten zur dauerhaften Übernahme vorliegen.

<a id="sp-b-04"></a>
**SP-B-04 · Versuchsbestätigung (ACK).** Dauerhafte Bestätigung des Servers für die inhaltsgleiche, vollständige Übernahme der zum Abschlussstatus eines einzelnen Versuchs gehörenden Daten.

<a id="sp-b-05"></a>
**SP-B-05 · Logisches Testergebnis.** Einmalig übernommener verwertbarer Ausgang mit seinen Pflichtartefakten für genau einen Test in einem Batch. In Version 1 liefert ihn der Pytest-Adapter. Mehrere Versuche können zu demselben logischen Test gehören.

<a id="sp-b-06"></a>
**SP-B-06 · Lernvorrang.** Bevorzugung eines geeigneten Runners für einen ohnehin erforderlichen Erstlauf, um einen fehlenden vergleichbaren Laufzeitwert zu gewinnen.

### Schnittstellenvertrag

<a id="sp-s-01"></a>
**SP-S-01 · Rust-Steuerungsserver ↔ Testadapter.** Gemeinsamer Nachrichtenvertrag zwischen dem Rust-Steuerungsserver und dem Testadapter auf Linux. In Version 1 ist der Endpunkt auf dem Runner der in Rust implementierte Pytest-Adapter. Version 1, UTF-8-JSON Lines über bestätigtes SSH. Start, Versuchsabschluss und ACK verwenden Batch-, Test- und Versuchs-ID. Die Startfreigabe bindet zusätzlich Zielhost und Belegungs-ID. Ein collection_error vor Annahme trägt Collection-ID, Snapshot, Ursprung und Diagnose.

**SP-K-01 · Rust-Steuerungsserver.** Verwaltet die Batch-Rangfolge, Startrechte, Laufzeitdaten und dauerhaften Bestätigungen. Vergibt und protokolliert Aufträge und verarbeitet Versuchsabschlüsse.

**SP-K-02 · Pytest-Adapter.** Die in Rust implementierte Pytest-Anbindung führt in Version 1 als einziger produktiver Adapter die Collection und die zugewiesenen Python-Tests mit dem aufgelösten Snapshot und der gebundenen Pytest-Umgebung auf einem geeigneten Linux-Runner aus. Löst Pytest-Node-IDs auf, erhält die Fixture- und Sessiongrenzen, meldet Collection-Diagnosen und Versuchsdaten und verarbeitet Einzelbestätigungen.

### Risiken der Umsetzung

<a id="sp-r-01"></a>
**SP-R-01 · Doppelstart durch konkurrierende Freigaben.** Abmeldung, Vorladung, Wiederverbindung und Slotmeldung können sich mit einem neuen Startrecht überschneiden. Ein abgemeldeter Host startet weiter oder zwei Prozesse verbrauchen dasselbe Kopienrecht. Bei zeitlich überlappenden Zuteilungen und Wiederanläufen möglich.

<a id="sp-r-02"></a>
**SP-R-02 · Verlorenes ACK nach dauerhafter Speicherung.** Ein Runner verliert die Verbindung zwischen Speicherung und Empfang der Einzelbestätigung. Ein logischer Test zählt doppelt, ein Ergebnis fehlt oder der Slot bleibt belegt. Bei unterbrochenem Rücktransport möglich.

<a id="sp-r-03"></a>
**SP-R-03 · Kalibrierlimit bleibt nach Abbruch aktiv.** Bei einem temporären Kandidatenlimit oberhalb des Dauerlimits endet die Messreihe ungeplant. Der Host startet regulär zu viele Worker oder bleibt für Batches gesperrt. Bei Abbruch oder Neustart während einer Reihe möglich.

## Offene Implementierungsentscheidungen

Festgelegt sind der Rust-Scheduler mit hostbewusster Greedy-Zuordnung, lokaler Verbesserung und Ready-Queue, ein vorrangiger Batch mit vorgezogenem Start des Nachfolgers auf freien Ressourcen in der Endphase, live änderbare Batch-Prioritäten und die ergebnisbezogene Kopiengrenze je Host. Die Berechnung verwendet vergleichbare Hostlaufzeiten und reale Kapazitätsgrenzen. Die Reihenfolge für Bereitstellung, Ergebnisbestätigung und Slot-Freigabe ist verbindlich.

Die Datenbankwahl ist entschieden (SP-ISS-02). Der Steuerungsserver verwendet SQLite 3. In Schritt 01.R wird der Wiederanlauf des implementierten Dienstes geprüft. ([SP-02.01](#sp-02-01))

Der Hostfaktor ist entschieden (SP-ISS-03, SP-DEC-02). Ein gemeinsamer Vergleichstest genügt. Jeder Test liefert einen Quotienten, und alle Quotienten zählen im arithmetischen Mittel gleich. Die Streuung bleibt unberücksichtigt. ([SP-09.06](#sp-09-06) · [SP-09.07](#sp-09-07))

Die Monitoranzeige ist entschieden (SP-ISS-05, SP-DEC-03). Sie zeigt bei berechenbarer ETA zum Beispiel „voraussichtlich gegen 15:10 Uhr“ und „noch 12 Minuten“, ohne Prognosespanne. ([SP-13.08](#sp-13-08))

Das Rechenbudget der lokalen Planverbesserung ist entschieden (SP-ISS-04, SP-DEC-04). Jede Hintergrundrunde hat standardmäßig 10 ms. Der Betreiber kann den Wert über `optimizer_time_budget` ändern. Freie Worker entnehmen zulässige Arbeit sofort aus dem gültigen Plan. ([SP-10.04](#sp-10-04) · [SP-10.05](#sp-10-05))

Alle fünf erfassten Fragen sind entschieden. Der Nachrichtenvertrag ist festgelegt (SP-ISS-01, SP-DEC-05). Start, Versuchsabschluss und dauerhafte Einzelbestätigung verwenden versionierte JSON Lines über SSH. Bei einer fehlgeschlagenen Collection vor der Annahme identifizieren Collection-ID und Snapshot die Diagnose. Beide Endpunkte verarbeiten die Nachrichten in Rust mit Serde und serde_json. Schritt 01.R prüft den Vertrag am Server, Schritt 05.R die Wiederzustellung mit dem Pytest-Adapter. ([SP-03.15](#sp-03-15))

**SP-DEC-06 · Linux-Produktumfang und Reihenfolge der Testadapter.** Version 1 unterstützt Python-Tests mit Pytest auf Linux und legt den gemeinsamen Adaptervertrag fest. In Version 2 kommt Rust über Cargo auf Linux als weiterer produktiver Adapter hinzu. Android- und macOS-Integrationstests, Geräte- und Simulatorverwaltung und eine plattformübergreifende Testmatrix sind für diese beiden Versionen nicht eingeplant. Damit lässt sich die Verteilung mit vorhandenen Pytest-Projekten abnehmen. Spätere Testwerkzeuge können dieselben Regeln zur Verteilung und Ergebnisübernahme verwenden. ([SP-02.11](#sp-02-11) · [SP-03](#sp-03) · [SP-03.17](#sp-03-17) · [SP-03.18](#sp-03-18) · [SP-15.19](#sp-15-19))

**SP-DEC-07 · Vier zusätzliche Auftragsarten für Version 3 auf Linux.** Version 3 umfasst Skriptaufträge mit großen Ein- und Ausgaben im vorhandenen Code-Cache, CTest für C/C++, Flutter-Unit- und Widget-Tests sowie lokale Kotlin- und Java-Tests für Android-Projekte. Alle vier nutzen Linux-Runner. Android-Gerätetests, mobile Integrationstests und macOS-Runner liegen außerhalb dieses Umfangs. Die lokalen Testwerkzeuge und Skripte können dieselbe Zuteilung, Datenübertragung und dauerhafte Ergebnisbestätigung nutzen. ([SP-15.20](#sp-15-20) · [SP-06.06](#sp-06-06) · [SP-03.20](#sp-03-20) · [SP-03.21](#sp-03-21) · [SP-03.22](#sp-03-22))

**SP-DEC-08 · Geschwindigkeit und Bibliothekswahl.** Bei gleicher Korrektheit entscheiden die reale Batchdauer und die Startlatenz. Mehr RAM ist innerhalb der Ressourcenbudgets zulässig. Eine einfach integrierbare Open-Source-Bibliothek erhält bei praktisch gleicher Leistung Vorrang. Gepaarte Kurztestläufe machen Zusatzkosten pro Test und Schwankungen der Batchdauer sichtbar. Das lokale Referenzprofil erhält einen ersten Zielwert. Ein belastbarer SSH-Grenzwert folgt aus Messungen am implementierten Transport. ([SP-18](#sp-18) · [SP-18.01](#sp-18-01) · [SP-18.02](#sp-18-02) · [SP-17.05](#sp-17-05))

**SP-DEC-09 · Hostbewusstes Greedy und lokale Suche in Rust.** ShardPacer implementiert Greedy und gezielte lokale Verschiebungen und Tausche selbst in Rust. Aries und OR-Tools CP-SAT entfallen als Produktabhängigkeiten und als Voraussetzung für die Entwicklungstests. In Phase 0 lag für 30.000 modellierte Aufgaben nach median 1,98 ms ein gültiger Greedy-Plan vor. Bei zwölf real ausgeführten Pytest-Tests war die mediane Batchdauer mit Greedy am kürzesten. Kleine Referenzmatrizen lassen sich durch vollständige Aufzählung prüfen. Die archivierten Solververgleiche bleiben als Begründung in Phase 0. ([SP-10.02](#sp-10-02) · [SP-10.04](#sp-10-04) · [SP-10.05](#sp-10-05) · [SP-10.08](#sp-10-08) · [SP-17.05](#sp-17-05) · [SP-18.03](#sp-18-03))

**SP-DEC-10 · Bibliotheken für Speicherung, Transport und Bedienung.** Die Rust-Komponenten verwenden rusqlite, Serde mit serde_json und RustCrypto sha2 an den festgelegten Schnittstellen. clap läuft im Client, Ratatui und Crossterm im Monitor, Criterion und Proptest ausschließlich in der Entwicklung. Die Vorstudie maß den SQLite-Schreibthread mit der C-Schnittstelle, das Hashen im Datenstrom sowie den Statuskanal mit einem Leser. Die Produktabnahme prüft das Rust-Binding, das JSON-Protokoll sowie den echten Monitor unter Last und erhält die dauerhafte Einzelbestätigung. ([SP-02.12](#sp-02-12) · [SP-03.15](#sp-03-15) · [SP-04.08](#sp-04-08) · [SP-13.09](#sp-13-09) · [SP-13.10](#sp-13-10) · [SP-13.11](#sp-13-11) · [SP-13.12](#sp-13-12) · [SP-15.12](#sp-15-12) · [SP-18.03](#sp-18-03))

**SP-DEC-11 · Standardprofil und freiwilliger stärker optimierter Eigenbau.** Das Standardprofil verwendet Stufe 3, ThinLTO und 16 Codegen-Einheiten. Das ausdrücklich wählbare Profil release-max verwendet FatLTO und eine Codegen-Einheit. Beide sind auf die gemeinsame Ziel-CPU ausgelegt. ThinLTO erlaubt Optimierung über Crate-Grenzen bei geringerem Linkaufwand als FatLTO. Mehrere Codegen-Einheiten erlauben parallele Codegenerierung. Welche Variante auf einen realen Batch wirkt, hängt von seiner Last ab. Die Produktabnahme misst die ausgelieferten Standardbinärdateien. Das Wahlprofil ist zunächst ungetestet, seine Laufzeitwirkung ungemessen. ([SP-18.04](#sp-18-04) · [SP-18.05](#sp-18-05) · [SP-18.06](#sp-18-06))

Der Bearbeitungsstand jeder Implementierungsentscheidung steht in ihrem SpecRoad-Issue. Die offene Liste zeigt Issues mit Status `open` oder `in_progress`. Jeder Eintrag hat eine verantwortliche Rolle und Abschlusskriterien. Der zugehörige Arbeitsschritt verweist auf das Issue.

Die Tabelle verbindet jede Entscheidung mit ihrem Issue und ihrem Prüfschritt. Den aktuellen Stand der offenen Fragen zeigt die aus SpecRoad erzeugte [offene Liste](../generated/ShardPacer.html#artifact-53502d5345432d30575a575859454a4448393648395a303658324330593539514b).

| Issue | Entscheidung | Planschritt |
|---|---|---|
| [SP-ISS-01](../spec/issues/SP-ISSUE-7YV7PREE4BMMCJD6ZYA6JCVS2S.json) | Entschieden. Versionierte JSON Lines über SSH für Start, Versuchsabschluss, Einzelbestätigung und Collection-Diagnose. | 01.R, 05.R und 14.R |
| [SP-ISS-02](../spec/issues/SP-ISSUE-7V9903Z31WG2ME2RBNQH62G7MP.json) | Entschieden. Der Steuerungsserver verwendet SQLite 3. | 01.R (Wiederanlauf prüfen) |
| [SP-ISS-03](../spec/issues/SP-ISSUE-68KR7ZYV43D5NXBSBMKQVRT3A1.json) | Entschieden. Ein gemeinsamer Test genügt. Arithmetisches Mittel der Einzelfaktoren, unabhängig von der Streuung. | 09.R (Berechnung prüfen) |
| [SP-ISS-04](../spec/issues/SP-ISSUE-0H3M65EQEDCBT579KKGWRC7A13.json) | Entschieden. Einstellbar, Standard 10 ms pro Hintergrundrunde. | 10.R (Budget und Startpfad prüfen) |
| [SP-ISS-05](../spec/issues/SP-ISSUE-0NB4B1TAW64Z3YP2J1ZGXDPN2N.json) | Entschieden. Der Monitor zeigt eine voraussichtliche Enduhrzeit ohne Prognosespanne. | 12.R (Anzeige prüfen) |

## Anforderungsregister

### Allgemeine Anforderungen

<a id="sp-01"></a>
**SP-01 · Ein Testaufruf im Fokus.** Der Server bestimmt einen vorrangigen offenen Batch. Er erhält den ersten Zugriff auf geeignete freie Ressourcen. In seiner Endphase sind auf freien Ressourcen neue Starts nachfolgender Batches gemäß SP-01.09 zulässig. Ohne zugelassenen offenen Batch bleibt der Fokus leer.

<a id="sp-01-01"></a>
**SP-01.01 · Getrennte Testaufrufe.** Jeder eigenständig angenommene Testauftrag erhält eine eigene Batch-ID und bindet seine Testauswahl, Codequelle, aufgelösten Snapshot und Umgebung. Auch Aufträge mit identischen Eingaben bleiben getrennt.

<a id="sp-01-02"></a>
**SP-01.02 · Eigene Priorität je Batch.** Der Server speichert für jeden Batch eine eigene ganzzahlige Priorität. Sie wird bei der Einreichung gesetzt und beträgt ohne Angabe 0. Ein größerer Wert hat Vorrang.

<a id="sp-01-03"></a>
**SP-01.03 · Gleichstand und Eingangsfolge.** Unter allen zugelassenen offenen Batches erhält derjenige mit der höchsten aktuellen Priorität den Fokus. Bei gleicher höchster Priorität bleibt der aktive Batch im Fokus. Gehört er nicht zu diesen Batches oder ist keiner aktiv, entscheidet deren älteste ursprüngliche Eingangsfolge.

<a id="sp-01-04"></a>
**SP-01.04 · Priorität im Betrieb ändern.** Bei laufendem Server lassen sich Prioritäten einzelner offener Batches anhand ihrer Batch-ID erhöhen und senken. Die bestätigte Änderung ist dauerhaft, gilt nur für diesen Batch und löst sofort eine Neubewertung aus. Ab dem Fokuswechsel erhält der nun vorrangige Batch zuerst Zugriff auf neue Zuteilungen.

<a id="sp-01-05"></a>
**SP-01.05 · Begonnene Arbeit beim Fokuswechsel.** Begonnene Versuche laufen unter ihrer ursprünglichen Batch-ID bis zur sicheren Grenze weiter. Ihre Slots zählen bis zur Freigabe als belegt.

<a id="sp-01-06"></a>
**SP-01.06 · Unterbrochenen Batch fortsetzen.** Ein zurückgestellter Batch behält seine bestätigten Ergebnisse, Messungen und ursprüngliche Eingangsfolge. Bei erneuter Startfreigabe plant der Server nur seine noch erforderliche Arbeit.

<a id="sp-01-07"></a>
**SP-01.07 · Alte Startfreigaben verwerfen.** Unmittelbar vor jedem unabhängig startbaren Test und vor Beginn einer zwingend gemeinsam auszuführenden Gruppe erteilt der Server die Startfreigabe nach Prüfung von Batch-Rangfolge, Slot sowie aktueller Fokus- und Plangeneration. Das gilt auch in einer fortgeführten Session. Die Gruppenfreigabe gilt bis zur sicheren Grenze des begonnenen Verbunds. Nur die aktuell zulässige Zuteilung berechtigt zum Start. Veraltete Reservierungen und bereits gepufferte Pakete verleihen kein Startrecht.

<a id="sp-01-08"></a>
**SP-01.08 · Blockierten Fokus beibehalten.** Vor seiner Endphase behält ein blockierter vorrangiger Batch seinen Platz. Eine vorübergehende Blockade allein gibt nachfolgende Batches nicht zur Ausführung frei. Der Wartegrund ist sichtbar.

<a id="sp-01-09"></a>
**SP-01.09 · Freie Ressourcen am Batch-Ende an den nächsten Batch vergeben.** Die Endphase des vorrangigen Batches beginnt, wenn jede noch benötigte, selbstständig zuteilbare Ausführungseinheit bereits läuft oder ihre Pflichtdaten zur dauerhaften Übernahme vorliegen. Ein tatsächlich gestarteter unteilbarer Verbund bindet auch seine späteren Mitglieder. Bloß reservierte oder vorgeladene Einheiten bleiben wartend. Pro freiem, geeignetem Slot hat sinnvolle Arbeit für den vorrangigen Batch einschließlich einer zulässigen schnelleren Endkopie Vorrang. Andernfalls startet dort der nächste offene Batch nach Rangfolge schon vor dem Abschluss des Vorgängers.

<a id="sp-01-10"></a>
**SP-01.10 · Ungewissen Start nach Verbindungsverlust abgleichen.** Jede erteilte Startfreigabe bindet Versuch, Zielhost und Belegungs-ID. Der Runner nimmt sie vor dem Prozessstart dauerhaft höchstens einmal an. Eine Wiederzustellung meldet den bekannten Stand. Bei unklarer Zustellung bleibt die Einheit bis zum Abgleich gebunden. Nach einem Serverneustart ermittelt der Dienst die möglichen Zielbelegungen aus dauerhaftem Zustand oder einem Runner-Abgleich, bevor er dieselbe Arbeit neu freigibt. Ein anderes Ziel darf dieselbe Arbeit erst übernehmen, wenn die alte Freigabe nachweislich unwirksam ist. Ist der frühere Versuch beendet, sein Ausgang aber unklar, setzt ein neuer Versuch die vom Adapter erklärte Wiederholbarkeit voraus. Eine tatsächlich parallele Ausführung benötigt zusätzlich die Freigabe und das Kopienrecht nach SP-12. Eine unbestätigte Startmeldung allein eröffnet keine Endphase.

<a id="sp-18"></a>
**SP-18 · Batchdauer als Geschwindigkeitsziel.** Ab Version 1 und für jeden weiteren Adapter optimiert ShardPacer bei gleicher fachlicher Korrektheit zuerst die tatsächliche Batchdauer bis zur dauerhaften Bestätigung des letzten Pflichtresultats samt Pflichtartefakten. Er darf dafür zusätzlichen Arbeitsspeicher innerhalb der geltenden Host- und Pufferbudgets einsetzen. Slotlimits, Datenintegrität, Wiederanlauf und Ergebnisbestätigung gelten auch unter Last.

<a id="sp-18-01"></a>
**SP-18.01 · Bei Gleichstand die leicht einbindbare Open-Source-Bibliothek wählen.** Bei gleicher Korrektheit und praktisch gleich guter Geschwindigkeit erhält eine leicht einbindbare Open-Source-Bibliothek Vorrang vor eigener Implementierung. Verursacht sie Arbeit pro Test, entscheiden gepaarte Wiederholungen mit identischen Kurztest-Batches, Last- und Cachebedingungen. Für reale Batchdauer und p99-Startlatenz wird die Wiederholstreuung vor dem Variantenvergleich bestimmt. Je Kennzahl gilt als Toleranz der Median der absoluten Differenzen aus mindestens fünf Paaren identischer Referenzläufe. Bei mindestens fünf gepaarten Variantenläufen in wechselnder Reihenfolge darf der Median der Differenzen (Kandidat minus Referenz) für keine der beiden Kennzahlen diese Toleranz überschreiten. Geltende Zeitbudgets bleiben zusätzlich einzuhalten.

<a id="sp-18-02"></a>
**SP-18.02 · Startlatenz und Batchdauer gemeinsam messen.** Der Server misst auf seiner monotonen Uhr vom Eingang des Batchaufrufs bis zur dauerhaften Bestätigung seines letzten Pflichtresultats einschließlich aller Pflichtartefakte. Die Startlatenz beginnt, sobald dem Server sowohl ein bereinigter freier Slot als auch für ihn startbare Arbeit bekannt sind, und endet beim Absenden der Startfreigabe. Die Abnahme weist pro Lauf den Median und die empirischen Quantile p95 und p99 der Freigaben aus. Für diese Quantile gilt der aufgerundete Rang p × N in der aufsteigend sortierten Stichprobe mit N Freigaben. Die Batchdauer berücksichtigt regulär abgeschlossene Aufträge einschließlich fachlicher Fehler. Jedes Intervall benötigt beide Zeitpunkte aus derselben monotonen Uhrdomäne des Servers. Bei einem Wechsel dieser Domäne oder fehlendem Endpunkt wird die Messung mit Grund separat gezählt. Abgebrochene und endgültig infrastrukturell gescheiterte Batches werden separat ausgewiesen.

<a id="sp-18-03"></a>
**SP-18.03 · Leistungs- und Eigenschaftstests als Entwicklungsabhängigkeiten führen.** Criterion dient reproduzierbaren Rust-Laufzeitvergleichen, Proptest prüft Scheduler-Eigenschaften wie einmalige Startfreigabe je Versuch und Einhaltung der Host-Slotlimits über Ereignisfolgen. Beide sind ausschließlich Entwicklungsabhängigkeiten. Der ausgelieferte Dienst und seine regulären Testaufträge benötigen sie zur Laufzeit nicht.

<a id="sp-18-04"></a>
**SP-18.04 · Ausgewogenes Compilerprofil als Release-Vorgabe verwenden.** Der Standardbuild der ShardPacer-Rust-Programme verwendet ab Version 1 cargo build --locked --release. Im Cargo-Workspace gelten opt-level = 3, lto = "thin", codegen-units = 16 und incremental = false. Der Release-Worker liefert dieses Profil aus. Die Leistungsabnahme erfasst die Batchdauer und die Startlatenz am so gebauten Produkt.

<a id="sp-18-05"></a>
**SP-18.05 · Stärkere Compileroptimierung für den Eigenbau anbieten.** Der Nutzer kann ShardPacer mit cargo build --locked --profile release-max bauen. Das Profil erbt release und setzt lto = "fat" und codegen-units = 1. Die Bauanleitung kennzeichnet es zunächst als ungetestet und den möglichen Laufzeitgewinn als ungemessen. Der normale Release-Worker verwendet weiterhin das Standardprofil.

<a id="sp-18-06"></a>
**SP-18.06 · Portable CPU-Basis für ShardPacer-Binärdateien wahren.** Beide Buildprofile verwenden je unterstütztem Linux-Ziel die dokumentierte, für die Zielhosts gemeinsame CPU-Basis. Die CPU des Build-Workers bestimmt die vorausgesetzten Befehlssatzerweiterungen nicht. Insbesondere setzen die Profile target-cpu=native nicht automatisch. ShardPacer reicht seine eigenen Compileroptionen nicht an die Test- und Buildaufträge der Nutzer weiter.

<a id="sp-19"></a>
**SP-19 · Lizenzunterlagen und erforderliche Quellen mit jedem GitHub-Release veröffentlichen.** Zu jedem ShardPacer-Release veröffentlicht ein GitHub-Actions-Worker am selben Release die vollständigen erforderlichen Lizenztexte sowie die vorgeschriebenen Urheber-, Attributions-, Änderungs- und NOTICE-Hinweise. Maßgeblich sind die tatsächlich ausgelieferten Artefakte samt direkten, indirekten und eingebetteten Bestandteilen sowie die jeweils angewendete Lizenz. Verlangt diese die Beilage im Paket, enthält auch das Paket die betreffenden Unterlagen. Genau dann, wenn die Verteilung zur Bereitstellung von Quellcode verpflichtet, lädt der Worker zusätzlich den vollständig vorgeschriebenen, zu den ausgelieferten Binärdateien passenden Quellstand samt erforderlichen Änderungen und Bau- oder Installationsdateien als Release-Anhang hoch. Der Worker prüft das vollständige Paket im Release-Entwurf. Mit der Freigabe sind alle Anhänge für die Empfänger am selben Release-Tag abrufbar.

### Steuerungsserver und Bedienung

<a id="sp-02"></a>
**SP-02 · Ein zentraler Steuerungsserver.** Ein einziger Steuerungsserver nimmt Testaufträge direkt als Batches entgegen und verwaltet eine gemeinsame Warteschlange aller zugelassenen Batches.

<a id="sp-02-01"></a>
**SP-02.01 · Dauerhafte Steuerungsdaten in SQLite 3.** Der Steuerungsserver speichert Versuche, Ergebnisse, Artefaktzuordnungen, Bestätigungszustände und Laufzeitmessungen dauerhaft in SQLite 3 auf dem Steuerungshost.

<a id="sp-02-02"></a>
**SP-02.02 · Unbeaufsichtigte SSH-Anmeldung.** Der Server kann sich an jedem geeigneten, als Runner registrierten Rechner per SSH-Public-Key-Authentifizierung ohne interaktive Eingabe anmelden, wenn das SSH-Ziel erreichbar ist und das Zielkonto den öffentlichen Schlüssel des Servers zulässt. Passwort- und interaktive Anmeldung sind ausgeschlossen.

<a id="sp-02-03"></a>
**SP-02.03 · Registrierten SSH-Hostschlüssel prüfen.** Der Server prüft den SSH-Hostschlüssel eines Runners gegen den registrierten Schlüssel, bevor er ihm Arbeit überträgt.

<a id="sp-02-04"></a>
**SP-02.04 · SSH-Verbindungen wiederverwenden.** Der Server verwendet die authentifizierte SSH-Verbindung eines Runners für weitere Übertragungen wieder.

<a id="sp-02-05"></a>
**SP-02.05 · Gemeinsames Slotlimit eines Hosts.** Das wirksame Worker-Limit eines Hosts gilt für alle gleichzeitig belegten Slots. Reguläre, Lern- und Beschleunigungsversuche zählen mit. Während einer exklusiven Kalibrierreihe ist das Kandidatenlimit gemäß SP-14.04 wirksam.

<a id="sp-02-06"></a>
**SP-02.06 · Slotlimit im Betrieb senken.** Ein bestätigtes neues Slotlimit gilt sofort für neue Starts. Während einer Hostkalibrierung gilt die Reservierung gemäß SP-14.04. Beim Absenken laufen bestehende Versuche aus. Neue Starts warten, bis wieder Kapazität unter dem Limit frei ist.

<a id="sp-02-07"></a>
**SP-02.07 · Steuerungshost als Runner.** Der Steuerungshost kann über SSH als gewöhnlicher Runner mit denselben Regeln für Kapazität, Ausführung und Bereinigung registriert werden.

<a id="sp-02-08"></a>
**SP-02.08 · Produktkomponenten in Rust.** Der gesamte ShardPacer-Produktcode ist in Rust implementiert. Das umfasst Server, Scheduler, Dispatcher, SSH-Transport, Runner-Steuerung, CLI, Monitor und sämtliche von ShardPacer bereitgestellten Testadapter einschließlich der Pytest-Hook-Anbindung. Die Verteilungsentscheidung liegt beim Rust-Scheduler. Zur Ausführung eingereichter Python-Tests verwendet der Runner den Interpreter und Pytest der gebundenen Testumgebung.

<a id="sp-02-09"></a>
**SP-02.09 · Runner während eines laufenden Batches hinzufügen.** Während ein Batch läuft, kann der Bediener einen weiteren Runner mit runner add registrieren. Sobald SSH-Anmeldung und Hostschlüsselprüfung erfolgreich sind, berücksichtigt der Scheduler die freien, geeigneten Slots des Runners bei der nächsten Zuteilung nach der geltenden Batch-Rangfolge. Hat nur dieser Runner einen freien, geeigneten Slot für einen startbereiten Test des vorrangigen Batches, startet der Test dort unter derselben Batch-ID. Dafür sind weder ein Neustart des Steuerungsservers noch eine erneute Einreichung nötig. Bereits laufende Versuche laufen unter ihrer bisherigen Versuchs-ID weiter.

<a id="sp-02-10"></a>
**SP-02.10 · Runner geordnet aus der Verteilung nehmen.** Mit der bestätigten Abmeldung speichert der Server den Zustand draining und beendet die Vergabe weiterer Freigaben. Reine Vormerkungen fallen sofort weg. Bereits versandte Freigaben bleiben bis zum nachgewiesenen Entzug oder zur Klärung ihrer Annahme der bisherigen Belegung zugeordnet. Auch eine offene Session erhält keine weitere Freigabe für einen unabhängigen Test. Ein begonnener unteilbarer Verbund erreicht seine sichere Grenze. Ergebnisse, Einzelbestätigungen und Bereinigung werden unter den bisherigen Kennungen auch nach Wiederverbindung abgeschlossen. Erst nach Freigabe aller Belegungen endet die Abmeldung.

<a id="sp-02-11"></a>
**SP-02.11 · Linux als Plattform für Steuerung und Runner.** Version 1 unterstützt Linux als Betriebssystem für den Steuerungsserver und die Runner. Jeder produktive Testaufruf wird auf einem geeigneten Linux-Runner ausgeführt.

<a id="sp-02-12"></a>
**SP-02.12 · Ergebnisse auf eigenem SQLite-Schreibthread dauerhaft bestätigen.** Ein eigener Schreibthread des Steuerungsservers verwendet rusqlite mit einer dauerhaften SQLite-Verbindung und wiederverwendeten vorbereiteten Anweisungen. Ergebnisübernahme und dauerhafter Commit laufen abseits der Zuteilung. Der Server bestätigt jeden Versuch erst nach dauerhafter Übernahme aller zu seinem Ausgang gehörenden Pflichtartefakte und erfolgreichem Commit seiner Zuordnung. Ein Schreibfehler lässt die Lieferung unbestätigt.

<a id="sp-02-13"></a>
**SP-02.13 · Steuerung unabhängig vom Terminal als Benutzerdienst betreiben.** Der Steuerungsserver läuft auf Linux dauerhaft unter einem Benutzerkonto ohne Root-Rechte. Das Öffnen, Schließen oder Trennen eines Clients oder Monitors lässt laufende Aufträge und den weiter erreichbaren Dienst unberührt.

<a id="sp-14"></a>
**SP-14 · Kalibrierung ausdrücklich starten.** Die Kalibrierung der Workerzahl eines ausgewählten Hosts wird ausdrücklich gestartet. Reguläre Batches verändern die Workerzahl nicht selbsttätig.

<a id="sp-14-01"></a>
**SP-14.01 · Vergleichbare Kalibrierläufe.** Jede zulässige Workerzahl der übergebenen Kandidatenliste wird auf demselben Host mit derselben vollständigen Testliste, Python-Umgebung und vergleichbaren Disk- und Cachebedingungen geprüft.

<a id="sp-14-02"></a>
**SP-14.02 · Vollständige Wanduhrdauer messen.** Maßzahl je Workerzahl ist die tatsächlich gemessene Gesamtdauer des abgeschlossenen Kalibrierbatches. Zeitfenster und anteilige Hochrechnungen ersetzen diese Messung nicht.

<a id="sp-14-03"></a>
**SP-14.03 · Schnellste gültige Workerzahl übernehmen.** ShardPacer zeigt die gültigen Laufzeiten und Ergebnisse je Kandidat und speichert für den Host die Workerzahl mit der kürzesten gültigen Gesamtdauer. Fehlgeschlagene oder unvergleichbare Läufe zählen nicht als gültige Messungen. Bei exakt gleicher kürzester gemessener Dauer gewinnt die kleinere Workerzahl. Fehlt jeder gültige Kandidat, endet die Reihe mit Diagnose und bisherigem Dauerlimit.

<a id="sp-14-04"></a>
**SP-14.04 · Zielhost für eine Kalibrierreihe reservieren.** Je Host kann genau eine Kalibrierreihe reserviert sein. Bis zur Freigabe weist die CLI eine zweite Reihe und eine manuelle Änderung des Dauerlimits auf diesem Host mit Exitcode 2 und der aktiven Kalibrier-ID zurück. Neue reguläre Starts und Nachforderungen auf diesem Host warten. Begonnene Ausführungseinheiten, Transfers und Cleanup laufen bis zur Freigabe aus. Erst danach gilt je Kalibrierkandidat dessen zulässige Workerzahl als vorübergehendes Slotlimit. Alle übrigen Hosts bedienen weiterhin ihre Batches.

<a id="sp-14-05"></a>
**SP-14.05 · Dauerlimit erst nach erfolgreicher Kalibrierung ändern.** Bis zur erfolgreichen Auswertung bleibt das gespeicherte Dauerlimit des Hosts erhalten. Der Server übernimmt das Ergebnis einmalig und atomar. Bei Abbruch oder einer endgültig ungültigen Reihe verwirft er das Kandidatenlimit, lässt begonnene Arbeit geordnet auslaufen und stellt das vorherige Dauerlimit wieder wirksam. Der Wiederanlauf erhält die Zuordnung zur Kalibrier-ID.

<a id="sp-15"></a>
**SP-15 · Vollständig skriptbare Kommandozeile.** Alle Bedien- und Verwaltungsaufgaben stehen über shardpacer in Shell und CI ohne interaktives Terminal zur Verfügung. Clientbefehle verwenden das konfigurierte oder ausdrücklich angegebene Serverziel.

<a id="sp-15-01"></a>
**SP-15.01 · Steuerungsdienst per CLI betreiben.** Die CLI kann den zentralen Dienst starten, seinen Zustand abfragen und ihn geordnet stoppen. Nach dem Wiederanlauf bleiben angenommene Aufrufe und bestätigte Ergebnisse abrufbar.

<a id="sp-15-02"></a>
**SP-15.02 · Batch-Priorität per CLI bedienen.** Mit batch submit --priority WERT lässt sich die Anfangspriorität angeben. batch set-priority BATCH WERT ändert die Priorität eines offenen Batches anhand seiner ID. batch show BATCH und die JSON-Ausgabe liefern den zuletzt bestätigten Wert im Feld batch_priority.

<a id="sp-15-03"></a>
**SP-15.03 · Runner per CLI verwalten.** Die CLI kann Runner mit SSH-Ziel und Slots registrieren, anzeigen, prüfen, umkonfigurieren und abmelden. Bei der Abmeldung enden neue Zuteilungen. Laufende Arbeit wird geordnet abgeschlossen. Die bestätigte Abmeldung und ihre sichere Fertigstellung folgen SP-02.10.

<a id="sp-15-04"></a>
**SP-15.04 · Testauswahl vollständig und skalierbar übergeben.** Bei Testadaptern akzeptiert batch submit die vollständige Collection, wiederholbare einzelne Auswahlkennungen oder eine UTF-8-Liste aus Datei oder Standardeingabe. Für Pytest sind dies vollständige Node-IDs. Ein Skriptauftrag ab V3 verwendet die Auftragsbeschreibung nach SP-15.20. Zwei getrennte Aufrufe mit je 30.000 Node-IDs behalten ihre jeweilige Auswahl.

<a id="sp-15-05"></a>
**SP-15.05 · Nur vollständige, nichtleere Aufrufe annehmen.** Der Server gibt den Batch erst nach vollständig übermittelter und erfolgreich aufgelöster Auswahl frei. Eine leere Auswahl, fehlerhafte Gruppenvorgaben und ein Collection-Fehler der übergebenen Auswahl führen zur atomaren Ablehnung mit Exitcode 2. Weder ein abgebrochener Upload noch eine teilweise erfolgreiche Collection hinterlassen einen startbaren Teilbatch.

<a id="sp-15-06"></a>
**SP-15.06 · Einreichung mit Request-ID wiederholen.** Eine Request-ID bindet je angegebener Codequelle atomar genau einen vollständigen Auftrag samt Batch-ID, Auswahl, zusammengefassten Benutzervorgaben für Testgruppen, Einzelaufruf-Option, ursprünglicher Einreichpriorität und ursprünglich aufgelöstem Snapshot. Auch nach Live-Prioritätsänderung oder Branch-Wechsel erhält eine identische Wiederholung dieselbe Batch-ID und die gespeicherte Auswahl.

<a id="sp-15-07"></a>
**SP-15.07 · Abweichenden Auftrag unter gleicher Request-ID ablehnen.** Unterscheiden sich ursprüngliche Auftragsdaten einschließlich Testgruppen, Einzelaufruf-Option oder Einreichpriorität bei Wiederverwendung einer gebundenen Request-ID, weist der Server die Einreichung mit Exitcode 2 ab. Der bereits angenommene Auftrag bleibt erhalten.

<a id="sp-15-08"></a>
**SP-15.08 · Batch-ID nach dauerhafter Annahme ausgeben.** Nach dauerhafter Annahme gibt batch submit im Textmodus allein die Batch-ID und in der JSON-Ausgabe das Feld batch_id zurück. Der angenommene Batch läuft unabhängig vom Client weiter.

<a id="sp-15-09"></a>
**SP-15.09 · Ersten dauerhaften Batch-Endzustand erhalten.** Bei konkurrierendem regulärem Abschluss, bestätigtem Abbruch oder endgültigem Infrastrukturfehler entscheidet der erste dauerhaft festgeschriebene Endzustand. Beim regulären Abschluss wird der Ausgang mit dem letzten Pflichtresultat im selben Transaktionsschritt festgeschrieben. Der Endübergang beendet die Vergabe neuer Freigaben. Zuvor versandte Freigaben und verspätete Versuchsdaten werden unter der ursprünglichen Belegung abgeglichen. Der gespeicherte Endzustand bleibt verbindlich.

<a id="sp-15-10"></a>
**SP-15.10 · Unterbrochenes Warten wiederaufnehmen.** Vorübergehender Verbindungsverlust, fehlender Fokus, belegte Slots und ausstehende Bestätigung halten den Batch offen. Ein Client kann das Warten mit derselben Batch-ID fortsetzen und erhält den gespeicherten Zustand.

<a id="sp-15-11"></a>
**SP-15.11 · Neue Starts nach Batch-Ende sperren.** Ein bestätigter Endzustand beendet neue Startfreigaben. Bereits begonnene Versuche laufen bis zur sicheren Grenze und liefern ihre Pflichtdaten weiter. Nie gestartete Tests bleiben als solche erkennbar.

<a id="sp-15-12"></a>
**SP-15.12 · Hilfe und maschinenlesbare Ausgabe.** Die CLI beschreibt Syntax, Optionen und Beispiele pro Befehlsgruppe und Unterbefehl. Die dokumentierte JSON-Ausgabe ist für Skripte maschinenlesbar und getrennt von Diagnosen. Der Rust-Client verwendet clap für Optionen, Unterbefehle und Hilfe. Er wertet die Argumente einmal je CLI-Aufruf aus. Die Zuteilung einzelner Tests führt keinen CLI-Parser aus.

<a id="sp-15-13"></a>
**SP-15.13 · Exitcodes unterscheiden.** Die CLI unterscheidet Erfolg (0), fachliche Fehlschläge bei batch wait (1), einschließlich fehlender Pflichtausgaben eines regulär beendeten V3-Skripts, ungültige oder abgewiesene Eingaben (2), Infrastruktur- oder Verbindungsfehler (3) und bestätigten Batch-Abbruch (4). Der Abruf vorhandener Ergebnisse kann auch bei Testfehlern erfolgreich sein.

<a id="sp-15-14"></a>
**SP-15.14 · Ergebnisse und Versuchshistorie abrufen.** Die CLI kann Ergebnisse, einzelne Versuche, Logs, Pflichtartefakte und Laufzeitwerte nach ihrer Zuordnung am zentralen Server abrufen. Eine Abfrage erhält den tatsächlich gespeicherten Zustand. Über timing remeasure kann der Bediener die einmalige Nachmessung nach SP-09.08 vormerken.

<a id="sp-15-15"></a>
**SP-15.15 · Konfiguration per CLI verwalten.** Die CLI zeigt gültige Einstellungen und wirksame Werte und wendet zulässige Änderungen mit dem dokumentierten Konfigurationsbefehl an.

<a id="sp-15-16"></a>
**SP-15.16 · Kalibrierung per CLI bedienen.** Die CLI startet eine Kalibrierreihe für Host, Snapshot, Umgebung, Testliste und Workerzahlen, zeigt ihre Ergebnisse und das wirksame Limit an und kann die Reihe über calibration cancel ID geordnet abbrechen.

<a id="sp-15-17"></a>
**SP-15.17 · Optionale Testgruppen beim Einreichen angeben.** Der Aufrufer kann jeder Pytest-Auswahl bei batch submit optional Gruppen aus vollständigen Pytest-Node-IDs mitgeben. Die Gruppenvorgaben gelten nur für diesen Batch. Die CLI unterstützt die wiederholbare Option --group und für große Listen --groups-from DATEI. Beide Formen sind ohne Datei im getesteten Repository nutzbar.

<a id="sp-15-18"></a>
**SP-15.18 · Gesamte Testauswahl als einen Pytest-Aufruf einreichen.** Bei jeder Auswahlform kann der Aufrufer mit --single-session alle ausgewählten Tests zu einer verbindlichen Ausführungseinheit zusammenfassen. Ein geeigneter Runner führt sie in der regulären Collection-Reihenfolge in einem Pytest-Aufruf mit gemeinsamem Fixture-Zustand aus. Die Vorgabe gehört zu den ursprünglichen Daten der Request-ID. Jeder Test behält seine eigenen Ergebnisse und Zeiten.

<a id="sp-15-19"></a>
**SP-15.19 · Testadapter beim Einreichen auswählen (V2).** In Version 2 können test list und batch submit mit --adapter cargo die Rust-Tests des gewählten Stands adressieren. Ohne Adapteroption gilt weiterhin Pytest. Der Server bindet die gewählte Adapterkennung an den Batch und seine Request-ID, auch wenn dieselbe Codequelle Python- und Rust-Tests enthält.

<a id="sp-15-20"></a>
**SP-15.20 · Skriptauftrag mit externer Beschreibung einreichen (V3).** Die CLI nimmt mit batch submit --adapter script --job-from DATEI oder --job-from - eine versionierte JSON-Beschreibung zusätzlich zu Codequelle, Snapshot und Umgebung an. Version 1 des Formats beschreibt je Einreichung einen Prozess durch argv, eine Zuordnung von Eingabenamen zu lokalen Quelldateien oder geprüften SHA-256-Objektreferenzen und eine Liste erforderlicher Ergebnisdateien oder Verzeichnisse. Die optionalen Freigaben repeat_safe und parallel_safe haben den Standardwert false. Unbekannte Formatversionen, unzugängliche Eingaben und unzulässige Pfade liefern eine Diagnose vor der Annahme. Der Auftrag erfordert keine ShardPacer-Datei im Repository.

### Testausführung und Isolation

<a id="sp-03"></a>
**SP-03 · Unterstützte Pytest-Versionen.** In Version 1 liefert ShardPacer ausschließlich den Pytest-Adapter aus. Er führt Python-Tests mit Pytest ab 9.0.0 bis ausschließlich 10.0.0 unter einer kompatiblen Python-Umgebung ab 3.10 aus. Die Integration wird an der unteren Grenze und der vorgesehenen Referenzversion geprüft.

<a id="sp-03-01"></a>
**SP-03.01 · Python-Umgebung an Fingerprint binden.** Vor dem Start prüft der Runner Interpreter, ABI, Plattform, Pytest, erforderliche Plugins und Abhängigkeiten anhand des Umgebungsfingerprints. Der Versuch enthält den tatsächlich verwendeten Fingerprint.

<a id="sp-03-02"></a>
**SP-03.02 · Geprüfte Umgebungen wiederverwenden.** Der Runner verwendet eine passende geprüfte Umgebung erneut. Bei einem Miss baut er die Umgebung isoliert auf und veröffentlicht sie erst nach erfolgreicher Prüfung. Während der Nutzung bleibt sie geschützt.

<a id="sp-03-03"></a>
**SP-03.03 · Snapshot und Testauswahl binden.** Ein Batch bindet Produktcode, Testcode, relevante Konfiguration, Adapter, Umgebung und Auswahl an den aufgelösten Stand.

<a id="sp-03-04"></a>
**SP-03.04 · Parametrisierte Tests eindeutig zuordnen.** Der Adapter liefert Pytest-Node-ID und logische Testidentität einschließlich Parametern. Unterschiedliche Anzeigenamen dürfen nur bei eindeutig geprüftem Parameterbezug zusammengeführt werden.

<a id="sp-03-05"></a>
**SP-03.05 · Pytest ohne xdist verteilen.** Die ShardPacer-Verteilung läuft ohne pytest-xdist als Laufzeitabhängigkeit. Auf dem Zielhost führt Pytest die ausgewählten Tests und Fixtures aus.

<a id="sp-03-06"></a>
**SP-03.06 · Pytest-Ausgänge einzeln melden.** Der Adapter meldet pro Test und Versuch den Ausgang samt Subtests, Fehlerdetails, Phasenzeiten sowie Log- und Artefaktverweisen. Skip, XFail, XPass und Fehler bei Collection, Setup und Teardown bleiben unterscheidbar. Eine Collection-Diagnose vor Annahme wird gemäß SP-03.16 korreliert.

<a id="sp-03-07"></a>
**SP-03.07 · Ergebnis bis zum Fixture-Abbau vorläufig halten.** Solange ein für den Testausgang erforderlicher Teardown aussteht, bleibt die Meldung vorläufig. Der Adapter ordnet einen Fehler im gemeinsamen Abbau den betroffenen Tests wie in der Referenzausführung zu.

<a id="sp-03-08"></a>
**SP-03.08 · Gemeinsame Session freigeben.** Der Adapter unterstützt auf einem belegten Slot eine frische Pytest-Session, die einen einzelnen Batch, Snapshot und Umgebungsfingerprint bindet. Begünstigt die Fortführung den erwarteten Batchabschluss, führt er weitere freigegebene, nachweislich kompatible Tests über Transportblockgrenzen hinweg im selben Pytest-Aufruf aus. Er erhält die reguläre Fixture-Lebensdauer, isolierte Versuchsschreibdaten, Einzelergebnisse und den geprüften sauberen Zustand an jeder zulässigen Testgrenze. Ein unabhängig verteilbarer Test ohne Kompatibilitätsfreigabe läuft im eigenen Prozess. Vorgegebene oder fachlich notwendige Gruppen behalten ihren gemeinsamen Aufruf.

<a id="sp-03-09"></a>
**SP-03.09 · Unteilbare Fixture-Verbünde.** Ein zwingend gemeinsamer Fixture-Verbund läuft nur als sicher isolierbare Einheit und darf nur an seiner sicheren Grenze unterbrochen werden. Bei fehlender Eignung meldet der Adapter den Grund vor dem Start.

<a id="sp-03-10"></a>
**SP-03.10 · Plugin-Auswahl je Snapshot.** Ein geprüftes Profil darf benötigte Plugins ausdrücklich laden und Autoload abschalten. Bei ungeprüfter Verträglichkeit gelten die Plugin-Einstellungen des Snapshots einschließlich der Assertion-Ausgabe.

<a id="sp-03-11"></a>
**SP-03.11 · Eignung und sichere Wiederholung melden.** Der Adapter meldet je Aufgabe, welche Runner zulässig sind und ob eine erneute oder parallele Ausführung sicher ist. Diese Freigabe gilt bei Lernen, Kopien und Infrastrukturwiederholungen.

<a id="sp-03-12"></a>
**SP-03.12 · Unveränderte Pytest-Repositories ausführen.** Kann Pytest die gewählte Testauswahl im unterstützten Versionsbereich mit ihren regulären Abhängigkeiten und Ressourcen auf einem geeigneten Runner ausführen, muss ShardPacer sie aus demselben unveränderten Checkout ausführen können. ShardPacer verwendet den angegebenen Snapshot, die vorhandene Pytest-Konfiguration, Fixtures und benötigten Plugins. Eigene Dateien, Marker, Hooks, Änderungen am Testcode oder Gruppenangaben für ShardPacer sind dafür nicht erforderlich.

<a id="sp-03-13"></a>
**SP-03.13 · Eine Testgruppe in einem Pytest-Aufruf ausführen.** Die Mitglieder einer beim Einreichen vorgegebenen oder vom Adapter als zwingend erkannten Gruppe laufen auf demselben Runner im selben Pytest-Prozess und in derselben Session. Der Adapter erhält die reguläre Pytest-Reihenfolge, die Fixture-Lebensdauer und den gemeinsamen Sitzungszustand. Jeder Test behält seine eigenen Ergebnisse und Zeiten.

<a id="sp-03-14"></a>
**SP-03.14 · Pytest-Tests standardmäßig einzeln verteilen.** Der Scheduler behandelt jeden ausgewählten Test standardmäßig als einzeln verteilbar. Das gilt auch bei Gruppen für andere Tests desselben Batches. Eine Gruppenangabe für diesen Test oder die Wahl von --single-session für die gesamte Auswahl bindet ihn an seine Gruppe. Ein gesonderter Unabhängigkeitsnachweis ist für die Einzelverteilung nicht erforderlich. Erkennt der Adapter eine zwingende gemeinsame Ausführung, hält er den betroffenen Verbund zusammen. Ohne ausdrückliche Gruppenvorgabe läuft die gesamte Auswahl gemeinsam, wenn dieser konkrete Befund keine engere Abgrenzung zulässt. Der Adapter meldet den Grund.

<a id="sp-03-15"></a>
**SP-03.15 · Versionierte Nachrichten zwischen Server und Pytest-Adapter.** Der Rust-Server und der Testadapter übertragen UTF-8-kodierte JSON Lines über den bestätigten SSH-Kanal. In V1 ist der Endpunkt auf dem Runner der Pytest-Adapter. Jede vollständige Nachricht besteht aus einem JSON-Objekt und einem abschließenden LF und trägt Version (anfangs `version: 1`) und Typ. Start, Versuchsabschluss und dessen ACK tragen Batch-, Test- und Versuchs-ID. Startnachrichten binden außerdem Zielhost und Belegungs-ID für den Abgleich wiederholter Freigaben. Eine Collection-Diagnose vor der Annahme verwendet ihre Collection-ID und den Snapshot gemäß SP-03.16. Eine unvollständige Zeile löst keine Zustandsänderung aus. Eine unbekannte Version wird vor Verarbeitung gemeldet. Der Steuerungsserver und der Pytest-Adapter verarbeiten die kleinen Steuer- und Ergebnisnachrichten an beiden Endpunkten in Rust mit Serde und serde_json. Binäre Nutzdaten und große Artefakte gehen getrennt als SSH-Bytestrom.

<a id="sp-03-16"></a>
**SP-03.16 · Fehler bei der Ermittlung der Testauswahl melden.** Scheitert die Collection vor der Batchannahme, meldet der Adapter einen eigenen Fehler zur Collection-ID und zum aufgelösten Snapshot mit betroffenem Modul oder Plugin und der Pytest-Diagnose. Eine schon teilweise ermittelte Auswahl wird vollständig abgewiesen. Es entstehen weder Teststarts noch ein angenommener Batch.

<a id="sp-03-17"></a>
**SP-03.17 · Testwerkzeuge über einen gemeinsamen Adaptervertrag anbinden.** Der Rust-Scheduler verwendet für Zuteilungen die vom Adapter gelieferten Testidentitäten, Ausführungseinheiten, Gruppengrenzen, Eignung und Angaben zur sicheren Wiederholung oder parallelen Ausführung. Auswahlkennungen behandelt er als undurchsichtige Werte. Der Adapter übernimmt Vorbereitung, Ermittlung der Tests und Ausführung und meldet Ausgang, Zeiten und Artefaktverweise in der gemeinsamen Form. Ein weiterer lokal auf Linux ausführbarer Testadapter lässt sich anbinden, ohne die fachliche Logik für Batchpriorität, Slotvergabe, Laufzeitlernen oder dauerhafte Einzelbestätigung zu ändern.

<a id="sp-03-18"></a>
**SP-03.18 · Rust-Tests mit Cargo auf Linux ausführen (V2).** Version 2 führt zusätzlich Rust-Unit- und Integrationstests aus gewöhnlichen Cargo-Projekten mit dem Standard-Testharness auf Linux aus. Der Cargo-Adapter bereitet die Testprogramme für den eingereichten Snapshot und die gewählte Buildkonfiguration vor, ermittelt Tests je Paket und Testziel und kann sie einzeln auswählen. Er meldet Ergebnisse und Pflichtartefakte über den bestehenden Adaptervertrag. Vorhandene Cargo-Projekte benötigen dafür keine ShardPacer-Datei.

<a id="sp-03-19"></a>
**SP-03.19 · Skriptprozess in der deklarierten Linux-Umgebung ausführen (V3).** Der Skriptadapter startet den angegebenen Prozess mit seiner Argumentliste in der zum Auftrag passenden Linux-Umgebung. Das Profil bindet die erforderlichen Versionen von Interpreter, Programmen und Bibliotheken einschließlich ihrer Laufzeitkonfiguration. Der Runner prüft das Profil vor dem Start. Fehlt auf allen geeigneten Runnern die Umgebung, bleibt der Auftrag mit erkennbarem Wartegrund offen. Ein Prozess bildet eine unteilbare Einheit. Ein neuer Start nach unklarem Ausgang setzt die erklärte Wiederholbarkeit voraus, eine parallele Endkopie zusätzlich die erklärte Sicherheit gleichzeitiger Ausführung.

<a id="sp-03-20"></a>
**SP-03.20 · Registrierte C/C++-Tests mit CTest ausführen (V3).** Mit --adapter ctest listet test list die von CTest registrierten Tests eines gewöhnlichen CMake-Projekts auf Linux auf. batch submit führt die gewählte Teilmenge aus. Der Adapter bindet Snapshot, Toolchain und Buildkonfiguration, erhält registrierte Fixture- und Ordnungsabhängigkeiten und ordnet jedem ausgewählten CTest-Test den nativen Ausgang zu. Erforderliche Fixture-Aufbauten und -Abbauten laufen wie im direkten CTest-Aufruf der Teilmenge. Ein reines DEPENDS ordnet bereits ausgewählte Tests und erweitert die Auswahl nicht. Tests mit derselben Ressourcensperre laufen innerhalb dieser Auswahl zeitlich getrennt. Kann der Adapter eine solche Grenze bei der Verteilung nicht erhalten, führt er die betroffene Auswahl in einem gemeinsamen nativen CTest-Aufruf aus. Ein als ein Test registriertes Programm bleibt eine Einheit. Das Projekt benötigt dafür keine ShardPacer-Datei.

<a id="sp-03-21"></a>
**SP-03.21 · Flutter-Unit- und Widget-Tests auf Linux ausführen (V3).** Mit --adapter flutter listet test list die lokal mit flutter test ausführbare Unit- und Widget-Auswahl eines gewöhnlichen Flutter-Projekts auf. batch submit führt die gewählte Teilmenge mit dem gebundenen Flutter-SDK auf dem Linux-Host aus. Auswahl und Kennungen unterscheiden mindestens die Testdateien. Gemeinsam auszuführende Fälle bleiben zusammen. Der Adapter meldet die Ausgänge in der gewählten, gelisteten Granularität und erhält die nativen Einzelmeldungen. Das Projekt benötigt dafür keine ShardPacer-Datei. Gerätegebundene Integrationstests liegen außerhalb dieses Adapters.

<a id="sp-03-22"></a>
**SP-03.22 · Lokale Kotlin- und Java-Tests für Android auf der JVM ausführen (V3).** Mit --adapter android-jvm listet test list lokale Kotlin- und Java-Tests eines gewöhnlichen Android-Gradle-Projekts für das gewählte Modul und die Buildvariante auf. batch submit führt die Auswahl über dessen lokalen Unit-Test-Task auf der Linux-JVM aus. Der Adapter bindet Gradle-Wrapper, geeignetes JDK und die vom Projekt benötigten Android-SDK-Komponenten. Modul und Variante unterscheiden gleichnamige Auswahlen. Die Ausgänge sind dem Auswahlumfang zugeordnet. Das Projekt benötigt dafür keine ShardPacer-Datei. Instrumentierte Tests, Geräte und Emulatoren gehören nicht zu diesem Adapter.

<a id="sp-07"></a>
**SP-07 · Isolierte Schreibumgebung je Versuch.** Jeder Versuch erhält auf Disk eigene Schreibpfade für Arbeitsverzeichnis, temporäre Daten, Test-Home, Caches, Artefakte und erzeugte Konfiguration. Diese Zuordnung gilt auch bei einem System-Temp im RAM sowie für Kindprozesse.

<a id="sp-07-01"></a>
**SP-07.01 · Schreibisolation vor Start nachweisen.** Ein Test mit Zugriff auf dauerhafte Hostpfade darf nur bei nachgewiesener vollständiger Isolation oder sicherer Rücksetzung laufen. Fehlt der Nachweis, meldet der Runner die fehlende Eignung vor dem Start.

<a id="sp-07-02"></a>
**SP-07.02 · Versuchsschreibdaten zurücksetzen.** Nach dem Einzel-ACK entfernt und prüft der Runner die ausschließlich dem Versuch zugehörigen Schreibdaten. Gemeinsamen Fixture- und Sitzungszustand einschließlich noch benötigter Dateien erhält er bis zur sicheren Gruppengrenze. Restprozesse beendet er an der für den Einzelversuch oder die Gruppe zulässigen Grenze und prüft die Bereinigung.

<a id="sp-07-03"></a>
**SP-07.03 · Slot erst nach ACK und Cleanup freigeben.** Die Freigabe vergleicht die gemeldete Belegungs-ID atomar mit der aktuellen. Alle in dieser Belegung gestarteten Versuche müssen einzeln bestätigt und die Rücksetzung geprüft sein. Doppelte und verspätete Freigaben lassen spätere Belegungen bestehen.

<a id="sp-07-04"></a>
**SP-07.04 · Wiederanlauf des Runners.** Nach einer Unterbrechung gleicht der Runner eigene Starts, Prozesse und Versuchsverzeichnisse mit dem Server ab. Die Startannahme und eine bestätigte Sperre einer unbenutzten Freigabe überdauern den Neustart. Nach Wiederverbindung gleicht der Runner die aktuelle Belegung ab, bevor er ausstehende Nachrichten ausführt. Bei unklarem Prozessausgang zeigt der Server den Wartegrund. Unbestätigte Pflichtdaten stellt der Runner erneut zu. Verwaiste Bereiche bereinigt er erst nach Prozessende und Bestätigung.

<a id="sp-07-05"></a>
**SP-07.05 · Fehlgeschlagene Bereinigung sperrt den Worker.** Bei unvollständiger Rücksetzung meldet der Runner cleanup_failed an Server und Monitor. Der betroffene Worker bleibt bis zur geprüften Wiederherstellung für neue Starts gesperrt.

<a id="sp-07-06"></a>
**SP-07.06 · Mindestfreiraum vor neuen Starts prüfen.** Der Runner prüft den freien Platz vor jedem Start gegen die je Host einstellbare Schwelle. Eine Einstellung von 10 GB muss möglich sein. Bleibt der Platz nach zulässigem Aufräumen zu knapp, warten neue Starts mit sichtbarem Grund.

<a id="sp-07-07"></a>
**SP-07.07 · Aktive Arbeitsbereiche bei Platzmangel schützen.** Beim Freiräumen löscht der Runner nur freigegebene verwaiste oder unvollständig bereinigte Umgebungen, die ältesten zuerst. Er schützt aktive Bereiche und Daten mit ausstehender Bestätigung.

<a id="sp-07-08"></a>
**SP-07.08 · Tatsächlichen Platzmangel melden.** Scheitert ein Schreibzugriff an Platzmangel, meldet der Runner den Dateisystemfehler mit Versuchs-ID und Phase. Ein sicherer Neuversuch setzt ausreichend freien Platz voraus.

<a id="sp-07-09"></a>
**SP-07.09 · Eingaben, Arbeitsbereich und Ergebnisse des Skripts trennen (V3).** Jeder Skriptversuch erhält den geprüften Code und seine benannten Eingaben schreibgeschützt sowie ein eigenes beschreibbares Arbeitsverzeichnis und ein leeres beschreibbares Ergebnisverzeichnis. Der Adapter setzt das Arbeitsverzeichnis als Prozess-Arbeitsverzeichnis und ersetzt {code}, {inputs}, {work} und {results} in den einzelnen Argumenten durch die jeweiligen absoluten Pfade. Er lässt nur eindeutig benannte Eingaben und deklarierte Ergebnisziele innerhalb der jeweiligen Wurzel zu und prüft beim Einsammeln auch auf außerhalb liegende Linkziele.

### Übertragung und Caches

<a id="sp-04"></a>
**SP-04 · Manifest je Transportblock.** Jeder Transportblock bindet Block-ID, Repository und Snapshot, Adapterkennung, die vom Adapter gelieferten Einheitenkennungen und die Umgebung an ein Manifest mit Dateipfaden, Inhaltsprüfsummen und Größen.

<a id="sp-04-01"></a>
**SP-04.01 · SSH-Datenstrom sicher bereitstellen.** Der Runner verarbeitet den Transport stückweise mit Flusskontrolle. Arbeitspfad, Archivpfad und Symlink dürfen beim Entpacken nur Schreibziele im zugewiesenen Bereich erreichen.

<a id="sp-04-02"></a>
**SP-04.02 · Teilbare Blöcke begrenzen.** Der Dispatcher begrenzt jede Transportlieferung nach konfigurierter Testzahl, Nutzbytes und verfügbarem Platz. Eine Transportblockgrenze allein beendet keine kompatible Pytest-Session. Vorgegebene Gruppen und zwingende Fixture-Verbünde bleiben auch über mehrere Lieferungen je ein Pytest-Aufruf. Ein konfigurierter Richtwert für die Paketlaufzeit ergänzt die Transportgrenzen.

<a id="sp-04-03"></a>
**SP-04.03 · Einzelresultate im Block erhalten.** Auch in einem Transportblock bleiben Status, Ergebnis und Zeiten jedes Versuchs einzeln zugeordnet. Transport- und Gruppenzeiten werden getrennt von den individuellen Testlaufzeiten gemessen.

<a id="sp-04-04"></a>
**SP-04.04 · Teilbearbeitete Blöcke fortsetzen.** Nach einem Abbruch übernimmt der Server bestätigte Einzelresultate und klärt den tatsächlichen Stand der offenen Versuche vor einer erneuten Zuteilung.

<a id="sp-04-05"></a>
**SP-04.05 · Startgrenze gruppierter Arbeit.** Ein vor dem Fokuswechsel übertragener Block darf danach nur seine bereits begonnene, nachgewiesen nicht unterbrechbare Gruppe bis zur sicheren Grenze fortsetzen. Die Verzögerung des Fokuswechsels ist messbar.

<a id="sp-04-06"></a>
**SP-04.06 · Gigabyte-Dateien mit begrenztem Speicher streamen (V3).** ShardPacer überträgt einzelne Eingabe- und Ergebnisdateien auch oberhalb von 4 GiB in beiden Richtungen. Bytezahlen und Dateipositionen werden mit mindestens 64 Bit verarbeitet. Die Dateibytes fließen stückweise über einen Datenkanal der bestätigten SSH-Verbindung. JSON-Lines-Steuernachrichten enthalten Kennungen, Manifeste und Bestätigungen. Ein konfigurierbares Pufferbudget und eine begrenzte Zahl gleichzeitiger Transfers begrenzen den belegten Transferspeicher unabhängig von der Dateigröße. Tatsächlicher Speicherplatz und die konfigurierte Freiraumreserve gelten auch hier.

<a id="sp-04-07"></a>
**SP-04.07 · Unterbrochene Dateiübertragungen verifiziert fortsetzen (V3).** Bei einer Unterbrechung von Eingabe- oder Ergebnisübertragung setzt ShardPacer an den bereits gespeicherten und durch Prüfsumme bestätigten Teilen desselben Inhalts fort. Nur fehlende oder beschädigte Teile werden erneut übertragen. Vor der atomaren Veröffentlichung prüft der Empfänger Gesamtlänge und SHA-256. Ein Verbindungsabbruch beim Rücktransport eines beendeten Versuchs löst nur die erneute Datenzustellung mit derselben Versuchs-ID aus. Eine verlorene Bestätigung lässt sich erneut abrufen.

<a id="sp-04-08"></a>
**SP-04.08 · SHA-256 während der Dateiübertragung prüfen.** Server und Runner berechnen SHA-256 im Rust-Prozess mit RustCrypto sha2 fortlaufend beim Lesen zum Senden und beim Schreiben empfangener Nutzbytes. Vor atomarer Veröffentlichung prüft der Empfänger Gesamtlänge und SHA-256 gegen das Manifest. Ein ununterbrochener Transfer benötigt keinen weiteren vollständigen Dateidurchlauf allein zum Hashen. Eine begründete Nachprüfung gespeicherter Teile beim Wiederanlauf bleibt möglich.

<a id="sp-05"></a>
**SP-05 · Ein SSH-Vorpuffer je Runner-Host.** Alle Slots eines Hosts teilen höchstens einen kommenden Block aus Nutzbytes und Manifest im Prozess-RAM. Die Reservierung zählt vom Transferbeginn bis zur Übergabe an einen zugeteilten Worker oder zum sicheren Verwerfen.

<a id="sp-05-01"></a>
**SP-05.01 · Bereitstellung erst nach Worker-Zuteilung.** Prüfung, Veröffentlichung und Entpacken fehlender Inhalte beginnen mit der Zuteilung an einen freien, bereinigten Worker oder mit der vom Server bestätigten Übergabe einer Folgelieferung an die bereits gebundene Session an einer sicheren Grenze. Der Vorpuffer enthält bis dahin nur Transportbytes und Manifest. Der erste Aufruf durchläuft die Python-Vorbereitung. Eine fortgeführte Session verwendet die für denselben Snapshot geprüften Inhalte und gültigen Collection-Ergebnisse weiter. Für neu benötigte Module führt der Adapter die reguläre Pytest-Collection aus. Kann er deren Semantik in der laufenden Session nicht erhalten, startet er für diese Auswahl einen frischen Aufruf.

<a id="sp-05-02"></a>
**SP-05.02 · Hostweites RAM-Budget beim Vorladen.** Bei belegtem Puffer oder überschrittenem Budget wartet der nächste Vortransport. Ein freier Worker kann direkt über SSH beliefert werden. Steuerdaten, laufende Versuche und Ergebnisrücktransport haben Vorrang.

<a id="sp-05-03"></a>
**SP-05.03 · Vorpuffer vor Verwendung prüfen.** Der Runner prüft Batch, Fokus- und Plangeneration, Block und Snapshot vor Verwendung eines Puffers. Überholte oder unvollständige Puffer verwirft er. Erneute Zustellung löst keinen zweiten Start aus.

<a id="sp-05-04"></a>
**SP-05.04 · Transport und Vorbereitung getrennt messen.** Der Runner erfasst Vorladebeginn, fertigen Puffer, bereitgestellten Arbeitsbereich, Beginn und Ende der Python-Vorbereitung sowie Teststart getrennt. Zur Vorladung gehören Dauer, Nutzbytes und Belegung.

<a id="sp-06"></a>
**SP-06 · Gemeinsamer schreibgeschützter Disk-Snapshot.** Alle Worker eines Hosts lesen denselben verifizierten Disk-Snapshot aus Produktcode, Testcode und Konfiguration schreibgeschützt.

<a id="sp-06-01"></a>
**SP-06.01 · Keine ShardPacer-Größenobergrenze auf Disk.** ShardPacer setzt weder dem Disk-Code-Cache noch einem Arbeitsbereich eine Größenobergrenze. Ein Versuch kann den tatsächlich verfügbaren Platz seines Dateisystems nutzen.

<a id="sp-06-02"></a>
**SP-06.02 · Snapshots atomar veröffentlichen.** Jeder Snapshot ist an Codequelle, Revision und Inhaltsmanifest gebunden. Der Runner veröffentlicht nur vollständig geprüfte Objekte atomar, sodass auch konkurrierende Leser eine vollständige Version sehen.

<a id="sp-06-03"></a>
**SP-06.03 · Nur fehlende Inhaltsobjekte übertragen.** Über SSH werden für einen Snapshot nur fehlende verifizierbare Inhaltsobjekte übertragen. Identische unveränderliche Objekte dürfen über Revisionen und Repositories gemeinsam genutzt werden.

<a id="sp-06-04"></a>
**SP-06.04 · Aktive Referenzen vor Löschung schützen.** Für laufende oder reservierte Arbeit benötigte Cache-Objekte und verwendete Umgebungen bleiben auch bei konkurrierender Pflege und nach Wiederanlauf geschützt.

<a id="sp-06-05"></a>
**SP-06.05 · Unbenutzte Cache-Inhalte verdrängen.** Bei Platzmangel entfernt der Runner ausschließlich ungenutzte, rekonstruierbare ShardPacer-Objekte, die am längsten ungenutzten zuerst. Er prüft den freien Platz nach jeder Löschung und lässt eine weiterhin unmögliche Aufnahme warten.

<a id="sp-06-06"></a>
**SP-06.06 · Code-Cache für Eingaben und abgeschlossene Ausgaben gemeinsam nutzen (V3).** Der vorhandene persistente Disk-Code-Cache je Runner speichert neben Code-Snapshots auch unveränderliche Eingabe- und abgeschlossene Ergebnisobjekte. Objekte werden anhand von SHA-256 und Länge geprüft, atomar veröffentlicht und von allen Workern des Hosts gelesen. Liegt der identische, geprüfte Inhalt beim berechtigten Empfänger vor, werden nur die Manifestreferenzen übertragen. Ein gespeichertes Ergebnis kann als Eingabe eines späteren Auftrags dienen. Aktive Eingaben und die einzige Kopie eines noch unbestätigten Ergebnisses sind vor Verdrängung geschützt. Für den Abschluss zählt weiterhin die dauerhafte Übernahme auf dem Steuerungshost.

<a id="sp-06-07"></a>
**SP-06.07 · Geprüftes Code-Manifest pro unveränderlichem Snapshot wiederverwenden.** Tests und Folgeaufträge für denselben nachweislich unveränderten Snapshot verwenden sein geprüftes Code-Manifest gemeinsam. Der Dienst berechnet es nicht für jede Testfreigabe neu. Bei veränderten Codebytes prüft er den neuen Snapshot und leitet eine neue Testidentität ab. Ein Cache-Treffer spart Bereitstellung, jeder neue Batch erhält seine eigene Ausführung und Bestätigung.

<a id="sp-08"></a>
**SP-08 · Snapshot-Bytecode an seinen Ursprung binden.** Ein Treffer für Snapshot-Bytecode setzt übereinstimmenden Quellinhalt, Snapshot, Pfadzuordnung, Python-Implementierung, Cache-Tag, Optimierungsmodus und relevante Umgebung voraus. Bei unklarer Bindung oder Beschädigung lädt Python die Quelle.

<a id="sp-08-01"></a>
**SP-08.01 · Bytecode-Schreibregeln des Snapshots einhalten.** Die zusätzliche Cache-Verwaltung gilt nur für freigegebene Produkt- und Testmodule und beachtet die Schreibverbote des Snapshots. Standardbibliothek und installierte Pakete verwenden die normalen Pfade der geprüften Python-Umgebung.

<a id="sp-08-02"></a>
**SP-08.02 · Bytecode atomar veröffentlichen.** Bei erlaubtem Schreiben entstehen neue Bytecode-Dateien zuerst im isolierten Versuch. Ausschließlich der Runner darf ein geprüftes Objekt atomar veröffentlichen. Parallele Leser erhalten vollständige Objekte.

<a id="sp-08-03"></a>
**SP-08.03 · Assertion-Rewriting korrekt wiederverwenden.** Bei Wiederverwendung von Assertion-Rewriting-Bytecode gehören Pytest-Version, Rewriting-Konfiguration und erforderliche Plugins zum Schlüssel. Die Optimierung setzt einen nachgewiesenen Treffer mit korrekter Assertion-Ausgabe voraus.

### Lernen und Scheduling

<a id="sp-09"></a>
**SP-09 · Lernabdeckung je Test und geeignetem Host.** Der Scheduler führt Laufzeitmessungen derselben nachgewiesenen Test-ID über wiederkehrende Batches zusammen und bevorzugt geeignete Runner mit offenem Lernvorrang und ohne vergleichbaren Messwert für die nächste erforderliche Ausführung. Schätzungen bleiben von vollständigen Hostmessungen unterscheidbar.

<a id="sp-09-01"></a>
**SP-09.01 · Fehlende Runner-Messungen bei der Zuteilung bevorzugen.** Bei jedem erforderlichen Erstlauf bevorzugt der Scheduler einen freien geeigneten Runner mit fehlendem vergleichbarem Messwert und offenem Lernvorrang. Reservierungen zeitgleicher Batches zählen bei der Wahl mit. Fehlt ein solcher Runner, kann ein regulär geeigneter Host übernehmen. Für einen kontrolliert abgebrochenen Lernlauf gilt SP-09.08.

<a id="sp-09-02"></a>
**SP-09.02 · Ein Erstlauf je Test und Batch.** Der Server verwendet den erforderlichen Erstlauf zugleich zur Laufzeitmessung. Zum alleinigen Zweck der Lernabdeckung darf derselbe Test innerhalb eines Batches weder parallel noch nacheinander zusätzlich gestartet werden. Ein regulär eingereichter weiterer Batch erhält seinen eigenen Lauf.

<a id="sp-09-03"></a>
**SP-09.03 · Reguläre Arbeit während des Lernens.** Hat ein freier Worker keine vorrangige geeignete Lernarbeit des auf diesem Slot zugelassenen Batches, darf er dessen reguläre Tests ausführen, während andere Lernversuche laufen.

<a id="sp-09-04"></a>
**SP-09.04 · Messung und Ergebnis dem richtigen Lauf zuordnen.** Jeder vollständige vergleichbare Lauf kann die Historie der exakten Test-ID auf seinem Runner ergänzen. Das Ergebnis gilt für den ausführenden Batch. Ein Ergebnis eines anderen Batches kann den aktuellen Erstlauf weder erfüllen noch abbrechen.

<a id="sp-09-05"></a>
**SP-09.05 · Zeitgrenze für extrem langsame Lernversuche.** Bei einem Lernversuch mit tatsächlich gemessener schneller Referenz prüft der Scheduler einen Abbruch, sobald die verstrichene Zeit mindestens die Referenzlaufzeit plus learning_excess_timeout erreicht. Der konfigurierbare Zuschlag beträgt standardmäßig 30 Minuten.

<a id="sp-09-06"></a>
**SP-09.06 · Schätzung aus vergleichbaren Hostmessungen.** Für zwei Runner genügt ein anderer Test mit identischer Test-ID und vollständigen, vergleichbaren Messungen auf beiden Runnern. Für jeden solchen Test teilt der Scheduler die mittlere gemessene Laufzeit auf dem Zielrunner durch die mittlere gemessene Laufzeit auf dem Referenzrunner. In den Hostfaktor geht jeder definierte Quotient genau einmal und gleichgewichtet ein. Der Hostfaktor ist das arithmetische Mittel dieser Quotienten. Die Streuung bleibt unberücksichtigt. Die geschätzte Gesamtlaufzeit ist das Maximum aus verstrichener Laufzeit und Referenzlaufzeit mal Hostfaktor.

<a id="sp-09-07"></a>
**SP-09.07 · Abbruch ohne belastbaren Hostfaktor.** Ohne einen gültigen Quotienten bleibt ein zulässig abgebrochener Versuch mit der verstrichenen Laufzeit als Untergrenze im Zustand incomplete/censored. Erst ein gültiges Vergleichspaar erlaubt eine Schätzung. Das erforderliche logische Ergebnis bleibt abgesichert.

<a id="sp-09-08"></a>
**SP-09.08 · Lernvorrang nach einem Zeitabbruch aussetzen.** Nach dem bestätigten Zeitabbruch eines Lernversuchs speichert der Server für Test-ID, Runner-Leistungsidentität und Umgebungsfingerprint, dass der automatische Lernvorrang ausgesetzt ist. Das gilt auch nach Neustart. Der Host bleibt regulär einsetzbar. Eine neue Test-ID, Runner-Leistungsidentität oder Umgebung eröffnet einen eigenen Lernzustand. Eine ausdrücklich angeforderte Nachmessung öffnet den Vorrang für genau einen ohnehin erforderlichen Erstlauf auf diesem Host.

<a id="sp-10"></a>
**SP-10 · Früheste dauerhafte Fertigstellung anstreben.** Der Scheduler optimiert die Restzuteilung des aktiven Batches auf die früheste dauerhafte Bestätigung des letzten Pflichtresultats. Bei vergleichbar schnellen Plänen bevorzugt er nützliche Auslastung und ausgeglichene Restlasten.

<a id="sp-10-01"></a>
**SP-10.01 · Tatsächliche freie Kapazität bestimmen.** Laufende Versuche aller Batches, gültige Reservierungen, ausstehender Rücktransport und Cleanup belegen ihre tatsächlichen Ressourcen. Der Scheduler plant nur mit geeigneter verfügbarer Kapazität.

<a id="sp-10-02"></a>
**SP-10.02 · Hostbewusste Greedy-Zuordnung.** Der Steuerungsserver berechnet den ersten zulässigen Plan mit einer eigenen hostbewussten Greedy-Heuristik in Rust. Bei vergleichbaren Laufzeitdaten bevorzugt er zulässige Einheiten, für die nur ein Runner infrage kommt oder die Laufzeitdifferenz zwischen bestem und zweitbestem geeigneten Runner groß ist. Jede Einheit geht unter Berücksichtigung der bereits belegten und verplanten Slots auf den geeigneten Slot mit dem frühesten prognostizierten Abschluss. Die Prognose umfasst Bereitstellung, Prozessstart, Importe, Collection, Ausführung, Nachforderung und dauerhafte Bestätigung. Pflichtgruppen bleiben ganz. Unabhängige Tests desselben Moduls dürfen für gemeinsame Einrichtung zusammenbleiben, wenn der erwartete Batchabschluss mindestens gleich früh bleibt und Eignung, Priorität und Lernabdeckung gewahrt sind.

<a id="sp-10-03"></a>
**SP-10.03 · Cache bei vergleichbaren Laufzeiten berücksichtigen.** Bei vergleichbaren Laufzeiten dürfen vorhandene Cache-Inhalte und fehlende Transferbytes die Hostwahl beeinflussen. Eignung, Fokus und Lernpflicht haben Vorrang.

<a id="sp-10-04"></a>
**SP-10.04 · Restplan in begrenzter Zeit verbessern.** Eine eigene Rust-Suche verbessert den gültigen Restplan im Hintergrund. Sie wählt wenige geeignete ungestartete Einheiten für Verschiebungen oder Tausche. Das einstellbare Zeitbudget optimizer_time_budget beträgt standardmäßig 10 ms je Runde und umfasst Kandidatenauswahl, Vorbereitung, Suche, Gültigkeitsprüfung und Bereitstellung der Verbesserung. Ein konfigurierter Wert, etwa 100 ms, ersetzt den Standard. Die Suche darf früher enden. Nur eine innerhalb der Frist bereitgestellte Verbesserung für die weiterhin aktuelle Plangeneration darf den gültigen Plan ersetzen.

<a id="sp-10-05"></a>
**SP-10.05 · Freie Slots aus gültiger Ready-Queue belegen.** Vor der Freigabe aus der priorisierten Ready-Queue prüft der Scheduler die Freigabe des Batches für den Slot einschließlich Rangfolge und Endphase vorrangiger Batches, Plangeneration, Eignung, Slot- und RAM-Kapazität sowie Cleanup. Aufwendige Verbesserungen laufen außerhalb des Startpfads und gelten nur für den weiterhin aktuellen Zustand.

<a id="sp-10-06"></a>
**SP-10.06 · Restplan ereignisgesteuert neu bewerten.** Neue Ergebnisse, Abweichungen von erwarteten Laufzeiten, geänderte Limits, Fokuswechsel und freie Slots lösen eine inkrementelle Neubewertung aus. Erwartet der Server durch eine Nachforderung einen früheren dauerhaften Abschluss, teilt er noch nicht begonnene zulässige Arbeit einem geeigneten Slot zu, auch wenn sie bereits anderswo vorgemerkt oder übertragen wurde. Eine reine Vormerkung kann der Server atomar umverteilen. Bei bereits versandter Freigabe gilt der Abgleich nach SP-01.10. Begonnene Versuche und Gruppen behalten ihre Belegung bis zur sicheren Grenze.

<a id="sp-10-07"></a>
**SP-10.07 · Nachschub nach erwarteter Laufzeit bemessen.** Bei vergleichbaren Laufzeitdaten bemisst der Scheduler den Nachschub anhand der erwarteten Restdauer, der verfügbaren geeigneten Slots und der Kosten für Nachforderung, Prozessstart und Collection. Er bindet nur so viel im Voraus, dass andere geeignete Slots noch unbegonnene Arbeit übernehmen können, wenn das den Batch früher beendet. Fehlen vergleichbare Zeiten, vergibt er kleine nachforderbare Einheiten, sodass freie Slots vorhandene teilbare Arbeit sofort übernehmen können. Eine vorgegebene oder zwingende Gruppe zählt als eine Ausführungseinheit.

<a id="sp-10-08"></a>
**SP-10.08 · Startfähige Arbeit beim auslösenden Ereignis freigeben.** Treffen Freimeldung und passende Arbeit in beliebiger Reihenfolge ein, löst das zweite Ereignis die unmittelbare Prüfung und Freigabe aus dem gültigen Plan aus. Der Dispatcher wartet dabei weder auf einen periodischen Takt noch auf das Ende einer Optimierung. Ohne startbare Arbeit wartet er blockierend auf Ereignisse oder tatsächlich fällige Fristen und verbraucht dafür keine CPU in einer aktiven Warteschleife.

<a id="sp-10-09"></a>
**SP-10.09 · Wiederholungsfristen auf den betroffenen Runner begrenzen.** Eine Wiederholungsfrist für einen unerreichbaren Runner gilt nur für diesen Host. Während der Frist kann der Server geeignete Arbeit auf anderen freien Runnern unmittelbar freigeben. Die Rückkehr des Hosts löst seine erneute Eignungs- und Kapazitätsprüfung aus.

<a id="sp-12"></a>
**SP-12 · Höchstens eine zusätzliche Kopie je anderem Host.** Für den letzten noch laufenden Test darf jeder andere geeignete Host während des gesamten Batches höchstens eine zusätzliche Beschleunigungskopie starten. Das Recht gilt über alle Slots und Verbindungen des Hosts.

<a id="sp-12-01"></a>
**SP-12.01 · Kopien nur für den letzten noch laufenden Test.** Eine Beschleunigungskopie setzt einen auf dem Zielslot zulässigen Batch mit genau einem fehlenden logischen Ergebnis voraus. Alle anderen Pflichtresultate sind dauerhaft bestätigt, und das Original läuft noch auf dem Ursprungshost.

<a id="sp-12-02"></a>
**SP-12.02 · Zielhost für eine Kopie zulassen.** Der Zielhost benötigt einen freien bereinigten Slot, geeignete Ressourcen und Umgebung sowie eine Freigabe für parallele Einzelausführung. Bereits reservierte oder laufende Versuche desselben Tests und vorrangige geeignete Lernarbeit werden berücksichtigt.

<a id="sp-12-03"></a>
**SP-12.03 · Früheres dauerhaftes Ergebnis prognostizieren.** Der Scheduler startet eine Kopie nur bei vergleichbaren Laufzeitdaten und einer ab jetzt erwarteten früheren dauerhaften Fertigstellung als beim Original. Die Prognose umfasst Bereitstellung, Transfer, Start, Ausführung und Ergebnisbestätigung.

<a id="sp-12-04"></a>
**SP-12.04 · Kopienrecht atomar reservieren.** Der Server reserviert Slot und Kopienrecht gemeinsam unter Batch-, Test- und Host-ID mit einer eindeutigen Versuchs-ID. Die Freigabe prüft die Voraussetzungen im selben geordneten Ablauf wie Fokuswechsel und Ergebnisübernahme. Bevor der erste SSH-Start gesendet wird, speichert der Server diese gemeinsame Reservierung dauerhaft. Der Runner führt wiederholte Zustellungen derselben Startfreigabe idempotent aus.

<a id="sp-12-05"></a>
**SP-12.05 · Kopienrecht über Wiederanläufe erhalten.** Eine gestartete, auch fehlgeschlagene Kopie verbraucht das Recht des Zielhosts. Eine unklare Ausführung wird unter derselben Versuchs-ID abgeglichen. Nur ein nachweislich vor dem Start verworfener Auftrag kann das Recht freigeben.

<a id="sp-12-06"></a>
**SP-12.06 · Original und Kopien logisch einmal zählen.** Das erste verwertbare, dauerhaft bestätigte Ergebnis schließt den logischen Test einmal ab. Ein regulärer Testfehler zählt als Ergebnis. Infrastrukturabbrüche und unvollständige Übertragungen erfüllen den Test nicht.

<a id="sp-12-07"></a>
**SP-12.07 · Verbleibende Kopien sicher beenden.** Nach logischem Abschluss hebt der Server offene Kopieraufträge auf. Laufende redundante Versuche enden an einer sicheren Grenze oder laufen geordnet aus. Vollständige Ergebnisse und Teilmessungen bleiben je Versuch nachvollziehbar.

### Ergebnisse, Messdaten und Monitor

<a id="sp-11"></a>
**SP-11 · Dauerhafte Einzelbestätigung.** Der Server quittiert jeden Versuchsabschluss einzeln und dauerhaft, sobald die zum gemeldeten Status gehörenden Pflichtdaten vollständig und inhaltsgebunden gespeichert sind. Bei einem Testergebnis gehören alle geforderten Ergebnisartefakte dazu. Bei Abbruch oder Infrastrukturfehler gehören Status, Grund, Phase und die dafür vereinbarten Nachweise dazu. Andere ausstehende Versuche verzögern dieses ACK nicht.

<a id="sp-11-01"></a>
**SP-11.01 · Ergebnisrücktransport begrenzen.** Ergebnisse, Logs und Pflichtartefakte werden asynchron über bestehende SSH-Verbindungen übertragen. Das konfigurierte Limit begrenzt die gleichzeitig ausstehenden Transfers. Bei Rückstau bleiben die betroffenen Daten geschützt.

<a id="sp-11-02"></a>
**SP-11.02 · Inhaltsbindung vor Ergebnisübernahme prüfen.** Der Server prüft Versuchsidentität, Abschlussstatus, Vollständigkeit der statusabhängigen Pflichtdaten und deren Inhaltsprüfsummen. Extern gespeicherte Pflichtdateien müssen vor dem SQLite-Commit vollständig geprüft, unveränderlich und unter ihrem Inhaltsbezug auf dem Steuerungshost absturzfest lesbar sein. Bei Speicherung im selben SQLite-Commit gilt dessen Dauerhaftigkeit auch für die Bytes. Die Transaktion ordnet dem Versuch seine Daten und der logischen Einheit höchstens ein verwertbares Ergebnis zu. Erst nach Commit folgt das Einzel-ACK. Die Bereinigung unreferenzierter Dateien berücksichtigt laufende Lieferungen und bereits festgeschriebene Verweise.

<a id="sp-11-03"></a>
**SP-11.03 · Ausstehende Pflichtartefakte kennzeichnen.** Vorab sichtbare Metadaten kennzeichnen ausstehende Pflichtdaten. Ausdrücklich optionale Artefakte dürfen separat eintreffen.

<a id="sp-11-04"></a>
**SP-11.04 · Identische Wiederanlieferung bestätigen.** Bei erneuter Zustellung derselben Versuchs-ID mit derselben Inhaltsbindung bestätigt der Server die bereits gespeicherte Lieferung auch nach einem Neustart.

<a id="sp-11-05"></a>
**SP-11.05 · Abweichende Wiederanlieferung als Konflikt behandeln.** Abweichende Ergebnisse oder Pflichtartefakt-Hashes unter derselben Versuchs-ID erzeugen einen Konflikt. Maßgeblich bleibt die erste gespeicherte Lieferung.

<a id="sp-11-06"></a>
**SP-11.06 · Späte Versuchsdaten zuordnen.** Nach einem Batch-Endzustand eingehende Versuchsdaten bleiben ihrer ursprünglichen Belegung und Historie zugeordnet. Ihre Bestätigung lässt den festgeschriebenen Batch-Ausgang bestehen.

<a id="sp-11-07"></a>
**SP-11.07 · Versuchsbestätigung und logischen Testabschluss unterscheiden.** Ein verwertbarer fachlicher Ausgang mit den für diesen Ausgang erforderlichen, dauerhaft übernommenen Daten erfüllt die logische Einheit. Dazu zählen Testfehler und ab V3 die diagnostizierten fachlichen Skriptfehler gemäß SP-11.08. Ein quittierter Abbruch oder Infrastrukturfehler beendet diesen Versuch. Der Server hält den logischen Test offen, solange das erforderliche Ergebnis noch aussteht und der Batch weiterläuft. Eine Wiederzustellung unter derselben Versuchs-ID ändert die Zählung nicht.

<a id="sp-11-08"></a>
**SP-11.08 · Prozess-Exitcode und Pflichtausgaben bestätigen (V3).** Exitcode 0 meldet den erfolgreichen Prozesslauf. ShardPacer bestätigt den Auftragserfolg erst, wenn zu jeder deklarierten Pflichtausgabe Pfad, Länge und SHA-256 aller zugehörigen Dateien geprüft und die Daten auf dem Steuerungshost dauerhaft übernommen sind. Eine fehlende Pflichtausgabe ergibt einen nachvollziehbaren Auftragsfehler. Ein regulärer Exitcode ungleich 0 ergibt einen fachlichen Fehlschlag mit unverändertem Exitcode und Diagnose. Bei beiden fachlichen Fehlerausgängen übernimmt der Server den ursprünglichen Prozess-Exitcode, stdout, stderr, die vorhandenen deklarierten Ausgaben und die Liste der fehlenden Pfade. Damit kann der Batch regulär fehlschlagen. Eine noch laufende Übertragung einer vorhandenen Pflichtdatei bleibt ausstehend. Eine Beendigung durch die Infrastruktur ist als eigener Versuchsausgang erkennbar.

<a id="sp-13"></a>
**SP-13 · Endzeit und Restdauer anzeigen.** Für jeden offenen Batch mit berechenbarer Prognose zeigt ShardPacer eine voraussichtliche Fertigstellungsuhrzeit und eine erwartete Restdauer.

<a id="sp-13-01"></a>
**SP-13.01 · Prognose bei Zustandsänderung aktualisieren.** Zuteilung, Messung, Abschluss, Versuchsstart und -abbruch, Prioritäts- und Kapazitätsänderungen sowie neu bewertete Wartezeiten aktualisieren die Prognose. Die Prognose berücksichtigt schon vor dem Abschluss eines vorrangigen Batches frei werdende Ressourcen und bereits begonnene Arbeit des Nachfolgers.

<a id="sp-13-02"></a>
**SP-13.02 · ETA bis zum letzten Pflichtresultat berechnen.** Die ETA reicht bis zur dauerhaften Übernahme des letzten logischen Ergebnisses samt Pflichtartefakten. Lernarbeit, Transfer, Fixture-Abbau und Cleanup gehen ein, soweit sie diesen Zeitpunkt verzögern. Späterer Nachlauf erscheint separat.

<a id="sp-13-03"></a>
**SP-13.03 · Unbestimmte ETA erklären.** Bei nicht abschätzbarer Restdauer liefert die Dienstabfrage null für Uhrzeit und Restdauer sowie einen Wartegrund. Der Monitor zeigt den Grund und nach Wiederherstellung der Prognose wieder beide Zeitwerte.

<a id="sp-13-04"></a>
**SP-13.04 · Fokus im Monitor sichtbar machen.** Die Hauptansicht zeigt ID, aktuelle Priorität, Status und Fortschritt jedes Batches. Sie markiert den vorrangigen Auftrag und zeigt schon laufende Nachfolger, zurückgestellte Arbeit und auslaufende Versuche mit ihren Batch-IDs.

<a id="sp-13-05"></a>
**SP-13.05 · Nützliche Auslastung und Leerlauf erklären.** Der Monitor zeigt nützliche Worker-Auslastung, Wartegründe und erwartete letzte Abschlüsse. Er berücksichtigt die belegte Kapazität auslaufender Arbeit anderer Batches.

<a id="sp-13-06"></a>
**SP-13.06 · Versuchs- und Lernfortschritt anzeigen.** Die Versuchsansicht trennt Lernabdeckung und logischen Fortschritt. Beim letzten Test zeigt sie Ursprung, mögliche Ziel-ETA, Kopienstatus je Zielhost und Herkunft des übernommenen Ergebnisses.

<a id="sp-13-07"></a>
**SP-13.07 · Runner-Ressourcen im Monitor darstellen.** Die Runner-Ansicht unterscheidet Slots, RAM-Budget, freien Disk-Platz, Disk-Code-Cache, Snapshot-Bytecode, SSH-Vorpuffer, Arbeitsbereiche und tatsächlichen Rückstau. Für jeden Cache erscheinen die vorgesehenen Belegungs- und Trefferwerte.

<a id="sp-13-08"></a>
**SP-13.08 · Prognoseunsicherheit kennzeichnen.** Der Monitor kennzeichnet die berechenbare Endzeit jedes Batches bei dünner wie bei dichter Messhistorie mit „voraussichtlich gegen“ und nennt genau eine Uhrzeit ohne Prognosespanne. Dazu zeigt er die geschätzte Restdauer. Bei unbestimmbarer ETA zeigt er den Wartegrund und lässt beide Zeitfelder leer.

<a id="sp-13-09"></a>
**SP-13.09 · Konsistenten RAM-Status über einen lesenden Unix-Socket anbieten.** Der Linux-Dienst liest seinen eigenen Arbeitsspeicher und sendet einem berechtigten Abonnenten über einen lokalen Unix-Domain-Socket sofort einen konsistenten ersten Stand. Er enthält Batch-ID, Fokus, Fortschritt, ETA und Runner- sowie Slotzustände. Für große Testmengen erhält die Übersicht Zähler und die angeforderten sichtbaren Details derselben Zustandsversion.

<a id="sp-13-10"></a>
**SP-13.10 · Statusänderungen alle 500 ms bündeln.** Nach dem ersten Stand liefert ein eigener Ausgabetask bei Änderungen höchstens ein Statusbild je 500 ms. Ein mitlesender Client erhält den jüngsten Stand spätestens mit der nächsten vorgesehenen Ausgabe. Für einen langsamen Leser hält der Dienst nur eine begrenzte Menge an Ausgabedaten vor und darf überholte Zwischenbilder verwerfen. Ein blockierter oder getrennter Client lässt Startfreigaben, Commit und Ergebnisbestätigung weiterlaufen.

<a id="sp-13-11"></a>
**SP-13.11 · Terminalansicht in einem eigenen Rust-Prozess zeichnen.** shardpacer monitor läuft als eigener Rust-Prozess mit Ratatui und Crossterm. Der Client verarbeitet Tastatur, Scrollen und Ansichtswechsel unmittelbar unabhängig vom Statusintervall. Er zeichnet geänderte Bildschirmzellen aus dem zuletzt empfangenen Zustand.

<a id="sp-13-12"></a>
**SP-13.12 · Monitoraktionen über den regulären Steuerbefehl ausführen.** Ändert ein Bediener im Monitor etwa die Priorität eines Batches, verwendet der Monitor denselben autorisierten Steuerbefehl samt Batch-ID, Prüfung und Bestätigung wie die CLI. Der Statuskanal erlaubt ausschließlich lesenden Zugriff.

<a id="sp-17"></a>
**SP-17 · Jeden Versuch eindeutig protokollieren.** Jeder Versuch erhält eine eigene Versuchs-ID und bleibt Batch, Snapshot, logischem Test, Host, Worker und Zweck zugeordnet. Die Historie erhält Ergebnis, Phasenzeiten und gegebenenfalls den Abbruchgrund.

<a id="sp-17-01"></a>
**SP-17.01 · Batch und Codequelle unterscheiden.** Jeder Batch hat eine eigene ID und eine feste serverseitige Eingangsfolge. Codequelle und aufgelöster Snapshot bezeichnen den getesteten Stand. Mehrere Batches können denselben Stand verwenden.

<a id="sp-17-02"></a>
**SP-17.02 · Messqualitäten unterscheiden.** Vollständig gemessene, geschätzte und abgebrochene Laufzeiten werden ausdrücklich als measured, estimated bzw. incomplete/censored geführt. Eine Teilmessung liefert eine untere Grenze.

<a id="sp-17-03"></a>
**SP-17.03 · Herkunft von Schätzungen erhalten.** Ein Schätzwert dokumentiert Referenzhost, Referenzwert, Hostfaktor, Stichprobengrundlage und bekannte Untergrenze. Ersetzt ihn ein vollständiger Messwert, bleibt die Herkunft in der Historie nachvollziehbar.

<a id="sp-17-04"></a>
**SP-17.04 · Vergleichbarkeit historischer Messungen prüfen.** Innerhalb derselben Test-ID werden Hostmessungen nur bei vergleichbarer Runner-Hardware, Leistungsidentität und relevanter Laufzeitumgebung gemeinsam ausgewertet. Änderungen am eingereichten Produkt- oder Testcode erzeugen gemäß SP-17.06 eine eigene Test-ID und Hostabdeckung. Alte Daten bleiben dem bisherigen Stand zugeordnet.

<a id="sp-17-05"></a>
**SP-17.05 · Planungswerte im Arbeitsspeicher führen.** Der Rust-Scheduler hält die aktuell benötigten Laufzeitschätzungen je Aufgabe und Runner im Arbeitsspeicher. Die priorisierte Startwarteschlange und ihre Indexe liegen ebenfalls im RAM. Einzelereignisse aktualisieren nur betroffene Einträge. Eine gewöhnliche Freigabe benötigt weder eine Sortierung des Gesamtbatches noch eine SQLite-Abfrage je Start für die Planungswerte. Rust-Standardtypen wie VecDeque, BinaryHeap und HashMap dienen je nach Zugriffsmuster als Warteschlangen und Indexe.

<a id="sp-17-06"></a>
**SP-17.06 · Testidentität über Batches und Codestände sichern.** Zwei Testvorkommen erhalten nur dann dieselbe test_id, wenn Codequelle, vollständiger Produkt- und Testcodestand, Adapterkennung, logischer Testpfad und typisierte Parameter eindeutig übereinstimmen. Jede Änderung am eingereichten Produkt- oder Testcode erzeugt eine neue Testidentität, auch bei gleicher Node-ID. Ein neuer Codestand beginnt mit eigener Hostabdeckung.

<a id="sp-17-07"></a>
**SP-17.07 · Phasen eines Versuchs korrelieren.** ShardPacer ordnet die Phasen seiner Ablaufspur über die Kennungen von Batch, Snapshot, Test, Versuch, Host, Worker und Block zu. Es misst lokale Intervalle mit monotonen Zeitstempeln und kennzeichnet deren Uhrdomäne, etwa durch Host- und Boot-ID. Für die Batchdauer zählt auf der Serveruhr die Zeit vom Eingang bis zur dauerhaften Bestätigung des letzten Pflichtresultats samt Pflichtartefakten. Überlappende Intervalle gehen einmal in die verstrichene Zeit ein.

<a id="sp-17-08"></a>
**SP-17.08 · Identität eines Skriptauftrags über Batches sichern (V3).** Die logische Identität einer Skripteinheit bindet Codequelle und vollständigen Snapshot, Adapter und Formatversion, die geordnete Argumentliste, die Eingabenamen mit ihren Inhaltsprüfsummen, die Pflichtausgaben und die aufgelöste Laufzeitumgebung. Private Versuchspfade und die Herkunft einer bytegleichen Eingabedatei beeinflussen die Identität nicht. Eine neue Einreichung mit neuer Request-ID bleibt ein eigener auszuführender Batch, auch wenn ihre Laufzeithistorie oder Datentransfers wiederverwendbar sind. Dieselbe Request-ID bindet die gesamte Einreichung einschließlich der Wiederholungs- und Parallelfreigaben.
