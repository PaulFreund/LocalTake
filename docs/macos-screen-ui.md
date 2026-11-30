# Normale macOS-Screensteuerung

Stand 13.11.2026, TASK-0155 /377. Im geöffneten Raum steht neben Live- und Originalwahl jetzt „Auswahl nur für lokale Vorschau öffnen …“. Bildschirm oder Fenster wird im selben vorhandenen Systempicker ausdrücklich gewählt. Die neue Quelle startet ausschließlich lokale Vorschau mit 320×180 und höchstens 5 Bildern/s. Ihre Anzeige schaltet sich nach dem passenden Auswahlabschluss ein. Live bleibt getrennt freizugeben, eine Originalaufnahme braucht weiterhin ihre eigene Ein-Take-Freigabe.

Bei einer reinen Vorschau löscht Pause das Bild und fordert Quellenstopp an; zum erneuten Start ist eine neue Auswahl nötig. Bei aktiver Live-/Originalquelle bleibt Pause auf die Anzeige begrenzt. Neue Live-/Originalwahl leert die Vorschau und verlangt erneutes Einschalten. Originalvorschau ist erst nach Aufnahmevorbereitung verfügbar. Raumwechsel, Unterbrechung und Schließen löschen Bild und ausstehende Vorschauzustimmung. Alte Portkopien bleiben unwiderruflich geschlossen.

Die bestehenden Busy-/Take-/Raum-/Lifecycle-Prüfungen schützen auch die neue Aktion. Ein Wechsel wartet auf die tatsächlichen SDK-/Source-/Codecabschlüsse des Vorgängers. Vorschau nach einer Originalfreigabe erfordert zuerst deren regulären Abschluss beziehungsweise ausdrückliches Beenden; sie übernimmt keine Originalberechtigung. Screenoriginale bleiben SDR720p/1080p/2160p nach Hostwahl.

391 verschiedene gezielte portable Rust-Fälle bestanden, darunter zwölf neue; drei bestehende optierende Fälle bleiben ignoriert. Alle 1295 bisherigen Testnamen sind erhalten, Inventar 1307. Der normale unsignierte Mac-ARM64-Build, die SDK-Fixture und der tatsächlich abgewartete Worker bestehen mit Exit 0. Mindestziel macOS 12.0, SDK 27.2, Fixtureziel 14.0, strikter FFI-Pass und 26 verbleibende Cargo-Warnungen. Windows-/Android-/iPhoneOS-Normalbuilds behalten 376-Herkunft, der Simulator 371-Herkunft. Das sind keine ausgeführten Apple-Callbacks, reale Bildschirmaufnahme oder Last-/Geräteabnahme.

Details und Fortsetzung: [Parität](native-parity.md), work/task155-turn377-checkpoint.json. Kein realer Picker, Capture oder Sensor wurde für diese Prüfung gestartet.

## Historischer Stand 376: Qualitätstexte


Stand 13.11.2026, TASK-0155 /376. Der Slint-Text nennt jetzt korrekt die seit 375 implementierten SDR-Screenoriginale mit 720p, 1080p und 2160p nach Hostwahl. Der zuvor stehengebliebene Hinweis, 2160 sei nicht verfügbar, ist entfernt. Normale Qualitäts-/Freigabe-/Take-Sperren bleiben erhalten. Die gemeinsame Zulassung gedrehter UHD-Kamerabilder erweitert die Mac-Screengeometrie nicht: Captureplan, Encoder und Metadaten bleiben bis 3840×2160 begrenzt.

Der normale Mac-ARM64-Build und die SDK-Prüfung bestehen; die gezielte aktuelle Auswahl mit 220 portablen Erfolgen enthält auch den neuen Geometrie-Abgrenzungsfall. Die 418 Screen-/Codec-Fälle behalten ihre 375-Herkunft. Vorschau aus einer aktiven Quelle ist vorhanden; eigenständige Screenvorschau und reale UHD-/Dauerlastabnahme bleiben offen. Details und Buildherkunft: [Paritätsmatrix](native-parity.md), work/task155-turn376-checkpoint.json.

## Historischer Stand 375: Mac-Screen-UHD


Stand 13.11.2026, TASK-0155 /375. Mac-Bildschirmoriginale können jetzt
SDR3840×2160 bei der gewählten Hostqualität aufnehmen. Die normale Auswahl
behält2160p/30fps/50Mbit; keine stille Herabstufung oder zusätzliche Freigabe.
Captureplan, NV12-Konverter, Screenencoder und Originalmetadaten akzeptieren
dieselbe genaue Geometrie. Farbe, rohe Quellzeit, qualifizierte Uhrintervalle,
Ein-Take-Freigabe, tatsächliche Abschlüsse und ursprüngliche Daten bleiben erhalten.

Drei eng gepackte BGRA-Plätze benötigen bei3840×2160 zusammen99.532.800 Bytes.
Die Prüfung geliehener SDK-Puffer erlaubt16384-Byte-Zeilen und höchstens
35.389.440 Bytes einschließlich Padding; Padding gelangt nicht in Bilddaten.
Der eine NV12-Konverter benötigt höchstens12.441.600 Bytes, der getrennte
Livepool höchstens37.324.800 Bytes. Die Original-Encoderwarteschlange bleibt
auf16MiB begrenzt: Bei2160p passt ein wartendes NV12-Bild hinein; weiterer
Druck beendet die Aufnahme ausdrücklich als Teilbestand. SDK-/Codecinterner
Speicher kommt hinzu. Das sind keine Dauerlast- oder Echtzeitgarantien.

418 gezielte portable Mac-Screen-/Codec-Fälle bestanden, darunter sechs
neue2160p-Fälle für volle gepolsterte Zeilen, exakte Schwarz/Weiß-NV12-Werte,
Uhr-/Farb-/Kopierdaten, drei Rohbildplätze, normale Qualitätswahl,
gesichertes Archiv/Wiederöffnung und16MiB-Druck/Teilbestand. 3 bestehende
optierende Fälle bleiben ignoriert. Vier alte Grenzfälle prüfen jetzt
3842/2162; der frühere2160p-Ablehnungsfall wurde für zugelassene2160p und
erhaltene Busy-/Take-Sperren angepasst. Alle anderen bisherigen Testnamen,
Testkörper, Fristen und Ignore-Regeln sind erhalten. Die zwei anfänglich
fehlgeschlagenen Test-Builds betreffen ausschließlich die neue UI-Fixture; ihre
Korrekturen ändern keine Produktbytes. Keine ausgeführten SDK-Callbacks,
Sensoren oder echte2160p-Videotoolbox-/Dauerlastabnahme werden daraus abgeleitet.

Der normale unsignierte Mac-ARM64-Build, die SDK-Fixture und der abgewartete
Worker bestehen mit Exit0. Unabhängig geprüft: cfg(test) aus, Defaultfeatures,
offline/locked, zwei Jobs, MACOS/min12.0/SDK27.2,26 Warnungen und strikter
FFI-Pass; keine Codesignatur. 584 Eingaben/6.362.041 Bytes des-a1-Stands.
Die danach korrigierte neue UI-Testdatei ist laut tatsächlicher.d-Datei im
normalen Mac-Programm ausgeschlossen; der gesamte Produktcode bleibt exakt.
27 Text-/Metadatennachweise lokal gesichert; Programm bleibtPRIDE. Kein
App-/Sensor-/Dialog-/Simulatorstart, keine Installation oder Veröffentlichung.
.env und Cargo.lock erhalten. Maßgeblich: work/task155-turn375-checkpoint.json.

Gesamtauftrag weiter Todo. Für Mac bleiben eigenständige Screenvorschau,
echte2160p-/Medien-/Mischsitzungsabnahme und Release-/Archivnachweis offen;
außerdem automatische iOS-Orientierung/2160p-Hochformat und Android-Screen-
Zeit-/Farbverträge. Die iOS-Pakete und zehn Builderfälle behalten371-Herkunft,
die150 bisherigen Rust-Erfolge365-Herkunft. Der Nutzer testet native Apps bei
Bereitschaft; Web-Handy-/Wärmetests bleiben gestrichen. Alle eigenen Prozesse
sind beendet; Fortsetzung benötigt keinen flüchtigen Tool-/Browser-/REPL-Zustand.

## Historischer Stand362: Vorschau aus aktiver Quelle

Stand 12.11.2026, TASK-0155 / 362. Die normale Mac-Bildschirmsteuerung361
hat jetzt eine ausdrücklich einschaltbare lokale Vorschau aus der bereits
aktiven Live- oder Originalquelle. Sie startet keinen weiteren Capture,
Encoder oder Worker. Der vorhandene Main-Pump liest den einen ersetzbaren
Übergabeslot; kein zusätzlicher Timer. Höchstens320×180RGB-Pixel und höchstens
alle200ms eine neue Kopie, auf dem bestehenden Sourceworker. Die Vorschau
liest die bereits vollständig geprüften sRGB-BGRA-Pixel derselben Acquisition;
keine NV12-Rückwandlung, keine SDK-/Originalframe-Lease in der Oberfläche.
Zeitstempel, gehaltene Originalintervalle und persistierte Originale bleiben
unverändert. Vorschaukonkurrenz verwirft nur das Vorschaubild.

Pause leert Bild und Übergabe, ohne Live oder Original zu stoppen. Neue Wahl,
Raum-/Lifecyclewechsel und Abschluss leeren die Anzeige; eine neue Quelle
braucht erneutes Einschalten. Alte Portkopien können nach Quellende nicht
reaktiviert werden. Originalvorschau ist erst mit tatsächlich vorbereiteter
Aufnahmequelle verfügbar. Eine eigenständige lokale Auswahl ohne Live-/
Originalquelle gibt es weiterhin nicht. Reservierung öffnet keine Quelle;
Raum-/Ein-Take-Freigaben und tatsächliche Main-/SDK-/Worker-Joins bleiben361.
Screenoriginale:SDR720p/1080p;2160p wird weiterhin ausdrücklich abgewiesen.
Live-only:640×360/15fps/750kbit; paralleles Live nutzt das Originalprofil.

455 verschiedene gezielte portable Fälle bestanden, darunter zehn neue
Vorschau-/RGB-/Budget-/Widerrufs-/Originalabschlussfälle. Zehn bestehende
optierende Fälle übersprungen, alle1260 vorherigen Testnamen erhalten,
Inventar1270. Die drei ergänzten alten Testdateien haben ausschließlich neue
Moduldeklarationen erhalten; alte Testkörper, Assertions, Fristen und
Ignorierungen sind gegenüber den gesicherten361-Dateien exakt erhalten.
Der leere fixture-only-Recorderfilter zählt nicht als Testpass.

Normale Windows-x64-, Mac-arm64- und Android-ARM64-Builds samt Java/JNI und
unsigniertem APK enden mit tatsächlichem Exit0 auf demselben Stand362-a2:
Debug, cfg(test) aus, keine Probe-Features, offline/locked, zwei Jobs.
Mac-Cargo und tatsächlich abgewarteter Worker0;571 exakte Eingaben/
6.284.775 Bytes, MACOS/min12.0/SDK27.2. 27 Warnungen einschließlich
CFGetTypeID const/mut bleiben; kein strikter FFI-Pass.19 Originalberichte/-logs
lokal gesichert, Programme separat gepinnt, kein Mac-Programm übertragen.
Kein sichtbarer App-, Sensor-, Dialog-, Installations- oder Veröffentlichungslauf.
.env/Cargo.lock erhalten, .env nicht übertragen. Alle eigenen Prozesse beendet.

A1 scheiterte im neuen UI-Test an Slints unterschiedlichen Größen-Typen.
A2 vergleicht dieselben erwarteten320×180 als Breite/Höhe. Nur die neue
Testdatei änderte sich; Produktcode und alte Tests sind zwischen-a1/-a2 exakt.
Der negative Compilerbeleg bleibt erhalten. Maßgeblich:
work/task155-turn362-checkpoint.json; vorheriger Kontrollstand361 separat.

Android-Screen-Live/-Originale bleiben mangels qualifizierter Zeitbasis und
Originalfarbprovenienz gesperrt. Die erneute Prüfung des
[Image-Vertrags](https://developer.android.com/reference/android/media/Image#getTimestamp())
ändert diese Zulassungsgrenze nicht. Weiter offen:iOS-Portrait und aktueller
iOS-Zielbuild, Mac2160p/eigenständige Vorschau sowie vollständige Geräte-/
Medien-/Mischsitzungsparität. Der letzte iOS-Nachweis behält322/325-Herkunft.
Der Nutzer prüft native Apps bei Bereitschaft; Web-Handy-/Wärmetests aus759
bleiben gestrichen. Kein neuer Web-Release, Gesamtauftrag weiter in Arbeit.

Der Ausnahmeabschluss bedient weiterhin Apples Default-RunLoop und die
bestehenden Slint-Timer. Rückgabecodes ersetzen keinen tatsächlich beobachteten
Besitzer-/Threadabschluss. Die vorherigen Steuerungsnachweise stehen separat
in work/task155-turn361-checkpoint.json.

## Historischer privater Slint-Adapter229


Stand: TASK-0155, Fortsetzung 229. Der private Adapter verbindet die vorhandenen Screen-Befehle und Statusfelder mit dem [Slint-Dienst](macos-screen-pump.md). Der normale Einstieg ruft die Bindung nicht auf; die normale Bildschirmgruppe bleibt gesperrt.

## Befehle und Status

Auswahlart, Plan, Settings und Zeitursprung werden ausdrücklich übergeben. Die vorhandene Request-Prüfung wird wiederverwendet; ungültige oder aktive Profiländerung wird abgewiesen, ohne das bisherige Profil zu verändern. Auswahl/Abbruch verwenden den vorhandenen Controller. Keine heimliche Qualitätsänderung oder Änderung der Live-Freigabe.

Das reine Rust-Modell unterscheidet wartende Auswahl, Picker, Vorbereitung, Capture, kodierte Live-Ausgabe, Closing, Retained und Ende. Lokaler Befehlsfehler, Source-/Encoderfehler und Live-Kernfehler bleiben sichtbar. Kodierte Pakete belegen keine Peer-Quittung. Capture und Live-Ausgabe werden weder als lokale Vorschau noch als aufnahmebereite Originalspur angezeigt; Vorschau, Bild und Originalfreigabe bleiben aus.

Pump meldet Snapshots über genau ein ablösbares UUID-Abonnement. Eine alte Abmeldung entfernt kein neues Abonnement. Alle Controller-/Listener-/Snapshot-Ausleihen und Timerentscheidungen sind vor dem Callback beendet. So behält eine reentrante Anforderung ihren eigenen Wake; reentrantes Schließen bleibt zulässig. Adapter und Komponenten-Callbacks halten einander nur schwach. Es entsteht kein zusätzlicher Leerlauftimer. Kernänderungen verwenden eine ausdrückliche Benachrichtigung.

## Abschlussbarriere

Der Adapter fordert den bestehenden Raumabschluss und Pump-Shutdown an. Abschlussbereit verlangt gemeinsam: ausdrückliches Schließen, Pump ohne bekannte Arbeit, tatsächlich angehängten und gejointen Raumworker, vorhandene Selection-Freigabe und einen obligatorischen externen Freigabenachweis. Dieser letzte Nachweis muss vom Besitzer tatsächlicher Konstruktor-Rückabwicklung beziehungsweise anderer Besitzer kommen; er ist noch nicht mit realen Mac-Besitzern verbunden. Ein beendeter Bildschirmdienst genügt deshalb weiterhin nicht als globaler SDK-Nachweis.

Adapter führt weder SessionClose.poll noch Join, Hide oder Quit aus. Der vorhandene Aufrufer muss den Raumabschluss und den Slint-Loop weiter bedienen. Raum-/Freigabefehler bleiben in Evidence erhalten. Abschlussbereit beschreibt freigegebene Ressourcen und behauptet keinen erfolgreichen Raumlauf.

## Geprüfter Stand

238 ausgewählte Rustfälle bestanden, keine ignoriert: 173 Screen- und 65 Encoderfälle, 16 neue plus alle 222 bisherigen. 792 Unitfälle inventarisiert, keine volle Suite. Neue Fälle prüfen Profil und Freigabe, getrennte Status, beide Fehler, Retained, blockierten Destruktor, schwache Befehle, ersetzte Abonnements, reentrante Wakes/Shutdown sowie Raum-Attachment, tatsächlichen Worker-Join, Selection-Freigabe und externen Nachweis.

Die vorhandenen Kopflose-Slint-/synthetischen SDK-/Pool-/Uhr-Fixtures und tatsächlichen Rustworker/Joiner bleiben im Einsatz. Jeder neue Fall prüft null Fenstererzeugung. Die vorhandenen generierten StudioWindow-Setter und Callback-Signaturen werden kompiliert; render/bind wurde mit keiner tatsächlichen Komponente ausgeführt. Kein reales Display, Apple-SDK, Decoder oder Peer wurde geprüft.

A1: drei Cargo-Befehle und ganzer Wrapper erfolgreich. Tatsächliches Unitbinary (70383616 Bytes) lokal erhalten. Windows-Normalbuild fresh:false; tatsächliches neues Binary lokal gesichert, nicht gestartet. Warnungsüberschriften 12/12/3 unverändert. Neun Abschlussprüfungen sowie Dokumentformat/Indexpräfixe bestanden; danach kein wiederholter oder breiterer Cargo-Lauf.

Vor A1 wurden 847 Eingaben eingefroren; danach keine Quelländerung. Fünf frühere Dateien geändert: zwei Moduldeklarationen, Sichtbarkeit der vorhandenen Validierung, Verfügbarkeit des vorhandenen SessionClose-Moduls für Mac und Pump-Benachrichtigung. Drei Dateien neu, übrige 839 exakt. Frühere Testkörper und tatsächliche SDK-/Source-/Session-/Codec-/Uhr-/Farb-/SPS-/Kernlogik, Abhängigkeiten, ganzer Cargo.lock, geschützte Dateien und alle historischen Belege bleiben erhalten. Kein Android-Neubau; bisheriges tatsächliches ARM-Binary erhalten.

Ein zu früher Build-Wrapper wurde vor jedem Cargo-Aufruf wegen noch laufendem Eingabeabgleich abgewiesen; kein Artefakt entstand. Danach wurde dessen explizites Ende abgewartet. Dieser Helferfehler und zwei lokale Lesefehler sind festgehalten; keine Compiler-, Laufzeit- oder Patchfehler. Frühere Fehlerstände bleiben erhalten.

## Offene Arbeit

Den obligatorischen externen Abschlussnachweis mit einer schmalen Beobachtung der vorhandenen nativen Konstruktor-/Retirement-Besitzer verbinden. Vorhandene Shared-/Retirement- und Selection-Lebenszeiten wiederverwenden, fehlgeschlagene Vorbereitung und späte SDK-Freigabe als offen erhalten; keine zweite Capture-/Shutdown-Steuerung. Fehlende oder zerstörte Belege dürfen kein quiescent ergeben. Kopflose Fälle prüfen, normale Mac-UI weiter gesperrt halten. Bei Antwort #264 zuerst das vorhandene Mac-Prüfskript und reale Buildfehler bearbeiten.

Reale Mac-Kompilierung und SDK-/ABI-/Link-/MainThread-/Picker-/SCK-/VT-/SPS-/Dekodier-/Farb-/Transportabnahme fehlen. Die Fragen #261 und #264 sind weiter offen; echte Ordner-/Pixel-Thermik, iOS, Mischsitzungen und übrige Parität bleiben unvollständig. Gesamtauftrag Todo, noch nicht abnahmereif.

Primärquelle: [Slint 1.18.1 Weak](https://docs.rs/slint/1.18.1/slint/struct.Weak.html). Lokale Belege: work/task155-macos-screen-ui-verification.json, build-results.json, research.json und source-snapshot-a1.json. Keine Anhänge.
