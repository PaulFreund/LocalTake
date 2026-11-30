# Android-Audiofokus

Die explizite Liveausgabe fordert ab API26 `AUDIOFOCUS_GAIN` mit
`USAGE_MEDIA`/`CONTENT_TYPE_MUSIC` an, passend zum bisherigen AAudio-Standard.
Verzögerte Fokusgewährung wird abgelehnt. `setWillPauseWhenDucked(true)`
fordert auch für ein Ducking-Signal den Rückruf an; LocalTake beendet dann
die Ausgabe. Die Lautstärketasten steuern den Medienstream. Das legt kein
bestimmtes Lautsprecher-, Bluetooth- oder Kommunikationsrouting fest.

Jeder tatsächliche Ausgabebesitzer erhält einen monotonen Rust-Token und
den zugehörigen Playback-Revisionswert. Der Java-Rückruf meldet nur Token
und Ereignis. Alle drei Verlustarten deaktivieren ausschließlich diese
Revision und wecken den Besitzer. Kein AAudio-Aufruf erfolgt im Rückruf.
Fokusgewinn aktiviert nichts; zum Weiterhören ist ein neuer Klick nötig.
Alte Java- und Rust-Rückmeldungen sind durch Token und Revision begrenzt.

Der Fokus bleibt auch nach Stop-Anforderung belegt, bis der Ausgabebesitzer
den Stream tatsächlich geschlossen hat. Erst danach folgt das Abandon
der konkreten Anforderung. Konstruktorfehler und Verweigerung räumen
denselben Besitz auf. Blockierende native Aufrufe werden nicht gewaltsam
unterbrochen; tatsächliche Joins bleiben erforderlich. Die Brücke hält das
konkrete anfordernde `AndroidApp`-/Activity-Handle fest, damit eine neue
Activity die Freigabe einer alten Generation nicht umleiten kann.

Die NativeActivity lädt die Bibliothek nativ. Deshalb registriert Rust den
einzigen statischen Java-Rückruf ausdrücklich per `RegisterNatives` gegen
die tatsächliche Activity-Klasse. Kein `FindClass` mit dem System-Classloader
und keine angenommene automatische JNI-Symbolauflösung. Die Registrierung
geschieht je Ausgabebesitzer, keine JNI-Abfrage pro Audioquantum.

Pause/Destroy signalisiert Fokusverlust und verhindert neue Anfragen;
Abandon bleibt beim tatsächlichen Ausgabeschluss. Capture, Originalsamples,
Originalqualität, Mikrofonrechte und Archivwahl werden nicht verändert.
Die Ablehnung eines Fokusgesuchs führt vor dem AAudio-Konstruktor zu einem
sichtbaren Fehler. Es gibt keinen versteckten Hintergrunddienst im Produkt.

Offizielle Grundlagen, am 06.11.2026 geprüft:

- [Android: Manage audio focus](https://developer.android.com/media/optimize/audio-focus)
- [AudioFocusRequest.Builder, API26](https://developer.android.com/reference/android/media/AudioFocusRequest.Builder)
- [JNI tips: native registration and class loaders](https://developer.android.com/ndk/guides/jni-tips)

Android ab Ziel-API35 begrenzt Fokusanforderungen auf die oberste App oder
einen zulässigen Vordergrunddienst. LocalTake fordert hier nur aus seinem
fortgesetzten Activity-Zustand an; eine OS-Verweigerung bleibt maßgeblich.
Eine Freigabe ist keine dauerhafte Spielberechtigung und keine Zusage über
Akustik, AEC, Telefonanrufe, Routing oder Geräte-/OS-Varianten.

## Nachweis vom 06.11.2026

174 Clienttests einschließlich endlicher Sample-/Paketvergleichsprobe und
Formatprüfung bestanden. Vier neue Prüfungen decken alle Verlustarten,
Verweigerung/Konstruktorfehler, alte Token/bereits zugestellte Rückrufe,
schnellen Retry und gehaltenen tatsächlichen Close einschließlich abgebrochenem
Room-Close ab. Der gemeinsame Kern blieb seit den vorherigen 334 Tests
unverändert. Keine neue Kern-/Server-/Web-Suite oder Windowsfenster-Abnahme.
Die abschließende Activity-Handle-Bindung änderte danach ausschließlich
Android-Code, der unter Windows ausgeschlossen ist; eigener Android-Build
und folgende Laufzeitprüfung erfolgten mit diesem endgültigen Stand.

APK `dd9754c5` regulär mit vorhandenem Schlüssel gebaut/signiert/geprüft und
aktualisiert: 631 Compilerbelege, opt0 außer SHA2 opt3, Debug-/Overflowprüfungen
aktiv, Original-Profiler aus. Gegenüber `8fd66916` ändern sich native Bibliothek
und Dex; vier andere Paketnutzdaten bytegleich. Alle 30 AAudio-Imports weiterhin
laut installiertem NDK ab API26 verfügbar; kein API26-Gerätenachweis.

Eigener API36-AVD mit ARM64-Nativebridge, zwei CPUs/2 GiB, Hostaudio/Kameras
aus. Tatsächlicher Vue-/Edge-Opus-Sender mit synthetischem 660-Hz-Ton,
physische Medien-/Bildschirmfunktionen durch Fehler-Guards gesperrt,
null Aufrufe, Hostbrowser stumm, keine externen ICE-Dienste. Android ohne
Mikrofonrecht, Archivwahl null, alle eigenen Quellen gesperrt, keine Writer.

Sechs Fokusgesuche: zwei abgelehnt vor jeglichem Stream, vier gewährt.
Die erste Verweigerung wurde absichtlich durch AppOps `ignore` erzeugt.
Der Testhelfer setzte zunächst irrtümlich `default` zurück; der originale
Android36-Modus laut Ausgangsdump war `foreground`. Dadurch zweite Ablehnung.
Nach Korrektur auf genau diese ursprüngliche Richtlinie erfolgreiches
bewusstes Hören. AppOps-Nutzungshistorie bleibt als Testspur erhalten.

Die vier Streams wurden durch Mute, Ducking (`-3`), vorübergehenden Entzug
(`-2`) und Home beendet. Der kleine eigene Fokusdienst gibt selbst keinen
Ton aus und hat keine Mikrofon-/Kamera-/Netzrechte. Bei beiden Fokusentzügen
blieb LocalTake die oberste fortgesetzte Activity. Schließung auf dem jeweiligen
Besitzerthread erfolgreich; Abandon jeweils danach auf demselben Thread.
Ausgabeschluss nach beobachtetem Rückruf im AVD: 66/18 ms, nach Lifecycle-Signal
32 ms; keine allgemeine Fristgarantie. Nach Freigabe durch den Testdienst kein
automatisches Wiederöffnen; tatsächlicher GAIN-Rückruf und permanente `-1`
Verlustart nur deterministisch geprüft. Konkurrenz verschiedener Activity-
Instanzen und gehaltene native Close-Aufrufe nicht am OS injiziert.

3.251.520 vollständig angenommene PCM-Frames, davon 3.177.600 nicht null,
vor Stereo-Duplizierung. Unterläufe 3/0/0/6; kein Beleg für verlustfreie
Übertragung, niedrige Latenz oder einen schnellen Hardwarepfad. AudioFlinger
zeigt je einen eigenen aktiven Ausgabetrack, danach keinen, keine Record-Clients.
Zurückgekehrte Fokusverfügbarkeit schaltet nichts ein. Leere media.aaudio-Dumps
liefern keinen zusätzlichen Streambeleg.

Beim Home-Test bleibt der Web-Peer 3,753 s nach dem Lifecycle-Signal noch
verbunden und ist bei der nächsten Probe 48,151 s danach verschwunden;
der genaue Übergangszeitpunkt wurde nicht gemessen. Audio war vorher geschlossen.
Rückkehr öffnet den Raum nicht automatisch. Erstes Rückkehrbild schwarz,
später ohne Produkt-UI-Interaktion normal; Dauer nicht kontinuierlich gemessen.

16 alte Räume und 671 Archivdateien bytegleich, neuer Zugang erhalten:
17 Räume. Testdienst/IME/Weiterleitung entfernt, ursprüngliche Fokus-Richtlinie
und IME wiederhergestellt, Mikrofon abgelehnt. Belege und endgültige
Prozessbereinigung: `work/task155-android-focus-verification.json`.
Physisches Telefon/Routing/Bluetooth/Kabel, Akustik/AEC, API26–35, Edge-Wärme,
Apple sowie frühere Capture-/Originalqueuefehler bleiben offen.

Nächster unabhängiger Umsetzungsschritt: Android-Dateiauswahl/SAF mit dauerhaftem
Uri-Recht und geeignetem nativen Archivzugriff. Ein content-Uri darf nicht als
gewöhnlicher Dateipfad ausgegeben werden. Gesamtticket bleibt Todo.
