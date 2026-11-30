# Private macOS-Screen-Source und Control

Stand 13.11.2026, TASK-0155 /377. Der vorhandene Source-/Controlpfad versorgt nun auch eine reine lokale Vorschau aus dem normalen Systempicker. Sourcecode, SDK-/Uhr-/Farb-/Alpha-/Joinregeln bleiben unverändert. Die neue Controller-Variante übergibt einen lokalen Sink ohne Medienausgabe; der vorhandene Worker prüft und konvertiert das Bild und befüllt seinen optionalen RGB-Vorschauslot. Pro Auswahl läuft der vorhandene Sourceworker; ein Encoder wird nicht erzeugt.

Der reine Vorschauplan ist auf 320×180 und höchstens 5 Bilder/s begrenzt: drei BGRA-Plätze mit zusammen 691.200 Bytes, ein NV12-Konverter mit 86.400 Bytes und ein ersetzbares RGB-Bild bis 172.800 Bytes. UI-Kopie und SDK-/OS-Speicher kommen hinzu. Pause dieser reinen Vorschau stoppt die Quelle; bei Live-/Originalansicht bleibt Pause auf die Anzeige begrenzt. Stop und Wechsel behalten den echten SDK-/Selection-/Workerabschluss.

391 verschiedene gezielte portable Rust-Fälle bestanden, darunter zwölf neue; drei bestehende optierende Fälle bleiben ignoriert. Alle 1295 bisherigen Testnamen sind erhalten, Inventar 1307. Der normale unsignierte Mac-ARM64-Build, die SDK-Fixture und der tatsächlich abgewartete Worker bestehen mit Exit 0. Mindestziel macOS 12.0, SDK 27.2, Fixtureziel 14.0, strikter FFI-Pass und 26 verbleibende Cargo-Warnungen. Windows-/Android-/iPhoneOS-Normalbuilds behalten 376-Herkunft, der Simulator 371-Herkunft. Das sind keine ausgeführten Apple-Callbacks, reale Bildschirmaufnahme oder Last-/Geräteabnahme.

Aktueller Umfang: [Parität](native-parity.md), Fortsetzung work/task155-turn377-checkpoint.json. Die folgende Beschreibung der ursprünglichen privaten Source ist historisch.

## Historischer Stand 223: ursprüngliche private Source


Stand: TASK-0155, Fortsetzung 223. Der private ScreenCaptureKit-Pfad besitzt nun eine Source-/Control-Anbindung mit einem Hauptthread-Besitzer und einem begrenzten Rust-Bildworker. Er verwendet die vorhandene Auswahl, Uhrprojektion und [Farbumwandlung](macos-screen-color.md). Er öffnet keinen Picker selbst und aktiviert keine normale UI, Raum-Publikation, Codec-Einspeisung oder Originalaufnahme. Konkretes Apple-Rust/SDK bleibt ungeprüft.

## Expliziter Start und Hauptthread-Besitz

Source::prepare erhält eine bereits ausgewählte Selection, Capture-Plan, exakt passende Encoder-Settings, den ausdrücklich übergebenen monotonen Ursprung und MainThreadMarker. Geometrie/Ursprung werden vor der nativen Erzeugung geprüft. Der Mac-Capture wird auf main erzeugt. Source enthält zusätzlich PhantomData<Rc<()>>; SDK-Objekte werden nicht als Send deklariert. Der private Driver ist eine schmale Grenze für denselben Ablauf mit synthetischen Tests, kein Plugin- oder Quellenwahlframework.

Control ist klonbar und Send/Sync. start übernimmt genau einen ausdrücklich angegebenen Sink, stop schließt die Rust-Zulassung. Keine dieser Methoden führt auf einem fremden Thread SDK-Aufrufe aus. Erst der Aufrufer von Source::progress auf main führt den angenommenen Start und den asynchronen nativen Fortschritt aus. Er muss auch Startbestätigung/Uhrbindung und Stop/Entfernung/Fence/Drain weiter bedienen. Control::progress berichtet die beobachtete native Phase mit den zusätzlichen Abschlussbedingungen; bis main einen Start ausführt, bleibt die native Phase Prepared. Ein zweiter Start oder Start nach Stop ist gesperrt.

Der Worker erhält nur einen Rust-Reader für besitzende Bildleihen, denselben Ursprung und einen wiederverwendeten Farbkonverter. Er erhält weder Stream/Picker/Selection noch einen CF-/Objective-C-Uhrbesitzer. Der Reader veröffentlicht Bilder nur bei laufender, qualifizierter nativer Quelle. Das bestehende Uhrbindungs-Gate bleibt bestehen.

## Bilder und Fehler

Ein eigener Sink erhält das vollständige geliehene LiveFrame mit tatsächlichem Ausgabefarbraum, zentrierter Chroma-Lage, Quellmetadaten, Sequenz und Uhrintervall. Die bestehende Kamera-Observer-/Views-Schnittstelle wird nicht still verwendet: Dort geht der Chroma-Vertrag verloren. Vor tatsächlicher Encoderanbindung müssen Bildpuffer, Konfiguration und ausgegebenes H.264 denselben vollständigen Farb-/Chroma-Vertrag bestätigen.

Die Frische des gesamten qualifizierten Intervalls wird vor und nach der Konvertierung geprüft: innerhalb einer Sekunde Vergangenheit und fünf Millisekunden Zukunft zum Kontrollzeitpunkt. Das sind technische Zulassungsgrenzen, keine neue physische Genauigkeitsgarantie. Vor dem angenommenen Start liegende Bilder werden ausgelassen. Die reine Live-Präsentationszeit ist der Mittelpunkt des Intervalls, auf Mikrosekunden abgerundet, und muss strikt steigen. Rohe PTS/Dauer/displayTime und Grenzen bleiben am selben Frame. Ankunftszeit ersetzt keinen PTS, und der Adapter erzeugt keine Dauer oder Ersatzbilder.

Vor Start und bei einem statischen laufenden Bildschirm wartet der Worker auf Ereignisse mit derselben Gate-Mutex/Condvar und einer Revisionsprüfung vor Zustands-/Bildabfragen. Es gibt keinen Prepared-Pollingtimer und nach Running keinen Bild-Timeout. Nur die Phase ab Übernahme des Startbefehls durch den Worker bis bestätigtem Running hat zwei Sekunden Zeitlimit. Ein Timeout schließt die Zulassung, beweist aber keinen SDK-Abschluss. Vorschauverluste und der nur teilweise erfassende vorhandene Drop-Zähler bleiben sichtbar; Originalqualität wird daraus nicht abgeleitet.

Der erste native Fehler bleibt bei späteren Worker-/Sinkfehlern erhalten. Frame- und Close-Panics des Sinks werden in Rust gefangen. Ein angenommener Sink wird genau einmal auf dem Worker geschlossen, auch bei Stop vor seiner ersten Nutzung. Sink-Aufrufe laufen ohne gehaltene Control-Mutex. Stop verhindert neue Zulassungen; ein vorher bereits zugelassener Aufruf darf noch fertiglaufen. Implementierungen müssen begrenzt und nicht blockierend sein und dürfen weder UI noch SDK-Besitzer bedienen.

## Zwei getrennte Abschlussnachweise

Lifecycle-Done allein bestätigt noch nicht das tatsächliche Ende der Hauptthread-Felder. Der SDK-Owner hat jetzt hinter seiner Selection ein letztes Rust-Drop-Feld. Erst nach der Zerstörung dieser vorherigen Felder signalisiert es die tatsächliche native Freigabe. Der Reader meldet davor trotz Lifecycle-Done weiterhin Closing. Unbestätigter Start/Stop oder fehlgeschlagenes Entfernen behält unverändert den exakten SDK-Owner samt Auswahl. Source-Ended verlangt zusätzlich einen wirklichen Worker-Join; eine Join-Bereitschaft oder bloßer Thread-Return genügt nicht.

Main führt keinen Worker-Join aus. Source::progress übergibt fertig erscheinende Handles, Source-Drop gegebenenfalls noch laufende Handles, an einen einzigen Prozess-Joiner. Dieser führt den tatsächlichen Join einschließlich letzter Thread-Zerstörung aus und trägt erst danach das Ergebnis ein. Der Prozess-Joiner selbst lebt absichtlich bis zum Programmende. Die Queue verwendet try_send mit 64 Plätzen; der Produktionspfad lässt, passend zur bestehenden Picker-Wachengrenze, höchstens 64 Source-Versuche im Prozess zu, einschließlich Erzeugungsfehlern. Es gibt keine unbeschränkte Liste verlorener JoinHandles.

Ein blockierender Sink oder Thread-Abschluss kann diesen Joiner und folgende Joins verzögern. Bei unerwartet voller/unterbrochener Queue wird der genaue Job weiter gehalten und Retained(Worker) gemeldet. Der Hauptthread wartet dadurch nicht auf den Sink/Join; SDK-Stop-Aufrufe selbst können weiterhin blockieren. Keine erfundene Freigabe und kein Timeout als Join-Ersatz. Ein schwacher Wake-Verweis vermeidet einen Context-Zyklus und wird nach tatsächlicher nativer Freigabe entfernt, sodass permanente SDK-Wachen keine alte Source-Allokation mehr behalten.

## Tatsächliche Prüfung und verbleibende Arbeit

A3: 110 ausgewählte Fälle bestanden, keine ignoriert; 23 neue Source-Fälle plus alle 87 bisherigen Screenfälle. 690 Unitfälle inventarisiert, keine volle Suite. Die neuen Fälle prüfen expliziten Start/main-Fortschritt, threadübergreifende reine Rust-Control mit nicht sendbarem Fake-Besitzer, Clock-Gate, echte Worker-Ausführung/Join, genaue Metadaten, Konvertierung/Farbe/Alpha/Frische, statischen Bildschirm über die Startfrist hinaus, Sinkfehler und Panics, Stop/Drop mit laufendem Aufruf, frühere native Fehler, fehlende reale Besitzerzerstörung, unbekannten/fehlgeschlagenen Stop, Stop während Start, Timeout ohne falschen SDK-Abschluss, frühe Parameterprüfung, 64er-Budget und Wake-Abbau.

A1 scheiterte beim Kompilieren an einem falschen expliziten Testmodulpfad. A2 korrigierte ihn, fand dann einen fehlenden Condvar-Testimport und eine neue Deprecated-Warnung für fetch_update. Vor jeder Korrektur wurden Wrapper-Ende und eingefrorene Quellen/Logs gesichert. Beide Fehlversuche erzeugten kein natives Binary und erreichten den Normalbuild nicht. A3 ergänzt den Import und verwendet für die neue Budgetzählung strong compare_exchange. Alle drei Quellstände bleiben erhalten. Insgesamt vier Cargo-Befehle: zwei erfolgreich, zwei Compilerfehler; keine fehlgeschlagenen Laufzeittests, Hilfsskript- oder Patchfehler. Finale Warnungsüberschriften 12/3 unverändert.

Der ganze A3-Wrapper endete erfolgreich; das tatsächlich neue Unitbinary ist gesichert. Windows-Normalbuild erfolgreich, bytegleiches erhaltenes Binary aus Fortsetzung 222, fresh:true, nicht gestartet. 828 ausgewählte Quellen vor jedem Versuch eingefroren: drei frühere geändert, vier ergänzt, übrige 821 exakt erhalten. Alle früheren Testquellen, Farb-/Uhrarithmetik, Kamera/Audio, Codecs/Worker, UI, Web/Kern, Android, ganzer Cargo.lock, Abhängigkeiten/Features und Apple-Mindestversion 12.0 bleiben erhalten. Android wurde nicht neu gebaut; früherer tatsächlicher ARM64-Stand erhalten.

Die 23 Fälle verwenden die Produktions-Source mit synthetischem SDK-Zustand und einer überprüften Erzeugerthread-Identität unter Windows. Sie belegen weder Apples Hauptthread noch echte SCK-/Clock-/Farb-/Drop-/Link-Eigenschaften. Das bestehende Mac-Prüfskript erfasst sie über macos_screen:: bereits. Bei Antwort auf #264 zuerst sh scripts/native-macos-devices-check.sh auf dem bereitgestellten Mac ausführen und reale SDK-/Rust-/Linkfehler beheben.

Nächster unabhängiger Schritt ist der vollständige Mac-Screen-Codecvertrag einschließlich zentrierter Chroma-Signalisierung und bestätigtem H.264-Ausgang. Danach private Hauptthread-Fortschritts-/UI-Anbindung innerhalb der bestehenden Freigaben; keine Wiederholung von Picker, Stream, Uhr, Farbe oder Source/Control. Originale benötigen weiterhin einen eigenen Verlustvertrag. Fragen #261/#264 offen; echter Ordner-/Pixel-/Thermiklauf, andere native/iOS-Parität und gemischte Sitzungen fehlen weiterhin. Gesamtauftrag Todo und nicht abnahmereif. Keine reale Auswahl, Sensor-/Inventur-/Medienläufe, SDK-/Geräte-/ADB-Aktualisierung, Pakete, Signierung, Installation, Veröffentlichung oder Anhänge.

## Primärquellen und Belege

[Rust JoinHandle](https://doc.rust-lang.org/std/thread/struct.JoinHandle.html), [begrenzter SyncSender](https://doc.rust-lang.org/std/sync/mpsc/struct.SyncSender.html), [Condvar](https://doc.rust-lang.org/std/sync/struct.Condvar.html) und [Weak](https://doc.rust-lang.org/std/sync/struct.Weak.html). SDK-Methoden und vorhandene Stream-/Uhr-/Farbverträge wurden wiederverwendet; keine neue SDK-Signatur ergänzt.

Lokale Belege: work/task155-macos-screen-source-verification.json, build-results.json, research.json und source-snapshot-a1/a2/a3.json.
