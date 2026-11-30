# iOS-Kameraoriginale

Stand 13.11.2026, TASK-0155 /378. Livebild und Originale verwenden dieselbe feste Ausrichtung, exakte Ausgangsmaße und ungespiegelte Pixel. Originalmetadaten unterscheiden alle vier Winkel ausdrücklich; gleiche Bildmaße allein reichen für 0°/180° oder 90°/270° nicht. Ein Originalworker mit dem anderen Winkel wird vor SDK-Erzeugung abgewiesen. 720p/1080p/2160p, Uhrfakten, Bitraten und Speichergrenzen bleiben erhalten. Der vorhandene AVFoundation-DataOutput dreht die Pixel; kein zusätzlicher Rust-Rotationspuffer, Worker, Timer oder KVO-Beobachter. Der kurzlebige Coordinator wird vor Rückkehr aus der Kamerawahl freigegeben. Checkbox, Status und Liste allein erzeugen ihn nicht.

Die normale iOS-Kameraauswahl bietet jetzt „Ausrichtung bei Kamerawahl automatisch übernehmen“. Nur die ausdrückliche Wahl einer aufgelisteten Kamera liest deren RotationCoordinator-Winkel. 0°, 90°, 180° und 270° werden exakt übernommen; unbekannte oder nicht passende Winkel führen zu einer verständlichen Ablehnung ohne Ersatzwahl. Die Auswahl bleibt für den Raum fest. Für eine neue Lage den Raum trennen und die Kamera erneut bestätigen; keine laufende Aufnahme ändert still ihre Geometrie. Manuelle 0°-/90°-Wahl bleibt verfügbar.

148 verschiedene gezielte portable Rust-Fälle bestanden, darunter acht neue; zehn bestehende optierende Fälle bleiben ignoriert. Alle 1307 bisherigen Testnamen sind erhalten, Inventar 1315. Der normale unsignierte iPhoneOS-ARM64-Xcode-App-Build, Cargo, der tatsächlich abgewartete Worker und die unabhängige Paketprüfung enden mit Exit 0. Mindestziel iOS 17.0, SDK 27.2, cfg(test) aus, Defaultfeatures, offline/locked, zwei Jobs und strikter FFI-Pass. Die neue Objective-C-SDK-Fixture besteht gegen arm64/iOS 17 mit -Werror. 595 bytegenaue native Eingaben, 6.427.775 Bytes; das vollständige Paket enthält drei Dateien mit insgesamt 146.182.467 Bytes. 75 Cargo-Warnungen bleiben, davon drei neue SDK-Methodennamen, sowie der bestehende generische Xcode-Zielplatzhalterhinweis. Die drei früher behobenen Paketwarnungen bleiben aus.

Die vier Winkel bleiben auch beim Archivabschluss und Hash-Reopen erhalten. Ein veralteter Winkel wird vor Kameravorbereitung abgewiesen, selbst wenn seine Bildmaße übereinstimmen. Bestehende Originale werden nicht umetikettiert. Der Gesamtauftrag bleibt Todo. Offen bleiben Android-Screen-Zeit-/Farbverträge, vollständige native Medien-/Mischsitzungsparität und praktische Kamera-/Lage-/UHD-/Dauerlast-/Geräte- sowie Release-/Archivabnahme. Die automatische Auswahl ist keine kontinuierliche Drehung innerhalb eines Raums. Der Nutzer prüft native Apps bei Bereitschaft; gestrichene Web-Handy-/Wärmetests bleiben gestrichen. Mac-Normalbuild und eigenständige Screenvorschau behalten 377-Herkunft, Windows/Android 376, Simulator 371. Die portablen SDK-/AVC-Ränder sind synthetisch; keine App, Kamera, Bewegungsabfrage oder sichtbares Fenster wurde bei dieser Prüfung gestartet.

Details: [iOS-Kameraausrichtung](ios-camera-orientation.md). Maßgeblich: work/task155-turn378-checkpoint.json, Prüfbericht und Originalindex. 52 exakte Text-/Metadatennachweise lokal gesichert; Programme bleiben auf PRIDE. .env und Cargo.lock bytegleich, .env nicht übertragen. Keine Installation, Signierung, Veröffentlichung oder Anhänge. Alle eigenen Buildprozesse und die an den jeweiligen Supervisor gebundenen temporären Wachhalter sind beendet.

## Historischer Stand 365: feste Kameradrehung

Stand 12.11.2026, TASK-0155 /365: Die normale Auswahl bindet jetzt auch ein
festes Hochformat mit Sensorrotation90° nach rechts, ungespiegelt und ohne
weiteren Display-/Muxtransform. Querformat verwendet weiterhin Rotation0.
Originalqualität720p ergibt720×1280,1080p ergibt1080×1920; Bildrate und Bitrate
bleiben erhalten.2160p-Hochformat wird vor SDK-Arbeit abgewiesen.

Die zwei Orientierungsmarker folgen den genauen Ausgangsmaßen. Kameraquelle,
Worker und gespeicherte Spur müssen dieselben Maße/Darstellung besitzen;
alte Marker werden nicht nachträglich umetikettiert. Die Wahl ist vor dem Raum
fest und bleibt auch während dessen tatsächlichem Abschluss gesperrt.
Keine automatische Geräte-/Schwerkraftdrehung. Details: [iOS-Kamera](ios-camera.md).

150 verschiedene gezielte portable Erfolge (149 A2 plus korrigierter neuer A3-
Archivfall); Produktcode A2/A3 gleich. Der vollständige Trackvergleich bildet
den JSON-Roundtrip auch im erwarteten Uhrwert ab. Der ursprüngliche Fehlerlauf
bleibt erhalten; alte Tests und Zeitregeln unverändert. Normale Windows-/Mac-/
Android-/iPhoneOS-Builds365-a3 tatsächlich0, Apple-Worker0. Das iOS-Executable
ist unsigniert,min17.0/SDK27.2,72 Warnungen, strenge Deklarationsprüfung bestanden.
Kein Xcode-App-Paket oder Geräte-/Sensor-/dekodierbarer Videolauf belegt.
Beleg: work/task155-turn365-checkpoint.json.

## Historischer Nachweis325

Aktueller Stand 12.11.2026,TASK-0155 /325: Normales iOS-main bindet die
ausdrückliche Kameraauswahl an die vorhandenen Live-/Originalraumfactories.
Der Quellstand322 ist auf PRIDE tatsächlich kompiliert und unsigniert gelinkt:
Exit0,arm64 Debug,min17.0/SDK27.2,72 Warnungen. Die unabhängige Parentreview325
bestätigt Originale und vollständiges Ende; TASK-0175 ist Done/archiviert.
Windows322-a2 mit84 gezielten portablen Fällen bleibt ein getrennter Nachweis.
Reale iOS-UI-/Sensor-/Geräte- und Mischsitzungsabnahme fehlen. Die älteren
Abschnitte behalten ihren datierten Stand; neue Anbindung in Fortsetzung322,
aktueller Apple-Zielbefund in Fortsetzung325.

Der separat aufrufbare Originalpfad verwendet die ausdrücklich gewählte iOS-Kamera, den vorhandenen Apple-Kameraowner und den gemeinsamen Video-/Dateiworker. Normales iOS-main und die Originalfactory der Raumquellenwahl bleiben gesperrt. Diese Implementierung erweitert den privaten Adapter; sie ist noch keine freigegebene normale Kamerafunktion.

## Freigabe und Bindung

Konstruktion öffnet weder Kamera noch Encoder. Vor jeder Originalsource muss bereits ein iOS-Originalworker für dieselbe PreparedTake-Identität, Clock-Origin und exakte NV12-Einstellung vorbereitet sein. Mac-Metadaten und veränderte Formate werden vor Kameravorbereitung abgewiesen. Der neue Worker verlangt die vollständigen iOS-Metadaten, einschließlich der festen Sensordarstellung: Rotation0, ungespiegelt, kein Displaytransform. Die Gerätekennung wird nicht automatisch in die Metadaten übernommen.

Live- und Originalfactories verwenden denselben Prozessplatz. Auswahl, Inventarliste, einmaliger Raumtoken und Lifecycle-Generation werden vor und nach Vorbereitung, Start und Bildkopie geprüft. Ein kurzer Suspend-/Resume-Zyklus oder eine spätere Wahl derselben UID erneuert keine alte Factory. Widerruf beendet die Aufnahme als Teilbestand; bereits kopierte, danach widerrufene Bytes gelangen nicht in den Originalworker.

Der Platz wird erst nach bestätigtem SDK-Stop, Delegate-Drain und tatsächlichem Owner-/Sourcethreadjoin frei. Ein fehlgeschlagener Stop behält die genaue Registrierung samt Delegate und Platz in Quarantäne; eine neue Auswahl umgeht diese Grenze nicht.

## Encoder und Originaldaten

Der bestehende VideoToolbox-Adapter ist jetzt auch für den privaten iOS-Pfad übersetzbar. Er verlangt Hardwarekodierung, verwendet begrenzte eigene NV12-Pixelpuffer und übernimmt genau eine bestätigte Ausgabe je Bild. Der vorhandene Callback-/Sessionbesitz und das Verwerfen fehlender oder unpassender Ausgaben bleiben erhalten. Apple beschreibt die [Hardwareanforderung](https://developer.apple.com/documentation/videotoolbox/kvtvideoencoderspecification_requirehardwareacceleratedvideoencoder) und den möglicherweise asynchronen [Ausgabeblock](<https://developer.apple.com/documentation/videotoolbox/vtcompressionsessionencodeframe(_:imagebuffer:presentationtimestamp:duration:frameproperties:infoflagsout:outputhandler:)>). Der Callback besitzt seine Ausgabe; er leiht keine später weiterverwendeten Pixelbytes aus.

Die geordnete Quelle behält ihre drei Aufnahmeplätze. Rohe rationale PTS, SDK-Dauer, Clockrelation, lokale Nanosekundenintervalle und Bildsequenz begleiten die AVC-Zugriffseinheit im vorhandenen SEI-Format. Explizite Mikrosekunden-Präsentationsintervalle ersetzen diese Erfassungsfakten nicht. Die Spur verwendet eigene nativeIosCamera-Metadaten; bestehende Mac-Spuren behalten ihre bisherigen Schlüssel und Werte. Verlorene Bilder, Lücken oder unbestätigte Abschlüsse bleiben Fehler bzw. Teilbestand.

Der Originalworker wird mit einem authentischen StartedTake gestartet und erhält den zugehörigen StoppedTake. Erst nach tatsächlichem Source-, Codec- und Dateithreadabschluss kann der übergeordnete Besitzer den gemeinsamen Abschluss schreiben. Der Hash-Reopen prüft die erhaltenen Dateien nach dieser Grenze.

## Tatsächliche Prüfung und Grenzen

Acht neue portable Fälle verwenden echte Source-/Owner-/Video-/Dateiworkerthreads mit ausdrücklich synthetischer SDK-Registrierung und strukturellem AVC-Testcodec. Sie prüfen drei geordnete NV12-Bilder samt rationalen SEI-Fakten nach realem Archiv-Reopen, falsche Take-/Format-/Plattformbindung, Widerrufe, kurze Lifecycle-Zyklen, Kopierwiderruf, gemeinsame Platzbelegung, blockierten Stop und Quarantäne. Die Testbilder des strukturellen Codecs sind kein decodierbarer Hardware-H.264-Nachweis.

Auf ENVY bestehen alle22 iOS-Kamerafälle sowie die betroffenen Screen-/Audio-/Kamera-/Encoder-/Writergruppen:597 unterschiedliche Erfolge, vier bestehende ausdrücklich ignorierte Fälle. Alle1186 bisherigen Testnamen bleiben erhalten; die Inventarliste enthält1196. Dreizehn iOS-Build-/Privatquellentests bestehen. Der neue dritte SDK-Vertrag bindet exakt denselben vorhandenen VideoToolbox-/CoreMedia-/CoreVideo-ABI-Vertrag gegen das jeweils echte iOS-SDK; ein abgewiesener Vertrag verhindert Cargo. Windows-Client und Geräteprobe wurden gebaut und nicht gestartet.

Der letzte tatsächliche Maclauf auf dem früheren602-Stand bleibt ein Negativbefund mit803 Erfolgen und sechs Fehlern. Die beiden Vorstartfixtures prüfen nun kausale Freigabe sowie den tatsächlichen SDK-Aufrufzeitpunkt; die Zwei-Spur-Fixture liefert ihr gesamtes deklariertes Aufnahmefenster. Die drei ursprünglichen Audio-Ursachen bleiben unbekannt. Neue Fehlerdiagnosen nennen Samplezahl, terminalen Source-State, Recyclingzahl und Ablauf; ein gezielter negativer Test hält die produktive Timestamp-Ablehnung bei verzögerten Callback-Batches aufrecht. Lokale Erfolge sind kein neuer Macpass.

Für diese neuen iOS-Produktzweige fehlen noch die aktuellen Device-/Simulator-SDK-, Rust- und unsignierten Linkbefunde. Die bereits angenommene601-Prüfung ersetzt sie nicht. Normale Raum-/Originalfreigabe, Portrait-/Landscape-Darstellung, reale gemischte Sitzungen und Geräte-/Sensorabnahme bleiben offen. Keine Kamera, native App oder Simulatorlaufzeit wurde für diese portablen Fälle gestartet. Die vollständigen lokalen Nachweise liegen unter work/task155-ios-original-verification.json.

## Privater Raumowner

Der zusätzliche private Spec::IosCamera übergibt den iOS-Spurtyp ausdrücklich an den gemeinsamen Aufnahmeowner. TrackSpec::IosCamera erzeugt die iOS-Metadaten und den dazu gebundenen Originalworker; eine ähnlich benannte normale oder Mac-Kamera wählt diesen Weg nicht. Der native Konstruktor verlangt die bereits ausdrücklich ausgewählte Kamera und ihren Raumtoken. Konstruktion öffnet keine Kamera. Normales iOS-main, die normale Quellenwahl und deren Originalgate bleiben unverändert geschlossen.

Der Recorder verwendet die bestehenden Start-, Stop-, Widerruf- und Joinwege. Nur der Originaleingang erhält die Original-Stummschaltung; dieser private Typ erzeugt keinen zusätzlichen Idle-Kamerafeed. Der gemeinsame Aufnahmeabschluss folgt erst nach tatsächlichem SDK-Stop, Delegate-Drain, Sourcejoin und Codec-/Dateiworkerabschluss. Ein Raumwiderruf erhält den bereits angenommenen Originalpräfix als Teilbestand.

Sechs neue portable Fälle prüfen den vollständigen privaten Raumweg: Metadaten und Hash-Reopen, getrennte ausdrücklich synthetische iOS-/Mac-Spuren unter einem gemeinsamen Abschluss, Raumwiderruf, echte Stop-/Joinbarriere bei abgebrochenem Await, Original-Stummschaltung und fremde Startidentität. Der Stoptest wartet kausal auf den Eintritt in den gehaltenen SDK-Stop. Der gespeicherte Aufnahmezeitraum wird mit der JSON-Darstellung des genau erklärten Fensters verglichen; rohe rationale Erfassungsfakten bleiben im unveränderten SEI-Vertrag.

Auf ENVY bestehen diese sechs Fälle und die betroffenen Recorder-/Screenraum-/Take-/Quellenwahl-/iOS-Sourcegruppen:114 unterschiedliche Erfolge und zehn bestehende ausdrücklich ignorierte Plattformfälle. Alle1196 bisherigen Namen bleiben erhalten, das Inventar enthält1202. Normaler Windows-Client und Geräteprobe wurden erneut gebaut und nicht gestartet. Der erste neue Testvergleich hatte eine einzelne JSON-f64-Rundungsabweichung; dieser tatsächliche Negativlauf sowie der frühere Compilerfehler bleiben mit Quellen, Ausgaben und Fehlbinary erhalten.

Die neuen privaten Raumzweige sind noch nicht aktuell auf Apple übersetzt oder auf Geräten geprüft. Die getrennt an PRIDE übergebene606-Quelle bleibt unverändert; ihre beauftragten Prüfungen werden durch diese spätere lokale Fortsetzung nicht ersetzt. Portrait-/Landscape-Vertrag, normale UI-Freigabe und physische Abnahme bleiben offen. SDK-Verbindungsrotation0, ungespiegelte Sensordaten, Clock-/Callbackbedingungen und alle Build-/Lock-/Manifestvorgaben sind unverändert. Nachweise:work/task155-ios-room-original-verification.json.

## Einmalige private Originalwahl

Die ausdrücklich private Originalwahl bindet beim Freeze beide Factories an genau denselben neuen Raumtoken. Der eingefrorene Typ bleibt IosCamera bis zum iOS-Originalworker; die vorhandene IdleVideo-Route kann die getrennt freigegebene Livefactory benutzen. Die normale add/replace-Wahl behält ihre bisherige Originalsperre. Freeze, Konstruktion und Auswahl öffnen keine Kamera. Raumende, erneute Wahl und ein kurzer Lifecycle-Zyklus können keine behaltene alte Factory erneuern. Der gemeinsame Kameraplatz bleibt bis nach tatsächlichem Stop, Drain und Threadjoin belegt.

Sechs zusätzliche portable Fälle prüfen diesen gesamten Wahl-/Freeze-Weg mit ausdrücklich synthetischem SDK und strukturellem Codec. Sie prüfen auch Original-Stummschaltung samt echtem Archiv-Reopen und unveränderte Livepixel. Ein absichtlich vor Start eingespeistes Bild muss weiterhin die strikte Assertion auslösen; der Test fängt genau diesen erwarteten Panic und prüft den unverändert leeren Originalworker. Der erste neue Lauf hatte drei Fixturefehler: zwei Wiederverwendungen eines bereits gebundenen Recorder-Eingangs und einen Reopen bei noch lebendem Archivbesitzer. Alle negativen Quellen, Ausgaben und das tatsächliche Fehlbinary bleiben erhalten. Die korrigierten Abläufe verwenden eigene Recorder-Eingänge und geben alle alten Archivbesitzer vor dem Reopen frei.

Die neuen Testdiagnosen verändern keine produktive Callback- oder Clockpolicy. Abgewiesene synthetische Kamerabilder melden Ordinalzahl, Capturephase, Sourcestatus und Zeitversatz. Die iOS-Audiofixture protokolliert ihren tatsächlichen Clockanker, Callback-Zeitpunkte und Batchjoin; das bestehende 5-Sekunden-Prädikat mit exakt9600 Samples bleibt gleich. Der negative verzögerte Batch muss weiterhin als Timestampfehler enden.

Der inzwischen tatsächlich abgeschlossene getrennte Mac606-Lauf enthält828 Erfolge und fünf Fehler bei erfolgreichem macOS-Client-/Probelink: drei Audiofälle mit Nullsamples und zwei abgewiesene Kamerabild-Fixtures. Das ist weiterhin ein offener Mac-Negativbefund. Die neue lokale Diagnose ersetzt ihn nicht. Beide anschließenden iOS606-Checks endeten vor Rust/Link im echten dritten SDK-Vertrag: zwei Hardwareencoder-Schlüssel sind erst ab iOS17.4 verfügbar, während das Minimum17.0 bleibt. Eine verfügbarkeitssichere Korrektur ist separat beauftragt; Hardwarepflicht, SDK-Vertrag und Minimum dürfen nicht gelockert werden. Orientierung, normale Freigabe und reale Geräteabnahme bleiben offen. Aktuelle lokale Belege:work/task155-ios-choice-original-verification.json.

## Verfügbarkeit der Hardwareencoder-Schlüssel

Der auf PRIDE anhand beider echten SDK27.2-Header erstellte kleine Korrekturentwurf ist übernommen. Die zwei erst ab iOS17.4 verfügbaren Hardwareencoder-Globals werden nur auf macOS direkt importiert. iOS prüft zunächst seine tatsächliche Laufzeitversion mit dem vorhandenen objc2-Mechanismus und löst danach beide Daten-Symboladressen über dlsym auf. Erst wenn beide Adressen vorhanden sind, liest die gemeinsame kleine Prüfgrenze beide exportierten CFString-Pointer. Fehlt ein Symbol oder ist einer der exportierten Werte null, endet die Vorbereitung mit Fehler vor den eigenen CF-Zahlen/-Wörterbüchern und vor VTCompressionSessionCreate. Das deklarierte Appminimum17.0 bleibt erhalten; der private Hardwareencoder ist unter17.4 dadurch weiterhin nicht verfügbar. Das ist eine kontrollierte Ablehnung ohne Softwareausweichroute.

RequireHardware=true und der anschließende tatsächliche UsingHardware-/CFBoolean-Beleg sind weiterhin Pflicht. Die Macroute verwendet die bisherigen Globals. Der gemeinsame echte C-ABI-Vertrag prüft auf iOS den dlsym-Prototyp und RTLD_DEFAULT unter Deployment17.0 sowie die Typen beider Globals innerhalb der17.4-Verfügbarkeitsgrenze. Alle bisherigen SDK-Layoutprüfungen bleiben erhalten. Lock, Dependencies und Buildscript sind unverändert.

Vier neue portable Unitfälle prüfen die tatsächlich produktiv verwendete Prüfgrenze: keine Symbolauflösung bei nicht verfügbarer OS-Version; vor jedem Datenzugriff vollständige Ablehnung beider fehlenden Symbolvarianten; Ablehnung aller drei Nullwertkombinationen; unveränderte Rückgabe beider vorhandenen Pointer. Die Fehladressfälle verwenden absichtlich eine unlesbare andere Adresse und müssen sie unangetastet lassen. Alle60 betroffenen Encoderfälle und sieben iOS-Buildskriptfälle bestehen auf ENVY. Sämtliche1208 vorherigen Testnamen bleiben erhalten, das Inventar enthält1212. Ein erster lokaler Compilerlauf mit falschem Pfad des neuen Untermoduls ist mit Originalquelle und Log erhalten; der korrigierte Lauf besteht. Die Skripttests verwenden synthetische Tools und sind keine ausgeführten Apple-SDK- oder Linknachweise.

Die Korrektur ist noch nicht aktuell auf Apple übersetzt, gelinkt oder auf einer realen iOS-Laufzeit ausgeführt. Die alten606-Negative bleiben erhalten. Die nachfolgende Quellübernahme muss als eigener Stand geprüft werden; laufende oder fremde ganze PRIDE-Phasen bleiben gesperrt. Normale iOS-Gates, Orientierung und Geräteabnahme bleiben offen. Nachweise:work/task155-ios17-hardware-verification.json.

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

## Fortsetzung325: Zielkompilierung der normalen Kamera-/Originalwahl

Der normale main-Einstieg aus322 wurde auf PRIDE genau einmal kompiliert und
unsigniert gelinkt:05:04:42.324–05:16:10.130UTC,Exit0,iPhoneOS/arm64/Debug,
min17.0/SDK27.2,offline/locked,zwei Jobs. Tatsächliches striktes
-Dclashing_extern_declarations ohne encoded override;72 Warnungen bleiben
im Original erhalten.610 Dateien/6.860.071Bytes/Digest5ee2309beaad600987246153061df03076890339978a84ad7aad7c1094301332
und ganze Cargo.lock unverändert. Parentreview325 bestätigt vollständiges
Nativeende/eigene Cleanup/Freigabe; TASK-0175 Done und archiviert.

[Genauer Build- und Abschlussbefund](ios-camera.md#fortsetzung325-tatsächlicher-iphoneos-build-der-kameraanbindung322).
Maßgeblich:work/task155-turn325-review.json und49 Originaldateien unter
work/task155-turn325-originals. Windows322-a2 mit84 gezielten Fällen und der
erste21PASS/3FAIL-Teststand bleiben getrennt. Kein realer iOS-Kamera-/Codec-/
UI-/Geräte-/Mischsitzungspass oder neue Produktfreigabe aus dem Link. Die
festen Querformat-/Freigabe-/Stop-/Drain-/Joinregeln bleiben unverändert.
