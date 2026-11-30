# Nativer Android-Client

Aktueller Stand439: Die eigene noch offene Systemauswahl sperrt neue Aktionen,
erhält aber den geöffneten Raum und seine Identitäts-Lease. Stop, Fensterverlust,
Destroy und gewöhnliche Pause bleiben echte Unterbrechungen; Rückkehr öffnet
keinen Raum automatisch. Mikrofonstreams prüfen zusätzlich eine prozessweit
eindeutige Activity-Epoche vor und nach dem Lesen, einschließlich kurzer
Pause/Resume-Wechsel und Activity-Ersatz. Kein tatsächlicher Mikrofonlauf in439.
Details: [Auswahl und Freigabe](android-screen-ui.md).

Drei normale ARM64-APKs gebaut, A2 und A3 tatsächlich im eigenen SDK-Emulator
bedient. A2 bestätigt zwei Quellen im selben Raum, Abbrechen ohne Trennung und
Home während des nächsten Dialogs mit Trennung und bewusstem Reopen-Erfordernis.
Dabei zeigte das Häkchen noch die alte Erlaubnis, obwohl der Kern die neue Quelle
korrekt sperrte. Die produktive Slint-Checkbox verwendet jetzt eine durchgehende
Zweiweg-Bindung. A3 bestätigt ein leeres Häkchen nach Verwerfen und neuer Auswahl,
keine Bilder vor neuer Freigabe und genau einen frischen Klick bis zum erneuten
Webvideo. Gesicherte 202×360-Bilder mit Zählern 119/7 und 151/4 in getrennten
Abschnitten; beide SDK-Besitzer verwenden denselben Raumursprung. System-Stopp
beendet Projektion, Display, Dienst und SDK-Besitzer bei laufender App und Raum.
Alle fünf Zugangs-/Teilnehmerdateien bleiben bytegleich.

51 verschiedene gezielte Rustfälle bestehen: 43 native Activity-/Kamera-/Screen-
UI-Fälle sowie acht Kern-/Raumakteurfälle. Alle 1642 bisherigen nativen Testnamen
erhalten, jetzt 1646; dies ist kein Lauf der gesamten Testliste. Zwei Java-
Prüfprogramme bestehen, einschließlich Activity-Ersatz. Der vorher tatsächlich
fehlschlagende Epochen-Kollisionstest bleibt als Gegenbeleg erhalten. Ein echter
Pointer-Test prüft die produktive Checkbox nach Backend-Widerruf.

API36 x86_64 mit ARM64-Übersetzung, 3 GiB/4 CPUs, SwiftShader, Kamera/Audio aus.
System-UI-ANR vor Appstart bleiben belegt; keine allgemeine Startreparatur oder
physische Leistungs-/Thermikabnahme. Keine Originalaufnahme, Übertragung oder
Exporte in439. Die verbleibenden normalen Windows-/Android-Abnahmen und die
interaktive Mac-Prüfung aus Frage861 bleiben offen; iOS gemäß858 zurückgestellt.
Belege/Fortsetzung: `work/task155-turn439-checkpoint.json`.
Gesamtauftrag nicht reviewbereit.

## Historischer Stand 438

Stand438: Zwei normale ARM64-APKs mit vollständig optimierter
Ziel-Runtime, aktiven Assertions/Überlaufprüfungen und vorhandenem Debugschlüssel
gebaut. Begrenzte Debugmeldungen erfassen den ersten SDK-/Fence-/Clock-Fehler.
A1 scheitert vor dem manuellen Pauseversuch an einer 6,466-ms-Uhrenmessklammer;
die Fence ist dabei 11,338 ms alt. Höchstens drei gepaarte Messversuche beheben
diese vermeidbare Messunterbrechung bei unveränderten 5-ms-/1-s-Grenzen und
festem Anker. Details: [Bild-Fertigstellungszeit](android-screen-clock.md).

A2 öffnet den gespeicherten vierten Raumzugang nach dem Update und liefert
tatsächliches Screen-Live-Video an den normalen Webclient. Zwei Pause/Fortsetzen-
Zyklen bestehen mit demselben SDK-Besitzer und Anker; vor und nach beiden
Fortsetzungen sind dekodierte 202×360-Bilder gesichert. Anschließender manueller
System-Widerruf beendet Projektion, Display, Dienst und SDK-Besitzer bei noch
laufender App. Alle vier Zugangs-/Teilnehmerdateien bleiben bytegleich.
Keine Originalaufnahme, Übertragung oder Exporte in438.

Eine bestätigte Systemauswahl im geöffneten Raum schließt dagegen weiterhin
den Raum über den Pause-/Systemunterbrechungspfad und verwirft die vorgemerkte
Quelle vor einem zweiten SDK-Open. Dieser Ablauf bleibt offen. Emulator:
API36 x86_64 mit ARM64-Übersetzung, 3 GiB/4 CPUs, SwiftShader, Kamera/Audio aus.
System-UI-ANR treten auch nach Erholung des Host-RAM auf; keine eindeutige
ANR-Ursache oder allgemeine Startreparatur behauptet. Ein 2-GiB-Start blieb vor
Android hängen und ist kein SDK-Nachweis. Keine physische Leistungs-/Thermikabnahme.

60 verschiedene gezielte Rustfälle bestehen; erster Codec-Verbrauchstimeout
und erfolgreicher unveränderter Einzel-/Gruppenvergleich bleiben dokumentiert.
1640 alte Testnamen erhalten, jetzt1642. Der Web-Prüfhelfer erreichte nach den
gesicherten Zyklen sein 30-Minuten-Limit und endete mit Exit1; sein späteres
Stop-Kommando blieb unverarbeitet. Die positiven Medienbeobachtungen sind
einzeln belegt, kein vollständig erfolgreicher Prüflauf behauptet.
Fortsetzung: `work/task155-turn438-checkpoint.json`. Gesamtauftrag nicht reviewbereit.

## Historischer Stand 437

Fortsetzung437 grenzt den bisherigen Streamfehler ein: Das erste Bild im
normalen Stufe-0-APK war bei der Zulassung 1,6248424s alt; die unveränderte
Grenze beträgt 1,005s. Nach der Fence-Beobachtung bis zur Zulassung vergingen
1,4327653s; Kopierarbeit und Scheduling sind nicht separat gemessen.
Bildzeitstempel und Anker stimmten überein. Ein normaler Vergleichsbuild mit
identischen Quellen, Java/Dex und Kamerakopierbibliothek auf Anwendungsstufe3
erreicht anschließend den Live-Encoder, scheitert aber ohne dekodierte Web-Bilder.
Ein weiterer App-only-Lauf A3 wurde noch mit 1,1011848s Bildalter abgewiesen;
die App-Optimierung allein ist somit kein zuverlässiger Startnachweis.
Zusätzlich trat ein Touch-UP-ANR auf. Die Cargo-Artefakte bestätigen weiterhin
Stufe0 für Slint-Core, JNI, Backend, Renderer und gemeinsamen Kern.
Der normale A4-Build optimiert nun die gesamte Ziel-Runtime auf Stufe3;
sechs kritische Artefakte bestätigen aktive Assertions und Überlaufprüfungen.
Java/Dex und C-Kopierbibliothek sind gegenüber A3 bytegleich. Im bereits
gestarteten AVD gelang nach einem Initialisierungstimeout und erneutem App-Start
die normale Bedienung. Ein erstes Bild wurde mit 0,8617427s Alter zugelassen.
Der Encoder scheitert an seiner tatsächlichen SPS: Baseline-Level4.1,
BT.709 limited, aber keine explizite Chromaposition. Automatische Fehlerfreigabe
beendet Projektion, Display, Dienst und SDK-Besitzer bei noch laufender App.
A5 trennt den Screen-Live-Encoder vom Original-Encoder und setzt
auch dort den Live-Levelhinweis. Fehlende Screen-VUI wird wie unter Windows
aus der kontrollierten NV12-Konvertierung signalisiert; Android bestätigt
anschließend die gesamte ausgegebene SPS streng. Widersprüche, Geometrie und
der tatsächliche Live-Level bleiben prüfpflichtig. 115 gezielte Windows-Unitfälle
bestehen (77 Encoder, 26 Android-Bedienung, 12 Live), darunter drei neue
C2-Regressionen. Alle bisherigen 1637 Testnamen bleiben erhalten, jetzt 1640.
Die normale A5-APK startet beim ersten Versuch im warmen AVD. Drei gespeicherte
Zugänge bleiben bytegleich. Tatsächliche SPS: Level3.1; ein erstes Bild wird
mit 0,2604933s Alter zugelassen. Der normale Webclient dekodiert 202×360;
ein tatsächlich empfangenes UI-Bild ist gesichert. Vor Pause meldet der
Webzähler 294 Videobilder, davon elf verworfen. Kein 15-FPS-Leistungsnachweis.
Pause funktioniert einschließlich SDK-Pause und Entfernung des Webvideos.
Fortsetzen scheitert noch: SDK-Start meldet zunächst Erfolg, dann endet die
Quelle vor neuen Webbildern. Keine Java-Ausnahme oder neue Stream-Clock-Diagnose
belegt den genauen Abbruchgrund. Eine frische Systemauswahl im bereits geöffneten
Raum endet ebenfalls als unterbrochen, ohne neue SDK-Quelle. Nächster Schritt:
Fehler im Quellenbesitzer, Fence-/Clock-Zulassung und Auswahl-Lifecycle genau
erfassen und getrennt korrigieren; Zeit-/Besitzprüfungen nicht abschwächen.
Der Vorschau-Startknopf ist nach der Android-Raumübergabe tatsächlich gesperrt.
A5-Freigaben enden nach Fehler automatisch; manueller System-Widerruf ist in
diesem Stand nicht erneut geprüft (A1–A3 separat bestanden). Kein physischer
Geräte-, Dauerleistungs- oder Thermiknachweis. Die folgenden 436-Belege sind
historisch; die aktuellen Ergebnisse stehen in der Paritätsmatrix.

Aktueller Nachweis aus TASK-0155 /436: normale ARM64-App mit tatsächlicher
lokaler Bildschirmvorschau, Pause/Resume derselben Freigabe und bestätigtem
System-Widerruf. Die aktuelle normale A4-APK öffnet den gespeicherten Raum mit
unveränderten Zugangsdateien nach dem Update. Der Raum wurde auch mit normalem
Windows- und Webclient geprüft; Screen-Live liefert noch keine dekodierten
Bilder. Die Raum-/Chat-/Lifecycle-Belege aus 435 bleiben erhalten. Details:
[native-parity.md](native-parity.md).

Die Haupt-Activity verwendet `singleTask`, weil eine erneute App-Auswahl im
Android-Systemdialog sonst einen zweiten nativen Profilbesitzer startete.
Der echte Auswahlpfad bestätigt jetzt genau eine Activity; die Profilsperre
bleibt erhalten. Grundlage: [Android-Startmodi](https://developer.android.com/guide/components/activities/tasks-and-back-stack#TaskLaunchModes).
Die Einzelauswahl von LocalTake aus 435 bleibt offen. Die gesamte eigene
Emulatoranzeige liefert inzwischen eine nutzbare Quelle und lokale Vorschau:
Ein kleiner interner Startpuffer ermöglicht die SDK-Rückmeldungen; die spätere
Ausgabe fordert RGBA8/sRGB an und prüft weiterhin jedes Bild. Der Startpuffer
wird nie ausgelesen oder veröffentlicht. Screen-Live scheitert danach an der
bestätigten Fertigstellungszeit/Quellfolge; A4 erhält diese konkrete Ursache
in der Oberfläche. Keine Zeitgrenze wurde gelockert, keine Originalaufnahme
erzeugt. Debug-Logs unter `LocalTakeScreen` enthalten wenige Zustandswechsel
und die Metadaten des ersten Bildes, keine Pixel oder Raumzugänge.

Der Android-Einstieg baut dieselbe Rust-/Slint-Anwendung wie der Windows-Client
als ARM64-`cdylib`. Das ist eine native Entwicklungsvorschau. Ein isolierter
Android-16-Emulatorlauf prüft inzwischen Start, Raumzugang und Wiederöffnung;
ein gebautes APK allein belegt weiterhin keine Laufzeit- oder Medienfunktion.
Die aktuellen tatsächlichen Prüfungen stehen in
[verification.md](verification.md); die gesamte Plattformparität bleibt offen.

## Start und dauerhafter Zustand

`apps/native/src/lib.rs` exportiert `android_main`. Die Anwendung initialisiert
den Slint-Android-Backend über `init_with_event_listener` und öffnet anschließend
den gemeinsamen Raumactor und die gemeinsame Oberfläche. Es gibt keinen zweiten
Raum- oder Dateizustand und keine WebView. Die Über-Ansicht verwendet auf Android
dieselbe Oberfläche; Zurück schließt zunächst diese Ansicht.

`LocalTakeActivity` erweitert die Android-`NativeActivity` für Systemleisten,
Mikrofon-/Kameraberechtigung und lesende Audio-/Kameralisten. Sie passt die Symbole bei Start, Fokus und Designwechsel
im Android-UI-Thread an. Ab API 30 verwendet sie `WindowInsetsController`, auf
API 26–29 die entsprechenden View-Flags; andere Flags und Slints Insets-/
Tastatur-/Back-Anbindung bleiben erhalten. Der Rust-Einstieg und Raumactor
bleiben gemeinsam. Grundlage: [Systemleisten](https://developer.android.com/develop/ui/views/layout/edge-to-edge-manually)
und [WindowInsetsController](https://developer.android.com/reference/android/view/WindowInsetsController).

Haupt-, Über- und Fehleransicht berücksichtigen Slints `safe-area-insets`.
Die Android-Scrollansichten erlauben Ziehen mit dem Finger. Eine Schaltfläche
ersetzt dort das Desktopmenü. Die Über-Ansicht übernimmt den Fokus und
bestätigt sowohl Back-Druck als auch das zugehörige Loslassen, bevor sie den
Fokus wieder freigibt. Das verhindert Androids anschließenden Activity-Abschluss.
Der sichtbare Zurück-Knopf schließt ebenfalls nur diese Ansicht. Grundlage:
[mobile Slint-Ansichten](https://docs.slint.dev/latest/docs/slint/guide/platforms/mobile/general/)
und [Tastaturzustellung](https://docs.slint.dev/latest/docs/slint/reference/keyboard-input/focusscope/).

Die Geräteabsätze reservieren ihre umgebrochene Höhe auch ohne Inventarzeilen;
damit überlappt die folgende Originalablage in den geprüften 360/480-Pixel-Fällen
nicht mehr. Tatsächlicher Vorher-/Nachhervergleich und Grenzen:
[Gerätelayout](native-device-layout.md).

Die [Kameraübersicht](android-camera-inventory.md) liest inzwischen begrenzte
Camera2-Metadaten ohne OS-Grant oder Stream. Der getrennte
[Kameraberechtigungsdialog](android-camera-permission.md) ist angebunden.
Seit Fortsetzung357 bindet die normale Oberfläche eine bewusst aus der aktuellen
Liste gewählte Kamera an genau einen Raum und den vorhandenen Camera2-Live-/
Originalpfad. Kameraauswahl verlangt API33 und aktuelle Android-Freigabe;
Auswahl und Raumfreigabe öffnen kein Gerät. Liveversand benötigt seine getrennte
Zustimmung. Listenwechsel, Rechteverlust, Pause/Fensterverlust und Raum-/UI-Ende
entwerten alte Factories dauerhaft und wecken auch vor Start wartende Quellen.
Der genaue Activity-Besitzer bleibt bis zum tatsächlichen Join erhalten.
Der generische Kamerakonstruktor bleibt gesperrt. Die
[Bildübernahme nach NV12](android-camera-frame.md) und strikten Zeit-/Format-/
Bildfolgeprüfungen laufen unverändert auf dem Rust-Quellenthread.

Stand357: 70 gezielte portable Tests bestanden, sieben bestehende optierende
Fälle übersprungen; normale Windows-x64- und Android-ARM64-Builds sowie das
unsignierte APK mit Exit0 fertig. Keine Installation, Signierung oder App-/
Sensorstarts. Das belegt Anbindung und Builds, keine physische Kamera- oder
vollständige Mischsitzungsabnahme. Frühere negative AVD-Zeit-/Überlauffunde bleiben
erhalten. Fortsetzungsbeleg: `work/task155-turn357-checkpoint.json`.

Profil, gespeicherte Raumidentitäten und Sperren liegen unter
`AndroidApp::internal_data_path()/LocalTake/native`. Fehlt ein absoluter interner
Pfad, öffnet die Anwendung das Profil nicht. Sie ersetzt ihn weder durch `HOME`
noch durch externen Speicher oder eine SAF-URI. Die appinterne Ablage überlebt
einen gewöhnlichen Prozessneustart; sie ist kein Schutz gegen das Löschen der
App-Daten oder eine Deinstallation. Wiederöffnung bleibt dieselbe geprüfte
Store-/Lease-Logik des gemeinsamen Kerns.

Die Activity-Anbindung veröffentlicht nur den vorhandenen zusammengefassten
Lifecycle-Zustand. Vor der ersten Kombination aus Resume und gültigem Fenster
bleiben Raumbefehle gesperrt, ohne eine erfundene Aufnahmeunterbrechung zu melden.
Pause, Stop oder Fensterverlust sperren erneut; Destroy ist für diesen Besitzer
endgültig. Resume ohne Fenster öffnet nichts. Fokus-/Tastaturereignisse erzeugen
keine eigene Unterbrechung. Der Raumactor beendet seine tatsächlichen Medien-,
Transport- und Dateibesitzer und wartet auf die vorhandenen Joins. Die Rückkehr
öffnet weder den Raum noch Quellen automatisch. Ein OS-Kill kann diesen Abschluss
abbrechen; ungesicherte Enden bleiben weiterhin nicht wiederherstellbar.

Verträge: [Slint Android](https://docs.slint.dev/latest/docs/slint/guide/platforms/mobile/android/),
[Event-Listener](https://docs.slint.dev/latest/docs/rust/slint/android/fn.init_with_event_listener),
[android-activity 0.6.1](https://docs.rs/android-activity/0.6.1/android_activity/struct.AndroidApp.html),
[Activity-Ereignisse](https://docs.rs/android-activity/0.6.1/android_activity/enum.MainEvent.html).

## Rechte und Netzwerk

Das Entwicklungsmanifest deklariert `INTERNET`, `RECORD_AUDIO` und `CAMERA`.
Kamera und Autofokus sind optionale Merkmale. Der neue
Mikrofonpfad ist gebaut und mit einer vollständigen synthetischen Aufnahme im
Emulator geprüft; physische Medien- und weitere Lifecycle-Abnahme bleiben offen. Ein eigener
Knopf fordert Androids Mikrofonfreigabe an; Start und Geräteabfrage fragen nicht
automatisch danach. Ablehnung lässt die übrige Anwendung verfügbar. Eine
Systemfreigabe wählt keine Quelle und startet weder Liveversand noch Aufnahme.
Vor Auswahl, Öffnen und Start sowie während des Lesens wird die aktuelle
OS-Freigabe erneut geprüft. Kein persistierter Dialogstatus ersetzt sie.
Ein eigener Knopf fordert nun auch die Kameraberechtigung an; der OS-Grant
allein öffnet keine Kamera. Breite Speicherrechte und Hintergrunddienste werden
nicht angefordert. Der Kamera-Captureadapter bleibt offen; spätere Ausgabe- und
SAF-Nachweise stehen in `verification.md`.
Ein Textfeld mit einem Pfad ersetzt keinen Android-Systemdialog und keine
persistierbare SAF-Freigabe. Der gemeinsame Kern akzeptiert eine `content://`-URI
nicht als gewöhnlichen Archivpfad.

Die neue lesende Eingangsabfrage verwendet `AudioManager.getDevices`; IDs bleiben
flüchtig. Der AAudio-Adapter öffnet ausschließlich den ausdrücklich gewählten
Eingang und verwirft eine abweichende Route. Ein Besitzerthread öffnet, startet,
liest, stoppt und schließt den Stream. Er hängt an vorhandener Source-/Live-/
WAV-Verwaltung und deren Join-/Abbruchpfad. AAudio-Sampleposition und
`CLOCK_MONOTONIC` liefern die Zeitbasis; keine erfundene Leseankunftszeit.
Ausgehandeltes Float-Format und Puffer werden begrenzt, Überlauf/Route-/
Berechtigungsverlust sind Fehler statt automatischer Ersatzquelle. Das
Anwendungsformat ist kein Nachweis des unveränderten Hardwareformats.

Stand 05.11.2026 nach Freigabe107: ARM64-APK mit API26-Minimum und API36-Ziel
gebaut/signiert, unabhängig auf ZIP-/ELF-16-KiB-Ausrichtung, Bibliotheken und
Activity-Einstiege geprüft und im eigenen API36-AVD installiert. Lesende Abfrage
ohne Grant zeigt vier virtuelle Eingänge. Explizite Anfrage, Ablehnung, Zurück-
Abbruch, erneute Anfrage, Grant und Entzug durch das OS tatsächlich geprüft.
Grant allein lässt null Quellen und keine Aufnahme aktiv; Quelle erst bewusst
gewählt. Kein physischer Geräte-, OEM- oder API26–35-Nachweis.

Der erste tatsächliche AAudio-Lauf erreichte Start und Schreiben, brach dann
mit der strengen Sample-/Gerätezeitprüfung ab. Der virtuelle Audio-HAL meldet
einen synthetischen Ton als Ersatz für den ausgeschalteten Eingang; kein echtes
Hostmikrofon. Nach regulärem Stop/Disconnect bleiben 1.024 Float-Stereoframes
bei48 kHz als8.248-Byte-WAV erhalten,0,021333 Sekunden. Unabhängiger WAV-/Hash-
und Metadatenleser bestätigt den ausdrücklich als `partial` markierten Bestand
und den gespeicherten Fehler. Kein erfolgreicher vollständiger Aufnahmelauf.
Ein weiterer Diagnoselauf nach Freigabe110 weist nun die Zeitabweichung nach:
1.024 fortlaufende Frames entsprechen bei48 kHz21,3333 ms; die beiden
AAudio-Zeitzuordnungen ergeben49,7997 ms. Die Differenz28,4664 ms überschreitet
die bestehende Grenze2,0213 ms. Kein positiver XRun-Zähler beobachtet; laut
[NDK-Vertrag](https://developer.android.com/ndk/reference/group/audio#aaaudiostream_getxruncount)
können Eingänge jedoch stets null melden. Ein verlorener Eingangspuffer ist
damit nicht ausgeschlossen. Ursache innerhalb von Startphase, Framework oder
virtuellem HAL noch offen; keine Zeitwerte erfunden oder Grenzen gelockert.

Die anschließende isolierte AAudio-Zeitreihe grenzt den Auslöser ein. Zwei
normale Drei-Sekunden-Läufe bleiben innerhalb rund21 µs vom ersten Zeitbezug.
Eine bewusst eingefügte80-ms-Pause nach dem ersten Leseblock erzeugt dagegen
mit2.304 Frames Standardpuffer (48 ms bei48 kHz) vorübergehend37,5745 ms
Abweichung; der XRun-Zähler bleibt null. Dieselbe Pause mit12.000 Frames
Pufferkapazität bleibt innerhalb rund12 µs. Das belegt Empfindlichkeit gegenüber
kurzen Lesepausen bei kleinem Puffer, keine dauerhaft fehlerhafte virtuelle Uhr
und keinen aus bloßen Clientzählern bewiesenen Sampleverlust.

Der Produktadapter fordert deshalb anhand des zunächst ausgehandelten Formats
etwa250 ms Kapazität, begrenzt auf die vorhandene Ein-MiB-Paketgrenze. Ist der
Standardpuffer kleiner, schließt derselbe Besitzer ihn vor Start/Writer-
Vorbereitung und öffnet denselben Eingang mit unverändertem Format erneut.
Tatsächliche Route, Format und Kapazität werden erneut geprüft; auch die
bisherige Ein-Sekunden-/Ein-MiB-Grenze und alle Zeitfehlerprüfungen bleiben.
Der [AAudio-Kapazitätswunsch](https://developer.android.com/ndk/reference/group/audio#aaaudiostreambuilder_setbuffercapacityinframes)
ist keine Zusage des Treibers und wird nicht ungeprüft übernommen. Größere
Kapazität bedeutet keinen absichtlichen Lesestau oder Beweis von Gerätelatenz.

Danach tatsächliche Aufnahme im Rust-/Slint-Client über denselben virtuellen
Eingang und eigenen Loopback-Raum:17,744354 Sekunden,851.729 Float-Stereoframes,
neun zusammenhängende WAV-Segmente. Unabhängiger Leser prüft alle61 Archivdateien,
WAV-/Segment-Hashes, Sample-/Medienintervalle, Zeitzuordnung und fehlerfreien
`saved`-Abschluss. Alle25 älteren Archivdateien bleiben bytegleich. Rohoriginale
bewahren den tatsächlich gelesenen Auslauf; dies ist keine Aussage über einen
exakten Schnitt am gemeinsamen Stop oder physische A/V-Synchronität.
154 native Rusttests einschließlich neuer Format-/Puffergrenzen bestanden.
Neue Test-App unter `tests/android-audio-clock` bleibt getrennt vom Produkt,
speichert nur Metadaten und wurde nach sechs Normal-/Stör-/Abbruchläufen entfernt.

Begrenzte Debug-Diagnosen für den ersten Audioblock, abgewiesenen Block oder
Überlauf ergänzt; keine Samples, Geräte-IDs oder Zugangsdaten im Diagnosetext.
Die Zeit-/Überlaufregeln bleiben unverändert. Neues APK gebaut, unabhängig
geprüft und gestartet; kein zweiter Captureversuch nach neuer Pause108.
492 Rustprüfungen, Windowsclient-Build und tatsächliche Windows-UI-Probe sind
frisch für den vorherigen Audiostand erfolgreich. Danach änderten sich nur zwei
Android-spezifische Diagnosedateien; Windows-/gemeinsame Eingaben sind bytegleich.
Frühere335 Webtests und zwölf Eingabefälle nicht erneut ausgeführt.

Voriger Haltepunkt `work/task155-android-audio-qualified-verification.json`;
zugehörige Fortsetzung in `work/task155-android-audio-qualified-next-work.json`. Für
Unified98 alle eigenen Programme regulär beendet, IME exakt wiederhergestellt,
Grant/benutzerspezifische Testflags zurückgesetzt und Test-IME entfernt. Alter
Raumzugang bytegleich; zusätzlicher synthetischer Raum und Originale erhalten,
Archivwahl wieder aus. Die Pause wurde durch Kommentar110 ausdrücklich
aufgehoben; der frühere Sicherheitsabgleich18:00 UTC ist überholt.

Der zweite Teilbestand ist ebenfalls `partial`:1.024 Frames,8.248 Byte;
unabhängig geprüft samt Abschlussfehler, die13 Dateien des ersten Versuchs
bytegleich erhalten. Ein Regressionstest verwendet die tatsächlichen Android-
Zeitstempel durch gemeinsame Timeline und echten temporären WAV-Schreiber:
nur der gültige Anfang bleibt, spätere plausible Zeitwerte beleben die Spur
nicht wieder. Alle acht gezielten Audio-Timelinetests bestehen.492 vorherige
Workspace- und335 Webtests wurden in dieser Fortsetzung nicht neu ausgeführt.

Bei zwei Archiv-/Rostertexten überlagerte die schmale Oberfläche den folgenden
Abschnitt. Die Archivübersicht fordert nun mindestens ihre aus dem umgebrochenen
Text berechnete Höhe. Neues ARM64-APK gebaut, unabhängig geprüft, installiert
und die vollständige Übersicht mit beiden Beständen ohne Überlagerung gelesen.
Windowsclient und tatsächliche Windows-UI-Probe ebenfalls frisch erfolgreich.
Der neue APK-Stand wurde für diese UI-Korrektur geprüft, nicht erneut als
vollständiger Audiolauf abgenommen. Aktueller Bericht und Fortsetzung:
`work/task155-android-audio-diagnose-verification.json` und
`work/task155-android-audio-diagnose-next-work.json` (voriger Stand).
Aktueller Bericht/Fortsetzung: `work/task155-android-audio-buffer-verification.json`
und `work/task155-android-audio-buffer-next-work.json`. Reguläre Weiterarbeit;
Produkt-Liveaudio, weitere Lifecycle-/Rechte-/SAF-/Medien- und physische Abnahmen
bleiben offen. Der weitere schmale Saved-Rooms-Bereich mit mehreren umgebrochenen
Zeilen braucht noch dieselbe gezielte Layoutprüfung; keine allgemeine mobile
Layoutabnahme aus der korrigierten Archivliste ableiten.

Primärverträge: [Berechtigungsanfrage](https://developer.android.com/training/permissions/requesting),
[AAudio](https://developer.android.com/ndk/guides/audio/aaudio/aaudio) und
[AAudio-Zeitstempel und Streamvertrag](https://developer.android.com/ndk/reference/group/audio).

HTTPS und WSS verwenden auf Android die versionierten öffentlichen WebPKI-Wurzeln
der gesperrten Abhängigkeiten. Die native Unix-Zertifikatssuche ist dort kein
Android-TrustManager. Auf anderen Plattformen bleibt die bisherige Auswahl
nativer Wurzeln erhalten. Android-System-/Nutzer-/Unternehmenszertifikate brauchen
einen eigenen Adapter. Zertifikats- und Hostnamenprüfung werden nicht abgeschaltet;
der bestehende Endpoint-Vertrag bleibt bestehen. Die Manifestoption für Klartext
ersetzt keine Transportprüfung des Rust-Codes.

`allowBackup=false`, alte Backup-Ausschlüsse und die neuen Ausschlüsse für Cloud-
sowie Geräteübertragung verhindern, dass die App ihre privaten Profile/Originale
für diese Android-Sicherungswege freigibt. Das ist keine Recovery-Kopie der
Aufnahmen und keine Aussage über ein kompromittiertes Gerät. Grundlage:
[Android-Sicherungsregeln](https://developer.android.com/identity/data/autobackup).

## Reproduzierbarer Windows-Build

Geprüfter Host: ENVY, Rust 1.99.1/MSVC, Java 25, SDK-Plattform 36,
Build-Tools 36.0.0 und NDK **30.0.16248370**. Das Rust-Ziel
`aarch64-linux-android`, Cargo, CMake/Ninja und Java müssen vorhanden sein.
Der Helfer ergänzt vorhandene Visual-Studio-CMake-/Ninja-Pfade; er installiert
keine SDKs, Rust-Ziele, Schlüssel oder zusätzlichen Paketwerkzeuge.

```powershell
# Einmalig die gesperrten Cargo-Abhängigkeiten in den Cache laden:
cargo fetch --locked

# ARM64-Bibliothek und nicht signierte Entwicklungs-APK, offline/locked:
pwsh -File scripts/native-android-build.ps1

# Optional mit dem bereits vorhandenen Standard-Debugschlüssel signieren:
pwsh -File scripts/native-android-build.ps1 -SignDebug

# Gezielte Diagnose ohne App-Optimierung; Entwicklungsprüfungen behalten:
pwsh -File scripts/native-android-build.ps1 -SignDebug -OptimizeNative:$false
```

Ein anderer SDK-Pfad kann über `-SdkRoot` oder `ANDROID_HOME` angegeben werden.
NDK-/Build-Tools-Versionen sind im Helfer festgelegt. Java kompiliert gegen das
explizite SDK-36-`android.jar`; der schmale CMake-Adapter und der Rust-Linker
verwenden ARM64/API 26. Der globale Name `ANDROID_PLATFORM` darf diese beiden
unterschiedlichen Zwecke nicht vermischen. Prozessumgebung wird anschließend
wiederhergestellt. Zwei Buildjobs und deaktivierte inkrementelle Übersetzung
begrenzen die parallele Arbeit; Debugsymbole sind für diesen Android-Build aus.

`-OptimizeNative` ist standardmäßig aktiv und setzt für diesen Aufruf
`profile.dev.opt-level=3`, einschließlich gemeinsamem Kern, UI und JNI.
`profile.dev.build-override.opt-level=0` erhält die bisherige Stufe für
Host-Buildwerkzeuge; die bestehende namentliche SHA2-Ausnahme bleibt Stufe3.
Explizites `$false` wählt die bisherige Stufe0-Runtime mit SHA2 auf Stufe3.
Die Einstellungen gelten nur im Android-Aufruf; Workspace-Manifeste,
Desktop-/Releaseprofile und Lockfile werden nicht geändert. Der Builder
prüft tatsächliche Zielartefakte für Anwendung, Kern, Slint-Core, JNI,
Android-Backend und Skia-Renderer auf Optimierungsstufe, aktive Assertions
und Überlaufprüfungen und speichert die Profile in `result.json`.
Grundlage: [Cargo-Profile und Build-Overrides](https://doc.rust-lang.org/cargo/reference/profiles.html).
Das bleibt ein Entwicklungsbuild; der Schalter allein belegt keine Geräte-/Dauerleistung.

Der Helfer wählt ausdrücklich `--lib`; der Desktop-`main` ist kein Android-
Einstieg. Er baut lokal eine native Entwicklungsvorschau mit Slints Android-/
Skia-Backend. Skias Buildskript kann ein zur gesperrten Version passendes
vorkompiliertes Archiv beziehen; Cargo `--offline` garantiert keinen vollständig
netzlosen ersten Skia-Build. Das ist kein Releaseprofil oder Leistungsnachweis.

Der kleine Activity-Adapter wird mit `javac --release 8` gegen SDK 36 und mit
[`d8 --min-api 26`](https://developer.android.com/tools/d8) zu `classes.dex`
übersetzt und beigelegt. Eigene Ressourcen werden als Basisressourcen an
`aapt2 link` übergeben; `-R` hätte Overlay-Semantik und weist neue Styles ab.
Helle und dunkle Startressourcen gehören zum selben Paket. Kein Gradle- oder
Java-Anwendungsmodell wird zusätzlich eingeführt.

Jeder Paketlauf schreibt einen neuen Ordner unter `work/android-build-*` mit
APK und `result.json`; frühere Belege bleiben erhalten. `aapt2` kompiliert das
Projektmanifest samt Sicherungsregeln. Nur benötigte zusätzliche Laufzeitbibliotheken
werden beigelegt; unbekannte dynamische Abhängigkeiten brechen den Paketlauf ab.
Native Bibliotheken werden unkomprimiert für direktes Laden abgelegt und vor
der Signatur auf 16 KiB ausgerichtet. `-SignDebug` verwendet ausschließlich den
bestehenden Standard-Debugschlüssel, erzeugt oder ersetzt keinen und prüft danach
die Signatur. Ohne diesen Schalter bleibt das APK unsigniert. Es wird nichts
installiert, gestartet, hochgeladen oder veröffentlicht.

Werkzeuge: [NDK r30](https://developer.android.com/ndk/downloads),
[zipalign](https://developer.android.com/tools/zipalign),
[apksigner](https://developer.android.com/tools/apksigner).

## Isolierter Emulatorlauf

Geprüfte Umgebung: Emulator 37.1.11 mit WHPX, Android 16/API 36 Google APIs
x86_64 Revision 7, ARM64-Übersetzung über `libndk_translation`, SwiftShader,
zwei CPUs und 2048 MiB RAM. Ein neues Testgerät verwendet ausschließlich das
vorhandene Systemimage; Profile, Snapshot und Daten vorhandener AVDs werden
nicht übernommen. Kamera, Mikrofon und Audioausgabe sind im Test deaktiviert.
Anfangs war zu wenig Platz für die Datenpartition vorhanden; Android forderte
mehr als 7 GB freien Platz trotz kleiner konfigurierter Partition. Ausreichend
Platz vor dem Start vorsehen. Der erste Boot erzeugte System-/System-UI-ANRs;
diese Umgebung liefert keine aussagekräftigen Startzeit-/Leistungswerte.

Installation und Start erfolgen ausdrücklich separat vom Buildhelfer, auf der
gewählten eigenen Testinstanz. `$serial` und `$apk` vorher passend setzen:

```powershell
adb -s $serial install -r --no-incremental $apk
adb -s $serial shell am start -W -n org.localtake.studio/org.localtake.studio.LocalTakeActivity
```

Die Laufzeitprüfung verwendet einen isolierten lokalen Koordinator über
ADB-Reverse und den bereits erlaubten HTTP-/WS-Loopback-Endpunkt. Der Raum wird
über die echte Oberfläche erstellt. Gespeicherte Zugangsdaten werden nach
Homescreen/Rückkehr und Prozesskill nachgehasht; ein unabhängiger WebSocket-
Beobachter prüft Trennung, bewusste Wiederöffnung und stabile Teilnehmer-ID.
Das ist kein Android-HTTPS-/WSS- oder physischer Gerätenachweis.

Android-TLS, API 26–35, OEM-/Datenträger-/Dateifreigabefälle und sämtliche
realen Medien-/Geräte-, Thermik- und Langzeitprüfungen bleiben offen. Erhaltene
Raumidentität nach Prozesskill belegt keine Sicherung ungeschriebener Medienenden.

### Wiederholbarer Start und Eingabeprüfung

`scripts/native-android-emulator.ps1 -Action Start|Status|Stop -DeviceFile …`
verwendet einen ausdrücklich isolierten vorhandenen LocalTake-Test-AVD. Der
JSON-Deskriptor enthält `directory`, `avdHome`, `avdPath`, `avdName`, `serial` und
`sdk`; die drei Gerätepfade müssen unter dem Projektordner `work` liegen.
Registry und tatsächlich verbundener AVD-Name müssen übereinstimmen. Kamera
und Audio müssen ausgeschaltet sein. Der Helfer erstellt kein Gerät, löscht
keine Daten und übernimmt keinen bereits laufenden Emulator. Jeder Start
bekommt eigene Logs; `ANDROID_AVD_HOME` wird danach wiederhergestellt.
Für Start sind begrenzte Ressourcen-Overrides verfügbar: `-MemoryMiB 3072 -Cores 4`
wurde in 435 verwendet. Standard bleiben 2048 MiB und zwei CPUs;
zulässig sind 2048–4096 MiB und zwei bis vier CPUs. Status/Stop akzeptieren
keine solchen Overrides. Mehr zugeteilter Speicher ersetzt weder eine
reagierende Oberfläche noch einen physischen Leistungsnachweis.
Die Speicheroption ist eine Anforderung: Der API-36-Emulator 37.1.11 erhöhte
2048 MiB im Startlog selbst auf 2560 MiB. Die Hostreserve muss den tatsächlich
verwendeten Wert berücksichtigen. `-BootDiagnostics` ergänzt ausschließlich
beim Start Kernelmeldungen, Android-Warnungen und Zeitstempel in den eigenen
Logs. Die Bereitschaftsbedingungen und Frist bleiben unverändert; die Logs
lokal behalten und vor einer Weitergabe auf vertrauliche Inhalte prüfen.
Eine leere oder nur aus `OK` bestehende AVD-Namensantwort gilt als unbekannte
Identität. Status/Stop verweigern dann den Zugriff mit der bestehenden
Besitzprüfung; ein erfolgreicher ADB-Exitcode allein bestätigt kein Gerät.
`scripts/native-android-emulator.test.ps1` prüft sieben isolierte Antwortfälle
einschließlich Offline, Leerantwort und fremdem Gerätenamen ohne SDK-Aufruf.
Zwei GiB freier Platz sind eine Untergrenze für die vorhandene Datenpartition,
keine Zusage für einen neuen AVD. Neue Partitionen benötigen deutlich mehr Platz.

Bereitschaft bedeutet hier `sys.boot_completed=1` und erreichbarer Paketdienst.
Auch der erneute API-36-Kaltstart zeigte System-/System-UI-ANRs; deren Abklingen
und eine reagierende Oberfläche müssen gesondert geprüft werden. Bootbereitschaft
und Prozess-ID reichen nicht zur UI- oder Leistungsabnahme.

Eine separate kleine Test-IME unter [tests/android-input](../tests/android-input/README.md)
prüft die echte `InputConnection`, ohne die Anwendung oder ihre Rechte zu ändern.
Der vorläufige Lauf vom 05.11.2026 wurde für die koordinierte ENVY-Wartung
angehalten. Ganze Commits, Batch-Eingaben und japanische Komposition kamen
einschließlich Umlauten und Emoji korrekt an. Schnelle Einzelereignisse zeigten
Zwischenstände; kurze feste Pausen führten auch zu Übertragungen in den nächsten
Testfall. Deshalb sind weder dauerhafter Zeichenverlust noch allgemeine
IME-/Hardwaretastatur-Kompatibilität daraus abgenommen. Fortsetzung: Queue erst
nachweisbar beruhigen, Großschreibung getrennt prüfen und tatsächliche
Formularwerte über eine isolierte Aktion bestätigen.

Checkpoint: `work/task155-android-input-checkpoint.json`. Test-IME entfernt,
ursprüngliche IME-Auswahl und aktivierte Methoden exakt wiederhergestellt;
gespeicherter Raumzugang bytegleich, eigener Emulator normal beendet.

Nach der ausdrücklichen Freigabe in TASK-0155 Kommentaren 96/97 wurde eine neue
Matrix mit stabilen IME-Ablesungen und tatsächlichen Slint-Formularaufrufen
ausgeführt. Sechs von acht beabsichtigten Eingaben stimmen überein: schnelle
Kleinbuchstabenfolge, ganze Unicode-Eingabe, lange/Unicode-Einzelcommits,
Unicode-Batch und japanische Komposition. Alle acht Formularwerte stimmen mit
dem jeweils beobachteten Text überein. Der lokale HTTP-Prüfempfänger lehnt jeden
Aufruf ab; es entsteht kein zusätzlicher Raumzugang.

Zwei konkrete Eingabefehler bleiben offen: ADB `AndroidProbe` wird zu
`androidprobe`, ausdrücklich eingespeistes Shift+A zu `a`, auch im Rust-
Formularaufruf. Damit ist Großschreibung über Hardwareereignisse gesondert von
der intakten IME-Eingabe zu behandeln. Der fest verdrahtete Keycode-zu-Text-Pfad
des gesperrten Slint-Android-Backends ist ein begründeter Ansatz für die nächste
Korrektur; Geräte-Zeichentabelle, Modifier, Sondertasten und Komposition müssen
zusammen korrekt bleiben. Noch keine Korrektur oder physische Abnahme behauptet.

Die neue Wartungsanforderung in Kommentar 98 wurde nach regulärem Ende der
bereits angenommenen Matrix umgesetzt. Aktueller Beleg:
`work/task155-android-input-settled-checkpoint.json`; eigener Empfänger und
Emulator beendet, IME-Auswahl wiederhergestellt, Raumdatei unverändert.

### Korrigierte druckbare Hardwaretasten

Nach Wiederfreigabe in Kommentar 100 verwendet der Android-0.6-Tastenpfad für
bekannte druckbare ASCII-Keycodes Androids Geräte-`KeyCharacterMap` und den
Modifier-Zustand des Ereignisses. Dadurch werden Großschreibung und Shift-
Satzzeichen aus dem Geräte-Layout übernommen. Slints spezielle Tastenwerte
und die Ereignisarten Druck/Wiederholung/Loslassen bleiben erhalten; der
IME-Pfad ist unverändert. Nicht auflösbare Zeichen, Steuerzeichen für Shortcuts
und Dead-Key-Ergebnisse behalten den bisherigen Fallback. Vollständige
Dead-Key-/Layout- und physische Tastaturabnahme bleiben offen.

Die Korrektur liegt als begrenzter Cargo-Patch der gesperrten Version 1.18.1
unter `third_party/i-slint-backend-android-activity`. Originalarchiv-Prüfsumme,
Dateiherkunft und Lizenztexte sind mitgeführt; nur eine ursprüngliche Rustdatei
ist geändert. Der globale Cargo-Cache wird nicht bearbeitet. Die lokale
[Patchbeschreibung](../third_party/i-slint-backend-android-activity/LOCALTAKE-PATCH.md)
nennt Umfang und Entfernungskriterium. Grundlage:
[Geräte-Zeichentabelle](https://docs.rs/android-activity/0.6.1/android_activity/struct.AndroidApp.html#method.device_key_character_map).

Zwölf Emulatorfälle mit echten Formularaufrufen sind erfolgreich: darunter die
beiden zuvor falschen Großschreibungsfälle, Shift-Satzzeichen, Ctrl+A mit
Ersetzen, Pfeiltaste/Backspace, Wiederholung und die unveränderten Unicode-/
Kompositionsfälle. Vierzehn HTTP-Aufrufe umfassen einen Vorbereitungsaufruf und
einen bereits angenommenen Aufruf vor einem Fixture-Lesefehler; sie sind keine
vierzehn unabhängigen Testfälle. Der Empfänger erzeugt weiterhin keinen Raum.
Androids Zurück aus der Über-Ansicht hält die Activity im Vordergrund.

Aktueller Beleg: `work/task155-android-keymap-verification.json`. Android-APK,
normaler Windowsclient und Windows-UI-Probe gebaut; Gerät und Test-IME danach
bereinigt, gespeicherte Raumdatei bytegleich. Die Wartungspause aus Kommentar 98
ist ausdrücklich aufgehoben; reguläre Fortsetzung gilt. Weitere Android-Medien-,
Rechte-/SAF-, API-26–35-, OEM-, physische und Apple-Abnahmen bleiben offen.

### Gespeicherte Räume im schmalen Fenster

Mehrzeilige Raumbezeichnungen reservieren jetzt mindestens ihre umgebrochene
Texthöhe. Damit bleibt die gesamte Zeile einschließlich Öffnen-Knopf oberhalb
des folgenden Chats; gespeicherte Identitäten und Resume-Verhalten ändern sich
nicht. Der vorherige Archivlisten-Fix bleibt erhalten.

Der tatsächliche Rust-/Slint-Client wurde nach neuem ARM64-Build und regulärem
Update im isolierten API-36-AVD geprüft: vier bestehende Raumzeilen sind bei
720×1280 Pixeln vollständig lesbar und überlagern weder andere Zeilen noch den
Chat. Alle vier Raumdateien und alle 61 vorhandenen Archivdateien wurden vor
und nach dem Update gehasht und sind bytegleich. Mikrofonrecht bleibt entzogen,
Originalablage aus, IMEs unverändert; kein Koordinator oder Medium wurde
geöffnet. Der Start zeigte erneut den bekannten System-UI-ANR; erst nach Wait
und reagierender Oberfläche wurden Darstellungsbelege gewertet.

Die echte Windows-Fensterprobe umfasst zusätzlich drei lange Raumtexte im
schmalen Fenster. Client und Probe sind frisch gebaut, alle bisherigen
Callback-Prüfungen und fünf Bilder erfolgreich. Beleg:
`work/task155-saved-rooms-verification.json`. Kein neuer Audio-/Lifecycle-,
Hardware- oder Apple-Nachweis; reguläre Facharbeit bleibt freigegeben.

### Tatsächliche Produktunterbrechung und aktiver Rechteentzug

Mit unverändertem APK `51f500ba…` wurden im eigenen API-36-AVD zwei laufende
Rust-/Slint-Produktaufnahmen geprüft. Home versetzt die Activity nachweislich
in den Hintergrund. Derselbe AAudio-Besitzer stoppt und schließt den Stream;
Rückkehr verwendet denselben Produktprozess, bleibt aber getrennt. Alle 106
Dateien bleiben bis zur bewussten Wiederverbindung bytegleich, keine neue
Aufnahme startet. Zwölf Float-Stereo-WAVs enthalten 1.147.658 Frames bei 48 kHz
(23,909541667 s). Der Abschluss meldet zutreffend Teilbestand und fehlenden
gemeinsamen Stop; keine ununterbrochene Hintergrundaufnahme behauptet.

Bewusste Wiederverbindung und erneutes Vorbereiten erzeugen im selben Raum
mit demselben Teilnehmer eine neue Aufnahme-ID. Während dieser Aufnahme
entzog der SDK-Test das Mikrofonrecht. Android beendete den Prozess wegen
`permissions revoked`; das ist kein Nachweis eines regulären Besitzer-Joins.
Erhalten sind sieben bestätigte WAV-Segmente mit 672.000 Frames / 14 Sekunden,
passenden Commitbelegen, Zeitintervallen und Prüfsummen. Abschlussbeleg fehlt;
710.712 Byte Restdatei samt Pending-Metadaten bleiben unverändert erhalten,
werden aber weder als bestätigte Samples noch als vollständige WAV gewertet.

Neustart hat eine neue PID, entzogenes Mikrofonrecht, keine Geräteabfrage und
alle Quellen gesperrt. Alle 137 Archivdateien, fünf Raumdateien und Identitäten
bleiben bytegleich; vier Räume und 61 Dateien stammen aus früheren Prüfungen.
Die Bestandsliste zeigt beide neuen Aufnahme-IDs, kennzeichnet den fehlenden
Abschluss jedoch noch nicht ausdrücklich. Eine begrenzte Statusanzeige anhand
der Abschlussmetadaten bleibt offen; sie darf keine Medienvollprüfung ersetzen.

Unabhängiger Leser prüft RIFF/Floatformat, alle Samples auf endliche Werte,
Sample-/Medienfolgen, Commitbelege, Clock-/Epoch-/Roster-Verknüpfung und Hashes.
Seine erste Abrundung eines Mikrosekundenwerts war falsch: der Writer rundet
auf den nächsten ganzzahligen Wert. Leser korrigiert, ursprüngliches Fehlerlog
erhalten, alle Prüfungen erfolgreich. Produkt-Zeitregeln unverändert.
Beleg: `work/task155-product-lifecycle-verification.json`.

Ablage aus, ursprüngliche IMEs exakt zurückgesetzt, Test-IME entfernt,
Mikrofon-Testflags bereinigt. Neustartprozess im Leerlauf per SDK force-stop,
eigener Koordinator per Ctrl+C, eigener Emulator und eigener ADB-Daemon regulär
beendet. Keine neuen Produktquellen oder Builds in diesem Prüfschritt. Weitere
Rechtewiedererteilungs-/Routen-/Liveaudio-, physische und Apple-Fälle bleiben offen.

### Abschlussstatus in der Archivübersicht

Die Archivübersicht liest jetzt zusätzlich `completion.json` mit dem
bestehenden 64-KiB-Limit und den vorhandenen Datei-/Schema-/Identitätsregeln.
Sie unterscheidet fehlenden und unlesbaren/ungültigen Beleg, Teilbestand oder
offenen Abschluss sowie als gespeichert gemeldete Quellen. Letzteres verlangt
einen angegebenen Aufnahmezeitraum, alle erwarteten Spuren im Beleg und keine
gemeldeten Fehler. Medien, Commitbelege, Hashes und zeitliche Abdeckung werden
dabei nicht neu geprüft; auch die positive Anzeige sagt das ausdrücklich.
Ohne lesbare Aufnahmemetadaten wird kein Abschluss zugeordnet. Ältere
serialisierte Katalogeinträge und empfangene Einträge bleiben bis zur
Katalogprüfung ungeprüft. Keine neue Export-/Transfer- oder Löschfreigabe.

Sieben gezielte Dateisystemtests und alle 501 Workspace-Tests erfolgreich,
darunter 154 Client-/330 Kern-/17 Servertests. Die echte Windows-Fensterprobe
prüft alle fünf Anzeigen; fünf Fensterbilder und bisherige Callback-Prüfungen
erfolgreich. Der zusätzlich definierte Unix-Linktest lief auf Windows nicht.
Neues ARM64-APK gebaut/signiert, unabhängig auf ZIP/ELF/16-KiB-Ausrichtung,
Bibliotheken und Activity-Einstiege geprüft und regulär im selben AVD
aktualisiert. Tatsächliche Anzeige aller fünf vorhandenen Aufnahmen bei
720×1280: ein fehlender Abschluss, drei Teilbestände und ein Beleg mit
gespeichert gemeldeten Quellen. Umbruch, Aktualisierungsknopf und Folgeabschnitt
ohne Überlagerung. Früher System-UI-ANR nach Wait beendet, erst reagierende
Oberfläche als Beleg verwendet.

Alle fünf Raumdateien und 137 Archivdateien vor/nach Update bytegleich, auch
die unbestätigte Restdatei. Kein Raum, Koordinator, Gerät, Mikrofon oder neue
Aufnahme geöffnet. Ablage wieder aus, IMEs exakt wiederhergestellt, Test-IME
entfernt, Mikrofonrecht weiter entzogen; eigener Emulator/ADB regulär beendet.
Beleg: `work/task155-completion-status-verification.json`. Weitere Medien-,
Lifecycle-/Rechtewiedererteilungs-/Routen-, physische und Apple-Fälle offen.

### Rechtewiedererteilung und ausdrücklicher Quellen-Neuversuch

Mit unverändertem APK `191e6286` im isolierten API-36-AVD geprüft: Android-
Mikrofonzugriff ablehnen und erneut im OS-Dialog erlauben, gleicher Prozess.
Weder die Rechteerteilung noch die einzelne Quellenfreigabe öffnet Audio.
Vierter Listeneintrag: angeforderte und aktive Route 12; nach voller begrenzter
Audiowarteschlange regulärer Besitzer-Stop/Close und sieben dauerhaft gesicherte
WAVs, 614.400 Frames / 12,8 s. Abschluss bleibt ausdrücklich partiell.

Bewusstes Ersetzen durch den ersten Listeneintrag gibt eine neue Vorbereitung
frei: gleicher Raum/Teilnehmer, andere Aufnahme-/Spur-ID, Route 8. Regulärer
Stop/Close, zehn WAVs mit 885.515 Frames / 18,448229167 s ohne Quellenfehler.
Unabhängige WAV-/Commit-/Hash-/Clock-/Rosterprüfung erfolgreich. Daraus folgt
keine Behebung des Warteschlangenfehlers durch den Routenwechsel und keine
physische Routen-/Dauerlauf-Abnahme. Alle Eingänge tragen im AVD denselben Namen.

Fünf alte Raumdateien und 137 alte Archivdateien unverändert; neue Raumdatei
und 69 neue Dateien erhalten, insgesamt sechs Räume / 206 Archivdateien.
Ablage aus, Quellen gesperrt, Recht entzogen, IMEs wiederhergestellt, Fixture
und Weiterleitung entfernt; eigene Testprozesse regulär beendet.
Beleg: `work/task155-permission-retry-verification.json`. Die Archivübersicht
zeigte nach neuen Takes noch ihren früheren Metadatenstand; gezielte Prüfung
von Aktualisieren/Wiederöffnen war offen und ist im folgenden Abschnitt geklärt.
Liveaudio, echte Routenunterbrechungen,
weitere Plattformparität, physische und Apple-Nachweise bleiben offen.

### Archivübersicht nach Raumende aktualisieren

Ursache des veralteten Stands: neue Roster gelangten in den Snapshot, die Liste
eigener Aufnahmebestände wurde dagegen erst beim Öffnen/Aktualisieren gelesen.
Nach tatsächlichem Ende aller Raumarbeiter wird diese begrenzte Metadatenliste
jetzt einmal neu gelesen, bevor Raumidentität oder Ablagewurzel freigegeben
werden. Derselbe besitzende Dateiarbeiter bedient den manuellen Refresh.
Keine Scans im Signal-/Medienloop, Medienprüfung oder neue Exportfreigabe.

Drei Actor-Regressionen zunächst am alten Code fehlgeschlagen, danach erfolgreich:
Trennen, Suspend und Programmende warten auf verspätetes Finalisieren und zeigen
Saved, Partial beziehungsweise fehlenden Abschluss richtig. Vorhandene Medien,
Raumdatei und Ablagewahl bleiben erhalten. Alle 504 Workspace-Tests und Formatcheck
erfolgreich. Windowsclient/Fensterprobe gebaut; Fensterprobe hier nicht ausgeführt.
Neues ARM64-APK `3508a51d` gebaut/signiert, unabhängig geprüft und regulär aktualisiert.

Tatsächlicher API-36-AVD: neuer Take scheitert auf Route 8 an der begrenzten
Audiowarteschlange. Vier bestätigte WAVs / 325.632 Frames / 6,784 s bleiben als
Teilbestand erhalten. Nach Trennen erscheint Acatalog samt Aufnahme-ID und
Partial-Anzeige ohne manuellen Refresh oder erneute Ordnerwahl; sein Roster zeigt
keine fehlenden Aufnahmemetadaten. Unabhängige WAV-/Commit-/Hash-/Clockprüfung
erfolgreich. Keine erfolgreiche Daueraufnahme daraus abgeleitet.

Sechs alte Raumdateien und 206 alte Archivdateien bytegleich; eine neue Raumdatei
und 21 neue Archivdateien erhalten, insgesamt sieben Räume / 227 Dateien.
Quellen/Ablage aus, Recht entzogen, IMEs zurückgesetzt, Fixture/Weiterleitung
entfernt; eigene Testprozesse und Listener beendet. Beleg:
`work/task155-catalog-refresh-verification.json`. Warteschlangen-/Schreiblatenz
ohne Grenzaufweichung weiter untersuchen; gleiche Eingangsnamen, Liveaudio,
weitere Medien-/Plattformparität und physische/Apple-Abnahme bleiben offen.

### Debug-Messung der Audiowarteschlange (06.11.2026)

Der WAV-Worker zählt in Debug-Builds begrenzt angenommene/entnommene Frames,
Spitzenfüllstand und Wartezeit sowie Öffnen, Sample-Schreiben und Finalisieren.
Logausgabe nur bei Eingabefehler und am Workerende, außerhalb der Queue-Sperre.
Keine Audiodaten, Geräte-/Raum-/Pfadkennungen oder persistenten Messdateien.
Release-Builds enthalten diese Zähler nicht. Die bestehenden 1-MiB-/64-Block-,
Sampleclock-/XRun- und Commitgrenzen bleiben erhalten.

Eigener API-36-AVD, ARM64-Debugcode auf x86-Nativebridge, Hostaudio/Kameras aus:

| Expliziter Eingang | Bestätigte Frames / WAVs | Gespeicherte Dauer | Finalisierung gesamt / Maximum | Spitzenqueue / maximale Wartezeit |
| --- | --- | --- | --- | --- |
| Route 8 | 1.605.217 / 17 | 33,442020833 s | 19,915813 / 2,274600 s | 630.784 Byte / 2,399520 s |
| Route 12 | 2.199.084 / 23 | 45,814250 s | 21,382341 / 1,204402 s | 475.136 Byte / 1,227894 s |

Beide Takes nach ausdrücklichem Stop Saved, unabhängig auf WAV-/Float-/Hash-/
Sample-/Clock-/Epoch-/Roster-/Abschlusskonsistenz geprüft. Kein natürlicher
Überlauf in diesen zwei Messläufen; frühere Ausfälle auf beiden Routen bleiben
ungelöst. Finalisierung umfasst Dateiarbeit, Hashprüfungen und dauerhafte
Publikation einschließlich Scheduling; die drei Commit-Zeitmarken sind darin
verschachtelt und keine einzelnen fsync-Messungen. Kein physischer oder Release-
Leistungsnachweis. Nächster Schritt: diese Kosten getrennt und mit optimiertem
ARM64-Code vergleichen, ohne Integritätsprüfungen oder Grenzen aufzuweichen.

Alle 156 Clienttests und Formatcheck bestanden, APK `3670c08b` gebaut/signiert
und unabhängig geprüft. Sieben alte Raumdateien / 227 alte Archivdateien sowie
eine neue Raumdatei / 138 neue Archivdateien erhalten: acht Räume / 365 Dateien.
Quellen/Ablage/Recht aus, Testflags bereinigt, IMEs exakt zurückgesetzt,
Fixture/Weiterleitung entfernt, eigene Testprozesse und Listener beendet.
Belege: `work/task155-audio-pressure-verification.json` und
`work/task155-audio-pressure-proof.json`.

### Endlicher Archivvergleich (06.11.2026)

Der tatsächliche Archivkern besitzt jetzt ein optionales Mess-Feature mit elf
getrennten Finalisierungsabschnitten und explizitem threadlokalem Besitzer.
Eine eigene kleine NativeActivity ohne Sensor-/Netzwerkrechte vergleicht drei
Compilerkonfigurationen mit identischen PCM-Werten, Datei-/Commitprüfungen und
aktiven Debug-/Überlaufprüfungen. Sechs verwertbare Läufe A/B/C/C/B/A nach
Beenden des anfänglichen System-UI-Hängers; zwei Vorläufe ausgeschlossen.

Median je Zwei-Sekunden-Segment: 0,907412 s ohne Optimierung,
0,124730 s mit ausschließlich optimiertem SHA-256-Paket, 0,251758 s bei
zusätzlicher Kernoptimierung. Die fünf Lese-/Hashabschnitte beanspruchen bei der
Ausgangsversion 87,7 % der Finalisierungszeit. Kein einzelner fsync-Wert oder
physischer/Release-/Produkt-Queue-Nachweis daraus abgeleitet. Alle acht
Archivbäume bytegleich, 24 WAVs und sämtliche Floatwerte unabhängig geprüft;
336/333 Kernprüfungen mit/ohne Feature bestanden.

Produkt-App nicht gestartet oder ersetzt; acht Räume / 365 Archivdateien,
Rechte/Ablage/IMEs unverändert. Mess-App nach tatsächlichen Joins entfernt,
eigener Emulator/ADB beendet. Details und reproduzierbarer Build:
[native-original-cost.md](native-original-cost.md). Nächster Produktnachweis:
gezielte SHA-256-Optimierung im normalen Android-Debugbuild ohne Mess-Feature,
danach reale synthetische Produktaufnahme mit unveränderten Integritätsgrenzen.

## Gezielte SHA2-Optimierung im Produkt-Debugbuild

Der normale Androidbuilder optimiert nun ausschließlich SHA2 auf Stufe 3 und
speichert seine tatsächlichen Cargo-Profile im jeweiligen Buildordner. Kern
und Client bleiben auf Stufe 0, Debug-/Overflowprüfungen aktiv, Produkt-Profiler
aus. APK `1b89e490` gebaut/signiert, unabhängig geprüft und regulär aktualisiert.
Tatsächlicher Vorher-/Nachher-Lauf auf Route 8: mittlere Finalisierung je
Segment 1,145927 auf 0,121802 s; Queue-Spitze 671.744 auf 98.304 Byte.
Zusätzliche optimierte Route 12: 0,124611 s / 90.112 Byte. Unterschiedliche
Aufnahmelängen, feste Reihenfolge, Debug-Nativebridge und Host-Scheduling
begrenzen die Aussage. Drei Saved-Takes, 93 WAVs unabhängig geprüft; alte
Bestände erhalten. Neun Räume / 671 Archivdateien, Testumgebung beendet.
Details und Grenzen: [native-android-sha2.md](native-android-sha2.md).
Die früheren Queue-Ausfälle sind noch nicht allgemein als behoben bewiesen.

## Lesbare Audioeingänge

Gleiche Android-Produktnamen werden nun durch OS-Gerätetyp und Nummer der
aktuellen sortierten Liste unterschieden. Typ und Nummer stehen vorn, interne
Gerätekennungen bleiben verborgen. Hinzufügen und Ersatz nutzen dieselbe
Zuordnung; Aufnahme-Metadaten behalten logische Spurbezeichnungen. Vier neue
Zuordnungs-/Grenzprüfungen und alle 160 Clienttests bestanden. APK `ffd4b4c2`
gebaut/signiert, unabhängig geprüft und regulär aktualisiert. Tatsächliche
AVD-Anzeige, ausdrückliches Hinzufügen/Ersetzen und Refresh ohne Audioöffnung
oder neue Medien geprüft. Neun Räume / 671 Dateien erhalten, Testumgebung
beendet. Details: [android-input-labels.md](android-input-labels.md).

## Tatsächliches Live-Audio zum Webclient

Das unveränderte APK `ffd4b4c2` sendet im eigenen API-36-AVD nach getrennter
OS-/Quellen-/Livefreigabe tatsächlich Opus-Audio an den lokalen Vue-Client.
Internes Mikrofon und FM-Tuner wurden bewusst gewählt; 1.274 Paketbelege
vollständig dekodiert. Pause, Fortsetzen, Ersatz und Trennen samt regulärem
Stop/Close geprüft. Telefonie wird aufgelistet, wurde im AVD aber abgelehnt;
Fehler sichtbar, kein automatischer Ersatz. Frühe RTP-Zeitlücken nach
Start/Fortsetzen sind noch ungeklärt; spätere Ausschnitte gleichmäßig.
Kein physischer oder allgemein lückenloser Qualitätsnachweis. Zehn Räume /
671 Archivdateien, alte Bestände erhalten, keine neuen Originale. Eigene
Testumgebung beendet. Details: [android-live-audio.md](android-live-audio.md).

## Diagnose der Liveaudio-Lücken

Ein Android-Debug-Aggregat nach Workerende macht die bestehenden Livezähler
sichtbar. Tatsächliche drei Route-8-Läufe und eine Route-12-Gegenprobe zeigen
Überläufe vor Opus, verspätete RTP-Aufgaben und geordnet geschlossene Eingänge
nach Zeitstempelfehlern. 912 weitere Pakete vollständig dekodiert; weiterhin
RTP-Lücken, keine allgemeine Behebung behauptet. 160 Clienttests bestanden,
APK `62ef0af8` gebaut/signiert/geprüft und regulär aktualisiert. Keine
Capture-/Queue-/Zeit-/Originalgrenze geändert. Elf Räume / 671 Archivdateien,
alte Bestände erhalten, keine neuen Originale, Testumgebung beendet.
Details und nächster Messschritt: [android-live-start.md](android-live-start.md).

## Geringere FIR-Kosten, Kaltstart weiter offen

Sichere direkte Ringspeicher-Slices ersetzen die Indizierung je Filtertap.
Samplebits und Opus-Pakete bleiben exakt gleich, einschließlich Null-/
Subnormalwerten. Endlicher gepaarter Windows-Debugvergleich: 3,37–4,35-fach
kürzere Filter-/Opus-Gesamtzeit bei 44,1/48/96 kHz; kein Android-/Wärmenachweis
aus diesen Zahlen. 163 Clientprüfungen bestanden, Android-APK `d75e21b8`
gebaut/signiert/geprüft und regulär aktualisiert. Android-Debug ergänzt feste
Worker-Zeitaggregate und Kontext für spätere Paketzeitfehler. Tatsächlicher
Kaltstart weiterhin mit 78 verworfenen Live-Blöcken; zwei warme Fortsetzungen
ohne weitere Capture-Überläufe/Lücken. 973 Pakete dekodiert, kalter RTP-Präfix
weiter lückenhaft. Zwölf Räume / 671 Archivdateien, alte Bestände erhalten,
keine neuen Originale; Testumgebung beendet. Details:
[android-live-cost.md](android-live-cost.md).

## Kaltstart nach Phasen gemessen

Android-Debug misst jetzt 15 feste Eingangszeitmarken, Workeranbindung und
erste Aufrufkosten. 163 Clientprüfungen bestanden, APK `042a55fa` gebaut,
signiert, unabhängig geprüft, regulär aktualisiert und tatsächlich ausgeführt.
Kalt 1.377 ms zwischen Prepared-Rückkehr und Startauftrag; Worker-Erzeugung/
Bindung je rund 5 ms, Korrelation/Feed je unter 1,3 ms. Der größte kalte
Opus-Aufruf 782 ms ist nicht der erste mit 138 ms. Keine Startoptimierung
oder allgemeine Fehlerbehebung daraus abgeleitet. Kalte Mailboxüberläufe
49 Blöcke, zwei warme Fortsetzungen ohne neue Überläufe/Lücken. 661 Pakete
dekodiert, kalter Präfix lückenhaft. 13 Räume / 671 Archivdateien, alte
Bestände bytegleich, keine neuen Originale, eigene Testprozesse beendet.
Details und Fortsetzung: [android-live-phases.md](android-live-phases.md).

## Live-Worker vor Eingangsstart bereit

Filter und unbenutzter Encoder werden zwischen Takes auf dem Live-Worker
vorbereitet; erst eine generationstreue Bereitschaft erlaubt Capture. Keine
PCM-Probe oder versteckte Ablage, Abbruch und tatsächliche Joins geprüft.
166 Clientprüfungen bestanden; Android-APK `bb8d67a3` gebaut/signiert/geprüft,
regulär aktualisiert und tatsächlich ausgeführt. Alle drei Vorbereitungen
liegen vor dem Start; kalte Handlerlatenz und Encoder-Neustartspitzen samt
68 Mailboxüberläufen bleiben offen, keine Gesamtbeschleunigung behauptet.
662 Pakete dekodiert, warme Ausschnitte durchgängig; ein Opus-Busy-Ereignis
auch in Warm 1 verhindert eine allgemeine Verlustfreiheitsbehauptung.
Zusatzprüfung bestätigt: Ohne Originalablage entsteht aktuell keine
Livesteuerung, trotz sichtbarer Quellen-/Livefreigabe. Recorder wird mit
`factory.zip(archive)` erzeugt. Diesen Modus als Nächstes unabhängig von
Originalvorbereitung ermöglichen. Alte 13 Räume / 671 Dateien erhalten,
jetzt 14 Räume, keine neuen Originale, Testumgebung beendet. Details:
[android-live-ready.md](android-live-ready.md).

### Live ohne gewählte Originalablage (06.11.2026)

Die Medienfactory wird jetzt auch ohne Archiv erzeugt. Originalvorbereitung
bleibt gesperrt; Live behält seine eigene Freigabe und tatsächlichen Joins.
334 Kern-/167 Clientprüfungen bestanden. APK `752fb507` gebaut/signiert/geprüft
und im API-36-AVD ausgeführt: nach sichtbarem kaltem Gerätezeitfehler zwei
ausdrückliche Fortsetzungen mit 609 dekodierten Paketen ohne Archiv/Writer.
Capture-/RTP-Lücken bleiben offen. Alle 14 alten Räume/671 Archivdateien
unverändert, jetzt 15 Räume; Testumgebung beendet. Details:
[native-live-without-archive.md](native-live-without-archive.md).

### Android-Liveaudioausgabe (06.11.2026)

Explizites Hören nutzt jetzt die Android-Systemausgabe ohne Mikrofonrecht
oder Originalablage. Neue Räume stumm; vorhandener Decoder/Mixer, raumeigener
AAudio-Stream, begrenzte Teilschreibungen und tatsächliche Joins. 170 Clienttests
bestanden. APK `8fd66916` gebaut/signiert/geprüft und im API-36-AVD ausgeführt:
2.559.360 angenommene PCM-Frames, davon 2.424.000 nicht null; Unterläufe 2/0.
Mute, aktiver Home-Wechsel und stummes explizites Wiederöffnen geprüft. 15 alte
Räume/671 Archivdateien erhalten, jetzt16 Räume; Testumgebung beendet.
Audiofokus/Routing und physische Abnahme offen. Details:
[android-audio-output.md](android-audio-output.md).

### Android-Audiofokus (06.11.2026)

Fokus pro Ausgabegeneration und konkreter Activity, explizite JNI-Registrierung.
Verlust/Verweigerung deaktiviert nur die zugehörige Playback-Revision; kein
automatischer Neustart bei Gewinn. Abandon folgt dem tatsächlichen AAudio-Close.
174 Clienttests bestanden, APK `dd9754c5` im API36-AVD geprüft: Verweigerung,
Mute, Ducking, vorübergehender Entzug bei sichtbarer App, Home und stumme Rückkehr.
Vier Streams erfolgreich geschlossen, Unterläufe 3/0/0/6; kein Akustik-/Latenzbeleg.
16 alte Räume/671 Archivdateien erhalten, jetzt17 Räume. Details und Grenzen:
[android-audio-focus.md](android-audio-focus.md). Android-Dateidialog/SAF als
nächster unabhängiger Schritt, Gesamtticket Todo.

2026-11-06: Android hat jetzt explizite interne Original-/Exportordner und eine
separate SAF-ZIP-Sicherung fertiger App-Exporte. Persistiertes URI-Recht und
privates Journal, Präfixvergleich vor Anhängen, vollständiges Rücklesen und
tatsächliches Close/Join; vollständige frühere Belege zuerst schreibgeschützt
prüfen. Kein content-URI als Archivpfad und noch kein direkter SAF-Archiveadapter.
174 Clienttests/neun Java-Prüfgruppen bestanden, final APK `fb162f7e` im API36-AVD
geprüft: Pickerabbruch, Neustart/Resume, wiederholtes Prüfen, erhaltener Konflikt,
Rechtefreigabe/abgewiesener Retry. ZIP32 mit 52 Dateien unabhängig geprüft.
Zwei frühere Downloads-Provider-Crashes nach externen Testmutationen und rw-Close
bleiben eine Einschränkung; final schreibgeschütztes Prüfen ohne neuen Crash.
17 Räume/671 alte Archivdateien und 52 neue Exportdateien unverändert erhalten.
Details [android-document-export.md](android-document-export.md). Gesamtticket
Todo; Providerfehler isolieren, zweiten Provider und Lifecycle prüfen.

2026-11-06: Providerprüfung bei unverändertem produktivem APK `fb162f7e` und
519 bytegleichen Produkteingaben erweitert. Neue isolierte Test-APK nutzt den
produktiven ZIP-Code. Zwei Downloads-Dokumente: ContentResolver-Präfix/Resume,
Konflikterhalt über r/rw und Wiederholungen ohne Crash. Produktiver Client mit
zweitem kontrolliertem seekbaren Provider: Home bricht blockiertes Öffnen ab,
explizites Fortsetzen speichert 52-Datei-ZIP, Neustart/Prüfen liest nur r, Entzug
weist Retry vor Provideraufruf ab. Kein neuer Produktbuild/Testlauf der alten
Rust-Suite behauptet. Details [android-document-provider-tests.md](android-document-provider-tests.md).
Providerverluste/Abbruch nach Schreibbeginn und physische/weitere Provider offen;
frühere ADB-korrelierte SQL-Crashes nicht als allgemein behoben ausgegeben. Todo.

2026-11-06: Abbruch nach tatsächlichem ZIP-Schreibbeginn im unveränderten APK
geprüft: Home erhält 2.295.542 korrekte Präfixbytes; bewusstes Fortsetzen derselben
URI ergänzt den Rest. Gezielter Testprovider-Prozessverlust beendet durch Android
auch den Client (DEPENDENCY DIED); 11.853.824 Präfixbytes und Pending-Journal
bleiben erhalten. Neustart kopiert nicht automatisch; explizites Fortsetzen und
r-Prüfung/append0 gelingen. Proxy-FD mangels erforderlicher Sperre vor Schreiben
abgewiesen. Kein neuer Produktbuild. Blockierende Schreibaufrufe, weitere/cloud
Provider, Entzug während I/O und physische Abnahme bleiben offen. Details im
[Provider-Testbericht](android-document-provider-tests.md). Gesamtticket Todo.

2026-11-06: Geräteabfrage um verfügbare Audioausgänge ergänzt, getrennte
flüchtige Rollenkennungen und Nummerierung. Kein Stream/Fokus/Route durch
Einlesen; Ausgangszeilen bestätigen weder aktive Route noch Format. 177 frische
Clienttests und drei Java-Gruppen bestanden. APK `ecb0b4d8` gebaut/signiert/
unabhängig geprüft und im API36-AVD regulär aktualisiert: vier Eingänge,
zwei Ausgänge, Wiederholung und bewusste Abfrage nach Neustart. Quellen gesperrt,
Mikrofon abgelehnt; alte Räume/Archive/Exporte/Journale unverändert. Kamera,
echtes Routing/Hotplug und physische Abnahme bleiben offen. Details
[android-device-inventory.md](android-device-inventory.md). Gesamtticket Todo.

2026-11-06: Android-Ausgang vor dem Raumöffnen ausdrücklich wählbar. Aktuelle
AAudio-Route beim Öffnen und während der Ausgabe geprüft; API36 liest alle
gemeldeten IDs über optionalen Einstieg, API26–35 nur die primäre ID. Kein
automatischer Ersatz oder Neustart nach Fehler. Wahl bis zum tatsächlichen
Raum-Close/Join gesperrt, nur flüchtig.180 Clienttests bestanden. Zwei APKs,
final `79c5cde4`, gebaut/signiert/unabhängig geprüft und im API36-AVD ausgeführt:
Lautsprecherwahl, Mute, aktives Home/stumme Rückkehr, angebotener Telefoniepfad
mit AAudio-Öffnungsfehler sowie bewusster Reset/Systemausgabe. Drei erfolgreiche
Streams mit4.900.800 Stille-Frames und tatsächlichem Close; keine Akustik- oder
Hotplug-Abnahme.17 alte Räume/671 Archive/Exportquellen/Journale erhalten,
ein eigener Testraum ergänzt. SDK-Vorprüfung jetzt vor erster ADB-Abfrage.
Details [android-audio-routing.md](android-audio-routing.md). Gesamtticket Todo.

2026-11-06: Camera2-Besitzer mit expliziter Geräte-/Format-/FPS-Prüfung,
aktueller Berechtigungs-/Lifecycleprüfung, zwei festen NV12-Puffern, begrenzten
Chroma-Zeilenpuffern und tatsächlichem Device-/Reader-/Eventthread-Close/Join.
Activity hält den Besitzer bis zum Join; Pause/Destroy signalisieren nur Stop.
Erster Stopgrund bleibt erhalten.19 Java-Prüfgruppen und signierte ARM64-APK
gebaut/unabhängig geprüft. Sieben abschließende Softwarefälle: beide Kameras,
Überlauf mit unverändertem gehaltenem Frame, unzulässiges Format, früher Stop,
fehlende Freigabe und echter Home-/Pause-Ablauf. Kein Produkt-Capture aktiviert;
JNI-/Rust-Zeit-/Encoderintegration und prozessweite Activity-Generationen bleiben
offen. Kopierpfad schneller, im kurzen Debug-Emulatorlauf weiterhin deutlich
über einem33,3ms-Framebudget; keine30fps-Abnahme. Details
[android-camera-source.md](android-camera-source.md). Gesamtticket Todo.

2026-11-06, Fortsetzung nach Wartungsfreigabe #145: Java-Kamerabesitz jetzt
prozessweit mit nicht umlaufenden Activity-/Capture-Generationen. Vorbereitung
erzeugt keine Bildanforderung; expliziter einmaliger Start, Stop bleibt terminal.
Neuer Activity-Besitzer wartet bis zum tatsächlichen alten Join; alte Lifecycle-
und Join-Aufrufe geben keinen neuen Besitzer frei. Öffnen/Start/Warten/Join nur
vom Worker. 28 Java-Prüfgruppen bestanden. Eigener API36-Softwaretest mit echtem
Activity.recreate(): 2,7 s bereit ohne Bilder, Neueröffnung vor Join verweigert,
danach neuer expliziter Start und fünf UI-Abweisungen; beide Besitzer tatsächlich
geschlossen/gejoint. Beide Sechs-Fall-Suites bestanden. Zwei Home-Versuche
scheiterten dagegen vorher am begrenzten Framepuffer, auch nach nachgelagerter
Test-Berichtserstellung; OS-/Reader-/Thread-Cleanup bestätigt, kein bestandener
Home-/30fps-Nachweis. Produkt-Capture bleibt aus. Rust-/AndroidApp-Besitz,
JNI-/Zeit-/Encoderintegration und Durchsatz/Unterbrechungsabnahme weiter offen.
Aktueller Bericht `work/task155-android-camera-ready-verification.json`.

2026-11-06: Kamera-Layoutkopie jetzt im schmalen ARM64-C-Helfer, synchrone
gewöhnliche JNI-Registrierung und zwei feste direkte NV12-Puffer mit jeweils
schreibgeschützter Verbraucheransicht. Keine Array-Pins, gespeicherten Pointer,
neuen nativen Threads oder automatischen Java-Ersatzkopien. Fehlende Bibliothek
stoppt vor Geräteöffnen mit NATIVE(9). 29 Java-Gruppen, 65 bytegenaue native
Layoutvergleiche, direkte JNI-Grenzprüfungen und Negativtest ohne Bibliothek
bestanden. Produkt-/Probehilfsbibliothek bytegleich, 7.160 Bytes, ARM64/API26,
16-KiB-Ausrichtung; bestehendes Rustprofil und Produkt-Profiler unverändert.
Sechs Kamerafälle und echter Activity-Neustart bestanden. Home-Versuch bereits
vor erstem Frame übergelaufen; 120-Frame-Prüfung nach zwei Frames ebenfalls
OVERRUN(2). Cleanup bestätigt, Durchsatz/Lifecycle weiter offen. Keine positive
30fps-/Hardware-/Wärmeabnahme, Produkt-Capture weiter gesperrt. Rustquellenbesitz,
Sensor-/Raumzeit, Android-Encoder und Live-/Originalanbindung fehlen weiterhin.
Bericht `work/task155-android-camera-native-verification.json`, Gesamtticket Todo.
