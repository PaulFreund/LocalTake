# Android-Liveaudio: Start- und Fortsetzungsdiagnose

Stand 06.11.2026, TASK-0155. Die tatsächlichen RTP-Lücken aus
[android-live-audio.md](android-live-audio.md) sind weiter eingegrenzt, aber
noch nicht behoben. Überläufe vor Opus, verspätete RTP-Aufgaben und abgelehnte
Gerätezeitstempel treten auf. Eine einzelne Initialisierungsursache oder eine
wirksame Optimierung ist damit noch nicht belegt.

## Änderung und Prüfbasis

`apps/native/src/live_audio.rs` schreibt im Android-Debugbuild nach dem
Beenden eines Live-Workers einmal die bestehenden 23 Diagnosezähler. Feste
Feldzahl, nur Zahlen, kein PCM, keine Paketdaten, Endpunkte oder Peerkennungen.
Keine neue Queue, Abhängigkeit oder Protokollierung pro Audioblock. Die vier
vollständigen Zeilen sind 1.964–2.088 Byte lang. Release hat diesen Zweig nicht.
Capture, Resampler/FIR, Opus, Pacing, Zeit-/XRun-/Queuegrenzen und Originale
bleiben unverändert.

Alle 160 nativen Clienttests bestanden; Formatcheck ebenfalls bestanden.
Die Windows-Tests kompilieren den Android-Zweig nicht. Dafür wurde das
tatsächliche Android-APK gebaut und ausgeführt. Erster Build scheiterte an
`serde_json`, das nur als Testabhängigkeit existiert; der akzeptierte Stand
nutzt die bestehende Debugdarstellung ohne Abhängigkeits-/Lockänderung.
Fehlversuch und dessen erste Quellenmomentaufnahme bleiben erhalten.

Akzeptiertes APK `62ef0af8`, bestehender Debugschlüssel, V2/V3, reguläres
Update ohne Datenlöschung. ZIP-CRC, ARM64-ELF, 16-KiB-Ausrichtung,
Activitysymbole und Bibliotheken unabhängig geprüft. 631 Cargoartefakte:
Client/Kern und übrige Pakete opt0, SHA2 opt3, Debug-/Overflowprüfungen aktiv,
Original-Profiler aus. Fünf weitere Paketbestandteile einschließlich Dex
bytegleich zum vorherigen APK `ffd4b4c2`.

## Tatsächlicher Versuch

Eigener API-36-AVD, x86_64 mit ARM64-Nativebridge, zwei CPUs/2 GiB,
WHPX/SwiftShader, Hostaudio/Kameras aus. Lokaler Vue-Client in eigenem
Edge-Profil 156.0.4314.58, frischer privater Raum mit flüchtigem
Koordinatorschlüssel, keine externen STUN-/TURN-Dienste. Webpeer ohne eigene
Quelle. Leerer eigener Archivordner für den bestehenden Medienpfad gewählt;
keine Originalaufnahme gestartet. OS-, Quellen- und Livefreigabe ausdrücklich.

Drei Route-8-Läufe des internen Mikrofons: erster Start sowie zwei
Fortsetzungen im verbundenen RTC-Link. Danach ausdrücklich FM-Tuner
bestätigt, Route 12 angefordert und aktiv. Vier gestartete Eingänge und vier
Formatproben; sämtliche acht Streams auf ihrem Besitzerthread geschlossen,
gestartete Eingänge vorher regulär gestoppt. Alle vier laufenden Quellen
endeten mit sichtbarem Zeitstempelfehler, ohne automatischen Ersatz.

Die Zähler gelten kumulativ für den Raum. Folgende Unterschiede stammen aus
aufeinanderfolgenden Worker-Abschlussständen. RTP läuft unabhängig weiter;
seine Momentaufnahme kann beim Workerabschluss noch fortschreiten. Maxima
bleiben kumulativ. Lücken sind Eingangsframes, Überläufe verworfene Blöcke.

| Lauf | Route | Neue Überläufe | Neue Eingangslücken / Frames | Neue Opus-Busy-Ereignisse |
| --- | ---: | ---: | ---: | ---: |
| Erster Start | 8 | 63 | 3 / 89.088 | 0 |
| Fortsetzung 1 | 8 | 9 | 7 / 66.560 | 0 |
| Fortsetzung 2 | 8 | 2 | 2 / 18.432 | 3 |
| FM-Gegenprobe | 12 | 48 | 35 / 335.872 | 0 |

Erster Abschluss: 73.728 Frames angenommen, 49.152 verarbeitet, 50
Opus-Pakete publiziert, noch kein RTP geschrieben. Vom letzten Stream-Open
bis zum Startaufruf vergingen etwa 2,677 s; bei den drei späteren Eingängen
86/16/26 ms. Das sind beobachtete Zeitabstände einschließlich Scheduling,
keine Messung einzelner Konstruktoren. RTP-Wakeup-Maximum nach Fortsetzung 1
194.644 µs, nach Fortsetzung 2 1.212.865 µs. Im letzten kumulativen Stand
elf übersprungene Subscriberpakete und vier wegen alter Generation verworfene
RTP-Angebote;
keine fehlgeschriebenen oder abgelaufenen RTP-Schreibvorgänge.

Drei akzeptierte Empfänger-Momentaufnahmen enthalten 302/301/309 vollständig
dekodierte Mono-/48-kHz-Pakete mit je 960 endlichen Samples: zusammen
912 Pakete / 875.520 Samples. Paket- und Decodefolge stammen jeweils aus
derselben Momentaufnahme; der spätere Statuszähler kann bereits höher sein.
Fortsetzungen haben vier/zwei Abstände außerhalb des 960-Sample-Rasters;
FM zusätzlich 21 fehlende 20-ms-Rasterpositionen und drei weitere
Rasterabweichungen. Inbound-RTP meldet jeweils keinen Netzpaketverlust.
Das erklärt keine Verluste vor dem Netz; PLC-Samples sind keine Paketbelege.
Nur Größen, Hashes, Zeit-/RTP-Werte und Decodeaggregate gespeichert.

## Zeitstempelfehler und Aussagegrenzen

Zwischen erstem und abgelehntem Paket weicht die nominale Samplezeit bei
den ersten drei Läufen um 14,6951 / 97,6020 / 104,5987 ms ab. Die bestehende
Ankergrenze von 2 ms plus 1000 ppm erlaubt dort 4,88 / 25,9786 / 24,72 ms.
Diese Werte verletzen bereits die Plausibilitätsgrenze; der genaue zuerst
ausgelöste Prüfzweig ist nicht protokolliert. Beim FM-Lauf beträgt die
Ankerabweichung nur 0,0062 ms und liegt innerhalb seiner 102,608-ms-Grenze.
Vorheriger Paketzeitstempel sowie Alter/Zukunft der Korrelation fehlen im
aktuellen Fehlerbeleg. Deshalb keine Gleichsetzung aller vier Fehlerursachen
und keine Lockerung der Integritätsprüfung.

Der erste Start erreichte die geforderte Paketmenge nicht. Ein späterer
Testaufruf mit Minimum 400 wurde durch die Helfergrenze 300 vor der Messung
abgelehnt; akzeptierte Sammlungen verlangen 300. Nach dem zweiten
Fortsetzungsfehler traf ein Tap die durch den Fehler verschobene Textzeile,
nicht die Pausetaste. Tatsächliche spätere FM-Pause am aktuellen Button
bestätigt. Einige Rückwärtsgesten auf deaktivierten Feldern scrollten nicht;
Rand-Scrollbar danach benutzt. Bekannten Boot-SystemUI-Hänger über Wait
beendet. Keine UI-, CPU-, Wärme- oder Audioqualitätsmessung daraus abgeleitet.

## Erhalt, Abschluss und Fortsetzung

Alle zehn alten Raumdateien und 671 Archivdateien bytegleich; ein neuer
Raumzugang erhalten, jetzt elf Raumdateien. Neuer Testarchivordner enthält
nur seine Sperrdatei, keine WAV-/MP4-/JSON-Originale. Raum normal getrennt,
Quellen/Livewahl durch Geräteabfrage gesperrt, Ablage aus. Mikrofonrecht und
Testflags entfernt, ursprüngliche IMEs exakt wiederhergestellt, Test-IME und
Weiterleitung entfernt. Produkt/Web/Vite/Koordinator/Emulator/ADB beendet;
abschließende Prozess-/Portprüfung leer, fremde Prozesse unberührt.
Keine Datei gelöscht/verschoben oder zusätzlich komprimiert.

Die abschließende Speicherprüfung meldet nur rund 1,91 GB frei. Vor weiteren
Build-/AVD-Läufen neu prüfen; die bestehende 2-GiB-Startgrenze nicht umgehen.
Die frühere abgewiesene rekursive Cachebereinigung bleibt unversucht.

Belege: `work/task155-android-live-start-check.json`,
`work/task155-android-live-start-verification.json` und
`work/task155-android-live-start-next-work.json`. 508 vor dem akzeptierten
Build eingefrorene Produkteingaben; nur `live_audio.rs` geändert.

Nächster Arbeitsschritt: mit begrenzten Aggregaten die Vorbereitung von
Encoder/Resampler/Worker und dessen Verarbeitungskosten getrennt messen;
bei Zeitstempelfehlern zusätzlich vorherigen Paketwert und
Korrelationsalter sichern. Verbundene RTC-Bedingungen und wiederholte
Starts/Fortsetzungen vergleichen. Erst danach eine belegte Änderung
umsetzen und unter denselben Bedingungen prüfen. Queue-/Expiry-/Zeit-/XRun-
und Originalgrenzen erhalten. Weitere Android-Datei-/Kamera-/Ausgabeparität,
Live bei ausgeschalteter Ablage, physische Edge-/OEM-/API26–35- und
Apple-Abnahmen bleiben offen. Gesamtticket Todo, nicht reviewbereit.
