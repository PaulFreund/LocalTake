# iOS-Kameraauswahl, Livebild und Originale

Stand 13.11.2026, TASK-0155 /378. Die normale iOS-Kameraauswahl bietet jetzt „Ausrichtung bei Kamerawahl automatisch übernehmen“. Nur die ausdrückliche Wahl einer aufgelisteten Kamera liest deren RotationCoordinator-Winkel. 0°, 90°, 180° und 270° werden exakt übernommen; unbekannte oder nicht passende Winkel führen zu einer verständlichen Ablehnung ohne Ersatzwahl. Die Auswahl bleibt für den Raum fest. Für eine neue Lage den Raum trennen und die Kamera erneut bestätigen; keine laufende Aufnahme ändert still ihre Geometrie. Manuelle 0°-/90°-Wahl bleibt verfügbar.

Livebild und Originale verwenden dieselbe feste Ausrichtung, exakte Ausgangsmaße und ungespiegelte Pixel. Originalmetadaten unterscheiden alle vier Winkel ausdrücklich; gleiche Bildmaße allein reichen für 0°/180° oder 90°/270° nicht. Ein Originalworker mit dem anderen Winkel wird vor SDK-Erzeugung abgewiesen. 720p/1080p/2160p, Uhrfakten, Bitraten und Speichergrenzen bleiben erhalten. Der vorhandene AVFoundation-DataOutput dreht die Pixel; kein zusätzlicher Rust-Rotationspuffer, Worker, Timer oder KVO-Beobachter. Der kurzlebige Coordinator wird vor Rückkehr aus der Kamerawahl freigegeben. Checkbox, Status und Liste allein erzeugen ihn nicht.

148 verschiedene gezielte portable Rust-Fälle bestanden, darunter acht neue; zehn bestehende optierende Fälle bleiben ignoriert. Alle 1307 bisherigen Testnamen sind erhalten, Inventar 1315. Der normale unsignierte iPhoneOS-ARM64-Xcode-App-Build, Cargo, der tatsächlich abgewartete Worker und die unabhängige Paketprüfung enden mit Exit 0. Mindestziel iOS 17.0, SDK 27.2, cfg(test) aus, Defaultfeatures, offline/locked, zwei Jobs und strikter FFI-Pass. Die neue Objective-C-SDK-Fixture besteht gegen arm64/iOS 17 mit -Werror. 595 bytegenaue native Eingaben, 6.427.775 Bytes; das vollständige Paket enthält drei Dateien mit insgesamt 146.182.467 Bytes. 75 Cargo-Warnungen bleiben, davon drei neue SDK-Methodennamen, sowie der bestehende generische Xcode-Zielplatzhalterhinweis. Die drei früher behobenen Paketwarnungen bleiben aus.

Bedienung, SDK-Bezug und Grenzen: [iOS-Kameraausrichtung](ios-camera-orientation.md). Der Gesamtauftrag bleibt Todo. Offen bleiben Android-Screen-Zeit-/Farbverträge, vollständige native Medien-/Mischsitzungsparität und praktische Kamera-/Lage-/UHD-/Dauerlast-/Geräte- sowie Release-/Archivabnahme. Die automatische Auswahl ist keine kontinuierliche Drehung innerhalb eines Raums. Der Nutzer prüft native Apps bei Bereitschaft; gestrichene Web-Handy-/Wärmetests bleiben gestrichen. Mac-Normalbuild und eigenständige Screenvorschau behalten 377-Herkunft, Windows/Android 376, Simulator 371. Die portablen SDK-/AVC-Ränder sind synthetisch; keine App, Kamera, Bewegungsabfrage oder sichtbares Fenster wurde bei dieser Prüfung gestartet.

Maßgeblich: work/task155-turn378-checkpoint.json, Prüfbericht und Originalindex. 52 exakte Text-/Metadatennachweise lokal gesichert; Programme bleiben auf PRIDE. .env und Cargo.lock bytegleich, .env nicht übertragen. Keine Installation, Signierung, Veröffentlichung oder Anhänge. Alle eigenen Buildprozesse und die an den jeweiligen Supervisor gebundenen temporären Wachhalter sind beendet.

## Historischer Stand 365: feste Kameradrehung

Stand 12.11.2026, TASK-0155 /365. Die normale iOS-Kamerawahl bietet jetzt
ein festes Hochformat vor der Raumöffnung: 90° nach rechts, ungespiegelt.
720p ergibt720×1280,1080p ergibt1080×1920; Bildrate und Bitrate bleiben
unverändert. Sensorformat, ausgegebene Pixelmaße, Livequelle, Encoder und
Originalmetadaten sind zusammen gebunden. Kein späterer Anzeigetransform,
kein zusätzlicher Rust-Rotationspuffer, Worker oder Timer.

Ein Formatwechsel verwirft die bisherige Kameraliste und ihre alten Kopien;
Kamera und Livefreigabe müssen erneut ausdrücklich gewählt werden.
Während eines gebundenen oder noch schließenden Raums bleibt die Wahl fest,
auch bei bereits freier UI-Anzeige: Die tatsächliche Choices-Sperre wird geprüft.
SDK-Winkel und Spiegelung werden vor/nach Bildkopie kontrolliert;
abweichende Verbindungen oder Pixelmaße werden abgewiesen. Keine automatische
Geräte-/Schwerkraftdrehung oder Spiegelung.2160p-Hochformat bleibt gesperrt,
weil3840 Pixel Höhe außerhalb des bisherigen Encoderbudgets liegen;
keine Herabstufung auf eine andere Qualität. Die Oberfläche nennt diese Grenze
und fordert zur Kontrolle der Bildlage in der Vorschau auf.

150 verschiedene gezielte portable Fälle bestätigt, neun neue; keine ignoriert.
Alle1274 bisherigen Namen erhalten, Inventar1283.149 Erfolge stammen aus A2,
der korrigierte neue Archivfall aus A3. Produktcode und alle anderen Testquellen
sind A2/A3 bytegleich. Der erste A3-Lauf des korrigierten Falls besteht;
bereits bestandene Fälle wurden dafür nicht wiederholt. Der erhaltene A2-Fehler
betraf einen neuen Vergleich von rohen f64-Bits mit JSON-gelesenen Uhrwerten.
A3 vergleicht weiterhin die ganze Spur nach demselben JSON-Roundtrip.
Keine Produkt-/Uhr-/Fristen-/Ignore-Änderung dafür; alte Testkörper unverändert.
Synthetische SDK-/AVC-Ränder prüfen Besitz, Geometrie, Metadaten und gespeicherte
Wiederöffnung; der AVC-Stub ist kein dekodierbarer Videonachweis.

Normale Debugbuilds365-a3 für Windows x64, macOS arm64, Android ARM64 samt
Java/JNI/unsigniertem APK und iPhoneOS arm64 enden tatsächlich0.
cfg(test) aus, Defaultfeatures, offline/locked, zwei Jobs; Apple-Worker0.
Beide Apple-Builds verwenden578 bytegenaue Eingaben/6.338.735 Bytes.
Mac:min12.0/SDK27.2,27 Warnungen inklusive CFGetTypeID const/mut;
kein strikter Mac-FFI-Pass. iOS:min17.0/SDK27.2,72 Warnungen,
-Dclashing_extern_declarations bestanden, keine encoded Rustflags.
Die einzelne ARM64-Scheibe im unsignierten lipo-Produkt ist bytegleich zum
Cargo-Executable. Die neuen iOS-Quellen sind im Depfile enthalten,
die neuen Testdateien ausgeschlossen.45 Apple-Textoriginale zusätzlich lokal;
Programme bleiben auf PRIDE. Die vorübergehende PRIDE-Verbindungsstörung
hatte keine ausgeführte A1-Übertragung; nur der aktuelle A3-Stand wurde gebaut.

Maßgeblich: work/task155-turn365-checkpoint.json. .env/Cargo.lock erhalten,
.env nicht übertragen. Keine Installation, separate Signierung, Veröffentlichung
oder App-/Sensor-/Simulator-/Geräteabnahme. Das iOS-Executable ist kein geprüftes
Xcode-App-Paket. Gesamtauftrag weiter in Arbeit. Nächster Schritt ist der
iOS-App-Paketweg mit der vorhandenen Toolchain. Automatische Orientierung,
2160p-Hochformat, Mac2160p/eigenständige Screenvorschau, Android-Screen-Zeit-/
Farbverträge und vollständige native Medien-/Mischsitzungsparität bleiben offen.
Der Nutzer prüft native Apps bei Bereitschaft; die in759 gestrichenen Web-Handy-/
Wärmetests bleiben gestrichen.

## Nachweis364 vor der festen Kameradrehung

Stand 12.11.2026,TASK-0155 /364. Die normale Raum-/Formularoberfläche passt
ihre Anordnung an schmale Scrollflächen an. Unter520 logischen Pixeln stehen
die fünf Raumaktionen untereinander, mindestens44 Pixel hoch. Feldinstanzen
für Raumname, Einladung und Chat bleiben beim Wechsel erhalten. Kein weiterer
Medienbesitzer, Timer oder automatischer Start; bestehende Freigaben unverändert.
79 portable Fälle bestehen, davon vier neue tatsächliche Slint-Eingabefälle.
Diese Softwarefenster auf Windows sind keine iOS-Laufzeitabnahme.

Der normale iPhoneOS-arm64-Debugbuild364-a4 enthält diese UI und endet mit
Cargo-/Skript-/Worker0:575 bytegenaue Eingaben/6.312.601 Bytes, cfg(test) aus,
Defaultfeatures, offline/locked, zwei Jobs,min17.0/SDK27.2,72 Warnungen.
-Dclashing_extern_declarations besteht ohne encoded Rustflags. Die einzelne
ARM64-Scheibe im unsignierten lipo-Produkt ist bytegleich zum Cargo-Executable.
Der Belegworker erkennt diesen Container jetzt korrekt.26 iOS-Textoriginale
lokal gesichert; Programme bleiben auf PRIDE. Kein Xcode-App-Paket oder
Simulator-/Geräte-/App-/Sensorlauf. Beleg:work/task155-turn364-checkpoint.json.

Die Kamera selbst ist unverändert Rotation0 und ungespiegelt. Die neue
Hochformatbedienung dreht keine Kameraoriginale. Apple unterscheidet
[physisch gedrehte DataOutput-Puffer](https://developer.apple.com/documentation/avfoundation/avcaptureconnection/videorotationangle)
von einem Anzeigetransform und liefert
[kamerabezogene Winkel](https://developer.apple.com/documentation/avfoundation/supporting-device-rotation-in-your-camera-app).
Aus diesen API-Regeln und den festen Originalformaten folgt für LocalTake:
Den Winkel vor Start an Ausgabegeometrie, Encoder und Metadaten binden.
Das bleibt der nächste Schritt; keine stillen Formatwechsel
in einer vorbereiteten oder laufenden Originalspur.

## Nachweis363 vor der Hochformatanpassung

Aktueller Stand 12.11.2026,TASK-0155 /363: Normales iOS-main bindet die
ausdrückliche Kameraauswahl an die vorhandenen Live-/Originalraumfactories322.
Die unveränderten aktuellen Produktquellen362 sind auf PRIDE jetzt für normales
iPhoneOS-arm64-Debug kompiliert und unsigniert gelinkt: Cargo/Buildskript0,
573 exakte Eingaben,min17.0/SDK27.2,72 Warnungen. Die strenge Prüfung
-Dclashing_extern_declarations besteht ohne überlagernde encoded Rustflags.
Der Belegworker endet1 wegen falscher Thin-Mach-O-Annahme für lipo; unabhängige
Artefaktprüfung bestätigt die bytegleiche einzelne ARM64-Scheibe und IOS-Ziel
ohne Signatur-Loadcommand. Originalfehler bleibt erhalten, kein Neubuild.
26 Textoriginale lokal; alle eigenen Build-/Hilfsprozesse beendet. Beleg:
work/task155-turn363-checkpoint.json. Keine Kameraimplementierung geändert363:
Rotation weiterhin0, Spiegelung aus; Portraitanpassung bleibt offen.
Kein Xcode-App-Paket oder iPhone-/Simulator-/Sensorlauf. Reale UI-/Geräte-/
Medien-/Mischsitzungsabnahme fehlt. Frühere Tests und Zielbefunde322/325
behalten ihre Herkunft; TASK-0175 bleibt Done/archiviert.

## Historischer privater Einstieg272/274

Der private Live-Source-Einstieg aus Fortsetzung272 hat seit Fortsetzung274 eine separat bindbare Kameraauswahl mit einmaliger Raumfreigabe. Normales iOS-main bleibt Metadaten-only; normale Kamerafactories, Raumaufnahme und VideoToolbox-Encoder sind noch nicht freigeschaltet. Ein Windows-Testlauf ist keine Apple-SDK-/Rust-/Link-/Geräteabnahme.

## Auswahl und Lebensdauer

Camera::selected erhält eine ausdrücklich gewählte UID und den vorhandenen Lifecycle. Konstruktion erzeugt nur Rust-Zustand; kein SDK-Aufruf, Inventar, Standardgerät oder Berechtigungsdialog. Die Wahl lebt ausschließlich im Prozess. Drop oder revoke entwertet alle alten Factorykopien. Auch ein kurzer Suspend/Resume-Zyklus entwertet die ursprüngliche Lifecycle-Generation dauerhaft. Eine spätere Wahl derselben UID hat einen eigenen Token.

Der private Live-Einstieg verwendet den bestehenden Apple-Kamera-Owner und Source/Control-Adapter. Genau ein Prozessplatz, drei begrenzte NV12-Puffer, spätes Bild verwerfen statt SDK-Rückstau. Vorbereitung startet keine Session. Erst der vorhandene ausdrückliche Source-Start ruft startRunning auf dem Owner auf. Auswahl/Lifecycle werden vor und nach Vorbereitung, Prüfung und Start kontrolliert. Der Callback prüft die Freigabe vor und nach dem Kopieren; widerrufene Bytes erreichen keinen Beobachter. Stop und Delegate-Drain bleiben auch nach Widerruf verpflichtend. Erst bestätigter Stop und Queue-Drain plus tatsächlicher Threadjoin geben den Platz frei; unbestätigtes Ende bleibt quarantänisiert.

## iOS-SDK-Regeln

Vor DeviceInput müssen NSCameraUsageDescription und bereits erteilte Video-Berechtigung vorliegen. Der Adapter fragt nie aktiv um Erlaubnis, liest keinen Mikrofonstatus und ersetzt keine UID. Ein Gerät muss genau passen, verbunden sein, Video unterstützen und Audio als Medientyp ausschließen. Exaktes direktes NV12-Format, Auflösung und rationale Bildrate bleiben gesperrt und werden erneut geprüft.

Die Session verwendet die gemeinsame AVAudioSession, schaltet deren automatische Konfiguration vor DeviceInput ab und bindet InputPriority. Sie ruft weder eine Audio-Session-API auf noch wählt sie Kategorie, Eingang oder Route. Apple dokumentiert, dass [automatische Konfiguration](https://developer.apple.com/documentation/avfoundation/avcapturesession/automaticallyconfiguresapplicationaudiosession) die bestehende Audioeinstellung verändern kann und nicht zurücksetzt. Eine [private Audiosession](https://developer.apple.com/documentation/avfoundation/avcapturesession/usesapplicationaudiosession) kann die eigene Wiedergabe unterbrechen; usesApplicationAudioSession=false wird deshalb nicht verwendet. Die bestehenden expliziten Audio-/Duplex-/Empfangsbesitzer bleiben zuständig.

Die genaue Videoverbindung wird vor Start gebunden: Seit365 gilt die ausdrücklich gewählte Rotation0 oder90, automatische Spiegelung aus, Bild ungespiegelt. Bei90 wird das exakt passende Landschafts-Sensorformat gewählt; die gelieferten NV12-Puffer müssen die vertauschten Ausgangsmaße besitzen. Geänderte Winkel, Spiegelung, Verbindung oder Bildmaße beenden die Quelle. Apple beschreibt [physisch gedrehte DataOutput-Pixel und deren Kosten pro Bild](https://developer.apple.com/documentation/avfoundation/avcaptureconnection/videorotationangle). Daraus folgt hier die feste Konfiguration vor Start und das Auslassen eines weiteren Anzeige-/Muxtransforms. LocalTake verwendet in diesem Schritt eine manuelle90°-Wahl, keinen RotationCoordinator und keine automatische Schwerkraft-/Geräteanpassung.

Die vorhandene Korrelation zwischen Session-synchronizationClock und Hostclock bleibt rational und prüft die unveränderte Uhridentität. Auf iOS17 wird kein veralteter Mac-Fallback benötigt; eine fehlende Synchronisationsuhr ist ein Fehler. Bilder behalten ihre eigenen Farbtags; unbekannte oder abweichende Metadaten werden nicht als BT.709 umetikettiert. Live-Übergabe akzeptiert nur den bereits unterstützten BT.709-Pfad. CoreFoundation-Referenzen werden direkt über CFRetained gehalten; die Kamera benötigt dazu keinen VideoToolbox-Encoder.

## Prüfung und offene Anbindung

Zehn portable Fälle prüfen inerte und ungültige Wahl, alte Factorykopien, kurze Scene-Zyklen, Widerruf während einer Bildkopie, Berechtigungsverlust, tatsächliches Stop-/Drain-Warten, Quarantäne und die explizite Audio-Sessionpolitik. Tatsächliche Rust-Source-/Ownerthreads, Callback-Puffer und Beobachter werden mit synthetischer Registrierung ausgeführt. Bestehende Mac-Clock-/Farb-/Frame-/Live-/Originaltests bleiben Regressionen. Keine echte Kamera oder AVAudioSession wird dabei geöffnet.

tests/ios-camera-source/abi.m spiegelt die verwendeten iOS-Selektoren, Typgrößen, NV12-/Berechtigungskonstanten und CoreMedia-/CoreVideo-Aufrufe als reinen SDK-Compilecheck. scripts/native-ios-build.bash --check führt ihn neben dem bisherigen Lifecycle-ABI-Vertrag mit dem ausgewählten echten SDK aus. Ausführen, Linken, Signing und Gerätetest sind getrennte Schritte.

Vor normaler Produktanbindung fehlen aktuelle Apple-Rust-/App-Linkbefunde, durchgängige VideoToolbox-/Originalspur-Anbindung, Orientierungsdarstellung und reale gemischte Sitzungs-/Lifecycle-/Geräteabnahme. Der private Live-Einstieg ist ein implementierter Adapter und keine bereits verfügbare normale iOS-Kamerafunktion. Die tatsächlichen SDK-/Fixture-Befunde sind unten getrennt beschrieben.

## Fortsetzung273: private Freigabe, Kameraliste und Auswahl

ios_camera ergänzt eine separat bindbare Kandidaten-UI. Normales main ruft sie noch nicht auf. Binden liest keinen SDK-Status und fragt keine Erlaubnis an. Nur ein ausdrücklicher Klick darf die Kamera-Systemfrage für AVMediaTypeVideo auslösen; der vorhandene iOS-Medienbroker serialisiert sie mit Mikrofonfragen. Schließen oder Drop der UI gibt einen noch vom OS besessenen Frageplatz nicht frei. Erst die tatsächliche Antwort beendet ihn. Die Callback-BOOL ersetzt keine Freigabe; ein Rückruf plant höchstens eine erneute aktuelle Statuslesung auf dem zugehörigen UI-Thread. Alte Rückrufe berühren keine geschlossene oder spätere UI. Apple verlangt die [Rückkehr zum MainActor für UI-Updates](https://developer.apple.com/documentation/avfoundation/avcapturedevice/requestaccess%28for%3Acompletionhandler%3A%29).

Die Kamerapolitik verlangt dieselbe tatsächliche App-/Executable-Zuordnung wie die bestehende Audiofreigabe, einen gültigen NSCameraUsageDescription-Text und genau Authorized für Video. Restricted, Denied, unbekannte Werte, fehlende Zwecke oder falsche Bundles erlauben weder Frage noch Inventar. Keine Mikrofonstatuslesung oder Audio-Session-API gehört zum Kamerabackend.

Eine ausdrückliche Abfrage liest einmalig DiscoverySession-Geräte mit begrenzten Arrays und strikt dekodierten UTF16-Feldern. Erfasst werden physische Weitwinkel-, Ultraweitwinkel-, Tele-, TrueDepth- und externe Kameratypen; keine implizite Defaultwahl. Discovery-Typen begrenzen die Liste, wie Apple im [Geräteauswahlvertrag](https://developer.apple.com/documentation/avfoundation/choosing-a-capture-device) beschreibt. Verbundenes Video ohne Audio-Medientyp wird vor und nach Metadatenlesung verlangt. Keine DeviceInput-/CaptureSession-Erzeugung, Formatverriegelung, Beobachter oder Pollingtimer. Ein Listeneintrag bestätigt noch kein nutzbares NV12-Format.

Nur die aktuelle eindeutige Liste kann über den privaten ausdrücklichen select-Einstieg eine Kamera liefern. UID, Label, Listenfreigabe und Lifecycle-Generation bleiben flüchtig. Abfrage, erneute Abfrage, Berechtigungsverlust, kurzer Scene-Zyklus, Schließen oder Drop entwerten vorher ausgegebene Wahlen samt Factorykopien. Derselbe UID-Text aus einer späteren Liste reaktiviert sie nicht. Der Live-Sourceadapter prüft die zusätzliche Listenfreigabe zusammen mit seinem vorhandenen Wahltoken vor/nach Owner- und Callback-Arbeit; Stop/Drain/Join bleiben verpflichtend. Die sichtbare Raumquellenwahl ist weiterhin gesperrt. Die Kandidaten-UI zeigt nur Freigabe und Metadaten; die noch fehlende Raum-/Originalanbindung wird nicht als verfügbar dargestellt.

Portable Software-Slint-Fälle prüfen reale Properties/Callbacks, einen synthetischen Main-Dispatcher und Hintergrundantworten sowie den gemeinsamen Medienbroker. Ein zusätzlicher tatsächlicher Source-/Ownerfall widerruft die Inventarfreigabe nach Vorbereitung und prüft verweigerten Start, bestätigten Stop/Drain/Join und alte Factorykopien. SDK-/Sensor- und Raumabnahme sind daraus nicht abgeleitet. Der vorhandene SDK-Compilevertrag enthält nun auch Kamera-Frageblock, Autorisierungswerte und Discovery-Selektoren/-Konstanten. Aktuelle Apple-Ausführung bleibt ein eigener Nachweis.

## Fortsetzung274: Kameraauswahl und einmalige Raumfreigabe

Der getrennte bind_sources-Einstieg verbindet die private Kamera-UI mit dem vorhandenen Auswahlbesitzer. Binden ist rein Rust und erhält vorhandene Mikrofon-/Empfangsfreigaben. Erst eine ausdrücklich geprüfte aktuelle Liste erlaubt Hinzufügen oder Ersetzen genau einer Kamera. Geräte-UIDs bleiben im Prozess; Raum-/Originalmetadaten verwenden das bestehende generische Kameralabel. Jede neue oder bestätigte Wahl verlangt eine neue Live-Entscheidung. Ersetzen während einer gebundenen Sitzung bleibt gesperrt; eine Mikrofonzeile kann nicht als Kamera ersetzt werden.

Vor freeze sind sämtliche Kamera-Specs nicht verfügbar. Freeze bindet eine aktuelle Wahl genau einmal an einen unveränderlichen Raumtoken, ohne SDK-Aufruf. Raumende widerruft alle daraus kopierten Livefactories, bevor die Auswahl entsperrt wird. Eine spätere Sitzung oder dieselbe UID kann diese alten Factories nicht erneuern. Für den nächsten Raum muss die Kamera erneut ausdrücklich gewählt werden. Veraltete Zeilen und Live-Verfügbarkeit zeigen denselben Status; eine widerrufene aktive Kamera kann stumm geschaltet, aber nicht erneut eingeschaltet werden. SDK-Statuslesungen und reentrantes Schließen laufen außerhalb des gemeinsamen Auswahlmutex.

Der bestehende Kamera-Owner kontrolliert zusätzlich den Raumtoken vor und nach Vorbereitung, Start und Bildkopie. Raumende während einer Kopie verwirft deren Bytes. Widerruf ersetzt keine Rücknahme: derselbe Prozessplatz bleibt bis zum tatsächlichen Stop, Delegate-Drain und Source-Threadjoin besetzt; ein neues Raumticket umgeht diese Grenze nicht. Eine unbestätigte Rücknahme behält die bisherige Quarantäne. Der Kamera-Consent selbst führt weder SDK-Arbeit noch einen Join aus. Originalvideo bleibt ausdrücklich nicht verfügbar; es gibt keinen Fallback auf eine andere Plattformfactory.

Neue portable Fälle verbinden echte Software-Slint-Callbacks mit dem Auswahlbesitzer und tatsächlichen Kamera-Source-/Ownerthreads. Ein weiterer Fall verwendet die vorhandenen tatsächlichen Audio-Source-/Playback-Worker mit synthetischem SDK-Rand: Kamerawiderruf lässt die bestehende Mikrofonfreigabe und dieselbe Duplexsession bestehen, ohne zweite Aktivierung oder vorzeitige Deaktivierung. Keine Kamera, native Audiosession oder normale App wird dabei gestartet. Normales main bleibt unverändert hinter dem Apple-Prüfgate.

TASK-0175 hat den eingefrorenen Stand273 gegen iPhoneOS27.2 und Simulator27.2/ARM64 mit Mindestziel17.0 tatsächlich geprüft: Lifecycle- und Kamera-Fixture jeweils Syntax/ABI und unsignierter Dylib-Link erfolgreich. Diese vier Fixture-Links sind keine Rust-App-Links oder Geräteabnahme. Die folgenden Rustprüfungen und die separat akzeptierte Mac-CFDictionary-Typkorrektur bleiben eigene Nachweise. Der kleine Testquellennachtrag274 ergänzt fehlende transitive cfg(test)-Dateien aus derselben eingefrorenen Basis; bestehende Tests werden nicht ersetzt oder abgeschaltet.

## Fortsetzung322: normale Auswahl mit Originalspur und tatsächlichem Schließpfad

main hält den neuen Kamera-UI-Besitzer zusammen mit dem vorhandenen Audio- und
Sessionbesitzer. Die normale Kamerawahl installiert das vorhandene iOS-Original-
und Livefactory-Paar. Freeze übernimmt die aktuelle Wahl einmal mit demselben
Raumtoken bis Spec::IosCamera, TrackSpec::IosCamera und zum vorhandenen
Originalworker. Die bisherige reine Livekandidaten-Bindung bleibt separat.
Generische Plattformfactories werden nicht als Ersatz freigeschaltet.

Auswahl und Freigabe bleiben flüchtig. Liste und Wahl öffnen weder Kamera noch
Encoder. Erneute Liste, Berechtigungs-/Lifecycleverlust und Schließen entwerten
beide alten Factories. Dieselbe UID in einem späteren Raum erneuert sie nicht.
Vor dem normalen Schließen und nach außergewöhnlicher Eventloop-Rückkehr wird
die Kamera-UI gesperrt; der bestehende SessionClose wartet weiterhin tatsächliche
Quellen-/Writer-/Sessionjoins ab. UI-Widerruf ist kein Stop-/Drain-/Joinbeleg.
Mikrofon-/Empfangswahl und deren Besitzer werden nicht ersetzt.

Die Oberfläche unterscheidet Originalaufnahme und getrennten Liveversand. Sie
benennt die feste ungespiegelte Querformatdarstellung. Keine automatische
Portraitrotation, Spiegelung oder neue SDK-Formatanpassung wird behauptet.

Vier neue Fälle verwenden echte Slint-Callbacks, gemeinsame Auswahl/Freeze,
tatsächliche Source-/Ownerthreads und den Originalschreiber mit synthetischem
Geräte-/Codec-Rand. Nach genau neun Frames werden Saved, vollständiger Beleg,
Pixel40..48, generisches Kameralabel und Wiederöffnung desselben Archivs geprüft.
Ein gehaltener nativer Stop verhindert Drain/Joinabschluss auch nach UI-Shutdown.
Alte Raumfactories bleiben nach neuer Wahl derselben UID gesperrt; Ersetzen und
Entfernen erhalten die bestehende Mikrofonfreigabe.

Der erste Build war erfolgreich, der erste Teststand hatte21PASS/3FAIL: die neue
Testliste entsprach nicht der festen UID des vorhandenen synthetischen Geräts.
Nur diese Testdaten wurden korrigiert; die strenge Probe-Assertion und alle
Produktregeln blieben unverändert. Der zweite Windows-Unitstand besteht84
eindeutige Fälle in sechs Gruppen je einmal,0FAIL/0ignored. Alle1214 alten
Testnamen bleiben erhalten, vier neue kommen hinzu. Der erste Befund bleibt
unter work/task155-turn322-portable-results.json erhalten; maßgeblicher
neuer Befund:work/task155-turn322-a2-portable-results.json. Kein Apple-Compile-/
Link-, Simulator-, Sensor-, Geräte- oder Mischsitzungspass folgt daraus.

## Fortsetzung325: tatsächlicher iPhoneOS-Build der Kameraanbindung322

Die vorbereitete Quelle322 aus Parentauftrag323/175#159 wurde genau einmal
mit scripts/native-ios-build.bash ohne --check auf PRIDE gebaut:12.11.2026,
05:04:42.324–05:16:10.130UTC,Exit0. iPhoneOS/arm64/Debug,unsigned,Minimum17.0,
SDK27.2,offline/locked,zwei Cargojobs,incremental0/devdebug0. Das ursprüngliche
Spawnumfeld enthält exakt RUSTFLAGS=-Dclashing_extern_declarations und kein
CARGO_ENCODED_RUSTFLAGS.72 verbleibende Warnungen sind vollständig erhalten;
keine CVBufferCopyAttachment-/clashing_extern_declarations-Diagnose.

Alle610 Quelldateien/6.860.071Bytes/Digest5ee2309beaad600987246153061df03076890339978a84ad7aad7c1094301332
und die ganze Cargo.lock vor/nach Build und allen Nacharbeiten unverändert.
Beide ursprünglichen Mach-O vor erlaubter Cleanup nur lesend geprüft:
arm64/IOS/min17.0/SDK27.2/unsigned. Die entfernten Outputs sind historische
Größen-/Hash-/Inspektionsbelege, keine heute erneut gelesenen Binaries.

60 tatsächliche Beobachtungen über Producer,Audit,eigene Cleanup,ursprüngliches
Nativeende und frische Endfreigabe:max16,467s Abstand/7,419s kompletter Batch.
Alle ursprünglichen Stufen Exit0,Nativeende05:16:25.863UTC,Freigabe05:16:30.034UTC.
Beobachtung5 speichert2166ms aus Zeitstempeln und2167ms aus einer separaten
Date.now-Ablesung; beide bleiben unverändert. Der erste strengere Vergleich
des Parent-Prüfskripts bleibt separat erhalten; keine Produktwiederholung.
Auch die vorbereitende Sortierkorrektur betraf nur den lesenden Dateivergleich.
Alle1399 früheren Originale und126 privaten Nix-Eingaben unverändert.

Parentreview325 liest den gespeicherten Originalfinal und49 gepinnte Original-
dateien unabhängig. TASK-0175 ist im endlichen Umfang Done/archiviert. Belege:
work/task155-turn325-review.json und work/task155-turn325-originals. Die84
Windowsfälle aus322-a2 sind getrennte portable Evidenz. Kein App-/Sensor-/
Simulator-/Gerätelauf, keine Signierung/Installation oder Laufzeitabnahme.
Portraitdarstellung, reale Berechtigungs-/Routen-/Dateidialog-/Lifecycle- und
vollständige Medien-/Mischsitzungsabnahme bleiben offen.
