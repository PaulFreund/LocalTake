# Android-Liveaudioausgabe

TASK-0155, 06.11.2026. Android kann empfangenes Raumaudio nach ausdrücklichem
Einschalten auf der System-Standardausgabe für Medien wiedergeben. Jeder neue
Raum beginnt stumm. Mikrofonrecht, eigene Quellen und Originalablage werden
dafür nicht benötigt. Der vorhandene Opus-Decoder, Mixer und begrenzte
Playout-Puffer bleiben gemeinsam mit Windows; ein kleiner AAudio-Adapter
implementiert den bestehenden Output-Vertrag. Die Oberfläche nennt die
jeweilige Plattformausgabe.

Alle Streamaufrufe einschließlich Stop/Close laufen auf dem Ausgabebesitzer.
Ein anderer Thread signalisiert ausschließlich Abbruch. Der Adapter verlangt
48 kHz, Stereo und Float; der gemeinsame Mono-Mix wird kanalgleich übergeben.
Puffer maximal 9.600 Frames, Quantum höchstens 960 Frames. Jeder native
Schreibaufruf erhält höchstens 20 ms Wartezeit, eine vollständige Übergabe ein
Gesamtfenster von 100 ms. Teilschreibungen zählen ausschließlich den akzeptierten
Präfix und behalten dessen Datenreihenfolge. Nullfortschritt führt über eine
abbrechbare Wartephase statt einer Schleife ohne Wartezeit. Der gemeinsame
Ausgabeabschluss wird erst nach dem vollständigen Quantum bestätigt. Fehler
verlangen erneutes bewusstes Einschalten. Tatsächliche Joins bleiben maßgeblich;
die Wait-Parameter sind keine Garantie für die Betriebssystemplanung oder
die Dauer eines nativen Close-Aufrufs.

Der optionale Ausgabekopf beruht nur auf übereinstimmenden nativen
Written-/Read-Zählern innerhalb des Pufferbudgets. Unterlauf, geänderter
XRun-Zähler oder widersprüchliche Zähler verwerfen diese Zuordnung. Kein
Hardware-/DAC-Zeitmodell wird erfunden. Originalsamples, Capture, Codecprofil,
Qualität und Originalgrenzen sind unverändert.

Grundlagen: [AAudio-Leitfaden](https://developer.android.com/ndk/guides/audio/aaudio/aaudio)
und [AAudio-Referenz](https://developer.android.com/ndk/reference/group/audio).
Alle 30 tatsächlichen AAudio-Imports des fertigen ELF sind anhand der
installierten NDK-30-Header ab API 26 verfügbar. Diese Prüfung ersetzt keine
API26-Geräteabnahme. Kein direkter API28-Usage-Aufruf; Ausgabe verwendet den
API26-Medienstandard.

170 Clientprüfungen einschließlich ausdrücklich aktivierter endlicher
Sample-/Paketvergleichsprobe und Formatcheck bestanden. Drei neue Prüfungen
decken exakte Stereoübergabe bei Teilschreibungen, akzeptierte Präfixe bei
nativen Fehlern, ungültiges PCM, Abbruch und Nullfortschritt sowie das Verwerfen
unbrauchbarer Ausgabeköpfe ab. Vorhandene Prüfungen zu Freigabegeneration,
Mute/Retry und gehaltenem tatsächlichem Outputende bestanden ebenfalls.
Kern unverändert seit den zuvor bestandenen 334 Kernprüfungen; keine frische
Kern-/Server-/Web-Suite behauptet. Der letzte zusätzliche XRun-Leseaufruf
liegt ausschließlich im auf Windows ausgeschlossenen Androidmodul.

APK `8fd66916` gebaut, mit bestehendem Debugschlüssel signiert, unabhängig auf
ZIP-CRC/ARM64/16-KiB-Ausrichtung/Activity/Bibliotheken geprüft und regulär
aktualisiert. 631 Compilerbelege: Client/Kern/übrige Pakete opt0, SHA2 opt3,
Debug-/Overflowprüfungen aktiv, Original-Profiler aus. Fünf andere
Paketnutzdaten einschließlich Dex bytegleich zum vorherigen APK.

Tatsächlicher Lauf: eigener API-36-AVD mit ARM64-Nativebridge auf x86_64,
zwei CPUs/2 GiB, Hostaudio/Kameras aus. Lokaler Vue-/Edge-Sender mit synthetischem
660-Hz-Ton, keine externen ICE-Dienste. Browserfunktionen für physische Medien
und Bildschirm durch Fehler-Guards ersetzt; alle Abfragen null, Hostbrowser
stumm. Android-Mikrofonrecht durchgehend abgelehnt, Ablage null, keine eigenen
Quellen und kein Originalwriter.

Vor Einschalten trotz ankommender Opus-Pakete kein AAudio-Stream. Zwei
ausdrückliche Wiedergabefenster, 32,086/22,497 s zwischen Start- und Stopaufruf:
1.502.400/1.056.960 vollständig angenommene PCM-Frames, davon
1.460.160/963.840 nicht null. Zusammen 2.559.360/2.424.000 Frames vor der
kanalgleichen Stereoübergabe. Zusätzlich je 960 Frames Ausgangsstille zur
Vorbereitung. Tatsächlicher Puffer 2.180 Frames, Quantum 960; keine native
Teilschreibung oder Nullrückgabe in diesen Läufen. Diese Fehlerpfade sind
deterministisch geprüft, nicht im Gerätelauf ausgelöst.

AAudio meldet zwei Unterläufe im ersten, null im zweiten Fenster. Der
angeforderte Low-Latency-Modus 12 wurde vom synchronen Legacy-Pfad zu Modus 10
geändert; kein Nachweis des schnellen Pfads. Akzeptierte PCM-Frames beweisen
keinen lückenlosen Netzempfang, akustische Qualität oder Ende-zu-Ende-Latenz.
AudioFlinger zeigt jeweils genau einen aktiven Track des Produktprozesses,
nach Mute keinen; keine aktiven Record-Clients. `media.aaudio`-Dumps leer,
daher nicht als Beleg verwendet. Stop und Close beider Streams erfolgreich
auf ihrem jeweiligen Besitzerthread.

Während einer 30,520-s-Mute-Beobachtung sendet der Web-Peer weitere 1.526
Pakete, ohne dass Android seine Ausgabe erneut öffnet. Home bei aktiver zweiter
Ausgabe schließt Stream und RTC-Peer. Rückkehr öffnet nichts automatisch.
Erste Rückkehraufnahme noch schwarz, spätere Aufnahme ohne weitere
UI-Interaktion normal; Renderdauer nicht gemessen. Ausdrückliches Neuverbinden
unter demselben laufenden Koordinator erzeugt einen neuen Link, bleibt trotz
eingehender Pakete stumm und öffnet keinen dritten Ausgabestream. Danach
normal getrennt.

15 alte Räume und 671 Archivdateien bytegleich, neuer Zugang erhalten:
16 Räume. Rechte/IME/Weiterleitung bereinigt, Produkt/Web/Koordinator/Emulator/
ADB beendet, finale Prozess-/Portprüfung leer. Wiederverwendete fremde PID
beim Identitätsabgleich unberührt. Keine Datei gelöscht, verschoben oder
komprimiert. .env/Lock/Debugschlüssel erhalten.

Belege: `work/task155-android-output-verification.json` und
`work/task155-android-output-next-work.json`; 513 Produkteingaben, Hash
`4d4560ee30f296088ed5eef6b34b96b6b3c3b680b96d01edf7d2e7c52d032377`.
Als Nächstes Android-Audiofokus an diese Lebensdauer anbinden: Verlust/Entzug,
expliziter erneuter Start, generationsgebundene Rückmeldungen und Abandon nach
tatsächlichem Close. Ducking, Telefon-/Bluetooth-/Kabel-/physische Audioprüfung,
normales Windowsfenster, API26–35, Edge-Wärme und Apple-Abnahme bleiben offen.
Keine AEC-, Hardwarezeit-, Leistungs- oder allgemeine Verlustfreiheitsgarantie.
Gesamtticket bleibt Todo.
