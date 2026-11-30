# Synthetische Kosten der nativen WAV-Finalisierung

Die optionale Cargo-Funktion `localtake-native-core/originals-profiling` misst
elf getrennte Abschnitte der tatsächlichen Datei-API. `Profile::begin()` aktiviert
feste, threadlokale Zähler; verschachtelte Profile werden abgewiesen. Der Besitzer
ist nicht zwischen Threads übertragbar, Drop deaktiviert die Messung auch bei
Unwind. Ohne Feature expandieren die Aufrufe zum ursprünglichen Ausdruck.
Mit Feature, etwa bei `--all-features`, wird ohne aktiven Besitzer keine Uhr
gelesen. Die Messung protokolliert und persistiert selbst nichts.

Die Abschnitte umfassen WAV-Rücklesen/Payloadprüfung, Vorbereitung,
Staging-Flush/-Sync, vollständigen Staging-Hash, Prüfung über einen neuen Handle,
Sequenzreservierung, Medienpublikation und -prüfung sowie Vorbereitung,
Publikation und Medienprüfung des Receipts. Reihenfolge, Prüfungen und
Commit-Callbacks bleiben erhalten. Zeiten enthalten Scheduling und Dateiarbeit;
die Lese-/Hashabschnitte sind keine reinen CPU-Messungen und Publikationsabschnitte
können weitere Synchronisation enthalten.

`scripts/native-original-cost-build.ps1 -Variant baseline`, `-Variant sha2`
und `-Variant core-sha2` erzeugen getrennte kleine ARM64-Test-APKs. Das isolierte
Cargo-Manifest liegt in einem neuen `work/original-cost-*`-Ordner, referenziert
den tatsächlichen Kern im Checkout und verwendet eine eigene Lockfile-Kopie.
Die Root-Lockfile wird kontrolliert. SDK/NDK und vorhandener Debugschlüssel
entsprechen dem Android-Client. Kein Installieren oder Hochladen im Buildskript.

Die App `org.localtake.originalcost` hat keine Sensor- oder Netzwerkrechte.
Ihre NativeActivity schreibt in ihrem eigenen privaten Verzeichnis drei feste
WAVs mit je 96.000 Frames, 48 kHz, F32 stereo. Erzeugung der genau darstellbaren
PCM-Werte liegt außerhalb der Zeiten. Öffnen, Schreiben und Finalisieren werden
getrennt erfasst; die elf Abschnittszähler betreffen Finalisieren. Alle Varianten
behalten Debug- und Überlaufprüfungen sowie unoptimierten Treibercode bei.
Nur die angegebenen Pakete ändern ihre Optimierungsstufe von 0 auf 3.

Nach `adb install -r --no-incremental <APK>` startet
`adb shell am start -W -n org.localtake.originalcost/android.app.NativeActivity`
einen endlichen Lauf. Ergebnis, `complete` und `joined` liegen in
`files/cost-<UUID>/`; `joined` wird erst im Destroy-Callback nach dem tatsächlichen
Thread-Join geschrieben. Vor erneutem Installieren oder Entfernen der Test-App
auf beide Marker warten und die gewünschten Belege kopieren. Dies ist ein
Dateitest ohne Aufnahmequelle, Recorder-Abschluss, Echtzeitqueue oder Produktlast.

## Gemessener Stand vom 06.11.2026

Eigener API-36-AVD, zwei CPUs, 2 GiB RAM, ARM64 auf x86-Nativebridge,
Hostaudio/Kameras aus. Sechs Läufe in Reihenfolge A/B/C/C/B/A, vor jedem Lauf
frische Paketinstallation; je Variante sechs Segmente. Zwei frühe Dateiläufe
während des bekannten System-UI-Hängers bleiben erhalten und sind aus allen
Vergleichswerten ausgeschlossen. Nach „Wait“ auf allen sechs Kontrollbildern
reagierender Launcher ohne ANR-Dialog. Zeiten sind Wanduhrzeiten einschließlich
Nativebridge/JIT und Scheduling, kein physischer oder Release-Benchmark.

| Variante | Median Finalisieren | Bereich Finalisieren | Median fünf Lese-/Hashabschnitte | Median Staging-Flush/-Sync |
| --- | --- | --- | --- | --- |
| A: Kern 0, SHA-256 0 | 0,907412 s | 0,716617–1,336558 s | 0,858622 s | 0,007208 s |
| B: Kern 0, SHA-256 3 | 0,124730 s | 0,102409–0,353466 s | 0,068959 s | 0,007760 s |
| C: Kern 3, SHA-256 3 | 0,251758 s | 0,129675–0,921507 s | 0,109268 s | 0,009992 s |

Bei A entfallen 87,7 % der gesamten Finalisierungszeit auf die fünf
Lese-/Hashabschnitte. B verkürzt deren Median hier um den Faktor 12,45 und den
Median des gesamten Finalisierens um 7,28. Eine zusätzliche Kernoptimierung zeigt
in dieser kleinen Stichprobe keinen verlässlichen Vorteil. 157 weitere
Dependency-Artefakte einschließlich Compilerprüfungen sind in allen Builds
identisch. Alle acht erzeugten Archivbäume sind bytegleich: unabhängig geprüft
wurden 24 WAVs, 4.608.000 Floatwerte, Sequenz-/Commit-/Hash-/Sample-/Clockbezüge.

336 Kernprüfungen mit Feature und 333 ohne bestanden. Drei neue Prüfungen decken
Thread-/Besitzergrenzen, Unwind und tatsächliche WAV-Publikation samt nachträglich
beschädigtem Payload ab. Bericht `work/task155-original-cost-verification.json`,
Medienbeleg `work/task155-original-cost-proof.json`.

Der Produktclient wurde hier weder neu gebaut, aktualisiert noch gestartet.
Acht Raumdateien, 365 Archivdateien, APK `3670c08b`, verweigertes Mikrofonrecht,
Ablagewahl aus und ursprüngliche IMEs sind unverändert. Test-App nach acht
bestätigten Joins entfernt, eigener Emulator/ADB beendet. Frühere Audioqueue-
Fehler bleiben offen. Nächster Schritt: gezielte SHA-256-Optimierung im normalen
Android-Debugbuild mit deaktiviertem Mess-Feature integrieren und anhand echter
synthetischer Produktaufnahmen prüfen; bisherige Queue-, Clock-/XRun- und
Dauerhaftigkeitsgrenzen weiter beibehalten.
