# Android: Phasen des Liveaudio-Kaltstarts

Fortsetzung von `android-live-cost.md`, TASK-0155, 06.11.2026. Im vorigen
Lauf lagen beim ersten Eingang 3.532 ms zwischen letzter AAudio-Öffnung und
Startaufruf. Die Workeraggregate beginnen erst nach dem ersten Eingangsblock
und konnten diese Zeit nicht zuordnen. Die folgende Diagnose trennt die
Startphasen, bevor daraus eine Änderung an der Vorbereitung abgeleitet wird.

## Umsetzung

Nur Android mit aktiven Debugprüfungen erfasst 15 feste optionale Zeitmarken
auf dem Eingangsbesitzerthread. Die eine Zahlenzeile wird bei dessen Rückkehr
ausgegeben, auch bei Fehler oder Abbruch. Werte sind Nanosekunden seit Beginn
dieses `android::run`, einschließlich Scheduling. Fehlende Schritte bleiben
`None`; keine erfundenen Nullzeiten oder Medienwerte.

| Marke | Abgeschlossener Schritt |
| --- | --- |
| opened | `open` einschließlich möglicher ungestarteter Neuöffnung und Format-/Pufferprüfung |
| prepared | `Control::prepared` nach Prüfung und Veröffentlichung von `Prepared` zurückgekehrt |
| commanded | `wait_capture` hat den Startauftrag erhalten |
| scheduled | Für Aufnahme gegebenenfalls bis zum geplanten Start gewartet |
| validated | Erneute Berechtigungs- und Routenprüfung |
| correlated | Korrelation mit `CLOCK_MONOTONIC` erzeugt |
| fed | Aufnahme- oder Live-Timeline mit Beobachter erzeugt |
| requesting | Unmittelbar vor `AAudioStream_requestStart` |
| requested | Erfolgreicher Startaufruf, Stream als gestartet markiert |
| started | `STARTED` erreicht |
| stamped | Erster gültiger Gerätezeitstempel verfügbar |
| running | `Running` veröffentlicht |
| buffered | Bestehenden Lesepuffer angelegt |
| reading | Unmittelbar vor dem ersten Leseversuch |
| read | Erster Leseversuch zurückgekehrt, einschließlich Timeline/Beobachter |

`prepared → commanded` misst die weitere Zeit bis zur Rückkehr aus dem Warten
auf den Startauftrag. Eine zusätzliche Debugzeile auf der Raumsteuerung misst
`Worker::spawn` sowie Beobachterbindung und Startauftrag getrennt; sie wird
erst nach dem Startauftrag ausgegeben. Diese Zeiten können sich mit Arbeit
auf dem Eingangs-/Workerthread überlappen und dürfen nicht pauschal addiert
werden. Der Empfänger kann bereits zwischen der Veröffentlichung von
`Prepared` und der Zeitmarke nach der Rückkehr arbeiten; die Anbindungszeiten
sind deshalb keine strikt enthaltenen Summanden. `opened` folgt den letzten Format-/Berechtigungsprüfungen und ist
deshalb später als die AAudio-eigene Meldung `openStream() returns`.

Die fünf bestehenden Workeraggregate erhalten zusätzlich die Dauer ihres
jeweils ersten Aufrufs. Filterzeit einschließlich Opus und Publikation bleibt
verschachtelt. Erster Aufruf und Maximum sind getrennte Werte; ein späterer
Aufruf kann das Maximum setzen. Keine Ausgabe pro Audioblock oder Paket,
keine PCM-/Paketbytes oder Geräte-/Raum-/Peerkennungen. Alle Diagnosefelder
sind fest begrenzt und worker-/besitzerlokal.

Capturefreigabe, Besitzerthreads und tatsächliche Joins, Samplezeit,
Koeffizienten/Floatreihenfolge, Codeceinstellungen, Pacing, acht Mailboxplätze,
4.096-Frame-Grenze, 200-ms-Ablauf, XRun-/Zeitprüfung und Originalpersistenz
bleiben erhalten. Es gibt kein Prewarming, keine versteckte Probeaufnahme,
keinen automatischen Ersatz und keine neuen Abhängigkeiten.

## Nachweise und Grenzen

Alle 163 nativen Clientprüfungen einschließlich ausdrücklich aktivierter
endlicher Vergleichsprobe sowie Formatcheck bestanden. Der normale
Android-Debugbuild ist gebaut und mit dem bestehenden Schlüssel signiert.
APK SHA-256 `042a55fa98c2d04551b4754e1743a7aae11be795aa90c9562efacb0f24b46e7e`.
Unabhängiger ZIP-/CRC-/ARM64-/16-KiB-/Activity-Test bestanden. 631
Compilerbelege bestätigen Client/Kern und übrige Pakete opt0, SHA2 opt3,
aktive Debug-/Overflowprüfungen und fehlenden Original-Profiler. Fünf andere
Paketnutzdaten einschließlich Dex sind bytegleich zum vorigen APK d75e21b8.

Die Windowsprüfungen kompilieren die Android-Zeitmarken nicht. Der tatsächliche
Androidlauf folgt unten. Zeiten auf einem eigenen API-36-AVD
mit ARM64-Nativebridge ersetzen weder physisches Android noch CPU-, Wärme-,
Akku-, Release- oder Apple-Nachweise. Die wiederholte endliche Windowsprobe
ist eine Integritätsregression; daraus wird kein neuer Optimierungsfaktor
abgeleitet.

## Tatsächlicher Androidlauf

Eigener API-36-x86_64-AVD, ARM64-Debugpaket über Nativebridge, zwei CPUs/
2 GiB, WHPX/SwiftShader, Hostaudio und Kameras aus. Frischer privater
Loopbackraum mit lokalem Vue-/Edge-Empfänger 156.0.4314.58 ohne eigene
Quellen und externe STUN-/TURN-Dienste. OS-Mikrofonrecht, sichtbare Quelle
„2 · Internes Mikrofon“ und Livefreigabe getrennt ausdrücklich bestätigt.
Angeforderte und aktive SDK-Route 8 stimmen. Kaltstart und zwei Fortsetzungen
im selben RTC-Link wurden jeweils ausdrücklich pausiert; kein Writer/Take.
Alle sechs Probe-/Eingangsstreams schließen auf dem Besitzerthread, die drei
gestarteten Eingänge erhalten vorher Stop.

| Dauer in ms | Kalt | Warm 1 | Warm 2 |
| --- | ---: | ---: | ---: |
| AAudio-Log: letzte Öffnung bis Startaufruf | 1.476 | 39 | 9 |
| Marken: opened bis requesting | 1.394,797 | 32,997 | 4,060 |
| prepared bis commanded | 1.376,880 | 24,316 | 0,297 |
| Worker-Erzeugung, anderer Thread | 5,375 | 7,933 | 0,631 |
| Bindung/Startauftrag, anderer Thread | 5,547 | 1,946 | 1,555 |
| Korrelation | 1,289 | 1,939 | 0,061 |
| Timeline/Feed | 0,778 | 1,299 | 0,018 |
| requesting bis erster Leseversuch zurück | 150,643 | 99,266 | 76,893 |
| Erster Filteraufbau | 116,706 | 13,827 | 4,086 |
| Erster Opus-Aufbau | 33,314 | 0,493 | 0,578 |
| Erster Opus-Paketaufruf | 137,835 | 1,077 | 0,479 |
| Größter Opus-Paketaufruf | 782,266 | 23,242 | 19,320 |

Die kalte Verzögerung liegt überwiegend im Zeitraum bis zum Startauftrag;
gemessene Worker-Erzeugung, Bindung, Korrelation und Feed erklären sie nicht.
Zustandszustellung, Aufgabenausführung, Arbeit vor dem Anbindungstimer und
Scheduling sind noch nicht untereinander getrennt. Im zweiten warmen Lauf
überlappt die Anbindung bereits mit der Veröffentlichung von `Prepared`.
Die Zeiten sind Walltime einschließlich Nativebridge und Scheduling, keine
CPU- oder bewiesenen JIT-Zeiten.

Der kalte größte Opus-Aufruf ist ausdrücklich **nicht** der erste Aufruf.
Allein Vorziehen der Konstruktoren oder eines ersten Encodes ist daher noch
keine belegte vollständige Lösung. Gegenüber den früheren 3.532 ms aus einem
anderen Kaltlauf wird kein Beschleunigungsfaktor behauptet: Dies ist eine
Diagnoseänderung ohne Startoptimierung, mit variierenden Laufbedingungen.

Die Aufnahmefenster bis zur manuellen Pause sind 67,139 / 22,531 / 49,197 s.
Der erste Lauf dauerte wegen Navigation durch das lange Formular länger;
erst ein weiterer Zug am tatsächlichen Scrollbargriff erreichte die
Live-Steuerung. Keine UI-Leistungsmessung oder identisch langen Benchmarkfenster.
Capture-Mailboxüberläufe 49 / 0 / 0 Blöcke, Eingangslücken 66.560 / 0 / 0
Frames, Subscriberübersprünge 39 / 0 / 0, kein Opus-Busy-Ereignis. Kalt
49 abgelehnte plus 16 dadurch veraltete 1.024-Frame-Blöcke entsprechen den
66.560 fehlenden Frames. Keine AAudio-XRun- oder Paketzeitstempelfehler in
diesen drei Läufen; frühere natürliche Zeitfehler bleiben ungelöst.

Drei gemeinsame Paket-/Decode-Momentaufnahmen 50 / 304 / 307: 661 Pakete,
634.560 endliche Mono-/48-kHz-Samples, jeweils 960 Samples. Kalter Präfix
mit 39 fehlenden 20-ms-RTP-Positionen, beide warmen Ausschnitte durchgängig;
alle Intervalle auf dem 960-Sample-Raster. Inbound-Netzverlust null schließt
Verluste vor dem Netz nicht aus. Während der letzten Pause über 34,933 s
unverändert 6.661 Netzpakete / 806.221 Byte; PLC-Zunahme sind keine neuen
Pakete. Raumtrennen entfernt den Peer. Rohmedien wurden nicht gespeichert.

Die drei vollständigen Zeitmarkenzeilen messen 507–528 Byte, die drei
Anbindungszeilen 107–108 Byte und die Workeraggregate 517–538 Byte, jeweils
einschließlich Logcatpräfix. Pro Eingangsbesitzer/Worker nur die begrenzten
Abschlusszeilen; keine neue Ausgabe pro Block. Alle 15 Marken tatsächlich
beobachtet. Fehler-/Abbruchvarianten der neuen Marken sind Android-kompiliert,
aber in diesem Lauf nicht durch einen absichtlich provozierten Fehler geprüft.

## Erhaltung und Abschluss

Zwölf alte Raumdateien und alle 671 Archivdateien bytegleich, ein neuer
Raumzugang erhalten: 13 Räume. Neuer leerer Testarchivordner enthält nur
`archive.lock`. Keine Originalaufnahme und kein Überschreiben alter Reste.
Quellen/Livewahl per erneuter Abfrage gesperrt, Ablage aus, Mikrofonrecht und
Testflags bereinigt, ursprüngliche IMEs exakt wiederhergestellt, Test-IME und
Weiterleitung entfernt. Produkt/Web/Vite/Koordinator/Emulator/ADB beendet.
Die erste letzte Prozessprüfung traf den vom normalen SDK-Stopp erzeugten
kurzlebigen `emulator -kill … -sleep 20`-Helfer und verweigerte die Freigabe.
Nach dessen eigenständigem Ende ist die Prozess-/Portprüfung leer; kein
fremder Prozess gestoppt. Keine Quell-, Aufnahme- oder Belegdateien gelöscht,
verschoben oder komprimiert.
Bekannten System-UI-Boot-Hänger vor Capture über „Wait“ beendet.

Bericht `work/task155-android-live-phases-verification.json`, Quellenliste
`work/task155-android-live-phases-build-inputs-accepted.json`, Laufdaten
`work/android-live-phases-runtime/three-runs-phases.json`. 510 Produkteingaben,
drei vorhandene Quellen geändert und ein Android-Debugmodul ergänzt.
`.env`, Lockdatei, Debugschlüssel und main/HEAD/Remote-main bleiben erhalten.
Keine frischen Kern-/Server-/Web-Suiten, normalen Windowsfenster-, physischen
oder Apple-Abnahmen behauptet. Keine Anhänge, Uploads, Commits oder Deployments.

Nächster Schritt: Zustellung/Ausführung des kalten `Prepared`-Ereignisses und
die langsamen Opus-Aufrufe anhand ihrer Position im Workerlebenslauf trennen.
Dann eine begrenzte abbrechbare Bereitschaft für Filter/Encoder vor Capture
prüfen; Fehler, Freigabegeneration und tatsächlichen Join erhalten. Keine
versteckten Originalsamples und keine Grenzlockerung. Danach weitere Android-
Datei-/Kamera-/Ausgabeparität und Live bei ausgeschalteter Ablage. Gesamtticket
weiter unvollständig und nicht reviewbereit.
