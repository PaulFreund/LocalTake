# iOS: Buildweg und aktueller Nachweis

Stand14.11.2026, TASK-0155 /397. Der native iOS-Client ist jetzt für Kamera- und Screenempfang an den vorhandenen gemeinsamen VideoToolbox-Adapter angeschlossen. iOS wird in H.264-/Apple-Modulen, Backendwahl und beiden Empfangsverfügbarkeiten berücksichtigt. Der bisherige Validator, CMTime-/RTP-Vertrag, Bildbesitz, begrenzte Vorschau und konservative Farbauswahl bleiben erhalten; Meldungen des gemeinsamen Adapters heißen jetzt Apple. Hardwaredecodierung bleibt erforderlich. Die beiden Decoder-Hardware-Schlüssel sind laut Apple ab iOS17 verfügbar und bestehen die tatsächliche Header-/Block-/Verfügbarkeitsprüfung bei Mindestziel17.0 gegen iPhoneOS- und Simulator-SDK27.2.

| Plattform | Tatsächlicher normaler Build397-A1 | Offene Laufzeitabnahme |
| --- | --- | --- |
| Windows x64 | Debug, Standardfeatures/dev-debug0, fünf Warnungen | Reale Sensoren/Ausgabe, WAN/TURN, UHD-/Dauerlast, Release/Archiv |
| Android ARM64 | Normale unsignierte APK, min26/target36/NDK30;19 Rust-/drei Java-Optionswarnungen | Reale JNI-/MediaCodec-/Projektions-/Geräte-/Lifecycle-/Mischsitzung |
| macOS arm64 | Normaler unsignierter Debugbuild, SDK27.2/min12;26 Warnungen | Tatsächliche VideoToolbox-Bilddekodierung, Geräte/Ausgabe/Lifecycle/Mischsitzung |
| iOS arm64 | Vollständiges unsigniertes iPhoneOS-Xcode-Debugpaket, SDK27.2/min17;71 Rust-Warnungen | Tatsächlicher Decoder/Hardware/Bildausgabe, UIKit-/Geräte-/Datei-/Routen-/Lifecycle-/Mischsitzung; Screen-Senden offen |

Beide Apple-Cargo-/Workerabschlüsse und Xcode-iPhoneOS jeweils Exit0; keine laufenden Buildgruppen. Normale Compilerabhängigkeiten bestätigen H.264, gemeinsamen Codec, Native/FFI und Zeitzuordnung auf iOS und macOS. ARM64-iOS-Scheibe des Pakets ist bytegleich zum tatsächlichen Cargo-Programm; Macprogramm ebenfalls. Plattform, SDK, Mindestversion und fehlende Appsignaturen sind unabhängig geprüft. Windows-PE und Android-APK/ELF sowie tatsächliche JNI-Einstiege sind geprüft. Der Simulator-Paketnachweis bleibt historisch371;397 prüft dort nur SDK-Syntax/Verfügbarkeit. Kein Release-/Archivlauf, App-, Geräte- oder Sensorstart. Apple-Buildartefakte wurden nicht übertragen oder angehängt.

65 verschiedene gezielte Rusttests bestehen:50 Displaytests einschließlich zwei neuer Lifecycle-Fälle plus15 vorhandene System-Lifecycle-Fälle; vier ausdrückliche Display-Opt-ins ignoriert. Die neuen Fälle führen den wirklichen Raumaktor, Koordinator, Store, Identitätslease, Empfangsworker und gemeinsamen Apple-Codec mit synthetischer Session aus. Sowohl Kamera als auch Screen liefern ein erzeugtes Bild; eine gehaltene Decoderdestruktion hält die Lease und Bindung. Kurze Suspend-/Resume-Signale schließen die alte Generation, Freigabe erfolgt erst nach tatsächlichem Join, der alte Sender wird abgewiesen und nur bestätigtes Resume öffnet dieselbe Identität erneut. Keine UIKit- oder VideoToolbox-Ausführung folgt aus diesen portablen Fällen. Inventar1407 erhält alle1405 Namen.398 alte Testdateien,397 davon bytegleich; in einer Datei kommt nur der neue Modulimport hinzu, alte Körper/Fristen/Ignore-Regeln bleiben exakt.

Der eigenständige Metadatenvertrag läuft jetzt zusätzlich auf echtem CoreVideo:441 Kombinationen, vier bekannte und437 unbekannte;441 Nachbarpufferprüfungen, neun Wechsel und2496 einmalige Freigaben bei2673 Anfragen. Die exakt extrahierten Produktfragmente und Ergebniswerte stimmen mit dem Windows-CF-Modell überein. Das sind erzeugte64×64-Puffer und tatsächliche CF-Attribute, keine Videodekodierung, Pixel-/Layout-/Monitorprüfung oder iOS-Laufzeit. Die erste absichtlich unsignierte ARM64-Prüfdatei wurde beim Start per SIGKILL beendet; ihre fehlende Signatur ist gesichert. Die korrigierte Prüfhilfe behält und prüft die automatische lokale Ad-hoc-Linkersignatur nur für ihr erzeugtes Prüfprogramm, ohne Zertifikat/Konto. Normale App-/Paketartefakte bleiben unsigniert. Apple dokumentiert diese Ausführungsanforderung; siehe docs/ios-video-decoder.md.

Builds und Unit-Binärdatei stammen aus A1, Funktionstests aus A2 (nur die Standalone-Linkerprüfhilfe geändert). Danach wurde ein einziges cfg-Attribut formatiert: identische Tokens und Funktionskörper, rustfmt-Prüfung Exit0. Die Quellenpins unterscheiden diesen abschließenden Formatstand ausdrücklich vom tatsächlichen Build-/Teststand; kein neuer Build nach dieser reinen Formatierung behauptet. Breites älteres Nativmanifest630:625 Dateien gleich, vier Produktionsdateien plus ein Testmodulimport geändert. Das aktuelle640-Dateien-Manifest enthält auch Prüfhilfen. Keine Gleichsetzung aller Manifestdateien mit Produktion.1148 aktuelle,1147 vor Dokumentergänzung ausgewählte Quellenpins.

Gesamtauftrag weiter Todo. Nächster unabhängiger Schritt: tatsächlichen gemeinsamen Apple-VideoToolbox-Decoder mit gesicherten erzeugten H.264-Zugriffseinheiten, Ausgabetokens, Pixeln, Skip und Freigabe prüfen; Apple-SDK-/CoreVideo-Metadatenbelege ersetzen das nicht. Reale iOS-Geräte- und gemischte Plattform-, WAN/TURN-, UHD-/Dauerlast- und Release-/Archivabnahme bleiben offen. Web-Handy-/Wärmetests bleiben gemäß Nutzerentscheidung gestrichen. Frühere RTC-/Original-/Transfer-/Exportnachweise wurden397 nicht wiederholt. .env, Cargo.lock, Originale und ältere Artefakte bleiben erhalten. Nachweise: work/task155-turn397-checkpoint.json, review.json, post-format-verified.json, apple-original-index.json sowie windows-audit.json/android-audit.json mit demselben Präfix. Keine Anhänge. Details: docs/ios-video-decoder.md.

## Historischer Stand vor397

Stand 13.11.2026, TASK-0155 /376. Die normale Kameraauswahl bietet feste, ungespiegelte Hochformatoriginale in 720×1280, 1080×1920 und jetzt 2160×3840. Für UHD bleiben 30 fps und 50 Mbit/s gewählt. Die vorhandene feste 90°-Capturewahl wird beibehalten; automatische Orientierung ist noch offen. Die gemeinsame Encoderprüfung akzeptiert die gedrehte UHD-Geometrie innerhalb desselben NV12-Maximums von 12.441.600 Bytes. Zusätzliche Rotationspuffer, Captureworker oder Timer wurden nicht eingeführt.

Der aktuelle normale iPhoneOS-ARM64-Debugbuild ist als vollständiges unsigniertes Xcode-App-Paket erfolgreich gebaut und unabhängig geprüft: Xcode, Cargo und tatsächlich abgewarteter Worker jeweils Exit 0. 588 Eingaben / 6.374.933 Bytes; Minimum iOS 17.0, SDK 27.2, cfg(test) aus, Defaultfeatures, offline/locked und zwei Cargo-Jobs. Die Mach-O-Plattform ist IOS (2), eine ARM64-Scheibe ist bytegleich zum Cargo-Programm. Drei Paketdateien umfassen 145.899.211 Bytes. Keine Codesignatur oder Debug-dSYM; die drei in 371 behobenen Paketwarnungen fehlen weiterhin. 72 Cargo-Warnungen und ein generischer Xcode-Zielplatzhalterhinweis bleiben erhalten.

220 verschiedene gezielte portable Rust-Fälle dieses Stands bestehen, darunter sechs neue für Geometrie, volle gepolsterte NV12-Kopien, normale Qualitätswahl und gespeicherten Source-/Worker-/Archivabschluss. SDK-/AVC-Daten sind synthetisch. Keine Aussage über reale UHD-Kamera-/VideoToolbox-Laufzeit oder thermisches Verhalten wird daraus abgeleitet. Der Simulator wurde 376 nicht neu gebaut: sein letzter tatsächlicher Paketnachweis stammt aus 371. Auch die zehn synthetischen Builderfälle behalten 371-Herkunft; Release-/Archiv- und Geräteabnahme bleiben offen.

39 genaue Text-/Metadatennachweise: work/task155-turn376-ios-original-index.json. Quellen, tatsächliche Logs, unabhängiger Paketaudit und Fortsetzung sind in work/task155-turn376-checkpoint.json verknüpft. App-Paket bleibt auf PRIDE, keine Artefaktanhänge, Installation, App-/Geräte-/Simulator-/Sensorstarts oder Signierung. .env und Cargo.lock erhalten, .env nicht übertragen. Der folgende 371-Stand beschreibt den älteren Geräte- und Simulatorlauf; aktuelle Grenzen und Restarbeit stehen in der [Paritätsmatrix](native-parity.md).

## Historischer Stand 371: Paketwarnungen und Simulator


Stand 13.11.2026, TASK-0155 /371. Die drei zuvor gemeldeten
Paketwarnungen sind behoben und an zwei vollständigen Xcode-App-Paketen geprüft.
Das Projekt setzt ALWAYS_SEARCH_USER_PATHS=NO. Das Manifest erklärt alle vier
iPad-Orientierungen; die drei iPhone-Orientierungen und die feste Kameraaufnahme
bleiben erhalten. Kein UIRequiresFullScreen-Ausweichen. Debug/dwarf erzeugt keine
unnötige dSYM; Release und ausdrücklich gewähltes dwarf-with-dsym behalten die
Symbolextraktion. Die optionale XcodeGen-Beschreibung stimmt mit diesen
Debug-/Release-Einstellungen überein; gebaut wurde das direkte Xcode-Projekt.

| Paket | Rust-Ziel / Mach-O-Plattform | Ergebnis | Paketgröße |
| --- | --- | --- | --- |
| iPhoneOS ARM64 | aarch64-apple-ios / IOS (2) | Xcode, Cargo, Worker und unabhängige Prüfung erfolgreich | 145.950.555 Bytes |
| Simulator ARM64 | aarch64-apple-ios-sim / IOSSIMULATOR (7) | Xcode, Cargo, Worker und unabhängige Prüfung erfolgreich | 145.787.487 Bytes |

Beide seriellen Läufe verwenden dieselben 580 geprüften Eingaben mit
6.347.352 Bytes, normale Debugprogramme, cfg(test) aus, Defaultfeatures,
offline/locked und höchstens zwei Cargo-Jobs. Mindestziel 17.0, SDK 27.2.
-Dclashing_extern_declarations besteht auf beiden Zielen; es bleiben
72 beziehungsweise 72 bekannte Cargo-Warnungen. Die drei Paketwarnungen
fehlen in beiden tatsächlichen Xcode-Logs. Hinweise zu generischen
Zielplatzhaltern sind in den Originalen erhalten und getrennt ausgewiesen.

Jedes Paket enthält verarbeitetes Info.plist, LocalTake und PkgInfo. Eine
ARM64-Scheibe, bytegleich zum jeweiligen Cargo-Programm, ohne Codesignatur;
Plattform, Versionen, Berechtigungstexte und Slint-Szenenklasse sind geprüft.
Die vier iPad-Manifestorientierungen sind kein Nachweis automatischer
Kamerarotation. Beide Ziele verwenden getrennte Unterordner eines neuen
Cargo-Ausgabeordners; der ursprüngliche 366-Quellstand und dessen Paket bleiben
bytegenau erhalten. Kein Intel-Simulator- oder tatsächlicher Release-/Archivbuild.

Zehn verschiedene synthetische Builderfälle bestätigt, darunter drei neue
Symbolfälle; sieben alte Testkörper samt Fristen und Ignore-Regeln unverändert.
A1 bestätigte acht Fälle. Zwei neue Windows-/Shellpfadvergleiche wurden allein
im Test korrigiert und danach gezielt erfolgreich wiederholt. Keine Produkt-
oder bisherigen Teständerungen für diesen Vergleich. Die Release-Fixture prüft
weiterhin debug=1 und strip=none; sie ersetzt keinen echten Archivbuild.
Die 150 portablen Rust-Erfolge und anderen Zielbuilds behalten ihre 365-Herkunft;
Rust-/Slint- und Rust-Testquellen wurden 371 nicht geändert.

Je 39 bytegenaue Textberichte, Logs und kleine Metadatendateien sind lokal
gesichert. Programme, App-Pakete und xcresult bleiben auf PRIDE; keine Anhänge.
Maßgeblich: work/task155-turn371-checkpoint.json sowie
work/task155-turn371-device-original-index.json und
work/task155-turn371-simulator-original-index.json. .env und Cargo.lock sind
unverändert; .env wurde nicht übertragen. Alle eigenen Buildprozesse sind beendet.

Gesamtauftrag weiter Todo. Automatische iOS-Orientierung/2160p-Hochformat,
Mac 2160p/eigenständige Screenvorschau, Android-Screen-Zeit-/Farbverträge und
vollständige native Medien-/Mischsitzungsparität bleiben offen. Kein App-,
Geräte-, Simulator- oder Sensorlauf, keine Installation, Signierung oder
Veröffentlichung. Der Nutzer prüft native Apps bei Bereitschaft; die in 759
gestrichenen Web-Handy-/Wärmetests bleiben gestrichen.

Apple beschreibt [geräteabhängige Plist-Schlüssel](https://developer.apple.com/documentation/bundleresources/managing-your-app-s-information-property-list)
und die verwendeten [Build-Einstellungen](https://developer.apple.com/documentation/xcode/build-settings-reference).

Der direkte Paketweg benötigt kein XcodeGen. Vorhandene Xcode-/Rust-Ziele,
Node und der vollständige lokale Abhängigkeitencache sind erforderlich.
Der Builder installiert keine Werkzeuge. Vom Repository-Hauptverzeichnis:

```sh
CARGO_BUILD_JOBS=2 CARGO_PROFILE_DEV_DEBUG=0 \
RUSTFLAGS=-Dclashing_extern_declarations \
xcodebuild -project apps/native/ios/LocalTake.xcodeproj -scheme LocalTake \
  -configuration Debug -sdk iphoneos -destination 'generic/platform=iOS' \
  -derivedDataPath work/ios-device-debug -jobs 2 CODE_SIGNING_ALLOWED=NO \
  CODE_SIGNING_REQUIRED=NO CODE_SIGN_IDENTITY= build

CARGO_BUILD_JOBS=2 CARGO_PROFILE_DEV_DEBUG=0 \
RUSTFLAGS=-Dclashing_extern_declarations \
xcodebuild -project apps/native/ios/LocalTake.xcodeproj -scheme LocalTake \
  -configuration Debug -sdk iphonesimulator \
  -destination 'generic/platform=iOS Simulator' ARCHS=arm64 \
  -derivedDataPath work/ios-simulator-debug -jobs 2 CODE_SIGNING_ALLOWED=NO \
  CODE_SIGNING_REQUIRED=NO CODE_SIGN_IDENTITY= build
```

Der 371-Nachweis wählte zusätzlich einen eigenen gemeinsamen DERIVED_FILE_DIR
für die beiden getrennten Cargo-Ziele; die Xcode-Ausgabeordner blieben getrennt.
Die vollständigen tatsächlichen Befehle stehen in den Originalberichten.

## Historischer Stand 370: ursprüngliches Gerätepaket abgeschlossen

Stand 13.11.2026, TASK-0155 /370. Das vollständige unsignierte
iPhoneOS-arm64-App-Paket ist jetzt gebaut und unabhängig statisch geprüft.
Die ursprüngliche366-Arbeit endete mit tatsächlichem Xcode-, Cargo- und
Worker-Exit0; kein zweiter Build. PRIDE ist nach der Nutzerantwort777 wieder
erreichbar. Die Zugangsfrage ist beantwortet; der nächtliche Wartezustand endet.

580 bytegenaue Eingaben mit6.346.565 Bytes: normaler Debugbuild, Testcfg aus,
Defaultfeatures, offline/locked, zwei Jobs; Mindestziel iOS17.0, SDK27.2.
-Dclashing_extern_declarations besteht;72 Cargo-Warnungen bleiben.
Das App-Paket enthält Info.plist, LocalTake und PkgInfo, zusammen145.964.347 Bytes.
Seine einzige ARM64-Scheibe ist bytegleich zum Cargo-Programm, ohne
Code-Signature-Loadcommand. Einstiegspunkt und Systembibliothekspfade sind
geprüft. Bundlekennung, Versionen, iPhone/iPad-Familien, Kamera-/Mikrofontexte
und SlintWindowSceneDelegate stimmen im verarbeiteten Manifest.

Xcode meldet weiterhin das alte Headermap-Format, fehlende Debugsymbole bei
diesem ausdrücklich ohne Debuginfo gebauten Debugprogramm und fehlende volle
iPad-Orientierungsfreigabe. Hinzu kommt die Meldung zum generischen
Geräteplatzhalter ohne OS-Version. Diese Hinweise bleiben offen und sind
keine Geräteabnahme. Nächste konkrete Arbeit: die Paketkonfiguration
bereinigen und anschließend den aktuellen Simulator-Paketweg prüfen, ohne
einen Simulator oder eine App zu starten.

Die ursprünglichen Zeitstempel reichen von12.11.,22:45UTC bis13.11.,06:00UTC;
Cargo selbst meldet11m20s. Die Wandzeit ist keine CPU- oder Energiemessung.
Der vorhandene Wächter verwendet eine monotone Uhr; ein durchgehendes
40-Minuten-Wandzeitlimit ist durch diesen Lauf nicht nachgewiesen.

31 bytegenaue Originalberichte, Logs und kleine Metadatendateien sind lokal
gesichert; Programme, App-Paket, dSYM und xcresult bleiben auf PRIDE.
Maßgeblich: work/task155-turn370-checkpoint.json und
work/task155-turn370-original-index.json. .env und Cargo.lock bleiben
unverändert; .env wurde nicht übertragen. Alle eigenen Prozesse sind beendet.

Keine Rust-/Slint-/Testquellenänderung in370. Die150 portablen Erfolge und
anderen Zielbuilds behalten365-Herkunft; keine unnötige Wiederholung.
Kein App-/Geräte-/Simulator-/Sensorlauf, keine Installation, Signierung,
Veröffentlichung oder Artefaktanhänge. Release/Archiv und Laufzeit bleiben
gesonderte Nachweise. Gesamtauftrag weiter Todo: vollständige native
Medien-/Mischsitzungsparität, automatische iOS-Orientierung/2160p-Hochformat,
Mac2160p/eigenständige Screenvorschau und Android-Screen-Zeit-/Farbverträge
bleiben offen. Der Nutzer prüft native Apps bei Bereitschaft; die in759
gestrichenen Web-Handy-/Wärmetests bleiben gestrichen.

Der eingecheckte direkte Paketweg benötigt kein XcodeGen:

```sh
CARGO_BUILD_JOBS=2 CARGO_PROFILE_DEV_DEBUG=0 \
RUSTFLAGS=-Dclashing_extern_declarations \
xcodebuild -project apps/native/ios/LocalTake.xcodeproj -scheme LocalTake \
  -configuration Debug -sdk iphoneos -destination 'generic/platform=iOS' \
  -derivedDataPath work/ios-device-debug -jobs 2 CODE_SIGNING_ALLOWED=NO \
  CODE_SIGNING_REQUIRED=NO CODE_SIGN_IDENTITY= build
```

Vorhandene Xcode-/Rust-Ziele, Node und der vollständige lokale Cargo-/Skia-Cache
sind erforderlich. Der Builder installiert keine Werkzeuge. project.yml bleibt
als optionale Beschreibung erhalten. Der370-Paketnachweis verwendet exakt die
366-Quellen und den dort eingecheckten Projekt-/Scheme-Aufbau; spätere
Konfigurationskorrekturen benötigen einen eigenen Nachweis.

## Historischer Stand366: Paketabschluss noch unbestätigt

Stand 12.11.2026, TASK-0155 /366. Der iOS-Paketweg hat jetzt ein direkt
mit Xcode baubares LocalTake.xcodeproj samt gemeinsamem Scheme; XcodeGen
ist dafür nicht erforderlich. Der vorhandene Rust-Builder bleibt unverändert,
sein Executable ist als Build-Ausgabe deklariert. Der zuvor fehlende
Kamera-Berechtigungstext ist im iOS-Manifest ergänzt. Dieser Text erteilt
keine Systemfreigabe und startet keine Quelle.

Xcode-Projekt- und Manifestprüfung, Scheme-Auflistung und tatsächliche
Build-Settings-Abfrage auf PRIDE endeten0: iPhoneOS/ARM64, Mindestziel17.0,
SDK27.2, Signierung aus. Ein vollständiger normaler Debug-Paketbuild ist seit
22:45UTC gestartet, offline/locked, ohne Testcfg/Zusatzfeatures, zwei Jobs,
mit -Dclashing_extern_declarations.580 bytegenaue Eingaben/6.346.565 Bytes
sind separat übertragen und geprüft; .env wurde nicht übertragen.

Zuletzt um22:51UTC lief Cargo noch ohne gemeldeten Fehler. Seit22:52UTC
ist die PRIDE-Providerverbindung geschlossen. Deshalb sind Build-Ende,
App-Paket und tatsächliche Exitcodes ausdrücklich noch unbestätigt.
Kein erneuter Buildstart. Ein eigener dauerhafter Supervisor protokolliert
die tatsächlichen Abschlüsse; der Buildworker hat eine40-Minuten-/2GiB-Grenze.
Ein ausgefallener lesender Statusaufruf ist kein unbekannter Buildstart.

Nächster festgelegter Check:12.11.2026,23:05UTC. Verbindung neu prüfen, dann
die vorhandenen Abschlussdateien lesen und bei tatsächlichem Erfolg das
App-Paket einschließlich verarbeitetem Info.plist, Mach-O und fehlender
Signatur prüfen. Bei weiterem Ausfall einen neuen Termin nach dem
Build-Limit setzen; keine fremden Dienste neu starten oder Arbeit duplizieren.

Rust-, Slint- und bestehende Testdateien sind bytegleich365; keine neuen
Tests oder wiederholten anderen Zielbuilds. Die150 portablen Erfolge und
vier bisherigen Zielbuilds behalten ihre365-Herkunft; sie ersetzen diesen
noch offenen Xcode-Paketnachweis nicht. Kein App-/Simulator-/Geräte-/Sensorlauf,
keine Installation, separate Signierung, Veröffentlichung oder Artefaktanhänge.

Maßgeblich: work/task155-turn366-checkpoint.json. Gesamtauftrag wartet auf
diesen fest terminierten Paketcheck; vollständige native Parität bleibt offen.
Automatische iOS-Orientierung/2160p-Hochformat, Mac2160p/eigenständige
Screenvorschau, Android-Screen-Zeit-/Farbverträge und native Medien-/
Mischsitzungsabnahme bleiben bestehen. Der Nutzer prüft native Apps bei
Bereitschaft; die in759 gestrichenen Web-Handy-/Wärmetests bleiben gestrichen.

Primärquelle: Apple verlangt den [Kamera-Berechtigungstext](https://developer.apple.com/documentation/bundleresources/information-property-list/nscamerausagedescription)
für Apps mit Kamera-API-Zugriff. Das fertige Manifest und die Systemfreigabe
werden damit nicht als ausgeführt oder abgenommen behauptet.

Der direkte Buildweg vom Repository-Hauptverzeichnis lautet:

```sh
CARGO_BUILD_JOBS=2 CARGO_PROFILE_DEV_DEBUG=0 \
RUSTFLAGS=-Dclashing_extern_declarations \
xcodebuild -project apps/native/ios/LocalTake.xcodeproj -scheme LocalTake \
  -configuration Debug -sdk iphoneos -destination 'generic/platform=iOS' \
  -derivedDataPath work/ios-device-debug -jobs 2 CODE_SIGNING_ALLOWED=NO \
  CODE_SIGNING_REQUIRED=NO CODE_SIGN_IDENTITY= build
```

Vorhandene Apple-/Rust-Ziele, Node und vollständiger lokaler Abhängigkeitencache
sind erforderlich; keine Werkzeuginstallation durch den Builder. project.yml
bleibt als optionale XcodeGen-Beschreibung erhalten. Der aktuelle Nachweis
betrifft erfolgreiche Vorprüfungen und einen gestarteten iPhoneOS-Build,
noch keinen erfolgreichen Paketabschluss. Release/Archiv, Simulatorpaket und
Laufzeit bleiben gesonderte Nachweise.

## Nachweis365 vor dem vollständigen App-Paket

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

Stand 12.11.2026, TASK-0155 / 363. Der normale iPhoneOS-arm64-Debugbuild
kompiliert/linkt die unveränderten aktuellen Produktquellen362 durch
scripts/native-ios-build.bash. Cargo und Skript enden tatsächlich0:
cfg(test) aus, Defaultfeatures, offline/locked, zwei Jobs, Minimum17.0/SDK27.2.
573 bytegenaue Eingaben/6.302.122 Bytes umfassen571 bisherige native Dateien
und die beiden vorhandenen iOS-Helfer. Cargo.lock bleibt exakt; .env wurde
nicht übertragen.72 Warnungen, aber -Dclashing_extern_declarations bestanden;
keine überlagernden encoded Rustflags. Die private nix-0.31.3-Anpassung ist
gegen den Archivhash aus Cargo.lock geprüft und auf126 Dateien des Buildordners
begrenzt.

Der Belegworker endet1 nach erfolgreichem Build: Er erwartete fälschlich ein
dünnes Mach-O für die lipo-Ausgabe. Eine unabhängige Prüfung bestätigt den
gültigen Universalcontainer mit genau einer bytegleichen arm64-Cargo-Scheibe,
IOS/min17.0/SDK27.2 und ohne Code-Signature-Loadcommand. Ursprünglicher Fehler
und Exitcode bleiben erhalten; kein erneuter Produktbuild.26 Textoriginale
sind lokal gesichert, beide Programme bleiben auf PRIDE. Alle eigenen
Build-/Hilfsprozesse beendet.
Beleg: work/task155-turn363-checkpoint.json.

Das ist ein Compile-/Linknachweis des Executables. Xcode-Projekt und fertiges
App-Paket wurden hier nicht gebaut; kein Simulator-/Geräte-/App-/Sensorlauf,
keine Signierung, Installation oder Veröffentlichung. Keine Produktänderung
oder neuen Tests363. Normaler Audioeinstieg315 und Kamera-/Originalwahl322
sind angebunden; Kamera weiterhin Rotation0, ungespiegelt. Portrait und reale
Routen-/Lifecycle-/Medien-/Mischsitzungsabnahme bleiben offen.

## Historischer Ausgangsstand250/251

Stand 10.11.2026, TASK-0155 / 250. Der gemeinsame Rust-Binäreinstieg ist
`apps/native/src/main.rs`; iOS benötigt keinen Android-`cdylib`-Einstieg. Die
iOS-spezifische Cargo-Auswahl ergänzt jetzt Skia zum vorhandenen Winit-Backend.
`apps/native/ios` enthält den unsignierten XcodeGen-Buildweg und das
Scene-Manifest für Slints `SlintWindowSceneDelegate`.

Das ist ein vorbereiteter Buildweg, kein gebauter oder funktionsfähiger
iOS-Client. Hier wurden weder ein Apple-SDK noch ein Simulator oder Gerät
verwendet. Fortsetzung 251 ergänzt den [iOS-Scene-/Profiladapter](ios-lifecycle.md) im
normalen Quellpfad: anfangs gesperrter Raum-Lifecycle, genaue Anwendungsscene,
Deaktivierung/Background/Disconnect, Foundation-Application-Support für Profil
und Locks und dieselbe mobile Inline-Über-Ansicht. Diese UIKit-/Foundation-
Rustzweige sind auf ENVY nicht für Apple kompiliert oder ausgeführt. Slints
Scene-Manifest allein ersetzt den Raum-Lifecycle weiterhin nicht.

Externe Dateifreigaben, ausdrückliche Original-/Exportablage, Berechtigungen,
AVFoundation-/VideoToolbox-Capture und Wiedergabe bleiben als iOS-Anbindung
offen. Die generischen Desktop-Medienpfade sind keine iOS-Abnahme. Vor einem
App-Start müssen echte SDK-/ABI-/Rust-/Link- und Lifecycleprüfungen bestehen.

## Auf einem vorhandenen Mac

PRIDE und die vorhandenen Apple-/Rust-Werkzeuge sind verfügbar; die frühere
Zugangsfrage264 ist erledigt. Der ältere getrennte Geräteprüfweg lautet:

```sh
sh scripts/native-macos-devices-check.sh --offline
```

Danach mit vorhandenen Rust-Zielen und SDKs getrennt kompilieren prüfen:

```sh
bash scripts/native-ios-build.bash --check aarch64-apple-ios
bash scripts/native-ios-build.bash --check aarch64-apple-ios-sim
```

Auf Intel-Macs ist das Simulatorziel `x86_64-apple-ios`. `--check` verwendet
das zum Ziel gehörige echte Xcode-SDK und `cargo check --locked --offline`.
Es prüft vorher die Scene-/Foundation-Verträge in `tests/ios-lifecycle/abi.m`
gegen genau dieses echte SDK. Es installiert keine Ziele oder SDKs. Fehlende lokale Abhängigkeiten werden als
Fehler gemeldet. Ein Check ist noch kein Link-, Paket- oder Laufzeitnachweis.

Für einen späteren vollständigen lokalen Build:

```sh
cd apps/native/ios
xcodegen generate --spec project.yml
xcodebuild -project LocalTake.xcodeproj -scheme LocalTake \
  -configuration Debug -sdk iphonesimulator \
  -destination 'generic/platform=iOS Simulator' CODE_SIGNING_ALLOWED=NO build
```

Xcode liefert Plattform, Architekturen und Ausgabepfade an den Rust-Builder.
Das Quellprojekt setzt iOS 17.0 als Entwicklungsziel; das ist noch keine
zugesagte Mindestversion. Geräte-ARM64, Simulator-ARM64 und Simulator-x86_64
bleiben getrennte Rust-Ziele. Nur mehrere Simulatorarchitekturen können zu
einem Simulatorbinary verbunden werden. Ein Gerätebinary wird nicht mit
einem Simulatorbinary vermischt.

Cargo arbeitet offline/locked mit höchstens zwei Jobs und ohne inkrementellen
Build. Xcode-Builds verwenden ihren eigenen Derived-Ordner. Der Builder
schreibt das dort erwartete Executable und gegebenenfalls dessen dSYM. Er
verweigert eingeschaltete Signierung und enthält keine Installations-, Start-,
Veröffentlichungs- oder Zertifikatsaktionen. Es wird kein Hintergrundmodus und
keine Kamera-/Mikrofonfreigabe durch das Manifest hinzugefügt.

## Hier prüfbar

`--plan PLATFORM ARCHS CONFIGURATION` führt keine Apple- oder Cargo-Werkzeuge
aus. Es prüft dieselbe Zielauswahl, die der Build verwendet. Die Node-Prüfung
deckt Geräte-/Simulatortrennung, Debug/Release, beide Simulatorarchitekturen,
ungültige oder doppelte Architekturen, unzulässige Konfigurationen,
Signierungsabweisung und die Abweisung eines Apple-Checks auf Nicht-Macs ab:

```sh
node --test scripts/native-ios-build.test.mjs
```

Shellsyntax, YAML-/Plist-Lesen und der bestehende Windows-Build werden separat
ausgewiesen. Keine dieser Prüfungen ist ein Apple-Build. Der Scene-/Profiladapter ist im Quellpfad angebunden;
Original-/Exportablage mit ausdrücklicher Freigabe und die Medienadapter bleiben
unabhängige Produktarbeit. Der Gesamtauftrag
bleibt Todo.

Primärquellen: [Slint iOS](https://docs.slint.dev/latest/docs/slint/guide/platforms/mobile/ios/),
die lokal vorhandenen Slint-1.18.1-Quellen für `ios/scene.rs` und Winit-0.30.13
sowie [Apple Scene-Lifecycle](https://developer.apple.com/documentation/technotes/tn3187-migrating-to-the-uikit-scene-based-life-cycle).
Die versionsgebundenen lokalen Quellen sind im Prüfbericht gehasht. Der
Buildweg übernimmt deren Scene-Delegatennamen, ohne daraus eine erfolgreiche
LocalTake-Lifecycle-Anbindung abzuleiten.

## Fortsetzung 252: interne iOS-Ablage

[iOS-Originale und Exporte](ios-storage.md): Das Profil bleibt in Application Support; Foundation löst Documents für die ausdrücklich gewählte interne Original-/Exportablage auf. Der konfigurierte Store speichert eine logische V2-Auswahl ohne Containerpräfix; V1-Auswahlen anderer Profile bleiben kompatibel und werden für iOS nicht automatisch umgedeutet. Fehlende Ablage wird nicht neu erzeugt. Die gemeinsamen Slint-/Core-/Exportwege werden mit synthetischen Dateien auf Windows geprüft; Foundation/iOS-SDK, externe Dateifreigabe und tatsächliche Apple-Bedienung bleiben offen. Aktueller lokaler Abschluss: work/task155-ios-archive-verification.json.

## Fortsetzung 253: iOS-Dateikopie

Die ausdrückliche Auswahl fertiger privater Exportdateien und ein UIKit-Copy-Adapter sind im Quelltext ergänzt. Ein eigener Dokumentvorgang hält die Quelle bis zum Picker-Abschluss und sperrt neue Core-Aktionen. Einzeldateien werden als Kopie gewählt; kein allgemeiner externer Verzeichniszugriff oder vollständiges ZIP-Paket. Zurückgelieferte URLs werden nicht geöffnet oder gespeichert. Apple-SDK-/Rust-/ABI-/Link- und reale Provider-/Cancel-/Lifecycle-Abnahme bleiben offen. Der bisherige Verlauf oben bleibt als datierter Stand erhalten. Details und Grenzen: [ios-documents.md](ios-documents.md).

## Fortsetzung 254: iOS-Mikrofonstatus und Routeninventar

Ausdrückliche AVAudioApplication-Freigabe und eine passive Routenabfrage sind im Quelltext ergänzt. Rückrufe halten einen exakten Prozessplatz, lesen den Status auf dem UI-Thread neu und schalten keine Quelle frei. Der vorhandene Gerätebesitzer zeigt begrenzte Metadaten ohne Audio-Session-Aktivierung oder neue Pollschleife. iOS-Aufnahme-/Wiedergabe-Factories bleiben nicht verfügbar. Apple-SDK-/Rust-/ABI-/Link- und reale Dialog-/Routenabnahme fehlen weiterhin. Der Verlauf oben bleibt erhalten. Details: [ios-audio.md](ios-audio.md).

## Fortsetzung 255: eigener iOS-Eingangs-Sessionbesitzer

Der private AVAudioSession-Quelladapter bereitet jetzt ausschließlich einen ausdrücklich gewählten Port vor und bestätigt dessen tatsächliche Route und Hardwareformat. Konfiguration und native Objekte bleiben am Hauptthread. Ein Prozessplatz und die Verbindung zum tatsächlichen vorhandenen Audioquellen-Join verhindern Deaktivierung während eines noch gehaltenen Quellthreads. Normale passive Anzeige, Freigabefrage und Quellenfactories starten weiterhin keine Session oder Aufnahme. Der konkrete iOS-AudioQueue-/PCM-Provider und seine normale UI-Anbindung fehlen noch; Apple-SDK-/Rust-/ABI-/Link und reale Geräteabnahme bleiben offen. Der bisherige Verlauf bleibt erhalten. Details: [ios-input.md](ios-input.md).

## Fortsetzung 256: privater iOS-AudioQueue-Eingang

Der konkrete iOS-AudioToolbox-Quelladapter verwendet jetzt den vorhandenen Apple-Blockpool, Queue-Besitzer und die gemeinsamen Live-/Original-Timelines. Er akzeptiert ausschließlich den Zugriff und das bestätigte Format des main-thread AVAudioSession-Besitzers. Die Queue erhält keine Geräte-UID; Routing bleibt bei AVAudioSession. Drei native Puffer und acht vorhandene Rust-Blöcke begrenzen den Eingang. Rückrufe prüfen Session- und Queue-Generation vor dem Kopieren und die Session erneut vor der Pufferrückgabe. Formatänderung, Unterbrechung und unbestätigte Freigabe sperren den Versuch. Teilweise erzeugte Queues gehören vor der Statusauswertung dem gemeinsamen Besitzer; synchrones Stop/Dispose und Callback-Drain bleiben dessen Abschlussgrenze. Ein Dispose-Fehler hält Queue-Platz und Session gesperrt.

Die Windows-Testfälle verwenden synthetische Session-/Queue-Backends mit echten bestehenden Source-/Writer-Threads und Callback-Aufrufen aus einem zusätzlichen Testthread. Sie prüfen Stereo-PCM-Kopien, den WAV-Pfad, Start-/Join-/Abbruchgrenzen und Fehler beim Start, Stop und Dispose. Das ist kein iOS-Aufnahme- oder Apple-Buildnachweis. Der normale iOS-Quellenfactory-Pfad bleibt unverfügbar; explizite aktive Eingangsbestätigung im Slint-UI, main-thread Session-Lebensdauer und frischer Zugriff beim Live-/Originalwechsel sind noch anzubinden. Ein Access erlaubt genau einen Source und wird nach dessen Join nicht wiederverwendet. Kein automatischer Neustart oder Default-Port.

Die beiden iOS-Zielabhängigkeiten crossbeam-channel0.5.17 und dispatch2 0.3.1 waren bereits im Workspace aufgelöst. Es wird keine neue Paketversion installiert. Der vorbereitete iOS-Headercheck enthält nun auch Queue-/Timestamp-Layouts, Block-/Funktionssignaturen und Eigenschaften; er wird auf ENVY nicht ausgeführt. SDK-/Rust-/ABI-/Linkprüfung, echte Freigabe/Routenwechsel/Background und Geräteabnahme bleiben offen. Bei Zugang aus Frage #264 zuerst das vorhandene native-macos-devices-check.sh auf dem Mac, anschließend die iOS-Prüfungen. Die vorherigen Abschnitte dokumentieren den damaligen Stand.

Vertragsquellen: [Apple: Dispatch-Eingangsqueue](<https://developer.apple.com/documentation/audiotoolbox/audioqueuenewinputwithdispatchqueue(_:_:_:_:_:)>), [Apple: Stop](<https://developer.apple.com/documentation/audiotoolbox/audioqueuestop(_:_:)>), [Apple: Dispose](<https://developer.apple.com/documentation/audiotoolbox/audioqueuedispose(_:_:)>), [Apple: Queue-Eigenschaften](https://developer.apple.com/documentation/audiotoolbox/audio-queue-properties).

## Fortsetzung 257: verfügbare iOS-Eingänge ausdrücklich prüfen

Die zusätzliche Schaltfläche „Verfügbare iOS-Eingänge prüfen“ führt einen eigenen, synchronen Hauptthread-Vorgang aus. Erst nach ausdrücklicher Aktion, aktueller Bundle-/Mikrofonfreigabe und im aktiven, unverbundenen Leerlauf wird die vorhandene Audio-Session kurz vorbereitet. Dieselbe begrenzte Session-Verantwortung prüft Idlekonfiguration und exklusiven Prozessplatz, setzt Record/Measurement und aktiviert. Danach werden höchstens 128 tatsächlich gemeldete Eingangsports gelesen; alle Textfelder sind vor Konvertierung auf 4096 UTF16-Einheiten begrenzt. Doppelte UIDs, falsche Portart und ungültige Metadaten verwerfen die aktive Liste. Keine Standardquelle, Portpräferenz, Queue oder Aufnahme wird erzeugt.

Die Metadaten werden erst nach bestätigter Deaktivierung und Wiederherstellung der Idlekonfiguration an die Anzeige zurückgegeben. Die gemeinsame Rücknahme versucht verbleibende Schritte auch bei Fehlern. Unbestätigte Rücknahme hält denselben Prozessplatz wie der Aufnahmebesitzer gesperrt; keine Portliste und kein automatischer Wiederholungsversuch. Eine leere Liste bleibt ausdrücklich leer. Route-/Interruption-/Medienserverereignisse, geänderte Freigabe und selbst ein kurzer Suspend/Resume während der Abfrage verwerfen das Ergebnis. Native Objekte, Getter und Rücknahme bleiben am Hauptthread. Ein Audiozugriff/Source wird nie freigegeben; der private Probe-Besitzer erreicht nicht READY.

Die vorhandene passive Routenanzeige und Freigabestatusabfrage aktivieren weiterhin nichts. Die UI erklärt, dass die neue Eingangsprüfung die Audio-Session kurz aktiviert und andere Audioausgabe unterbrechen kann. Keine implizite Folgeabfrage nach einer Mikrofonfreigabe. Schutzgrenzen werden auch bei direktem Callback-Aufruf geprüft; während der synchronen Abfrage verhindert devices-busy verschachtelte Geräteaktionen. Ergebnisse nach UI-Schließen, Freigabeverlust oder Lifecycle-Wechsel erscheinen nicht als frische Ports. UIDs bleiben flüchtig und werden nicht angezeigt oder persistiert; Formate und Systemstandard werden nicht behauptet.

Neue portable Tests prüfen Reihenfolge und Rücknahme, partielle Vorbereitung, leere Liste, Generation/Freigabe/Ereignisrennen und Quarantäne. Der neue Windows-Slint-Prüfclient verwendet einen synthetischen Backend und echte vorhandene DeviceUi-Callbacks samt tatsächlichem Shutdown/Join; er öffnet weder eine native Audio-Session noch Mikrofon, Core-Raum oder Netzwerk. Die bestehende private Queue-/PCM-Implementierung und ihre Source-Joins werden wiederverwendet. Die normale iOS-Quellenfactory bleibt unverfügbar: Portfreigabe für einen Raum, main-thread Session-Lebensdauer während tatsächlicher Source-Nutzung und frischer Besitzer beim Live-/Originalwechsel sind weiterhin anzubinden.

Apple-SDK-/iOS-Rust-/ABI-/Link und reale Session-/Routing-/Freigabe-/Geräteabnahme sind offen. Der vorhandene vorbereitete Headercheck deckt die hier verwendeten Selektoren bereits ab; auf ENVY wird er nicht ausgeführt. Keine neue Abhängigkeit, Paketversion oder SDK-Installation. Die früheren Abschnitte halten den damaligen Stand fest.

Verträge: [Apple: verfügbare Eingänge](https://developer.apple.com/documentation/avfaudio/avaudiosession/availableinputs), [Apple: bevorzugter Eingang nach Aktivierung](<https://developer.apple.com/documentation/avfaudio/avaudiosession/setpreferredinput(_:)>), [Apple: Kategorien und Audiounterbrechung](https://developer.apple.com/library/archive/documentation/Audio/Conceptual/AudioSessionProgrammingGuide/AudioSessionCategoriesandModes/AudioSessionCategoriesandModes.html).

## Fortsetzung 258: Besitzer für aufeinanderfolgende iOS-Quellen

Der private Hauptthread-Besitzer in ios_audio/sources.rs hält eine ausdrücklich gewählte, flüchtige UID und die ursprüngliche Lifecycle-Generation. Seine Konstruktion führt keine nativen Aufrufe aus. Für jeden späteren Live- oder Originalquellstart bereitet er einen frischen vorhandenen Session-Besitzer vor, prüft dessen aktuelle Freigabe/Route/Format und erzeugt den echten Source mit seinem bestehenden Joinbeleg. Ein Access wird nicht für mehrere Sources wiederverwendet. Die konkreten iOS-Einstiege verwenden den bereits implementierten AudioQueue-Provider; seine Laufzeitlogik bleibt unverändert.

Eine belegte Source wird weder ersetzt noch durch eine zweite Anfrage still gesperrt. Die neue rein beobachtende source_pending-Abfrage unterscheidet dies vom ausdrücklichen Schließen: Erst close entzieht den Zugriff. State::Ended und ein abgebrochener Close-Future sind weiterhin kein tatsächlicher Thread-Join. Der Hauptthread behält den Session-Besitzer bis zum wirklichen Join, ohne dort einen Source-Join oder Wartevorgang auszuführen. Danach erfolgt die vorhandene Präferenz-/Aktivierungs-/Idlerücknahme, bevor der nächste Besitzer vorbereitet wird. Ein unbestätigter Thread oder Dispose sowie fehlgeschlagene Rücknahme sperren die Wiederverwendung ohne Wiederholung. Wird der Besitzer während Pending verworfen, bleibt der Prozessplatz auch nach einem späteren Source-Join konservativ gesperrt.

Kurzer Suspend/Resume entwertet die ursprüngliche Wahl dauerhaft, auch wenn die neue Session erst nach dem Lifecycle-Wechsel angelegt wurde. Fehlgeschlagene aktuelle Freigabe oder Route vor Source-Erzeugung führen zur vorhandenen Rücknahme. Ein bewiesener Vorbereitungsfehler ohne unsichere Freigabe darf erst durch eine neue ausdrückliche Anfrage versucht werden. Es gibt keinen neuen Produktionsworker, Timer, Poller, Standardport, automatischen Neustart oder persistierte UID.

Portable Tests verwenden den synthetischen Session-Backend und echte vorhandene Source-Threads. Sie prüfen Live/Original/Live mit frischen Besitzern, konkurrierende Anfrage nach Ended aber vor Join, abgebrochenen Close, Schließen/Drop während Pending, Providerfehler/Panik, fehlgeschlagene Rücknahme und Lifecycle-/Policy-/Routenrennen. Es wird keine native Audio-Session oder Aufnahme geöffnet.

Die normale iOS-Factory und Quellenwahl bleiben bis zur konkreten Verbindung mit der Oberfläche gesperrt. Die synchronen Quellenfactories laufen auf dem vorhandenen Tokio-Session-Arbeiter; AVAudioSession muss auf main bleiben. Noch erforderlich sind eine begrenzte, abbrechbare Hauptthread-Anforderung für die exakt freigegebene Raum-/Quellenwahl sowie eine iOS-Schließgrenze, die die Slint-Ereignisschleife bis zum tatsächlichen Worker-Join und zur Session-Rücknahme offen hält. Ein verspäteter oder verworfener Rückkanal darf keinen unbestätigten Source-Drop auf main erzwingen. Dieser private Besitzer allein ist kein UI-, iOS-Rust-/SDK-/ABI-/Link-, Sensor- oder Gerätebeleg. Bei Zugang aus Frage #264 zuerst sh scripts/native-macos-devices-check.sh auf dem bereitgestellten Mac, dann die tatsächlichen iOS-Prüfungen. Fragen #261/#264 bleiben offen.

## Fortsetzung 259: gemeinsame iOS-Schließgrenze

Der normale iOS-Client verwendet jetzt den vorhandenen SessionClose-Besitzer für seinen echten Session-Arbeiter. Ein neuer Hauptthread-Schließbesitzer hält die Slint-Ereignisschleife offen, bis der Worker tatsächlich gejoint, die vorhandene Auswahlrücknahme bestätigt und der eigene Dokumentpicker nach Ergebnis und Dismissal beendet ist. Eine Stop-Anforderung oder ein einzelner Abschluss genügt nicht. Der Dokumentpicker meldet seinen Abschluss an diesen Besitzer und beendet die Schleife nicht mehr unabhängig. Standalone-Prüfclients behalten ihr bisheriges Picker-Verhalten. Synchrone oder doppelte Rückrufe dürfen keine verschachtelte RefCell-Ausleihe oder doppelte Freigabe erzeugen.

Während des Schließens sperrt application-closing die Oberfläche und den gemeinsamen programmatischen Command-Einstieg. Verspätete Core-Snapshots können Busy/Status nicht zurücksetzen und Arbeit erneut freigeben. Die normale Raum-/Quellenbedienung setzt das Flag nie. Ein schwach referenzierter 25-ms-Timer läuft ausschließlich während des Schließens und endet mit Abschluss oder Drop; kein neuer Worker oder Leerlaufpoller. Workerfehler bleiben nach bestätigtem Join sichtbar. Frühes Schließen wartet auf die Worker-Anbindung; ein Fehler vor dem tatsächlichen Spawn kann die vorhandene cancel-before-attach-Grenze verwenden.

Kehrt der Eventloop unerwartet zurück, fordert der Besitzer ebenfalls Stop und Pickerabbruch an und prüft weiter echte Abschlüsse. Der iOS-Fallback verarbeitet auf main kurze CoreFoundation-Durchläufe im wirklichen Default-Modus (10 ms, Rückkehr nach behandelter Quelle) und schläft bei unmittelbar zurückkehrendem Modus kurz. Ein Runloop-Rückgabecode gilt niemals als Join oder Freigabe; ein noch laufender Worker wird weder abgetrennt noch auf main blockierend gejoint. Der vorbereitete Apple-Headercheck ergänzt Funktionszeiger und skalare ABI. Dieser native Fallback ist auf ENVY weder kompiliert noch ausgeführt; UIKit-/CFRunLoop-/Winit-/iOS-ABI-/Link- und Geräteabnahme bleiben offen. Ein harter OS-Prozessabbruch garantiert keinen auswertbaren Cleanup.

Der neue Windows-Slint-Prüfclient verwendet den tatsächlichen gemeinsamen Schließbesitzer, echte zurückgehaltene Session-Threads und einen synthetischen Dateipicker. Er prüft beide Abschlussreihenfolgen, synchronen Abbruch, verzögerte Auswahlrücknahme, erhaltenen Workerfehler, frühes Schließen und einen Rückkehrpfad mit injiziertem Hauptthread-Pump. Die fertig angelegte synthetische Exportdatei bleibt unverändert. Das ist kein Apple-, Sensor-, Routing- oder UIKit-/Providerbeleg. Der vorhandene Core-/Dateiexport-Prüfclient wird als Regression weiter verwendet.

Die normale iOS-Mikrofonfactory bleibt unverfügbar. Als Nächstes fehlen die ausdrücklich freigegebene Raum-/Quellenwahl und die begrenzte, abbrechbare Anforderung vom synchronen Session-Arbeiter zum vorhandenen Hauptthread-Session-/Quellenbesitzer. Verspätete Antworten dürfen keine Source auf main fallen lassen. Beim Schließen müssen noch anstehende Factory-Anfragen beendet werden, bevor der Worker auf seinen tatsächlichen Join wartet; Native Session-Rücknahme ist an die bestehende Auswahlrücknahme anzuschließen. Ein Fallback nach beendetem Slint-Loop muss native main-queue-Anforderungen ebenfalls verarbeiten können. Die Quellen-/Session-/AudioQueue-Laufzeitlogik und ihr tatsächlicher Source-Join bleiben unverändert. Bei Maczugang aus Frage #264 zuerst sh scripts/native-macos-devices-check.sh, dann die iOS-Prüfungen; Fragen #261/#264 bleiben offen.

Vertrag: [Apple: CFRunLoopRunInMode](https://developer.apple.com/documentation/corefoundation/cfrunloopruninmode%28_%3A_%3A_%3A%29) beschreibt einen aktuellen Thread-Modus mit begrenzter Laufzeit und unterschiedlichen Rückkehrgründen; commonModes ist kein ausführbarer Modus. Die C-Signatur wurde zusätzlich mit dem [von Apple veröffentlichten CFRunLoop.h](https://raw.githubusercontent.com/apple-oss-distributions/CF/main/CFRunLoop.h) abgeglichen; dieser historische Header ersetzt die vorbereitete Prüfung gegen ein tatsächliches iOS-SDK nicht.

## Fortsetzung 260: begrenzte Worker/main-Brücke und PRIDE-Zugang

Die private Brücke stellt vorhandene synchrone Live-/Original-Factories für den bestehenden Session-Arbeiter bereit. Eine Anfrage, ein begrenzter Antwortkanal und ein zusammengefasster asynchroner Hauptthread-Auftrag; höchstens zwei Sekunden Antwortwartezeit mit Lifecycle-/Abbruchprüfung im wartenden Aufrufer, kein neuer Produktionsworker oder Timer. Synchrone Aufrufe am Besitzer-Hauptthread werden sofort abgewiesen. Native Sessionvorbereitung und Rücknahme bleiben dort; über den Kanal gehen ausschließlich Rust-Access-Daten. Die tatsächliche Source wird auf dem bisherigen Aufrufer erzeugt und dort verworfen/gejoint, niemals als verspätete Kanalantwort auf main.

Ein geschlossenes oder durch Suspend/Resume veraltetes Scope sperrt Zugriff sofort. Timeout, verlorener Empfänger, alte/falsche Besitzerzustellung und Dispatcherfehler/Panik können keinen neuen Source-Start freigeben. Die Anfrage-ID verhindert, dass eine abgewiesene zweite Anfrage den noch laufenden vorherigen Source entwertet. Während nativer Vorbereitung kann close reentrant nur Rust-Gates sperren; native Rücknahme folgt nach Ende der laufenden Ausleihe. Vergiftete Mutex-Zustände sperren den Scope. Keine Standardquelle, persistierte UID, automatische Reautorisierung oder Wiederaufnahme.

Der vorhandene Source-Joinbeleg hat einen optionalen einmaligen Rust-Weckruf. Erst der tatsächliche Source-Threadjoin (auch nach abgebrochenem close-Future) setzt den Zustand und weckt main für Rücknahme. Ended oder Stop genügt nicht. Benachrichtigungspaniken werden gefangen, damit die vorhandene joined-Ergebnis-/Condvar-Publikation nicht übersprungen wird. Unbestätigtes Dispose/Threadende und native Rücknahmefehler halten die bestehende Prozessquarantäne ohne erneuten Versuch. Sessionfehler behalten einen eigenen typisierten Source-Fehler; kein erfundener OSStatus.

Der native Dispatcher verwendet die vorhandene dispatch2-Hauptqueue, ein generationengeprüftes schwaches main-only Register und Autoreleasepool. Seine Jobs tragen keinen nativen Besitzer, keine Source und keine Slint-Fensterreferenz. Damit ist er unabhängig vom Slint-Eventproxy; der vorherige CoreFoundation-Fallback kann noch anstehende Mainqueue-Arbeit verarbeiten. Native Apple-SDK-/Rust-/Link- und Laufzeitbelege sind hierfür noch nicht vorhanden. Die normale iOS-Factory bleibt gesperrt: ausdrückliche Raum-/Quellenfreigabe, schließende Factory-Abweisung und Session-Rücknahme müssen als nächster Schritt an den bestehenden Auswahl-/Schließbesitzer angeschlossen werden. Gemeinsame Playback-Session und reale iOS-Medien-/Provider-/Hardware-/Mischsitzungsabnahme bleiben offen.

Neue portable Tests verwenden die tatsächlichen bestehenden Source-Threads und den bisherigen synthetischen Session-Backend. Sie prüfen begrenzte Anfragen, Timeout/späte Antwort, main-Aufruf, explizite Live/Original/Live-Folgen, reentrantes Schließen, alten Besitzer, Lifecycle-Rennen, Abbruch nach Access vor Source, Ended vor echtem Join, abgebrochenen Close, Quarantäne und fehlerhafte Benachrichtigung. Diese Prüfläufe ersetzen keinen AVAudioSession-/AudioQueue-Gerätebeleg.

Nutzerkommentar #334 erlaubt jetzt PRIDE für macOS/iOS und ausdrücklich eigene Untertickets wegen Laptop-Sleep/Wake. PRIDE.agent-manager meldet Codex/default ready und macOS Apple Silicon. Zwei delegierte Aufträge erhalten den festen Host und konkrete Fragen/Watches/UTC-Termine für Wiederaufnahme; schwere Builds nacheinander. Frage #264 nach Maczugang ist damit beantwortet, #261 für Ordnerlauf/physische Pixel8-/Edge-/Wärmemessung bleibt offen. Zuerst auf PRIDE sh scripts/native-macos-devices-check.sh --offline auf exakt übertragenen eingefrorenen Quellen versuchen, danach iOS-SDK-/ABI-/Rust-/Linkprüfung. Keine Buildartefakte anhängen, Signierung, Installation oder Veröffentlichung. Toolchain-Readiness ist kein bestandener Build.

Nachtrag zu Fortsetzung260, Nutzerantwort #339: Vollständiges Xcode aus dem offiziellen Mac App Store samt benötigter iOS-Plattform/SDKs und normalen Erststartkomponenten sowie der große Download sind ausdrücklich freigegeben. Ausschließlich TASK-0174 ist Installationsbesitzer auf PRIDE; TASK-0175 beobachtet seinen Abschluss und beginnt danach mit iOS-Prüfungen. Keine Doppelinstallation/neues Ticket/erneute grundsätzliche Freigabe. Speicher vorher prüfen und Nutzer-/Produktivdaten erhalten. Tatsächlich unverfügbare Apple-Anmeldung,2FA oder manuelle Lizenzzustimmung konkret melden. Die frühere Zugangsfrage #264 und die neue Bereitstellungsfrage #338 sind beantwortet; nur #261 bleibt offen. Minimales Rust ist im macOS-Buildauftrag freigegeben. Der erste Mac-Gesamtcheck wurde tatsächlich versucht und scheiterte am fehlenden vollständigen Xcode; vorhandene SDK-Teilprüfungen ergeben korrigierbare ABI-/API-Befunde. Noch kein abgenommener Mac-/iOS-Rust-/Link-/Gerätelauf. Diese neue Freigabe betrifft Entwicklungswerkzeuge; keine LocalTake-Signierung, Installation, Veröffentlichung oder Buildanhänge.

## Fortsetzung262: einmalige iOS-Quellen- und Raumfreigabe

Die private Worker/main-Brücke ist jetzt an den vorhandenen Auswahlbesitzer und dessen Raum-Consent angeschlossen. Die UID wird direkt aus dem bereits festgelegten Sources-Adapter übernommen; ein zweiter frei wählbarer Factory-Bezeichner entfällt. In Raum-/Originalmetadaten bleibt das generische Mikrofonlabel. Eine ausdrücklich vorbereitete iOS-Auswahl allein liefert noch keine verwendbare Factory. Erst freeze bindet genau einen Raum. Beim Ende des Consent werden alle dazugehörigen Live-/Original-Factories gesperrt, bevor die Auswahl entsperrt wird. Behaltene Specs oder Factory-Kopien, erneutes freeze derselben alten Auswahl und ein späterer anderer Eingang können die alte Freigabe nicht reaktivieren. Vor-/Nachprüfung um die Source-Erzeugung schließt auch ein zeitgleiches Raumende aus; verworfene Sources werden auf ihrem bisherigen Aufrufer gejoint.

Das Entfernen einer Auswahl und Raumende führen ausschließlich Rust-Abbruch aus: keine SDK-Aufrufe, Dispatcherzustellung oder Source-Destruktion unter dem Auswahlmutex. Ein Hauptthreadbesitzer hält die native Brücke separat. Der bestehende SessionClose führt den einmaligen Abbruchhaken vor Stop und Worker-Join aus. Damit kann eine auf main wartende Factory sofort abbrechen, während der Eventloop weiterläuft. Erst nach dem tatsächlichen Session-Workerjoin prüft main die vorhandenen Source-/Queue-/Session-Rücknahmebelege und räumt danach die Auswahl auf. Pending erhält den Besitzer; ein unbestätigter nativer Release bleibt gecacht und quarantänisiert. Stop/Ended oder ein verworfener Close-Future werden nicht als Join gewertet. Das entspricht der getrennten Abschluss-/Synchronisationsgrenze von [Rust JoinHandle::join](https://doc.rust-lang.org/std/thread/struct.JoinHandle.html#method.join).

Die neue native Auswahlfunktion ist bewusst noch nicht durch die normale Geräte-UI aktiviert. Die normale iOS-Mikrofonfactory, Auswahlunterstützung und Hinweise bleiben unverändert gesperrt, bis aktueller Apple-Rust-/SDK-/Linknachweis, UI-Freigabefluss und gemeinsame Playback-Session belegt sind. Main installiert nur einen leeren Rust-Besitzer und die Schließhaken; weder Geräteabfrage, Berechtigungsfrage noch Audio-Session werden dabei gestartet. Kein neuer Produktionsworker, Timer, Sensor-/Appstart oder Default-Eingang. Portable Tests benutzen bestehende synthetische Backends und tatsächliche Source-Threads; sie ersetzen keinen AVAudioSession-/AudioQueue-/iOS-Gerätebeleg.

PRIDE meldet in Hauptkommentar348 tatsächlich Xcode27.2/27B52, drei SDKs27.2, verfügbare ARM64-iOS-Runtime27.2 und Rust1.99.1 samt aarch64-apple-ios/aarch64-apple-ios-sim. TASK-0174 bleibt alleiniger Installationsbesitzer; keine erneute Grundsatzfreigabe oder zweite Installation. Die tatsächlichen Mac-Rust-/Slint-/device_probe-Läufe warten noch auf freie fremde Compilerlast, iOS folgt seriell in TASK-0175. Diese Bereitschaftsmeldung ist kein bestandener Rustbuild oder Gerätebeleg. Neue lokale Quellen benötigen vor einer entsprechenden Apple-Abnahme einen exakten, begrenzten Deltaabgleich. Frage261 zu echtem Ordnerlauf/Pixel8-/Edge-/Wärme bleibt offen. Gemeinsame Playback-Session und Hardware-/Mischsitzungsabnahme bleiben Teil der unabhängigen Fortsetzung.

## Fortsetzung263: gemeinsamer iOS-Sessionbesitzer und echte Ausgangs-Joins

Der private AVAudioSession-Besitzer kann jetzt neben einer Eingangsquelle genau einen Ausgangsworker halten. Beide Rollen besitzen getrennte Generationen, Reservierungen und tatsächliche Joinbelege. Die native Freigabe wartet auf beide tatsächlichen Threadjoins und bestätigte Queue-Rücknahme. Ein Queue-Stop, ein fertiger Threadkörper, ein verworfener Join-Future oder eine verlorene Freigabequittung reichen nicht. Unbestätigtes Dispose, Workerpanik oder vergiftete Quittungsspeicherung bleiben dauerhaft quarantänisiert; ein späterer Erfolgsbericht überschreibt keinen vorherigen Fehler. Abbruch und Generationenprüfung bleiben Rust-only. Benachrichtigungspaniken dürfen einen bereits belegten Join nicht unterschlagen.

Während eine Ausgabe weiterläuft, kann der vorhandene Sources-Besitzer nach tatsächlichem Eingangsjoin dieselbe Session für Live/Original/Live weiterverwenden. Er prüft weiterhin exakte Eingangskennung, Format, aktuellen Ausgang, Berechtigung, Lifecycle und Ereignisgeneration, ohne Kategorie, Aktivierung oder bevorzugten Eingang erneut zu setzen. Jede neue Eingangsquelle erhält eine neue Generation; veraltete Access-Prüfungen können die laufende neue Quelle/Ausgabe weder freigeben noch durch eine bloße Prüfung beenden. Umgekehrt beendet ein sauberer Ausgangsjoin eine noch laufende Eingangsquelle nicht. Ein erneutes ausdrückliches Ausgangsvorhaben bekommt eine neue Ausgangsgeneration. Erkannte Routen-/Formatänderung oder kurze Unterbrechung sperrt beide Rollen, ohne Ersatzquelle oder automatische Reaktivierung.

Der bestehende Playback-Worker trägt den Ausgangsbeleg über seine vorhandene tatsächliche JoinHandle::join-Grenze. Ein Anbieter markiert vor dem ersten Queue-erzeugenden FFI die möglicherweise lebende Queue und erst nach Stop/Drain/Dispose ihren bestätigten Abschluss. Auch fehlgeschlagene Teilkonstruktion muss diesen Vertrag erfüllen. Der Worker wartet weiter auf seinem bisherigen Thread; kein neuer Produktionsworker oder Timer. Unterbrechung während Vorbereitung oder Wiedergabe schaltet die bestehende Audioanzeige über deren Fehlerpfad aus. Reine Eingangsbackends lehnen einen Ausgangswunsch ab, ohne die laufende Eingangsfreigabe zu entwerten.

Der neue, separat aufrufbare native Duplex-Konstruktor verwendet PlayAndRecord plus Measurement, Optionen0; die vorhandenen Record-only-Konstruktoren und passive/aktive Eingangsprüfung behalten ihre bisherigen Verträge. PlayAndRecord unterstützt gleichzeitigen Eingang/Ausgang und verlangt Aufnahmefreigabe; Measurement minimiert Systemverarbeitung und kann den Ausgabepegel senken ([Apple Kategorie](https://developer.apple.com/documentation/avfaudio/avaudiosession/category-swift.struct/playandrecord), [Apple Modus](https://developer.apple.com/documentation/avfaudio/avaudiosession/mode-swift.struct/measurement)). Es wird keine Mischung mit anderen Apps, Lautsprechererzwingung oder Hintergrundberechtigung automatisch gesetzt. Vor Deaktivierung müssen alle Audioobjekte enden; Apple beschreibt sonst isBusy mit möglicher Zustandsänderung ([Apple Aktivierung](<https://developer.apple.com/documentation/avfaudio/avaudiosession/setactive(_:options:)>)). Die iOS-SDK-Fixture prüft zusätzlich PlayAndRecord, Ausgangsroute und den signed-NSInteger-Kanalgetter; auf ENVY kann sie nicht tatsächlich gegen Apple kompilieren.

Dies ist eine geprüfte Lebensdauerintegration, noch keine verfügbare normale iOS-Wiedergabe oder Mikrofonaufnahme. Der native iOS-Ausgangsrenderer, gemeinsame Worker/main-Ausgangsanfragen und die Verbindung des sichtbaren Freigabeflusses fehlen weiter. Der normale Playback-Backend und Mikrofonfactory bleiben unverändert gesperrt; keine Plattformfähigkeit aus einem synthetischen Backend ableiten. Portable Tests benutzen den echten bestehenden Source- und Playback-Worker mit synthetischem Session-/Output-Backend, ohne Sensor oder Ausgabe. Aktuelle Apple-Rust-/SDK-/Link- und reale Hardware-/Mischsitzungsnachweise müssen noch folgen.

PRIDE bleibt der feste, derzeit vom AgentManager getrennte Host. TASK-0174 besitzt Mac/Toolchain, TASK-0175 folgt nach tatsächlichem Mac-Lastende seriell mit iOS. Bestehende Quellen-Deltaabgleiche, Hashes und Watches erhalten; keine fremde Last stoppen, keine zweite Installation oder erneute Nutzerfreigabe339. Frage261 für Ordner-/Pixel8-/Edge-/Thermiknachweis bleibt offen. Gesamtauftrag zur unabhängigen Umsetzung fortsetzen.

## Fortsetzung264: nativer iOS-Ausgabeadapter und begrenzte Worker/main-Anfragen

Der private iOS-Ausgabeadapter verwendet jetzt dieselbe begrenzte AudioQueue-Engine wie macOS: drei feste960-Frame-Puffer, interleaved Float32/Stereo bei48kHz als Clientformat, begrenzte freie Indizes und gemeinsame PCM-Prüfungen. Die native Queue entsteht auf dem bestehenden Playback-Worker über AudioQueueNewOutputWithDispatchQueue. Die eingefrorene AVAudioSession-Hardwareroute bleibt davon getrennt; Hardwarekonvertierung gehört dem SDK. Auf dem Worker werden keine AVAudioSession-Objekte verwendet und keine Ersatzroute oder Kategorie gesetzt. Der iOS-Adapter beobachtet das Queue-Streamformat; Routen-/Lifecycle-/Interruption-Nachrichten kommen weiterhin vom gemeinsamen Hauptthreadbesitzer. Die vorhandene Mac-Implementierung und deren SDK-Fix bleiben erhalten; nur die gemeinsame Engine erhält den Freigabebeleg und plattformneutrale Fehlertexte.

Apple beschreibt synchrones AudioQueueDispose mit immediate=true als Ende der Queue samt Puffern und weiterer Callbacks ([Dispose](<https://developer.apple.com/documentation/audiotoolbox/audioqueuedispose(_:_:)>)); der Adapter hält zusätzlich den seriellen Dispatch-Drain ein. Erst danach meldet die Engine den tatsächlich bestätigten Stop/Dispose/Drain. Fehler bleiben dauerhaft unbestätigt; bei fehlgeschlagenem Dispose bleibt die native Registrierung samt Permit erhalten. Diese Meldung ersetzt den vorhandenen tatsächlichen Workerjoin nicht. Teilkonstruktionsfehler durchlaufen denselben Rücknahmeweg, die erste Queue-FFI ist vorab im Sitzungsbeleg markiert. AudioQueueNewOutputWithDispatchQueue ist eine iOS-API ([Apple](<https://developer.apple.com/documentation/audiotoolbox/audioqueuenewoutputwithdispatchqueue(_:_:_:_:_:)>)); die SDK-Fixture ergänzt die exakten Outputblock-/Konstruktor-Typen, ohne ihre bisherigen Checks zu ersetzen. Tatsächliche Apple-Kompilation bleibt erforderlich.

Die bestehende Eingangsbrücke erhält genau einen zusätzlichen Ausgabeauftrag mit eigener Antwort, Phase und Zwei-Sekunden-Grenze. Nur ein Rust-OutputAccess geht vom Hauptthread an den vorhandenen Worker; dort bindet er vor Anbieteraufbau seinen einmaligen Joinbeleg. Die Hauptthread-Session kann ausdrücklich zuerst für Ausgabe vorbereitet werden und danach denselben gewählten Eingang für Live/Original/Live verwenden. Ein noch nicht beanspruchter beantworteter Ausgabeauftrag hält seine Vorbereitung fest; ein späterer Eingangsauftrag darf sie nicht vorher aufräumen. Ein voller, abgebrochener oder verspäteter Auftrag darf keinen neuen Anbieter starten. Kein Mutex liegt über nativen Sessionaufrufen oder Output-Drops. Queue-/Workerende weckt denselben bestehenden Hauptthreadbesitzer.

Room.playback_factory bindet die Ausgabe an dieselbe einmalige Auswahl-/Raumfreigabe. Kopierte Factories und alte Räume verlieren ihre Berechtigung bei Raum- oder Auswahlende und können diese später nicht erneuern. Der getrennte native choose_duplex/install_duplex-Weg bereitet nur den neuen ausdrücklichen Vertrag vor; vorhandene Record-only-Standardwege bleiben erhalten. Normale DeviceUi, main und Standard-Playbackfactory sind weiterhin unverändert: Der sichtbare gemeinsame Freigabe-/Inventar-/Auswahlfluss und seine Factory-Verbindung fehlen noch. Somit ist dieser private Adapter implementiert, aber keine normal verfügbare iOS-Aufnahme/Wiedergabe oder Geräteparität behauptet.

Gezielte portable Tests nutzen den bestehenden echten Playback-Port/-Worker und Source-Join sowie synthetische Session-/Queueanbieter. Neue Fälle decken Ausgabe zuerst, Live/Original/Live, beide Joinreihenfolgen, volle/verspätete Aufträge, beantwortete Freigaben vor Claim, alte Raumfactories und unbestätigte Stop-/Dispose-Freigaben ab. Keine Sensor-, App-, Simulator- oder Hardwareausführung auf ENVY. Die bestehenden PRIDE-Tickets174/175 prüfen nach Wiederverbindung aktuelle Quellenpins seriell Mac vor iOS; die Apple-Werkzeuge sind laut348 bereit, neue Compiler-/Linkbefunde fehlen. Keine zweite Installation oder Buildanhänge. Frage261 und die bestehenden realen Ordner-/Pixel8-/Edge-/Thermik-/Files-/Routen-/Mischsitzungsnachweise bleiben offen; Gesamtauftrag weiter Todo.

## Fortsetzung265: raumgebundene iOS-Playbackfactory im tatsächlichen Startpfad

main verwendet für iOS jetzt eine Factory, die beim Aufbau des zunächst stummen Playback-Ports genau einen unveränderlichen Freigabeplatz für diese Raumöffnung reserviert. Die bestehende Core-Session erstellt ihren Playback-Port vor dem Recorder; dessen vorhandenes media_recorder::selected/source_choices::freeze bindet anschließend denselben konkret gewählten iOS-Eingang und die Ausgabe. Unter dem Auswahlmutex werden nur Rust-Kennungen und Backend-Closures gebunden, keine native Session, Queue, Ausgabe oder Joins. Windows-/Android-/Mac-Standardfactories behalten ihren bisherigen Weg; Core selbst bleibt unverändert.

Die Kennung ist die gehaltene Identität dieser expliziten Input-Auswahl, keine erneute Suche nach einem gleichnamigen Gerät und kein Vergleich allein anhand der UID. Selbst Entfernen und erneutes Auswählen derselben UID validiert den alten Port nicht. Nach freeze enthält dessen OnceLock genau das Backend des einen Room; spätere Ausgabe-Worker lesen niemals die aktuelle globale Quellenwahl. Room-/Inputende sperrt erhaltene Backendkopien und erneutes Einschalten eines alten Ports, auch während bereits ein neuer Raum mit derselben UID freigegeben ist.

Ein zweiter Port kann den offenen Platz nicht übernehmen. Ein vor Bindung geschlossener Port kann durch einen frischen Platz ersetzt werden; sein alter Platz bleibt geschlossen. Explizites Leeren der Quellenwahl verwirft einen noch ungebundenen Platz. Ohne konkrete iOS-Eingangsfreigabe, nach Auswahlwechsel oder bei unerwarteter Recorder-vor-Playback-Reihenfolge wird kein Standardausgang oder späterer Raum verwendet. Das anfängliche Portobjekt ist stumm; auch das reine Binden erzeugt keine native Session oder Ausgabe. Ein bewusstes Einschalten vor vollständiger Bindung meldet einen Fehler und verlangt erneutes Einschalten.

Die Ausgabe bleibt über die bestehende room-owned Playback-Port-/Worker-Lebensdauer an dieselbe Input-/Output-Session und deren tatsächliche Join-/Queuebelege gebunden. Die neue Factory wird in main vor dem Sessionworker als reine Rust-Closure gebaut und dann im vorhandenen run_with_lifecycle-Aufruf verwendet. Der tatsächliche Core-Aufbau ist in packages/native-core/src/session.rs nachgelesen; eine künftige Änderung seiner Reihenfolge führt im Adapter zum gesperrten Zustand. Keine Core-API oder Paket-/Lockänderung.

Neue portable Fälle verwenden die tatsächlichen Playback-Port-/Source-Worker mit synthetischer Session und Ausgabe: Bindung vor erstem nativen Zugriff, ein gemeinsamer Sessionbesitzer, gleiche UID mit anderer Auswahlidentität, doppelte/geschlossene Ports, Quellenleerung, falsche Reihenfolge, alte gebundene Backends neben einer neuen Raumfreigabe und Raum ohne iOS-Eingang. Damit ist die Factory-Zuordnung implementiert. Der sichtbare iOS-Freigabe-/Inventar-/Auswahlfluss und tatsächliche Apple-Rust-/SDK-/Link-/Geräteabnahme fehlen weiterhin; DeviceUi und Mikrofon-Auswahlflags bleiben unverändert gesperrt. Kein verfügbarer normaler iOS-Aufnahme-/Wiedergabebetrieb behauptet, kein App-/Sensor-/Simulatorstart. PRIDE174/175 bleiben die bestehenden seriellen Apple-Prüfungen; Frage261 für reale Ordner-/Pixel8-/Edge-/Thermiknachweise bleibt offen. Gesamtauftrag weiter Todo.

## Fortsetzung266: Kandidatenfluss für ausdrückliche iOS-Eingangswahl

Der optionale Auswahlbesitzer und seine echten synthetischen Slint-Callbacks sind unter [iOS-Eingänge](ios-input.md#fortsetzung266-geprüfte-eingangsliste-und-sicherer-auswahlfluss) beschrieben. Passive oder veraltete Listen erlauben keine Wahl; native Rücknahme läuft außerhalb des Auswahlmutex und wartet tatsächliche Joins. Normaler main bleibt bis geprüften aktuellen Apple-Rust-/SDK-/Linkbefunden im bisherigen Metadatenmodus. Kein normal verfügbarer iOS-Aufnahme-/Wiedergabe- oder Gerätepass behauptet.


## Fortsetzung276: reproduzierbare iOS-Rust- und Dependencykorrektur

Stand 11.11.2026. Die zwei auf PRIDE bereits für Device und Simulator geprüften
Appkorrekturen sind jetzt im Elternquellstand: der explizite Pfad zum vorhandenen
`playback_macos/ios.rs` und der konkrete `UIWindowScene`-Typ beim bestehenden
Zeigervergleich. Der zweite Ausdruck wurde anschließend nur mit Rustfmt
formatiert. Die ursprünglichen Kind-Nachherbytes bleiben im Prüfbeleg erhalten.
Der normale iOS-Einstieg bleibt Metadaten-only; Originalvideo, VideoToolbox und
Orientierungsdarstellung sind damit noch nicht freigegeben.

`scripts/native-ios-build.bash` verwendet nun den privaten
`scripts/native-ios-nix.mjs`-Helfer. Er liest das bereits vorhandene, durch
Cargo.lock gesperrte nix-0.31.3-Archiv und prüft dessen SHA256
`cf20d2fde8ff38632c426f1165ed7436270b44f199fc55284c38276f9db47c3d`.
Das Archiv wird weder heruntergeladen noch im gemeinsamen Cache verändert.
Alle126 regulären Dateien werden begrenzt und mit sicheren relativen Pfaden
gelesen; Links, unerwartete Einträge und abweichende Bytes werden abgewiesen.
In einer eigenen Kopie unter dem Buildausgabeordner ändern sich ausschließlich
fünf cfg-Gates in zwei Quelldateien: KextControl, UtunIfname sowie der zugehörige
CString-Import, GetCString und dessen Impl sind auf macOS begrenzt.
Die zwei Nachher-SHAs stimmen exakt mit dem bereits tatsächlich auf iOS
kompilierten Kind-Fix überein. Alle124 übrigen Dateien und Cargo.toml bleiben
bytegleich. Kein Lint wird unterdrückt, keine Paketversion oder Featureauswahl
geändert.

Ein eigener Cargo-Konfigurationspfad wählt diese Kopie ausdrücklich über die
begrenzten [Cargo-paths-Overrides](https://doc.rust-lang.org/cargo/reference/overriding-dependencies.html#paths-overrides).
Weder Projekt-/globale Cargo-Konfiguration noch Registryquellen werden dafür
überschrieben. Vor und nach jedem Cargo-Aufruf werden Lockidentität, alle126
Dateien und der Konfigurationsinhalt geprüft. Wiederverwendung verlangt denselben
vollständigen Zustand; beschädigte oder unvollständige Kopien bleiben zur
Diagnose erhalten und werden nicht automatisch repariert. Fehlende gecachte
Archive sind ein Offlinefehler, keine automatische Installation.

Checks verwenden standardmäßig `target/localtake-ios-deps` beziehungsweise den
gesetzten CARGO_TARGET_DIR. Xcode verwendet seinen vorhandenen eigenen
Derived-Ordner. Der bestehende Mac-/SDK-/Rust-Ziel- und Signierungscheck bleibt
vorangestellt. Die endgültige Rust-Verknüpfung erfolgt nun mit
`cargo rustc ... -- -C link-arg=-Wl,-no_adhoc_codesign`, damit auch ld keine
Ad-hoc-Signatur erzeugt. CODE_SIGNING_ALLOWED=NO bleibt erforderlich; keine
Installation oder Ausführung folgt daraus.

```sh
node --test scripts/native-ios-build.test.mjs scripts/native-ios-nix.test.mjs
bash scripts/native-ios-build.bash --check aarch64-apple-ios
bash scripts/native-ios-build.bash --check aarch64-apple-ios-sim
```

Auf ENVY bestanden zwölf Node-Fälle. Sie prüfen das echte gesperrte Archiv,
exakte Nachherpins, Wiederverwendung, beschädigte Archive/Quellen/Config/Lock und
den Fehlererhalt. Ein ausdrücklich synthetischer Werkzeugharness prüft die
Device-/Simulator-Checks, beide Release-Simulatorarchitekturen, Configübergabe,
Jobs2, Offline/Locked, fehlende Ad-hoc-Signierung und Weitergabe von Cargo-Exit101.
Er ist kein Mac-, SDK- oder App-Build. Zwei anfängliche Harnessfehler betrafen nur
Git-Bash-PATH beziehungsweise Windows-/POSIX-Pfade; ursprüngliche Ausgaben und
Quellstände sind erhalten. Produktgrenzen wurden dafür nicht verändert.

Zusätzlich liefen zwei echte Cargo-Metadatenbefehle locked/offline für das
iOS-Ziel auf ENVY. Cargo wählte nachweislich die private nix-Kopie. Alle512
Pakete, Versionen, Abhängigkeiten, Features und Resolver-Verbindungen stimmen
überein, nachdem ausschließlich der neue nix-Paketursprung samt Dateipfaden
auf den ursprünglichen Registryursprung abgebildet wurde. Cargo.lock blieb
vollständig gleich. Das ist kein Compiler- oder Apple-SDK-Nachweis.

Die vorherigen tatsächlichen zwei iOS-Rustchecks und zwei unsignierten
Device-/Simulator-App-Links auf PRIDE gelten genau für die erhaltene
595-Kandidatenkopie mit dem isolierten Fix, nicht für diesen neuen Stand.
Beide Apple-Tickets haben inzwischen die Fixture275-Quelle übernommen; neue
Quellen dürfen keinen laufenden eingefrorenen Abschnitt verändern. Der gesamte
fremde0176-Abschnitt und danach die gegenseitige Mac-/iOS-Phasengrenze bleiben
vor neuer Compilerlast zu prüfen. Reale Geräte-/Lifecycle-/Medienabnahme und
Frage261 bleiben offen. Gesamtauftrag Todo. Prüfbericht:
`work/task155-ios-build-repair-verification.json`.
