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
6. Hake im privaten Kandidaten nur den Teilschritt ab, dessen Abnahmekriterien erfüllt sind. Eine reine Dokumentationsänderung lässt offene Implementierungsschritte offen. Halte bei einer Spec-Änderung Quelle, native Artefakte, Planbindungen und die betroffenen Markdown-/HTML-Exporte synchron. Prüfe gezielt die veränderten IDs, Referenzen, Planabdeckung und Sprungziele. Lege die erfolgreichen gezielten SpecRoad-Nachweise mit dem geprüften Baum im Serienmanifest ab. Der Worker prüft ihre Bindung vor jedem Commit. Die Termine für die strikte Vollprüfung stehen in Abschnitt 5.

## 4. Bis zu sechs Kandidaten privat vorbereiten

Ziel sind sechs einzeln prüfbare Kandidaten. Am Planende oder bei weniger bearbeitbaren, freigegebenen Teilschritten darf die Serie kürzer sein. Jeder Kandidat enthält seinen eigenen Code, seine Tests, den zugehörigen SpecRoad-Stand und die vorgesehene Commit-Nachricht.

Speichere die Reihenfolge, die erwartete Git-Basis, den exakten Dateistand jedes Kandidaten (etwa per Git-Baum-ID), die Prüfbefehle und die Ergebnisse der kurzen Läufe in einem nur für den Benutzer zugänglichen Serienverzeichnis. Eine Folge von Änderungen muss sich schrittweise auf die gespeicherte Basis anwenden lassen. Prüfe das vor der Übergabe. Kandidaten, private Arbeitsbereiche und Laufprotokolle bleiben im privaten Serienverzeichnis. Markiere einen größeren Modellumbau, einen geplanten SpecRoad-Wechsel oder einen Releasekandidaten bei dem Schritt, der ihn einführt.

## 5. Prüfworker starten und den Turn beenden

Starte den versionierten [Prüfworker](tools/pruefworker.py) als unabhängigen Hintergrundprozess mit `python3 tools/pruefworker.py SERIENVERZEICHNIS --repo REPOSITORY`. Leite seine Ausgabe nach `worker.log` im Serienverzeichnis. Gib ihm dieselbe Toolchain und dieselben Testumgebungen wie bei den gezielten Prüfungen. Er verwendet einen eigenen abgetrennten Git-Arbeitsbaum. **Sobald der erste Volltest läuft und der Worker die Übernahme in `uebernommen.json` bestätigt hat, verlinke seine Live-Statusdatei und beende den Entwicklungsturn.** Scheitert der Start, kümmere dich im laufenden Turn darum.

Im privaten `serie.json` stehen die Git-Basis `base`, die mit `specroad version --format json` ermittelte Buildkennung `specroad` und die geordneten `steps`. Jeder Schritt enthält `step`, `previous_tree`, `tree`, `commit_message`, `artifact_count` und die SHA-256-Werte der gezielten Nachweise unter `checks`. Unter `specroad_checks` stehen die geprüfte Baum-ID in `tree` und die Pfade der erfolgreichen gezielten SpecRoad-Nachweise in `reports`. Bei reinen Änderungen an Entwicklungswerkzeugen genügt eine leere Liste, wenn das SpecRoad-Projekt, die Produktquellen und die Rust-Workspace-Konfiguration identisch sind. Dauerhafte Einzelentscheidungen und gesperrte Teilschritte bleiben im Manifest nachvollziehbar.

### Vor jedem einzelnen Commit

1. Bestätige den erwarteten Vorgänger und den eingefrorenen Git-Baum. Prüfe die gezielten SpecRoad-Nachweise für die geänderten Anforderungen, betroffenen Abnahmefälle, Codeverweise und Planbindungen. Eine Änderung am Modell oder an den Produktquellen braucht diese Nachweise auch zwischen zwei Vollprüfungen.
2. Prüfe den gesamten Rust-Workspace mit `cargo fmt --all --check`, `CARGO_BUILD_WARNINGS=deny cargo clippy --locked --workspace --all-targets` und **`cargo test --locked --workspace`**. Dazu gehören die vorhandenen Integrations-, Adapter- und Abnahmetests. Die geänderten Tests allein genügen im Worker für keinen Commit.
3. Sind alle für diesen Kandidaten fälligen Prüfungen grün, committe genau den geprüften Baum mit seinem vorgesehenen Vorgänger. Führe `dev` lokal per Fast-Forward nach und halte Commit, Baum, Befehle und Prüfergebnisse fest. Zwischenstände bleiben bis zur Freigabe der Serie lokal.

### Wann SpecRoad vollständig prüft

- **Am Serienende, vor dem gemeinsamen Push nach `origin/dev`.** Führe auf dem letzten eingefrorenen Stand `./specroad/pruefen --format json` aus. Der Wrapper startet das vollständige native `validate --strict` mit lesendem Zugriff auf die zugehörigen Quellen. Auch eine Serie mit nur einem Kandidaten endet mit dieser Prüfung.
- **Beim Wechsel der SpecRoad-Version oder des Builds.** Prüfe den ersten betroffenen Kandidaten vollständig. Der Worker vergleicht den Build mit dem letzten belegten Stand. Kennzeichne den Wechsel zusätzlich mit `version-change` in `strict_reasons`, insbesondere bei der Übernahme in einem frischen Checkout. Wechselt die Installation nach dem Einfrieren, halte an und erneuere die gezielten Nachweise mit dem neuen Build.
- **Bei einem größeren Umbau des Spezifikationsmodells.** Markiere den betreffenden Kandidaten mit `model-change`, etwa beim Umstellen einer Anforderungshierarchie oder beim Neuzuordnen ganzer Gruppen von Abnahmefällen. Änderungen an Projektkonfiguration, Profilen, Regeln, Mappings oder dem Prüfaufruf erkennt der Worker selbst. Die normale Pflege einzelner Anforderungen, Nachweise und Planbindungen fällt unter die gezielte Prüfung.
- **Vor einem Release** braucht der exakte Release-Commit mit dem eingesetzten SpecRoad-Build einen grünen Vollnachweis. Markiere einen neuen Releasekandidaten mit `release`. Prüfe einen bereits vorhandenen Release-Commit mit `python3 tools/pruefworker.py PRIVATES_RELEASEVERZEICHNIS --repo REPOSITORY --release COMMIT`. Der Worker verwendet einen passenden, belegten Vollnachweis erneut oder prüft diesen Commit in einem eigenen Arbeitsbaum.

Treffen mehrere Gründe auf demselben Stand zusammen, genügt eine vollständige Prüfung. Ein grüner Zwischenstand ersetzt die Prüfung eines späteren Serienendes nicht. Der Vollnachweis umfasst den vollständigen JSON-Bericht, den SpecRoad-Build sowie Git-Commit und Baum. Der Worker prüft Exitcode, Vollständigkeit, Diagnosen und die erwartete Artefaktzahl. Nach einem grünen Serienende pusht er alle lokalen Seriencommits gemeinsam. Hat sich das Remote-Ziel zwischenzeitlich verändert, hält er vor dem Push an.

## 6. Nach Fehler oder Unterbrechung fortsetzen

Beim ersten fehlgeschlagenen Pflichtlauf hält der Worker an. Bereits grüne lokale Commits bleiben erhalten. Ein ausstehender oder fehlgeschlagener Vollnachweis am Serienende sperrt den Push der gesamten Serie. Das Protokoll nennt Schritt, Baum, Befehl, Fehler und zugehörigen Prüfbericht. Ein Spezifikationsfehler geht gemäß Abschnitt 2 zur Reparatur in den verursachenden Teilschritt zurück.

Gleiche vor der Wiederaufnahme die privaten Nachweise mit Git ab. Passen Baum, Vorgänger und Prüfprotokolle, kann der Worker einen begonnenen Schritt oder einen ausstehenden Push fortsetzen. Er erkennt bereits erzeugte Commits und einen bereits angenommenen Serien-Push. Repariere einen fehlerhaften Kandidaten in der kurzen Schleife und friere betroffene Nachfolger auf der korrigierten Basis erneut ein. Verwende für veränderte Bäume ein neues privates Serienverzeichnis, damit vorhandene Protokolle erhalten bleiben. Die fälligen Prüfungen laufen erneut. Erfordert die Reparatur eine fachliche Entscheidung oder eine wesentliche Änderung nach Abschnitt 2, bleibt der Kandidat bis zur Entscheidung angehalten.
