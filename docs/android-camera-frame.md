# Android-Kamerabilder nach NV12

`CameraFrame` übernimmt ein vollständiges `YUV_420_888`-Bild synchron über einen
nativen Layoutkopierer in einen vom Besitzer wiederverwendeten, exakt bemessenen
direkten NV12-Puffer. Die Java-Arrayvariante bleibt als Referenz verfügbar. Es verändert weder
Samplewerte noch Farbe, Auflösung oder Ausrichtung. Die Y-Zeilen werden ohne
Padding kopiert; anschließend folgen U/V-Paare. Planare und überlappende
semiplanare U/V-Ebenen werden über ihre tatsächlichen Abstände gelesen.

Der Vertrag verlangt drei direkte Ebenen, Y-Pixelabstand 1, gleiche U/V-Zeilen-
und Pixelabstände und U/V-Pixelabstand 1 oder 2. Position und Limit der Puffer
bleiben erhalten. Die letzte Zeile braucht nur bis zum letzten Sample zu
reichen. Grundlage: [Image.Plane](https://developer.android.com/reference/android/media/Image.Plane)
und [YUV_420_888](https://developer.android.com/reference/android/graphics/ImageFormat#YUV_420_888).

Vor dem ersten Zielschreibzugriff werden alle Ebenen geprüft. Nur gerade Maße
von 16×16 bis 3840×2160 innerhalb derselben Einzelgrenzen wie die gemeinsamen
nativen Videoeinstellungen werden akzeptiert. Maximal 12.441.600 NV12-Bytes;
der zugängliche Samplebereich jeder Ebene bleibt innerhalb 16 MiB. Fehlende,
zu kurze oder inkonsistente Ebenen, andere Formate/Maße, Cropping und falsche
Ziellängen werden abgewiesen. Ungeprüfte Zeilenabstände gehen nicht in eine
kleinere Integerrechnung ein. Keine Skalierung oder Ersatzqualität.

Der Aufrufer hält das `Image` bis zum Ende der Kopie offen und schließt es
anschließend selbst. Der Helfer öffnet keine Kamera, besitzt keine Queue und
speichert keine Bilddaten. Er gibt den positiven `Image.getTimestamp()`-Wert
unverändert zurück. Dessen Herkunft und die Korrelation mit der Raumzeit muss
der spätere Quellenbesitzer bestätigen; die Kopie allein bestätigt das nicht.
Die [Image-Zeitstempel](https://developer.android.com/reference/android/media/Image#getTimestamp())
haben herkunftsabhängige Zeitbasen. Für
[SENSOR_INFO_TIMESTAMP_SOURCE_REALTIME](https://developer.android.com/reference/android/hardware/camera2/CameraCharacteristics#SENSOR_INFO_TIMESTAMP_SOURCE)
nennt Android `elapsedRealtimeNanos`; unbekannte Herkunft ist keine bestätigte
Audio-/Raumkorrelation. Es gibt keinen Ersatz durch Callback-Ankunftszeiten.

Vier portable Java-Prüfgruppen verwenden den tatsächlichen Helfer: planare
Bildmuster, Padding/Position/verkürzte Endzeilen, überlappende NV21-Ebenen und
Wiederverwendung, fehlerhafte Strides/Längen/Budgets mit unverändertem Ziel
sowie die maximale Bildgröße. Zusätzlich werden die neun bestehenden Gruppen
für Kamera-/Audioinventar und Kameraberechtigung ausgeführt.

`tests/android-camera-frame` ist eine gesonderte, nur zum Testen installierbare
Activity. Der Host muss zuvor den eigenen AVD und ausschließlich
`emulated/emulated`-Kameras prüfen. Die Activity verlangt zusätzlich den
Emulator-Fingerprint, `ranchu`, Shell-Zugriff und eine bewusst übergebene Kamera
0 oder 1. Sie übernimmt genau vier 1280×720-Bilder durch dieselbe Produktklasse,
prüft ausgewählte SDK-Samples und die Ablehnung eines beschnittenen Bilds.
Pro Fall ein NV12-Ziel und ein `ImageReader` mit höchstens zwei Images. Die
Belege enthalten nur Hashes, Strides, Zeitstempel und Abschlusszustände.
Keine Rohbilder, Medienspur oder Netzwerkübertragung. Erfolg setzt den
`CameraDevice.onClosed`-Rückruf, Reader-Close und den Join des Ereignisthreads
voraus. Fehler oder fehlende Bestätigung bleiben fehlgeschlagene Testfälle.

Der Produkt-Dex enthält den Helfer. Die Rust-Quelle ruft ihn noch nicht auf:
Kameraauswahl, Ersatzquelle und nativer Konstruktor bleiben gesperrt. Noch
offen sind Quellenbesitzer/JNI, Gerätezeitkorrelation, Originalencoder und
vollständige Aufnahme-/Live-/Lifecycle-Anbindung. Die isolierte Probe ist kein
Nachweis dieser Produktfunktion, fester Bildrate, physischer Kameras oder
Kopierleistung. Tatsächliche Ergebnisse stehen in `verification.md` und
`work/task155-android-camera-frame-verification.json`.

Nachweis am 06.11.2026: Alle 13 Java-Gruppen bestanden, davon vier neue
Bildgruppen. Die 182 Clientausführungen und 334 Kerntests bleiben frühere
Ergebnisse; Rust/Kern/Server/Web wurden für diesen Java-Baustein nicht erneut
getestet. Alle 534 bisherigen Eingaben bytegleich, fünf neue Code-/Builddateien;
539 Eingaben mit Hash
`6475c188d3c47c429c2820d111d0e17ba34411bcd6d017d6235f57f684388ff6`.
Produkt-APK `92ec1034ac28efed9573fd191af00bab42a06ed0489e2cc72215cf7113ca4385`,
56.836.730 Bytes, mit bestehendem Schlüssel signiert/regulär aktualisiert.
Neun ZIP-CRCs, ARM64, 16-KiB-Ausrichtung und Activity-Einstiege unabhängig
geprüft. Nur Dex geändert; native Bibliothek und vier übrige Nutzdaten
bytegleich. 631 Compilerbelege mit unverändertem Profil, Produkt-Profiler aus.

Eigener API36-AVD, zwei Softwarekameras und Hostaudio aus: Jeweils vier tatsächliche
1280×720-Bilder, zusammen acht. Ebenenabstände je Bild Y `[1280,1]`, U/V jeweils
`[640,1]`, NV12 je 1.382.400 Bytes. Unveränderte aufsteigende Zeitstempel,
Sampleprüfungen und Crop-Abweisung bestanden. Gemeldete Zeitstempelquelle
REALTIME, Orientierung 90° beziehungsweise 270°; keine Rotation oder
Raumzeitkorrelation daraus abgeleitet. Reader/Device geschlossen, Ereignisthread
gejoint. Der Kameradienst belegt genau zwei Connect-/Disconnect-Paare der
Test-App und danach keine aktiven Clients. Keine Produkt-Kameraverbindung.
Nur zwei JSON-Ergebnisse gespeichert, kopiert und vor Entfernung des eigens
installierten Testpakets bytegleich geprüft; keine Rohbilddatei.

Produktstart mit Kamera/Mikrofon weiterhin verweigert, zunächst ohne Inventar.
Eine bewusste Geräteabfrage zeigt Eingänge und gesperrte Kameraauswahl; weder
Grant noch Capture. SystemUI-ANR beim Produktstart mit Wait bestätigt. Bluetooth-
Systemdienst-SIGABRT bereits vor der ersten Probe, späterer Backtrace desselben
Abbruchs im globalen Crashpuffer; 177 Bytes zu Beginn, 6.867 Bytes zum Ende.
Keine Produkt-/Probe-Fatals in zwölf Produkt- und zwei Probelogs beobachtet.
Alle 18 Räume/671 Archivdateien/52 Exportquellen/
sieben Journal-/Zeigerdateien/drei öffentlichen ZIPs erhalten. Kein Raum/Take,
Originalwriter, Playback oder Export; Anzeige/IME/reverse unverändert, Ablage
aus. Produkt/SDK normal beendet, Prozesse/Ports leer, keine Nachlauffrist
abgelaufen oder fremder Prozess beendet.

Ein Java-Start wurde vor Kompilierung vom 2-GiB-Schutz abgewiesen; der spätere
Lauf bestand. Der erste Probeausleser behandelte die über `exec-out` gelesene
Fehlermeldung einer noch fehlenden Ergebnisdatei als JSON. Nach Korrektur wurde
die ursprüngliche gespeicherte Anfrage erfolgreich gelesen; Kamera 0 wurde
nicht nochmals gestartet. Eng begrenzte verlustfreie Komprimierung eigener
Compiler-/APK-/ELF-Dateien, 18 eindeutige Pfade mit unveränderter Größe/SHA
geprüft; keine Löschung/Verschiebung für die Ressourcenwartung. Beim SDK-Ende
2.041.901.056 Bytes frei, weiterhin vor jedem Build/Start neu prüfen.

2026-11-06, Folgearbeit: Der Camera2-Besitzer und seine begrenzte Übergabe sind
in [android-camera-source.md](android-camera-source.md) beschrieben. Die U/V-Kopie
liest jetzt ganze Zeilen in zwei wiederverwendete kleine Puffer (zusammen maximal
7.678 Bytes), bevor sie auf dem Heap interleavt. Fünf aktuelle Formatgruppen
bestanden, einschließlich Wiederverwendung zwischen beiden Pixelstrides,
versetzten/aliased Ansichten, ungültigem Workspace und maximaler Bildgröße.
Der alte Aufruf bleibt verfügbar und erstellt nur diese begrenzten Zeilenpuffer;
der damalige Capturebesitzer hielt sie über seine Frames.

Eigener API36-AVD, gleiches 1280×720/angefordertes30fps-Profil und weiterhin
zwei Softwarekameras/Hostaudio aus: je vier normale Frames pro Kamera. Vorher
größtes beobachtetes Alter 5.024,24ms, danach633,85ms. Neue normale Kopierzeiten
62,50–356,09ms; keine konstante30fps- oder reale Geräteabnahme. Kurzer Vergleich
über zwei Boots derselben AVD, keine CPU-/Akku-/Thermikmessung und keine
Rust-Zeitkalibrierung. Zeitstempel unverändert, keine Qualitätsreduktion.
Der native Quellen-/Encoderpfad bleibt gesperrt. Vollständiger aktueller Bericht
`work/task155-android-camera-source-verification.json`.

2026-11-06, aktueller Kopierpfad: Der Capturebesitzer verwendet zwei feste direkte
NV12-Puffer und `CameraFrame.copyNative`. Der synchrone ARM64-C-Helfer validiert
zusätzlich alle JNI-Grenzen und verweigert Ziel-/Quellenüberlappung vor dem ersten
Schreibzugriff. Keine Array-Pins, gespeicherten Pointer oder native Allokation.
65 bytegenaue Layoutvergleiche einschließlich Maximalbild und überlappender
U/V-Ebenen, 20 direkte JNI-Abweisungen, fünf Java-Abweisungen sowie Canary- und
Positionsprüfungen bestanden. Fehlende Bibliothek stoppt mit NATIVE(9) vor dem
Geräteöffnen. Die Java-Zeilenkopie bleibt allein als geprüfte Referenz verfügbar.
Home-/120-Frame-Fälle liefen weiterhin in Überlauf; kein Durchsatz-/Hardware-
oder Raumzeitnachweis. Details und aktuelle Grenzen in
[android-camera-source.md](android-camera-source.md), Bericht
`work/task155-android-camera-native-verification.json`.
