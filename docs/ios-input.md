# iOS: Besitzer für eine ausdrücklich gewählte Audio-Session

Aktueller Stand 12.11.2026, TASK-0155 / 321: Der normale iOS-Audioeinstieg aus315
ist mit der CoreVideo-Typkorrektur im tatsächlichen neuen320-Build kompiliert und
unsigniert gelinkt:Exit0, iPhoneOS/arm64/Debug/min17.0/SDK27.2. Das tatsächliche
Originalumfeld verwendet -Dclashing_extern_declarations ohne encoded override.
Keine CoreVideo-Deklarationsdiagnose;68 verbleibende Warnungen. Alle609 Quellpins
und vollständigen Originalprotokolle sind unabhängig geprüft. TASK-0175 ist im
neuen endlichen Umfang abgenommen und archiviert. Reale iOS-Laufzeit-/Geräte-,
Routen-/UI-/Dateidialog- und Mischsitzungsnachweise bleiben offen. Die folgenden
Abschnitte behalten ihren datierten Stand; Details stehen in Fortsetzung321.

Fortsetzung 255 von TASK-0155. Der AVFAudio-Backend ist eine Quellimplementierung;
Apple-SDK-/Rust-/ABI-/Linkprüfung und reale iOS-Läufe fehlen. Der normale
iOS-Quellenfactory-Pfad bleibt nicht verfügbar. Die vorhandene passive
Routenanzeige und Mikrofonfrage aktivieren weiterhin keine Session.

Der neue private Besitzer bereitet ausschließlich eine explizite Port-UID vor.
Er fragt keine Freigabe an, wählt keinen Systemstandard und startet keine
Aufnahme. Der spätere AudioQueue-Provider fehlt noch. Er muss den bestehenden
begrenzten AudioQueue-Pool und PCM-/Timeline-Pfad verwenden und dessen
Dispose-/Callback-Drain-Ergebnis korrekt melden. Das ist kein neuer
iOS-Mikrofon-, PCM-, Live- oder Exportnachweis.

Vor jeder Vorbereitung werden UID-Länge/NUL, der aktive Lifecycle und ein
exklusiver Prozessplatz geprüft. Der Native-Backend prüft am Hauptthread erneut
die bestehende Bundle-/Nutzungshinweis-/Mikrofonfreigabe. Er übernimmt nur die
unveränderte Idlekonfiguration SoloAmbient/Default ohne Optionen oder bevorzugten
Eingang. Ein fremder oder zukünftiger Playback-Besitzer wird nicht verdrängt.
AVAudioSession hat hier keinen verwendeten Getter, der einen fremden Aktivzustand
beweisen könnte; die Exklusivität gilt für die LocalTake-Besitzer. Die gemeinsame
Steuerung einer späteren Wiedergabe ist noch offen.

Erst dann setzt der Backend Record/Measurement ohne Misch- oder Routingoptionen
und aktiviert die Session. Die Eingangspräferenz wird danach aus dem tatsächlichen
`availableInputs`-Array gewählt: maximal 128 Ports, jede UID vor der Konvertierung
auf 4096 UTF16-Einheiten begrenzt. Genau eine UID muss übereinstimmen. Nil,
mehrdeutige, verschwundene oder fremde Ports werden nicht als Ersatz akzeptiert.
Nach dem Setzen muss die aktuelle Route genau diesen einen Eingang bestätigen.
Die tatsächliche Hardware-Samplerate muss ganzzahlig zwischen 8 und 192 kHz,
die signierte Kanalzahl zwischen eins und acht liegen. Die bestehende
Formatvalidierung bleibt beteiligt. Keine Rate, Kanalzahl oder Portwahl wird
ersatzweise geraten; Datenquellen innerhalb eines Ports werden hier nicht gewählt.

Vier AVAudioSession-Benachrichtigungen besitzen begrenzte Observer und Blöcke:
Routenwechsel, Unterbrechung sowie Medienserververlust und -reset. Der Block liest
keine Notification-Daten und hält ausschließlich einen Rust-Zustand. Native
Objekte, Getter, Konfiguration und Observerentfernung bleiben am Hauptthread.
Eine stabile Ereignisgeneration muss den abschließenden Routensnapshot umklammern.
Eigene Routenänderungen während der Vorbereitung sind zulässig; jede nach der
Freigabe beobachtete Änderung sperrt den Zugriff endgültig für diesen Besitzer,
auch wenn die Route zurückwechselt. Spät zugestellte eigene Änderungen können
daher konservativ eine erneute ausdrückliche Vorbereitung verlangen. Reale
Benachrichtigungsreihenfolge ist noch ungeprüft. Interruption-Ende, Resume oder
Medienserverreset öffnen nichts automatisch. Auch ein kurzer Suspend/Resume
bleibt über die vorhandene Lifecycle-Generation erkennbar.

Der weitergereichte Zugriff enthält nur flüchtige UID, bestätigtes Format und
Rust-Signalzustand. Ein einzelner Quellthread darf reserviert werden. Die
vorhandenen `Source::spawn`-/`spawn_live`-Arbeiter und ihre Start-/Writergrenzen
bleiben zuständig. Die neuen Verbindungen in `Source::close` und `Drop` melden
einen Abschluss erst nach dem tatsächlichen `JoinHandle::join`. Die Meldung
`State::Ended`, Stop-Anforderung oder der Abbruch eines Close-Futures genügt
nicht. Der Joinbeleg umfasst keinen erfundenen nativen Dispose: Der spätere
Provider muss unbestätigte Callback-/Queue-Freigabe wie die vorhandenen Anbieter
als `Error::Release` oder `Error::Thread` zurückgeben.

Schließen sperrt den Zugriff zuerst. Solange der Quellthread gehalten wird,
bleibt das Ergebnis Pending; keine Präferenzlöschung oder Deaktivierung erfolgt.
Erst nach seinem bestätigten Join werden Präferenz gelöscht, Session mit
NotifyOthersOnDeactivation deaktiviert und die geprüfte Idlekonfiguration
wiederhergestellt. Fehler in einem Schritt verhindern nicht die übrigen
Aufräumversuche. Ein ungewisser nativer Abschluss wird nicht wiederholt und gibt
den Prozessplatz nicht frei. Wird der Session-Besitzer während Pending verworfen,
bleibt dieser Platz ebenfalls gesperrt; es wird nicht während unbekannter IO
deaktiviert. Der normale spätere Aufrufer muss den Besitzer bis zum Abschluss
halten. Observerentfernung ist kein Join; späte Blockkopien erreichen nur ihren
eigenen bereits gesperrten Rust-Zustand.

Die portablen Tests verwenden einen synthetischen Session-Backend und echte
vorhandene Audioquellen-Threads. Ein zurückgehaltener Observer beendet den Thread
erst nach seiner bereits veröffentlichten Ended-Meldung. Die Tests prüfen
abgebrochenen Close, synchronen Drop, echte Joins, Aufnahmestartgrenze,
Providerfehler/Panik, unbestätigte Freigabe, alte Rückrufe, Ereignisrennen,
Suspend/Resume, Formatabweichungen und partielle Konfiguration/Rücknahme.
Sie öffnen keine reale Audio-Session, Sensoren oder Ausgabegeräte. Ein
Session-Backend ersetzt keinen AudioQueue- oder iOS-Gerätenachweis.

Der vorbereitete Apple-Headercheck enthält die verwendeten Selektoren,
Konstanten, Notification-Namen und die signierte `NSInteger`-Kanalzahl. Er wird
hier nicht ausgeführt. Bei Zugang aus Frage #264 zuerst
`sh scripts/native-macos-devices-check.sh` auf dem bereitgestellten Mac, danach
tatsächliche iOS-Rust-/SDK-/ABI-/Linkprüfung. Native Eingangsbestätigung,
Allow/Deny/Settings, Route-/Headset-/Bluetoothwechsel, Background/Close und
Deaktivierungsfehler bleiben offen.

Vertragsquellen:

- [Apple: bevorzugten Eingang setzen](<https://developer.apple.com/documentation/avfaudio/avaudiosession/setpreferredinput(_:)>)
- [Apple: Session aktivieren/deaktivieren](<https://developer.apple.com/documentation/avfaudio/avaudiosession/setactive(_:options:)>)
- [Apple: Audio-Session-Präferenzen](https://developer-mdn.apple.com/library/archive/qa/qa1631/_index.html)
- [Apple: AudioQueue-Eingang](<https://developer.apple.com/documentation/audiotoolbox/audioqueuenewinput(_:_:_:_:_:_:_:)>)
- [Apple: synchrone Queue-Entsorgung](<https://developer.apple.com/documentation/audiotoolbox/audioqueuedispose(_:_:)>)
- Veröffentlichte objc2-avf-audio-0.3.2-Referenz aus Fortsetzung 254,
  `work/task155-ios-audio-bindings/{AVAudioSession,AVAudioSessionTypes}.rs`.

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

## Fortsetzung266: geprüfte Eingangsliste und sicherer Auswahlfluss

Der neue optionale bind_sources_with-Pfad verbindet die vorhandenen Slint-Callbacks für Mikrofonwahl, Ersetzen, Entfernen und Quellenentzug mit einem eigenen iOS-Auswahlbesitzer. Der normale main-Aufruf bleibt bind und damit Metadaten-only, bis aktuelle Apple-Rust-/SDK-/Linkbefunde geprüft sind. Eine portable synthetische Probe verwendet die Kandidatenbindung; sie ist keine verfügbare normale iOS-Aufnahme und kein Apple-Nachweis.

Nur die ausdrücklich ausgelöste aktive Eingangsprüfung darf eine flüchtige UID-/Label-Liste hinterlegen. Berechtigung, App-Bundle, Nutzungshinweis und Lifecycle werden vor und nach Abfrage sowie vor und nach Wahl geprüft. Passive Routen, alte UI-Listen, ungültige/mehrdeutige Kennungen oder kurze Suspend/Resume-Folgen erlauben keine Auswahl. Keine erste Gerätewahl, native Aktivierung oder Berechtigungsfrage bei Bindung. Der generische DeviceUi-Mikrofonpfad wird im Kandidatenmodus vollständig durch diese vier Callbacks ersetzt. Für einen neuen Raum muss der Eingang erneut ausdrücklich gewählt werden; gleiche UID ist keine alte Raumfreigabe.

Ersetzen validiert beide Indizes, verwirft erst die bisherige Rust-Inputfreigabe und verlangt danach bestätigte Rücknahme des alten Besitzers. Native choose/retire laufen außerhalb des Auswahlmutex. Pending oder ein gespeicherter Rücknahmefehler hält denselben Besitzer und verhindert neuen Einbau; kein automatischer Retry, Ersatzgerät oder zweiter Sessionbesitzer. Leeren und neue Abfragen entziehen die Quellenwahl. Berechtigungs-/Lifecycleverlust widerruft auch einen gesperrten Raum sofort durch reine Rust-Stornierung, ohne native Rücknahme während laufender Worker oder permanenten App-close-Zustand. Nach tatsächlichen Joins kann eine neue ausdrückliche Prüfung wieder freigeben. SessionClose behält native Rücknahme nach seinen echten Workerjoins.

Zehn neue portable Auswahltests prüfen genaue Reihenfolge trotz gleicher Namen, ungültige Listen/Indizes, den tatsächlichen Raumlock bei veralteten UI-Flags, Pending, Wahlwechsel, erneute Freigabe, verschachtelte Wahl und Shutdown/Unterbrechung während Einbau. Der neue ios_choice_ui_smoke führt echte Slint-Callbacks mit synthetischer Berechtigung, Inventar und Quellenbesitzer aus; er startet keinen Audio-/Outputanbieter, Core-Raum, Sensor oder Netzwerk. Die bestehende Metadatenprobe ios_inputs_ui_smoke wird unverändert mitgeprüft. Die bisherigen Session-/Queue-/Port-/Source-Tests bleiben der getrennte Nachweis dieser Adapter.

Reale Apple-Kompilation und Quellenübernahme auf PRIDE174/175 bleiben unbestätigt; keine neue Installation oder neue Freigabefrage. Erst ursprüngliche Ausführungen und fremde Last klären, Mac174-Pflichtcheck vor iOS175 seriell. Reale Ordner-/Pixel8-/Edge-/Thermik-, Files-/Headset-/Bluetooth-/Background-/Mischsitzungsnachweise bleiben offen; Frage261 unverändert.

## Fortsetzung267: Auswahlcallbacks und tatsächliche Raum-Worker gemeinsam prüfen

Fünf neue Integrationsfälle verwenden die echte StudioWindow, DeviceUi-, Berechtigungs-, Auswahl- und Playback-Callbacks mit Slints vorhandenem MinimalSoftwareWindow. Es wird genau ein reiner Softwareadapter auf einem eigenen synthetischen Hauptthread erzeugt; kein Betriebssystemfenster gezeigt und kein normaler App-/SDK-Eventloop gestartet. Der vorhandene Kandidatenfluss bind_sources_with arbeitet dabei mit echten scope::Input-/Room-Freigaben, source_choices::freeze, Worker/main-Brücke, Sources, Input-/Output-Sitzungsbesitzer und tatsächlichen Source-/Playback-Workern. Nur das Berechtigungs-/Inventar-/SDK-Backend und dessen native Randoperationen sind synthetisch. Das ist eine neue gemeinsame Integrationsprüfung, kein Apple- oder CoreActor-Sitzungsnachweis.

Die Fälle prüfen Ausgabe plus Live/Original/Live mit einer gemeinsamen Sitzung, getrennt aufgehaltenes Input- und Outputende, erneute ausdrückliche Auswahl derselben UID nach beiden tatsächlichen Joins, Berechtigungsentzug während eines gesperrten Raums samt frischer Wiederfreigabe, dauerhaft gespeicherten nativen Rücknahmefehler ohne erneuten Versuch und App-Schließen bei tatsächlich gleichzeitig wartendem Eingangs- und Ausgabeauftrag vor jeder Vorbereitung. Ein test-only Leser bestätigt beide wartenden Rust-Aufträge, ohne sie zu bearbeiten. Die synthetischen Gates halten echte Worker nur bis zur ausdrücklichen Freigabe; RAII und feste Fristen verhindern hängende Tests. Eine synthetische Dispose-Meldung ersetzt dort nur das SDK-Ende, niemals den tatsächlichen Rust-thread.join.

Keine Quelle wird gestartet: Source-Worker bestätigen Vorbereitung und werden ohne CaptureStart beendet. Der Originalfall benutzt einen eigenen synthetischen PreparedTake, schreibt aber keine Aufnahme. Der Ausgabeanbieter verarbeitet ausschließlich synthetische stille/finite Quanten. Alte Spec-/Factorykopien können weder die alte noch eine neue Auswahl freigeben. Bei Pending bleibt der alte tatsächliche Sitzungsbesitzer belegt; erneute UI-Wahl ruft keinen neuen Anbieter auf. Erst nach belegtem Source- und Playback-Ende darf die explizite Wahl einen neuen Besitzer erzeugen. Berechtigungsrückkehr oder eine bloße Listenabfrage wählt nichts automatisch.

Die Ergänzung enthält nur cfg(test)-Module und einen cfg(test)-Zustandsleser sowie diese Dokumentation. Release-/normale Produktpfade bleiben identisch; vorhandene Windows-/Android-Binaries werden weiterverwendet. Normales iOS-main bleibt bis aktuellen geprüften Apple-Rust-/SDK-/Linkbefunden im bisherigen Metadatenmodus. PRIDE174/175 warten weiter auf Wiederverbindung; Quelle, SDK-Kompilation und echte Geräte-/Mischsitzungsabnahmen sind damit nicht bestätigt. Frage261 für reale Ordner-/Pixel8-/Edge-/Thermiknachweise bleibt offen.

## Fortsetzung268: Kandidaten-UI mit tatsächlichem CoreActor und Raumidentität

Drei zusätzliche Integrationsfälle verwenden den wirklichen CoreActor, die produktiven Recorder-/Playbackfactories und die normalen main::bind-/render-Funktionen. Ein eigener Koordinator lauscht ausschließlich auf 127.0.0.1 mit dynamischem Port; TURN, Telemetrie und Clienthosting sind aus. Nur eigene temporäre Profile und Raumdaten werden angelegt. Die UI bekommt echte Snapshot-Zustände; die Fälle setzen connected/source-choice-locked nicht selbst und rufen freeze nicht direkt auf. Die SDK-/Berechtigungs-/Inventar-/AudioQueue-Ränder bleiben synthetisch. Das ist kein Apple- oder Gerätebeleg.

Der vorhandene Testanbieter bekommt einen getrennten ausdrücklichen Live-Fixture-Modus: Der tatsächliche IdleAudio-/Source-/Live-Worker darf einen synthetischen Live-Start mit einem stillen PCM-Quantum verarbeiten. Es gibt keine Mikrofonabfrage oder Original-Aufnahmekapazität. Der bisherige Standardmodus verlangt unverändert, dass CaptureStart ausbleibt. Der Playback-Sink verarbeitet weiterhin nur synthetische Quanten. Normale Produktpfade und iOS-main bleiben unverändert.

Bei UI-Trennung bleiben die echte Raumidentität und unveränderte gespeicherte Zugangsdaten bis zu beiden tatsächlichen Source-/Playback-Joins gesperrt. Ein einzeln bestätigtes Medienende erlaubt keine neue Auswahl. Nach Abschluss erfordert derselbe persistierte Raum einen frisch ausdrücklich gewählten Eingang; gleiche UID bedeutet keine Wiederverwendung der alten Freigabe. Eine kurze Suspend-/Resume-Folge schließt die Sitzung ebenfalls und verlangt nach Medienende neue Wahl plus explizite Wiederaufnahme mit dem aus dem real gerenderten Snapshot stammenden Lifecycle-Acknowledgement. Rückkehr ins Vordergrundereignis allein startet nichts.

Der dritte Fall hält eine durch die tatsächliche Core-Recorderfactory wartende Hauptthreadanfrage vor jeder nativen Vorbereitung an. SessionClose storniert sie mit seinem tatsächlichen cancel-before-stop-Haken, bevor der bestehende Sessionthread wirklich gejoint und danach die Auswahl zurückgenommen wird. Alle Testkoordinatoren werden beendet/gejoint; temporäre Profile sind von Nutzerprofilen und Medien getrennt. Normale iOS-Playbackanzeige/Metadaten-Gate, native SDK-/Rust-/Linkabnahme, expliziter listen-only-Freigabefluss und reale Hardware-/Mischsitzungsparität bleiben offen.

## Fortsetzung315: Audio-Quellenwahl im normalen iOS-Einstieg

Nach der unabhängigen Review der begrenzten Apple-Prüfaufträge verwendet main
jetzt ios_audio::bind_sources. Die Bindung erhält dieselbe Selection, denselben
Lifecycle und denselben scope::Native-Besitzer wie die vorhandene
SessionClose-Abbruch- und Rücknahmelogik. Die native Rücknahme bleibt außerhalb
des Auswahlmutex und nach dem tatsächlichen Sessionworker-Join. Es entsteht
kein zweiter Medienbesitzer. Der bisherige ungenutzte normale Metadateneinstieg
entfällt; bind_with bleibt für isolierte Berechtigungs-/Inventarproben erhalten.

Das Binden fragt weder Berechtigung noch Inventar ab und aktiviert keine
Audio-Session. Die erste sichtbare Statusmeldung beschreibt jetzt den
verfügbaren Freigabe-/Prüf-/Auswahlweg. Mikrofone verlangen weiterhin eine
ausdrückliche aktuelle Berechtigung und aktive Eingangsliste. Passive Routen
oder alte Raumkennungen wählen nichts aus. Reiner Empfang verlangt die eigene
Freigabe vor jedem Raum und zusätzlich das Einschalten im zunächst stummen
Raum; eine verweigerte Mikrofonfreigabe öffnet dabei keinen Mikrofoneingang.
App-Schließen widerruft wartende Aufträge vor dem Stop und wartet weiter die
tatsächlichen Source-/Playback-Joins ab. Kamera und Screen werden hier nicht
freigeschaltet.

Ein neuer Windows-Unitbuild auf ENVY wurde offline/locked mit zwei Jobs
ausgeführt, Exit0. Auf einer vor den Tests gesicherten unveränderten Binary
liefen drei überschneidungsfreie Gruppen je einmal: 25 Auswahl-/UI-/CoreActor-,
10 Scope-/Schließ- und 13 Raum-Playbackfälle, zusammen 48 PASS / 0 FAIL /
0 ignored. Alle 1.214 bisherigen Testnamen sind erhalten. Die Fälle verwenden
echte Rust-Quellen-/Ausgabeworker und tatsächliche Joins mit synthetischen
Apple-Rändern; die CoreActor-Fälle nutzen ausschließlich eigene temporäre
Profile und ihren Loopback-Koordinator. Berechtigungsentzug, reiner Empfang
bei verweigertem Mikrofon, Suspend/Resume, alte Raumfreigaben, verzögerte Joins
und fehlgeschlagene Rücknahme bleiben geprüft. 13 Native- und eine
Serverwarnung sind im Originalbuildprotokoll erhalten. Maßgeblich sind
work/task155-turn315-portable-results.json und die getrennten Originallogs.

Dieser Windows-Lauf kompiliert den geänderten, nur für iOS aktiven main-Aufruf nicht für
Apple. Die früheren Apple-Befunde306 und der getrennte Controller307 behalten
ihre genaue Herkunft einschließlich der damaligen Überwachungslücken. Für den
neuen Quellstand folgen deshalb noch die konkrete Apple-Zielkompilation und
der Linknachweis. App-/Simulator-/Sensor-/Geräteausführung, Routen-/Background-
und vollständige Mischsitzungsabnahme sind weiterhin offen. Keine Paket- oder
Lockänderung, Installation, Signierung oder Veröffentlichung.

## Fortsetzung319: tatsächlicher iPhoneOS-Build des normalen Audioeinstiegs

Der konkrete315-Anschluss wurde auf PRIDE genau einmal mit dem normalen
scripts/native-ios-build.bash ohne --check gebaut: iPhoneOS/arm64/Debug,
unsigniert, Minimum 17.0, offline/locked, zwei Cargojobs. Tatsächlicher Compile-/
Linklauf 12.11., 02:09:15.912–02:20:35.709UTC, Exit0; keine Wiederholung oder
Quellkorrektur. Der Stand mit 609 Dateien und 6.844.037 Bytes und Digest
f74ed34da03e287c70345e5301734e17967d0fc8b373b89dbd750f082ac336bd sowie
die ganze Cargo.lock blieben vor/nach Build, Audit und Cleanup identisch.

Cargo- und Lipo-Mach-O wurden vor der erlaubten eigenen Cleanup nur lesend
geprüft: arm64, IOS, min17.0, SDK27.2, keine Signatur. Beide entfernten Binaries
sind historische Größen-/Hash-/Inspektionsbelege. Vollständige getrennte Logs
und Exits bleiben erhalten. Die 69 Compilerwarnungen einschließlich der
uneinheitlichen CVBufferCopyAttachment-Deklaration sind nicht behoben.

Alle 58 tatsächlichen Beobachtungen halten 30 s ein: maximal 15,586 s Abstand und
6,533 s vollständige Batchdauer. Producer, Audit, Cleanup und ursprünglicher
Nativeabschluss haben Exit0; Freigabe erst nach frischer Endprüfung um
02:20:56.040UTC. Getrennt davon bleibt eine Abrufabweichung: Der ursprüngliche
Beobachter fordert das fremde TASK-0176 mit einem Kommentar statt nur als
Phasenkarte an. Die gespeicherten Beobachtungen enthalten keine fremden
Kommentarereignisse; das macht den zu breiten Abruf nicht zulässig. Der
bestehende TASK-0175-Auftrag hat Leser und Guards in einer getrennten Kopie
korrigiert. Elf Syntaxprüfungen und sechs isolierte Fälle auf PRIDE bestehen;
dieselben sechs Fälle bestehen einmal in der ENVY-Review. Abgefragt wird nur
die Phasenkarte, private Getter bleiben unangetastet, ungültige oder fehlende
Karten sperren ohne Vollticketfallback. Alle 662 geschützten Originaldateien
sind unabhängig unverändert nachgehasht. TASK-0175 ist abgenommen, Done und
archiviert. Der ursprüngliche Befund wird nicht rückwirkend geändert; kein
neuer Build ist beauftragt.

Maßgeblich: work/task155-turn319-review.json,
work/task155-turn319-cardfix-review.json und die unveränderten Originale
unter work/task155-turn319-originals. Die 48 Windowsfälle aus315 bleiben ein
separater portabler Befund. Kein App-/Simulator-/Sensorlauf, keine Signierung
oder Installation und keine reale Audio-/Routen-/UI-/Mischsitzungsabnahme
folgen aus dem erfolgreichen Link.

## Fortsetzung321: strikter iPhoneOS-Build der CoreVideo-Typkorrektur

Die Encoder-Brücke gibt CVBufferCopyAttachment nun wie die drei übrigen
Brücken als *const CFType zurück. Der bestehende Besitzer übernimmt den Wert
mit ausdrücklichem Void-Cast; keine zusätzliche Retain-/Releaseoperation.
Genau ein neuer normaler scripts/native-ios-build.bash ohne --check auf
PRIDE:12.11.,03:26:19.927–03:37:50.824UTC,Exit0, iPhoneOS/arm64/Debug, unsigned,
Minimum17.0,offline/locked,zwei Cargojobs,incremental0/devdebug0. Das tatsächlich
übergebene vollständige Umfeld enthält RUSTFLAGS=-Dclashing_extern_declarations
und kein CARGO_ENCODED_RUSTFLAGS. Im Originalstderr35781Bytes bleiben68 einzelne
Warnungen erhalten; keine CVBufferCopyAttachment-/clashing_extern_declarations-
Diagnose und kein Compilerfehler. Die historischen69 Warnungen aus316 bleiben.

609 Dateien/6.844.195Bytes/Digest80465faf8b0fb6b069db3cb70cf75cde5c799a22cca7d8a83297228fef3dcbfc
und die ganze Cargo.lock unverändert. Beide vor erlaubter Cleanup geprüften
Mach-O sind arm64/IOS/min17.0/SDK27.2/unsigned; entfernte Binaries bleiben
historische Größen-/Hash-/Inspektionsbelege. 60 echte Beobachtungen umfassen
Producer,Audit,eigene Cleanup, ursprünglichen Nativeabschluss und frische
Endprüfung: maximal15,019s Abstand/5,741s Batch, alle ursprünglichen Exits0,
Freigabe03:38:13.639UTC. Die letzte Auditablesung5,541s und der spätere
Freigabezeitstempel mit5,542s bleiben als getrennte Clockablesungen erhalten.

Der tatsächlich gepinnte Leser verwendet für176 nur die exakte card ohne
comments/Vollticketfallback. Alle60 gespeicherten Fremdkarten enthalten nur
die erlaubten Phasenfelder. Die alte316-Abrufabweichung und306-Zeitlücken bleiben
historisch bestehen. Alle713 älteren Originaldateien und126 privaten Nix-Eingaben
sind unabhängig erneut unverändert bestätigt. TASK-0175 ist Done und archiviert.
Maßgeblich:work/task155-turn321-review.json und die48 primären/protokollierenden
Originaldateien unter work/task155-turn321-originals. Kein weiterer Produktlauf,
App-/Simulator-/Sensor-/Gerätelauf, keine Signierung/Installation oder Rollout;
kein realer Audio-/Routen-/UI-/Mischsitzungspass.
