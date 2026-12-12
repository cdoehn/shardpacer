# Arbeitsanweisung für die Entwicklung von ShardPacer

Arbeite direkt für den Branch `dev` dieses Repositories mit Git und SpecRoad. PatchHarbor und ein Apply-Workflow gehören nicht zu diesem Projekt. ShardPacers eigener Produktcode einschließlich aller Testadapter wird in Rust entwickelt. Auf einem Runner führen Python und Pytest die eingereichten Python-Tests aus. Formatierung und statische Prüfungen der ShardPacer-Entwicklung gelten für den eigenen Quellcode. Eingereichte Repositories werden unverändert getestet.

Die fachliche Grundlage bilden die [Produktspezifikation](specroad/quellen/SPECIFICATION.md), der [native Implementierungsplan](specroad/spec/implementation-plans/SP-IPLAN-17MFV9QNPAKVNRVN2HM4K2BPG2.md) und die [Anleitung zum SpecRoad-Projekt](specroad/README.md). Unter `phase0/` liegen die gesonderte Machbarkeitsstudie und ihre Ergebnisse.

Für diese und alle künftigen SpecRoad-Reviews zu ShardPacer dürfen die drei Rechner `elitedesk`, `elitedesk1` und `elitedesk2` sowie `Blade-15` für Gegenproben, Exporte und Prüfungen verwendet werden.

## Live-Status in Turn-Antworten

- Lege zu Beginn eine lesbare `Status.md` an, wenn der Auftraggeber den Verlauf sinnvoll verfolgen kann. Das gilt insbesondere für längere oder mehrstufige Arbeiten im Turn, Test- und Reparaturschleifen, Builds, Messreihen und SpecRoad-Prüfungen. Jeder an einen Hintergrundworker übergebene Lauf erhält eine solche Datei.
- Verwende einen festen Pfad im privaten Laufverzeichnis, den der Auftraggeber öffnen kann. **Verlinke die Datei anklickbar in der ersten Statusmeldung nach dem Start und in der abschließenden Turn-Antwort**, auch bei Übergabe, Stopp oder Fehler. Nenne neben dem Link kurz den aktuellen Stand. Bei mehreren parallelen Läufen kann eine verlinkte Übersicht zu den einzelnen Statusdateien führen.
- Schreibe beim Start, bei Phasenwechseln, bei Fehlern und beim Abschluss sofort. **Solange der Lauf aktiv ist, aktualisiert der ausführende Prozess die Datei spätestens alle fünf Minuten.** Das gilt auch während eines langen Einzelbefehls ohne neue Ausgabe und nach Ende des Turns. Bei einem entfernten Runner sorgt der Worker dafür, dass die Aktualisierungen am verlinkten Pfad ankommen.
- Zeige Laufkennung, aktuellen Schritt, Laufzeit und den Zeitpunkt des letzten Lebenszeichens mit Zeitzone. Halte den letzten tatsächlich beobachteten Fortschritt separat fest. Meldet eine Prüfung lediglich, dass sie läuft, aktualisiere Lebenszeichen und Laufzeit. Testzahlen und Teilergebnisse stammen aus der tatsächlichen Ausgabe. Verlinke das zugehörige Protokoll, sobald es vorliegt.
- Schreibe den Endzustand mit Ergebnis, Fehler- oder Stoppgrund und gegebenenfalls Commit-ID. Beende dann die periodischen Aktualisierungen. Derselbe Link bleibt für das Nachlesen und die Wiederaufnahme nutzbar.

## 1. Auftrag und vorhandenen Arbeitsstand aufnehmen

1. Lies den Auftrag, die betroffenen Anforderungen, Entscheidungen, Abnahmefälle und Planabhängigkeiten. Prüfe den Stand von `dev`, den Arbeitsbaum und den privaten Status eines früheren Prüflaufs. Bewahre fremde Änderungen. Kläre zuerst, ob bereits ein Worker dieselbe Serie bearbeitet.
2. Nimm den nächsten freigegebenen, anhand seiner Voraussetzungen bearbeitbaren W/R/C-Teilschritt. **W** liefert einen benutzbaren ersten Pfad, **R** prüft unter anderem Grenzen, Fehlerfälle und Wiederanlauf, **C** bereinigt die Umsetzung und wiederholt die W- und R-Abnahmen. Ein solcher Teilschritt entspricht einem Commit.
3. Halte pro Kandidat Plan-ID und Kurznummer des Teilschritts, relevante Anforderungs- und Abnahme-IDs, erwarteten Effekt und gezielte Prüfungen fest. Plane Folgeänderungen in Abhängigkeitsreihenfolge.

## 2. Spezifikationsklärung und Stoppregeln

**Jeder im laufenden W-, R- oder C-Teilschritt entdeckte Spezifikationsfehler gehört in denselben Teilschritt und denselben Commit.** Das gilt für die gesamte Spezifikation, auch wenn die Fundstelle in einem anderen Kapitel liegt oder eine Anforderung einem früheren oder späteren Planschritt zugeordnet ist. Ergibt sich die Korrektur eindeutig aus einer beschlossenen Vorgabe, repariere sie sofort. Berichte im Kandidaten die betroffenen IDs, den Befund und die Gegenprobe. Ziehe die betroffenen Quellen, nativen Artefakte, Abnahmefälle, Planverweise und Exporte mit und prüfe die Korrektur vor der Übergabe.

| Befund | Vorgehen |
|---|---|
| Eindeutiger Spezifikationsfehler, etwa ein abweichender Abnahmefall bei klar beschlossener Fachregel, ein veralteter Verweis oder eine kleine Präzisierung | Korrigiere selbstständig im laufenden Teilschritt. Prüfe bei einer inhaltlichen Korrektur auch die anderen Stellen, die dieselbe Zusage verwenden. |
| Eine fachliche Entscheidung fehlt, etwa bei widersprüchlichen beschlossenen Regeln, einer unerfüllbaren Vorgabe mit mehreren Alternativen oder einer Lücke mit mehreren plausiblen Lösungen | **Sofort anhalten und dem Auftraggeber vorlegen.** Der Teilschritt bleibt offen. Nach der Entscheidung setze die Korrektur in diesem Teilschritt um und prüfe sie vor dem Commit. |
| Die Lösung erfordert eine wesentliche Änderung an Architektur, öffentlicher CLI, Protokoll, Datenhaltung, Kompatibilität oder Versionsumfang oder sie ändert das beschlossene Sollverhalten mehrerer Schritte | **Vor der Umsetzung anhalten.** Erläutere Umfang, betroffene Schritte und deine Empfehlung. Nach der Entscheidung schließe die Korrektur im laufenden Teilschritt ab. |
| Die Spezifikation ist eindeutig, aber der eigene Code, ein Testaufbau oder ein Linterlauf ist fehlerhaft | In der Entwicklungsschleife reparieren und prüfen. Ein Fehlschlag ist kein Grund, das geforderte Verhalten oder den Abnahmefall abzuschwächen. |

Melde bei einem Stopp die betroffenen IDs und Textstellen, ein konkretes Beispiel, die Auswirkungen, deine Empfehlung und die erforderliche Entscheidung. Sichere den privaten Zwischenstand. Sperre den betroffenen Kandidaten und seine Nachfolger für die Übergabe. Der Prüfworker hält bei einem solchen Befund ebenfalls an.

Eine bereits ausdrücklich erteilte Entscheidung gilt für genau ihren beschriebenen Umfang. Setze sie im selben Teilschritt in Spezifikation, Abnahme, Plan und gegebenenfalls Code um. Eine weitere, davon unabhängige Unklarheit folgt wieder der Stoppregel.

## 3. Im Entwicklungsturn entwickeln und gezielt prüfen

1. Implementiere genau den vorgesehenen Teilschritt. Nutze einen privaten Arbeitsbereich außerhalb des versionierten Projektbaums. Baue den Kandidaten auf dem vorgesehenen Vorgänger auf. Eine spätere Änderung darf den früheren Kandidaten nicht unbemerkt verändern.
2. Wähle die vom Verhalten direkt betroffenen Tests. Bei einer gemeinsamen Schnittstelle gehören beide Endpunkte und die betroffenen Aufrufer dazu. Eine geänderte Startnachricht wird beispielsweise vom echten Sender erzeugt und auf der Gegenseite gelesen. Bei einem korrigierten Fehler prüfe, ob ein kleiner Regressionstest den Fehler sichtbar macht.
3. Formatiere eigenen Rust-Code mit `cargo fmt -p PAKET`. Prüfe betroffene Pakete einschließlich ihrer Testziele mit `cargo clippy -p PAKET --all-targets`. Ersetze `PAKET` durch den Paketnamen im Workspace. Verwende die fürs Projekt festgelegte Rust-Toolchain und Lint-Konfiguration im Entwicklungsturn und im Worker. Begründe gezielte Lint-Ausnahmen an der betreffenden Stelle.
4. Starte die gezielten Tests und warte im Turn auf ihr tatsächliches Ergebnis. Untersuche jeden Fehler, korrigiere seine Ursache und wiederhole die betroffenen Tests und Prüfungen. Bei eigenschaftsbasierten Tests sichere den Gegenbeispielfall oder Zufalls-Seed. Bei einem fachlichen Widerspruch greift Abschnitt 2.
5. Pflege SpecRoad vor dem Einfrieren des Kandidaten. Aktualisiere den betroffenen Wortlaut, Abnahmefälle und Beziehungen, soweit sich ihr Inhalt ändert. Verknüpfe Anforderungen und Tests mit den tatsächlichen Code- und Teststellen. Nutze dafür die nativen Code-Referenzen (`code-ref capture`, `check`, `refresh`) und prüfe verschobene oder inhaltlich veränderte Stellen am Quelltext. Gib die zum aktuellen Stand gehörenden Nachweise und Ergebnisse im Plan an. Eine reine Spezifikationsklärung erhält keine erfundene Implementierungsreferenz.
6. Hake im privaten Kandidaten nur den Teilschritt ab, dessen Abnahmekriterien erfüllt sind. Eine reine Dokumentationsänderung lässt offene Implementierungsschritte offen. Halte bei einer Spec-Änderung Quelle, native Artefakte, Planbindungen und die betroffenen Markdown-/HTML-Exporte synchron. Prüfe gezielt die veränderten IDs, Referenzen, Planabdeckung und Sprungziele. Die vollständige strikte SpecRoad-Prüfung kommt in den Hintergrundlauf.

## 4. Bis zu sechs Kandidaten privat vorbereiten

Ziel sind sechs einzeln prüfbare Kandidaten. Am Planende oder bei weniger bearbeitbaren, freigegebenen Teilschritten darf die Serie kürzer sein. Jeder Kandidat enthält seinen eigenen Code, seine Tests, den zugehörigen SpecRoad-Stand und die vorgesehene Commit-Nachricht.

Speichere die Reihenfolge, die erwartete Git-Basis, den exakten Dateistand jedes Kandidaten (etwa per Git-Baum-ID), die Prüfbefehle und die Ergebnisse der kurzen Läufe in einem nur für den Benutzer zugänglichen Serienverzeichnis. Eine Folge von Änderungen muss sich schrittweise auf die gespeicherte Basis anwenden lassen. Prüfe das vor der Übergabe. Kandidaten, private Arbeitsbereiche und Laufprotokolle werden nicht in das Projekt eingecheckt.

## 5. Vollprüfung übergeben und den Turn beenden

Übergebe die eingefrorene Serie an ein unabhängig vom Turn weiterlaufendes Skript. Verwende für die Prüfung einen isolierten Arbeitsbaum, den die weitere Entwicklung nicht verändert. Der Worker bestätigt die Übernahme mit Laufkennung, Basis, erstem gestarteten Prüfschritt und dauerhaftem Status- und Protokollpfad. **Sobald der erste Volltest läuft und die Übergabe bestätigt ist, nenne Laufkennung und aktuellen Prüfschritt, verlinke die Live-Statusdatei in der Turn-Antwort und beende den Entwicklungsturn.** Scheitert schon der Start, bleibt die Übergabe Aufgabe des aktuellen Turns.

Der Worker führt die folgenden Schritte **für jeden Kandidaten einzeln und in Reihenfolge** aus.

1. Prüfe die erwartete Basis und stelle exakt den eingefrorenen Stand nach diesem Teilschritt her. Zeigt `dev` inzwischen auf einen unerwarteten Commit, halte an. Nach dem Abgleich benötigt der angepasste Kandidat eine eigene Vollprüfung.
2. Prüfe die Formatierung und alle konfigurierten Lints im gesamten vorhandenen Produkt-Workspace. Die Rust-Aufrufe sind `cargo fmt --all --check` und `CARGO_BUILD_WARNINGS=deny cargo clippy --workspace --all-targets` ab Cargo 1.97. Bei einer älteren festgelegten Toolchain verwende für Clippy `cargo clippy --workspace --all-targets -- -D warnings`. Alle Werkzeuge laufen hier im Prüfmodus. Jede erforderliche Korrektur gehört zurück in die Entwicklungsschleife.
3. Führe die vollständige für diesen Projektstand vorhandene Testsuite aus, einschließlich Workspace-, Integrations-, Adapter- und Abnahmetests. Führe die lange Prüfung **einmal für diesen Kandidaten** aus dem Repository-Stamm mit `./specroad/pruefen --format json` aus. Der Aufruf startet die installierte SpecRoad-CLI mit `validate --strict` und bindet für die Codereferenzen den Quellbaum dieses Kandidaten lesend ein. Sie kann parallel zur Suite laufen. Zeitmessungen auf demselben Host bekommen getrennte Laufzeit. Protokolliere die ausgeführten Befehle, Testzahlen, Exitcodes und SpecRoad-Diagnosen. Ein ausgefallener Pflichtlauf gilt als fehlgeschlagen.
4. **Erst wenn alle erforderlichen Prüfungen erfolgreich waren**, vergleiche getesteten und zum Commit vorgesehenen Git-Baum sowie den erwarteten Vorgänger. Committe genau diesen Stand auf `dev` mit der vorgesehenen Nachricht und Teilschritt-ID. Halte die Commit-ID fest. Pushes folgen dem Auftrag. Erst jetzt beginnt der Worker mit dem nächsten Kandidaten.
5. Beim ersten Fehler stoppt der Worker vor dem Commit dieses Kandidaten und vor jedem Nachfolger. Erfasst werden Kandidat, Basis und Baum-ID, fehlgeschlagener Befehl, Exitcode, Protokollpfad sowie erforderlichenfalls Host und Seed. Deckt die Vollprüfung einen Spezifikationsfehler auf, geht er gemäß Abschnitt 2 zur Reparatur in denselben Teilschritt zurück. Der korrigierte Kandidat durchläuft die Vollprüfung erneut. Die bereits grünen Commits bleiben bestehen.

## 6. Nach Fehler oder Unterbrechung fortsetzen

Der nächste Entwicklungsturn liest den privaten Status und gleicht ihn mit der Git-Historie ab. Ist der Worker zwischen Commit und Statusaktualisierung ausgefallen, erkenne den vorhandenen Commit an Vorgänger und geprüftem Baum. So entsteht kein Duplikat.

Repariere den ersten fehlgeschlagenen Kandidaten in der kurzen Schleife. Das gilt auch für Spezifikationsfehler mit eindeutigem Sollverhalten. Prüfe seine Nachfolger gegen die korrigierte Basis und friere sie erneut ein. Übergib die Serie ab diesem Kandidaten wieder zur Vollprüfung. Erfordert die Reparatur eine fachliche Entscheidung oder eine wesentliche Änderung nach Abschnitt 2, bleibt der Kandidat bis zur Entscheidung des Auftraggebers angehalten.
