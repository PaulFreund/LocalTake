# Android-Screen: bestätigte Render-Fertigstellungszeit

Stand 15.11.2026, TASK-0155 /438: Der normale A1-Lauf protokolliert den ersten
SDK-Besitzerfehler vor einem manuellen Pauseversuch: eine 6.465.800-ns-Messklammer
bei nur 11.338.100 ns alter Fence. Die feste Grenze von 5.000.000 ns verwirft
diese unterbrochene Messung. Der Adapter versucht eine solche gepaarte Messung
jetzt höchstens dreimal. Jede akzeptierte Klammer bleibt innerhalb derselben
5 ms; ungültige Uhrenwerte und Aufruffehler bleiben unmittelbar terminal.
Die tatsächliche Fence, ihre 1-s-Altersgrenze, der feste Anker und beide
strengen Quellfolgen bleiben erhalten. Die Wiederholung einer Messung setzt
keinen Anker neu und ersetzt die Fertigstellungszeit nicht durch Ankunft.

Der normale A2-ARM64-Client besteht im eigenen API36-AVD zwei tatsächliche
Screen-Live-Pause/Fortsetzen-Zyklen. SDK-Besitzerthread 4005 und derselbe
gepaarte Anker bleiben über alle drei aktiven Abschnitte erhalten. Der normale
Webclient dekodiert nach jedem Fortsetzen erneut 202×360-Video; Bilder der
Android-Oberfläche sind gesichert. Erste Zulassungsalter der drei Abschnitte:
228.114.200, 148.913.600 und 145.847.200 ns. Das belegt diese Abläufe, nicht die
ungeklärte genaue Ursache des alten A5-Abbruchs aus437. Eine tatsächliche
Wiederholungsanzahl der Messungen wurde im SDK-Lauf nicht gezählt.

Acht Clock- und 52 Besitzerfälle bestehen im Windows-Testprogramm. Ein erster
Besitzerlauf hatte einen Codec-Verbrauchstimeout; derselbe Fall isoliert und
die vollständige Wiederholung bestanden mit unverändertem Binary und denselben
Fristen. Der erste Fehler bleibt erhalten und seine genaue Ursache offen.
Alle bisherigen 1640 Testnamen sind erhalten, hinzu kommen zwei Clock-Fälle.
Der Web-Prüfhelfer endete nach den gesicherten Zyklen am 30-Minuten-Limit mit
Exit1; der Browser selbst wurde mit Exit0 geschlossen. Kein insgesamt grüner
Prüfhelferlauf behauptet. Maßgeblich: `work/task155-turn438-android-a2-runtime-result.json`
und `work/task155-turn438-unit-verification.json`.

## Historischer Stand 381

Stand /381: Die unveränderten festen Fence-Fakten werden jetzt bis in den bestehenden Take-/Originalwriter und als exakte binäre SEI-Fakten ins Archiv geführt. Start erfolgt erst zum geplanten Termin; Quellen-Retirement bleibt ausdrücklich bestätigt. Zeitgrundlage und frühere Nachweise bleiben unten erhalten. [Originalpfad und Binärschema](android-screen-originals.md). Normale Android-UI weiterhin lokale Vorschau.

## Historischer Stand 380


Stand /380: Die festen Fence-Fakten werden jetzt im qualifizierten Verbraucher bis zur NV12-Ausgabe mitgeführt; Bild-Fertigstellung und rohe Image-PTS bleiben getrennt. Siehe [Konvertierung und Screen-Codec-Grenze](android-screen-nv12.md). Die normale Oberfläche bleibt bei lokaler Vorschau. Die folgende Zeitgrundlage und ihre 379-Nachweise bleiben erhalten.

## Historischer Stand 379

Stand13.11.2026, TASK-0155 /379.

Der Android-Screenbesitzer besitzt jetzt einen getrennten internen Pfad für qualifizierte Bild-Fertigstellungszeiten. Er liest die zum konkreten Image gehörende SyncFence vor dem Ebenenzugriff. Deren bestätigte CLOCK_MONOTONIC-Signalzeit wird über einen festen, gepaarten Instant-Anker abgebildet. Rohe Image-Nanosekunden bleiben unverändert und behalten ihre unbekannte Produzentenzeitbasis. Die Fence-Zeit beschreibt fertige Bilddaten, nicht die ursprüngliche Aufnahme-/Darstellungszeit des Bildinhalts.

Android beschreibt [Image.getTimestamp](https://developer.android.com/reference/android/media/Image#getTimestamp()) als produzentenabhängig. [SyncFence.getSignalTime](https://developer.android.com/reference/android/hardware/SyncFence#getSignalTime()) liefert dagegen die Signalzeit in CLOCK_MONOTONIC, entsprechend System.nanoTime. Der neue Adapter nutzt ausschließlich diesen dokumentierten Fertigstellungszeitpunkt für seine getrennten Zeitfakten. Er fragt die zum [konkreten Image gehörende Fence](https://developer.android.com/reference/android/media/Image#getFence()) vor getPlanes ab. Ein fehlender oder nicht bestätigter Signalzeitpunkt wird abgewiesen.

Die geprüfte [AOSP-Implementierung von ImageReader.SurfaceImage.getFence](https://android.googlesource.com/platform/frameworks/base/+/refs/heads/main/media/java/android/media/ImageReader.java#1274) dupliziert den Dateideskriptor; die native Seite behält ihre Fence-Autorität. Der Adapter schließt das erhaltene SyncFence-Objekt separat, bevor er die Image-Ebenen liest.

Ein qualifizierter Verbraucher erhält vollständige Anker-/Beobachtungsdaten, rohe Image- und Fence-Zeit sowie untere Grenze, festen Mittelpunkt und obere Grenze als getrennte Fakten. Der Anker entsteht einmal vor dem ersten qualifizierten Surface-Start und bleibt über Verbraucherwechsel und Vorschaupausen bestehen. Spätere Beobachtungen prüfen die Schnittmenge der Uhrintervalle, ohne die Abbildung neu zu setzen. Budget: höchstens 5 ms pro Messklammer, ein Fence-Warten von höchstens 50 ms und höchstens 1 s Bildalter. Ungültige, offene, zukünftige oder zu alte Fences, Uhrabweichungen und nicht steigende Image-/Fencefolgen beenden den qualifizierten Pfad. Es gibt keine Ersatzzeit aus Callbackankunft oder Image-PTS.

QualifiedLatest hält den bestehenden ersetzbaren Übergabeplatz; QualifiedOrdered beendet die Quelle bei dessen Überlauf. Beide verlangen eine passende Zeitbestätigung für genau die rohe Image-Zeit. Die bestehende Image-Lese-/Schließgrenze, SDK-Besitzerpause, Service-Autorität und tatsächlichen Joins bleiben erhalten. Die duplizierte Fence wird nach einem Versuch geschlossen, bevor Ebenen geliehen werden; der äußere Besitzer schließt das Image auch bei Fehler oder Unwind. Es entstehen keine weitere Bildwarteschlange, Pixelkopie, Worker oder Timer.

Die bisherige lokale Vorschau verwendet weiter acquireLatestImage und 320×180-RGB-Thumbnails bei höchstens fünf Kopierversuchen/s. Sie erzeugt keine Fence-Fakten und erhält durch diesen Adapter keine Sende-/Aufnahmefreigabe. Der qualifizierte Pfad fügt nur kleine Zeitmetadaten zum vorhandenen BGRA-Frame hinzu; die bestehenden Bild- und Speichergrenzen bleiben bestehen. SDK-/GPU-Speicher wird daraus nicht als begrenzt abgeleitet.

55 verschiedene gezielte portable Fälle sind bestätigt, darunter zehn neue; keine ignoriert und keine offenen Fehler. 54 Erfolge stammen aus A2, der korrigierte ältere Hochformatfall aus A3. Dessen bisherige Geometry-Erwartung war seit der gemeinsamen UHD-Geometrieerweiterung376 veraltet: Das unveränderte Windows-Screenprofil lehnt weiterhin dieselben Hochformatmaße als Quality ab. Nur diese genaue Erwartung wurde geändert; alle 1315 alten Namen, Fristen und Ignore-Regeln bleiben erhalten, Inventar1325. Der anfängliche Fehlerlauf bleibt gesichert, erfolgreiche Fälle wurden nicht erneut ausgeführt. A2/A3/A4 haben denselben portablen Produktcode; die spätere iOS-/Windows-unabhängige Android-JNI-Importkorrektur ist im Windows-.d ausgeschlossen.

Die neuen Fälle decken feste Anker und unbekannte rohe Image-PTS, Nanosekunden samt Unsicherheitsintervall, ungültige/offene/alte/zukünftige Fences, falsche Messklammern, Uhrdrift, strenge Folgen, spätere Raumursprünge, den Wechsel zwischen qualifizierten und gewöhnlichen Vorschauen sowie fehlende Belege und geordneten Überlauf mit tatsächlichem Besitzerjoin ab. Die SDK-Ränder und Uhren sind synthetisch.

Normaler Android-ARM64-Build und vollständiges unsigniertes APK sind erfolgreich und unabhängig geprüft: cfg(test) aus, Defaultfeatures, offline/locked, zwei Cargo-Jobs, SDK36/NDK30, MinimumAPI26. 599 native Eingaben mit 6.450.057 Bytes; APK61.245.538 Bytes. Gepackte Rust-/JNI-Bibliotheken sind bytegleich, beide normalen Programmeinstiege definiert, keine Signatur. 20 native Rust-Warnungen und drei bestehende Java-Optionswarnungen. Die API36-Java-Fixture für Image.getFence, SyncFence.await/getSignalTime/close und Duration.ofMillis ist übersetzt; JNI-Deskriptoren geprüft. Weder Fixture noch App, MediaProjection oder reale Fence wurden ausgeführt.

Der erste Unitbuild scheiterte an einem fehlenden expliziten Modulpfad. A2 konnte alle neuen Fälle ausführen; zusätzlich scheiterte der Android-Bibliotheksbuild am neuen Import über die Desktop-Crateroot statt über das Bibliotheksmodul client. Der korrigierte, formatierte A4-Androidstand ist gebaut und geprüft; seine Laufzeitdateien sind in der tatsächlichen .d-Datei enthalten, die Testdateien ausgeschlossen. Beide anfänglichen Fehler sind erhalten.

Die normale Oberfläche bleibt bei der ausdrücklich gestarteten lokalen Vorschau ab API34; sie fordert keine Fence-Qualifizierung an. Liveversand und Screenoriginale bleiben bis zur Quellen-/Encoder-/Raum-/Metadatenanbindung gesperrt. Die neue Zeitbasis muss dort ausdrücklich als Render-Fertigstellungszeit geführt werden; sie belegt keine Korrelation der rohen Image-PTS mit einer gemeinsamen Uhr. Per-Image-RGBA8/sRGB, vollständige deckende Alpha-Prüfung, Bildmaße und Puffergrenzen bleiben erhalten. Eine vorgelagerte HDR-Umsetzung durch Android wird damit nicht ausgeschlossen. Praktische Fence-Verfügbarkeit, Farben, UHD-/Dauerlast, native Mischsitzungen und Release-/Archivabnahme bleiben offen. Web-Handy-/Wärmetests bleiben gemäß759 gestrichen.

Maßgeblich: work/task155-turn379-checkpoint.json, Prüfbericht, Test- und Android-Audit. .env und Cargo.lock bytegleich; bisherige Artefakte erhalten. Keine Installation, Signierung, Veröffentlichung oder Anhänge. Der iPhoneOS-Build behält378-, Mac377-, Windows376- und Simulator371-Herkunft. Alle eigenen Build-/Testprozesse sind beendet; Fortsetzung benötigt keinen flüchtigen Tool-/Browser-/REPL-Zustand.
