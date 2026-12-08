# Was ein privates Worker-`tmpfs` bei SpecRoad Apply1 bringt

**Schätzung vom 5. Dezember 2026.** Für eine pauschale Aktivierung würde ich 0 % Laufzeitgewinn einplanen. Bei gezielter Moduswahl ergibt die unten beschriebene Rechnung 3,4 Worker-Minuten gewonnen pro vollständigem Katalog. Sie lässt die Langläufer mit ungeklärtem Vorteil auf Disk.

| Modell für denselben Katalog | Geschätzte Änderung der Worker-Zeit |
| --- | ---: |
| `tmpfs` für alle, Wirkung je gemessener Testgruppe hochgerechnet, drei offene Gruppen mit gleicher Laufzeit angesetzt | 38,8 Worker-Minuten zusätzlich benötigt |
| Auch für jede einzelne offene Stichprobenziehung derselben Gruppe gleiche Laufzeit angesetzt | 15,6 Worker-Minuten zusätzlich benötigt |
| Modus anhand eines Paars wählen, an einem anderen Paar bewerten, sonst Disk | 3,4 Worker-Minuten gewonnen |

## Welche Daten die Rechnung tragen

Der Katalog enthält 30.257 Tests. Für jede Identität liegen im Datenbankstand bis Lauf 771 drei bestandene Phasen desselben gültigen Versuchs vor. Ihre jeweils zuletzt gemessenen Zeiten ergeben 64,16 Worker-Stunden, verteilt über mehrere Läufe und Hosts. Ein Prozent entspricht 38,5 Worker-Minuten. Die 100 zeitaufwendigsten Tests tragen 55,2 % dieser Summe. Die Apply-Auswahl hängt von der jeweiligen Änderung und der Laufzeitgeschichte ab. Die SQLite-Historie enthält keine Modusspalte. Die Startprofile des letzten Laufs verweisen auf arbeitskopie- oder runlokale temporäre Verzeichnisse. Auf allen drei EliteDesks liegen die entsprechenden Pfade auf ext4. [Laufzeitregeln](https://github.com/cdoehn/specroad/blob/ff304e1e402502dbbbe2dc60125b613b3812cacd/docs/development/Test_Runtime_Measurements.md) · [Konfiguration der Worker-Pfade](https://github.com/cdoehn/specroad/blob/ff304e1e402502dbbbe2dc60125b613b3812cacd/tools/dev/test_hosts/pool.py)

Die Ziehung verwendete acht Gruppen und 79 nach historischer Dauer gewichtete Ziehungen mit festem Zufallsstart. Sie umfasste 78 unterschiedliche Testidentitäten. Für 57 davon liegen 109 vollständige Einzelvergleiche vor. Das Verhältnis je Test verwendet die Summe aus Setup, Aufruf und Teardown. Bestandene Subtests werden innerhalb ihres Elterntests gezählt. Je Test zählt der Median seiner gültigen Vergleiche. Die Hochrechnung gewichtet die Gruppen nach ihren Worker-Sekunden und korrigiert die Ziehungsgewichte um seither aktualisierte Datenbankzeiten. Zeitlimits, unvollständige Tests und fehlerhafte Versuchsaufbauten erhalten keinen Geschwindigkeitswert. Ein inzwischen neu vermessener Test hatte bei der Ziehung noch keine Dauer und trägt 2,26 Sekunden zum Katalog bei. [Messpaare](messpaare.csv) · [Rechnung](schaetzung.json)

| Testgruppe | Historische Worker-Zeit | Auswertbare / geplante Ziehungen | Änderung der Dauer als Ersparnis |
| --- | ---: | ---: | ---: |
| Sehr kurz, unter 0,2 s | 0,24 h | 28 / 28 | −5,83 % |
| Kurz, 0,2 bis unter 10 s | 5,43 h | 16 / 16 | +3,73 % |
| Mittel, 10 bis unter 150 s | 10,59 h | 8 / 12 | −0,04 % |
| Lange Proposal- und Plan-Resource-Work-Tests | 22,45 h | 4 / 8 | −4,07 % |
| Weitere lange Tests | 6,73 h | 1 / 7 | +1,26 % |
| Lange Python-Matrix | 11,62 h | 0 / 3 | offen |
| Lange Transporttests | 2,41 h | 0 / 3 | offen |
| Lange Low-Resource-Checkpoints | 4,70 h | 0 / 2 | offen |

Positive Werte bedeuten kürzere Laufzeit auf `tmpfs`. Die Gruppen mit mindestens einem vollständigen Vergleich tragen 70,8 % der historischen Zeit. Die direkt mit beiden Modi gemessenen Stichprobentests selbst stehen für 0,89 historische Worker-Stunden. Die übrigen 18,73 Stunden in den drei offenen Gruppen bleiben die größte Unsicherheit. Würde RAM dort im Mittel fünf Prozent helfen oder schaden, verschöbe sich die erste Hochrechnung um 56,2 Worker-Minuten in die jeweilige Richtung. Auch innerhalb von Gruppen mit wenigen fertigen Paaren können andere Testfälle den Mittelwert verschieben.

Für die gezielte Auswahl war die 10-%-Schwelle eine Rechenannahme. Ein Paar wählt `tmpfs`, wenn es dort mehr als 10 % Zeit spart. Ein anderes Paar desselben Tests liefert den angerechneten Effekt, einschließlich möglicher Verschlechterung. Die Rechnung tauscht die Rollen der Paare und mittelt. Bei 52 Testidentitäten war diese Prüfung möglich. Die übrigen Ziehungen bleiben in diesem Szenario auf Disk. Im normalen Ablauf kann jede Beobachtung vom nächsten ohnehin fälligen Test stammen.

## Was ein Nutzer an der Uhr sieht

**Regulärer Apply-Lauf 771.** 8.979 gültige Tests, 52 geplante Worker, 32:34 Minuten vom Start bis zum Abschluss in der Laufzeitdatenbank. Der letzte Test prüfte alle veröffentlichten Befehlsbeispiele. Sein vollständiges Messpaar ergab +3,37 % Ersparnis. Auf seine historischen 716,0 Sekunden übertragen sind das 24,1 Sekunden. Der nächste Nachzügler, ein Schema-Test, wurde 21,9 Sekunden vor ihm fertig. Sein Messpaar ergibt 21,6 zusätzliche Sekunden. Bleiben die historischen Startzeiten und alle übrigen Dauern fest, endet der Lauf mit beiden Änderungen rund 0,4 Sekunden früher. Würde nur der Befehlsbeispieltest beschleunigt, ergäben sich rund 21,9 Sekunden. Diese Szenarien beruhen auf je einem vollständigen Paar. Für den dritten Nachzügler lief die RAM-Gegenprobe ins Zeitlimit. Serverstart, Warteschlangen, Netzwerklaufzeit und veränderte Zuteilungen können die tatsächliche Endzeit beeinflussen.

**Größerer historischer Lauf 763.** 25.879 gültige Tests, 2:23:40 gemessene Wartezeit. Die beiden Checkpoint-Tests liefen damals auf dem Blade rund 141 Minuten und endeten drei Sekunden auseinander. Bei gleicher Startzeit und fünf Prozent kürzerer Laufzeit **beider** Tests ergäben sich 7,0 Minuten früheres Ende. Das ist eine Sensitivitätsrechnung. Für dieselben Originaltests habe ich auf einem EliteDesk je Variante die Zeit bis zur achten von 46 verbuchten Plan-Arbeitseinheiten verglichen. Beim Modul waren es 60,3 s auf Disk und 56,2 s im RAM, beim gepackten Programm 60,3 und 62,3 s. Abtastabstand zwei Sekunden. Die späteren Checkpoints und die anschließenden Befehle können sich anders verhalten. [Zeitmodell des großen Laufs](grosslauf.json)

## Messbedingungen und Platzgrenze

Alle neuen Testprozesse liefen auf den drei freigegebenen EliteDesks ohne `sudo`. Für die direkten Paare erhielt jeder Linux-Gast einen privaten, nachgewiesenen 128-MiB-`tmpfs`-Mount oder ein frisches ext4-Arbeitsverzeichnis. Der verifizierte Quellstand blieb schreibgeschützt. 5.176 Dateien des ursprünglichen Worker-Snapshots stimmten bytegleich mit dem verwendeten Git-Stand überein. Kurze Gruppen liefen auch in umgekehrter Reihenfolge. Die zusätzlichen mittleren Paare liefen auf verschiedenen physischen Kernen desselben EliteDesks mit vertauschten Modi. Zwei zusätzliche lange Proposal-Vergleiche bekamen gleichzeitig je einen Kern für Disk und RAM. Versuchssummen und Einzelphasen bleiben separat sichtbar. Eigene private Mounts scheiterten im nativen Benutzer-Namespace und im systemd-Benutzerdienst auf allen drei Hosts. Mit der aktuellen nativen ShardPacer-Konfiguration beträgt der unmittelbar nutzbare Gewinn daher null. [Versuchsregister und Rohdaten](nachweise.tar.gz) · [User-Mode Linux](https://packages.debian.org/trixie/user-mode-linux)

Die nativen Zeitfenster für drei besonders lange Tests enthalten zusätzliche Hinweise. Beim ausgewählten Python-Matrix-Test entfielen bis zum beobachteten Zeitpunkt 1,23 von 383 Sekunden auf zuordenbare Synchronisierungen. Beim Transporttest waren es 1,67 von 1.457 Sekunden, beim Checkpoint-Test 77,56 von 1.457 Sekunden. Die Dauer dieser Systemaufrufe und das übrige Dateisystemverhalten können sich auf dem gesamten Test anders verteilen.

Die nativen Disk-Gegenproben trennen CPU-Arbeit von Wartezeit. Die drei Nachzügler aus Lauf 771 verbrachten ohne Tracing zwischen 98,5 und 99,1 % ihrer Zeit im Benutzerprozess. In gesonderten erfolgreichen Trace-Läufen summierten sich jeweils 1.213 zuordenbare Synchronisierungen im Arbeitsverzeichnis auf 2,99 s, 5,19 s und 28,34 s. Bei einem separaten Proposal-Test waren es 0,20 s für 42 Synchronisierungen. Die native Platte und das Gast-ext4 unterscheiden sich. Bei einem Kontrolllauf über 384 synchronisierte Dateien betrugen die Mediane rund 0,66 s nativ auf ext4, 0,22 s im Gast auf ext4 und 0,12 s im Gast auf `tmpfs`. Ein nativer Produktivgewinn lässt sich daher nur näherungsweise aus den Gastpaaren ableiten. [Native Kontrollen](native-kontrollen.csv)

**Der Platz-Fallback hat einen konkreten Anwendungsfall.** Der unveränderte SpecRoad-Test mit 100.000 Belegdateien lief bei genau 128 MiB in `ENOSPC`. Der RAM-Versuch dauerte 9,8 s. Auf ext4 bestand der Test in 26,7 s bei 411,3 MiB Spitzenbelegung. Beim ersten Kapazitätsversuch wurde auch das lokale Messprotokoll voll. Die gültige Wiederholung schrieb dieses Protokoll auf ein separates Dateisystem. Bestätigter Platzmangel ist für diese Größe Grund für die direkte Disk-Ausführung.

**Empfehlung zum Messzeitpunkt.** Disk als Ausgangspunkt verwenden und unbekannte, geeignete Tests bei einer späteren regulären Ausführung auch mit privatem `tmpfs` messen. Einen RAM-Vorteil erst nach Wiederholung für die Planung nutzen. Bei den zwei Checkpoint-Nachzüglern lohnt sich diese Beobachtung am meisten, weil ihr Einfluss auf die Endzeit so groß ist.

**Anschließende Produktentscheidung.** ShardPacer verwendet für sämtliche Testversuche isolierte Disk-Arbeitsbereiche ohne eigene Größenobergrenze. [Verbindliche Spezifikation](../../../specroad/generated/ShardPacer.html#sp-06)
