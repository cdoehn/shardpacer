# ShardPacer

ShardPacers Produktcode einschließlich aller Testadapter wird in Rust entwickelt. In Version 1 verteilt es die eingereichten Python-Testaufträge mit Pytest auf registrierte Linux-Runner. Auch der Steuerungsserver läuft auf Linux. Der Scheduler verwendet eine gemeinsame Adapterschnittstelle für lokale Linux-Testwerkzeuge. Version 2 ergänzt Rust-Tests mit Cargo. Version 3 sieht Skriptaufträge mit Gigabyte-Ein- und Ausgaben über den vorhandenen Disk-Code-Cache, CTest für C/C++, Flutter-Unit- und Widget-Tests sowie lokale Kotlin- und Java-Tests für Android auf der Linux-JVM vor. Die Produktspezifikation und der Implementierungsplan werden mit SpecRoad direkt in diesem Repository gepflegt. Der Entwicklungsbranch heißt `dev`.

- [Produktspezifikation als HTML](specroad/generated/ShardPacer.html)
- [Implementierungsplan als HTML](specroad/generated/ShardPacer-Implementierungsplan.html)
- [SpecRoad-Projekt mit Anforderungen, Abnahmefällen und Entscheidungen](specroad/README.md)
- [Anforderungen der Machbarkeitsstudie](phase0/specroad/generated/Machbarkeitsstudie.html) · [Ergebnisbericht](phase0/ShardPacer_Machbarkeitsstudie_Ergebnisse.md)
