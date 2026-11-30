# iOS: Scene-Lifecycle und privates Profil

TASK-0155 / 251, 10.11.2026. Der normale Rust-Einstieg bindet jetzt einen
iOS-Scene-Monitor und die von Foundation ermittelte Profilwurzel an den
vorhandenen Raumkern an. Der gemeinsame Store, Recorder, Medienbesitzer und
ihre tatsächlichen Joins bleiben bestehen. Die iOS-Ansicht verwendet dieselbe
Inline-Über-Ansicht wie Android und erzeugt dafür kein zweites Fenster.

**Die UIKit-/Foundation-Rustzweige wurden hier nicht für Apple kompiliert oder
ausgeführt.** Die nachstehenden tatsächlichen Windowsprüfungen führen den
gemeinsamen Rust-Gate-/Room-/Storepfad mit synthetischen Scene-Ereignissen aus.
Ein iOS-Client mit Kamera, Mikrofon, Wiedergabe und Dateifreigaben ist damit
weiterhin nicht fertig.

## Scene und Aufnahmeunterbrechung

Der Monitor wird vor der Slint-Komponente und ihrem UIKit-Ereignisloop
registriert. Er beginnt mit `Lifecycle::initially_suspended`. WillConnect
allein gibt keinen Raum frei. Erst DidActivate der genau zugeordneten
`UIWindowScene` mit der Anwendungsszenenrolle erlaubt die erste ausdrückliche
Raumöffnung. Andere Rollen, Objekte und alte Scene-Generationen dürfen weder
aktivieren noch den aktuellen Besitzer trennen. Doppelte Connect-Meldungen
desselben Objekts werden ignoriert; eine zweite gleichzeitige Anwendungsszene
sperrt den Gate dauerhaft, statt einen bestehenden Raum zu übernehmen.

WillDeactivate, DidEnterBackground und DidDisconnect setzen das vorhandene
Unterbrechungssignal. Wiederholte Meldungen während derselben Pause erzeugen
keine zusätzlichen Generationen. Eine schnelle Deactivate/Activate-Folge
behält ihre Unterbrechungskennung. Der Raumactor beendet Transport, Recorder
und Wiedergabe über seine bestehenden Besitzer und Joins. Aktivierung erzeugt
keinen Create-/Resume-/Quellen-/Takeauftrag. Nach einer tatsächlichen
Unterbrechung ist die übliche ausdrückliche Bestätigung der dargestellten
Generation erforderlich. Nach Disconnect kann eine neue Scene eine neue
interne Kennung erhalten; alte Kennungen bleiben wirkungslos.

Die fünf Notification-Blöcke halten ausschließlich eigenen Rust-Zustand und
einen nie wiederverwendeten Registrierungstoken. Der aktuelle Scene-Besitzer
liegt als stark gehaltenes UIKit-Objekt ausschließlich im Hauptthreadregister.
Objekt-/Rollenabfrage und die Freigabe eines alten UIKit-Objekts liegen außerhalb
der Registry-Ausleihe. Ein unerwarteter Callbackthread sperrt nur den Rust-Gate
und greift auf kein UIKit-Objekt oder Hauptthreadregister zu. Keine rohe
UI-Adresse wird gespeichert, dereferenziert oder an Worker übertragen.

Beim Monitorende wird die Rust-Zulassung vor dem Abmelden der genauen
Notification-Tokens stillgelegt. Abmelden wird nicht mit einem Join aller
kopierten Blöcke gleichgesetzt. Späte Blöcke besitzen ihren eigenen alten
Rust-Zustand und können eine neuere Registrierung nicht erreichen. Der Monitor
ist um `launch_with` und damit dessen tatsächliches Session-/Geräteworkerende
gescoped. Callbacks führen keinen Dateiflush, Capturestart, Bedienqueue-Auftrag
oder wartenden Join aus. UIKit-/Foundation-Aufrufe und Objektfreigaben bleiben
reale SDK-Grenzen, deren Verhalten noch auf Apple zu prüfen ist.

Apple beschreibt Deaktivierung auch für kurze Systemunterbrechungen. Die
konservative LocalTake-Politik schließt deshalb den Raum bereits dabei; sie
verspricht keine Hintergrundaufnahme. OS-Kill oder Suspend kann das geordnete
Ende unterbrechen. Nur zuvor dauerhafte Präfixe sind wiederherstellbar, und
ungesicherte Aufnahmeenden können fehlen.
[Apple Deaktivierung](https://developer.apple.com/documentation/uikit/uiscene/willdeactivatenotification),
[Aktivierung](https://developer.apple.com/documentation/uikit/uiscene/didactivatenotification),
[Background](https://developer.apple.com/documentation/uikit/uiscene/didenterbackgroundnotification),
[Disconnect](https://developer.apple.com/documentation/uikit/uiscene/diddisconnectnotification).

## Profil und gespeicherte Identität

Foundation liefert Application Support im Benutzerbereich. Genau ein
absoluter, begrenzter Pfad wird akzeptiert. Darunter bleiben
`LocalTake/native/profiles/default` und `LocalTake/native/locks` an derselben
vorhandenen Store-/Lease-Logik. Die iOS-Verzweigung liest weder XDG/HOME als
Ersatz noch Desktop-`--data-dir`-Argumente. Der Resolver selbst erstellt keine
Ordner. Erst `Store::open` legt das private Profil und seine Locks an.

Dieser Schritt wählt kein Originalarchiv und keinen Exportordner, öffnet keinen
externen Dateidialog und erfindet keine Dateifreigabe. Auch vorhandene absolute
Archivpfade werden nicht still umgeschrieben, wenn sich ein Containerpräfix
ändert. Ausdrückliche Original-/Exportablage und externe Dateifreigaben sind
die nächste getrennte Produktarbeit. Profildaten sind keine Sicherung gegen
das Löschen der App-Daten oder eine Deinstallation.
[Apple Application Support](https://developer.apple.com/documentation/foundation/filemanager/searchpathdirectory/applicationsupportdirectory).

## Tatsächliche Prüfung auf ENVY

17 ausgewählte native Rustfälle bestanden: 15 Lifecyclefälle und zwei
Profilfälle. Zehn sind neu, sieben bestanden bereits. Keine ignorierten Fälle
in diesen Gruppen und keine volle Suite. Die Unit inventarisiert 983 Namen;
alle 973 bisherigen Namen sind erhalten. Der normale Windows-Client wurde
tatsächlich neu kompiliert und lokal erhalten, nicht gestartet. Vorhandene
Warnungen bleiben: zwölf pro Unitgruppe, drei im normalen Windows-Build.

Auch die Android-ARM64-Bibliothek wurde mit dem vorhandenen SDK/NDK tatsächlich
neu gebaut (`--locked --offline`, zwei Jobs). Die erhaltene ELF64/AArch64-Datei
hat für alle LOAD-Segmente 16-KiB-Ausrichtung. Keine APK-Erstellung, Signierung,
Installation oder Ausführung auf einem Android-Gerät in dieser Fortsetzung.

Ein neuer Fall startet den echten lokalen Rust-Koordinator und den normalen
Raumactor/Recorder mit leerer Quellenwahl und eigener privater Storewurzel.
Die erste Create-Anfrage wird vor Scene-Aktivierung abgewiesen. Danach
erstellt der Actor den Raum und seine dauerhafte Zugangsdatei. Nach schneller
Deactivate/Activate-Folge hält ein tatsächlich gestarteter Rust-Medienchild
seinen Abschluss zurück: Die echte exklusive Identitätsdatei bleibt gesperrt,
obwohl die Scene wieder aktiv ist. Erst nach dessen wirklichem Thread-Join
wird die Identität frei. Ein ausdrücklich bestätigter Resume verwendet
dieselbe Raum-/Teilnehmeridentität und exakt dieselben gespeicherten Bytes.
Danach geordneter Shutdown und erneuter Nachweis der freigegebenen Lease.
Keine Capturequelle, Originalaufnahme, tatsächliche Audioausgabe oder
UIKit-Operation wird dabei gestartet.

Die übrigen neuen Fälle prüfen fremde/veraltete Scenes, getrennte Verbindung
und Aktivierung, Koaleszierung, zweite Scene, Retirement und kopierte
Rückrufe nach tatsächlichem Threadende, Kennungserschöpfung und vergiftete
Sperre. Die bewusst gefangene Poison-Panik und der frühere Unwindfall stehen
im Testlog; es sind keine fehlgeschlagenen Tests. Die Profilfälle prüfen
Dateigleichheit und echte Store-Profilsperren. Ein Containerpräfixwechsel wird
durch Kopieren nur einer eigenen synthetischen Raumdatei nachgestellt; das ist
kein tatsächlicher iOS-Dateisystem-/Berechtigungslauf und kein Nachweis einer
Originalarchivmigration.

Der neue Native-Abhängigkeitseintrag wählt die bereits gesperrte
`objc2-ui-kit 0.3.2`. Paketversionen, Registry-Quellen, Prüfsummen und alle
anderen Lockbytes bleiben unverändert. Die anfangs unversionierte UIKit-Kante
wurde von `--locked` vor dem Compiler abgewiesen; Cargo erzeugte im eigenen
kleinen Offline-Resolverausschnitt die eindeutige Kante. Beide UIKitversionen
0.2.2 und 0.3.2 waren bereits vorhanden. Der auf Windows gefilterte Graph
enthält keine UIKit-Crate; kein Paketdownload oder SDK-Refresh.

## Echte Apple-Prüfung und verbleibende Arbeit

Frage #264 bleibt der vorhandene Zugangsauslöser. Zuerst
`sh scripts/native-macos-devices-check.sh` auf dem bereitgestellten Mac. Danach
prüft `bash scripts/native-ios-build.bash --check RUST_TARGET` vor Cargo die
neue Objective-C-Signaturdatei `tests/ios-lifecycle/abi.m` gegen das zum
Gerät-/Simulatorziel gehörige echte SDK. Hier wurde nur die Shellsyntax
geprüft; weder dieser Headercheck noch die iOS-Rustmodule wurden ausgeführt.

Noch erforderlich: echte Rust-/SDK-/ABI-/Linkprüfung, Start im Simulator,
Callbackreihenfolge und MainThread-Verhalten, wiederholte Scene-Wechsel,
Fehler-/Blockierungsfälle der SDK-Grenzen, tatsächliche Datei-/Profilrechte
und mobile Bedienung. Danach Geräte-/Berechtigungs-/Capture-/Wiedergabeadapter
und gemischte Sitzungen. Ordnerdialog, Pixel/Edge/Thermik und physische
Abnahme aus #261 bleiben getrennt offen. Keine neue Frage, Signierung,
Installation, Veröffentlichung oder Anhänge; Gesamtauftrag Todo.

Quellpfade: `apps/native/src/system_lifecycle/{ios,ios_signal}.rs`,
`apps/native/src/ios_storage.rs`, `apps/native/src/main.rs` und die dort
angehängten Tests. Versionsgebundene UIKit/Foundation-0.3.2- und
Slint-1.18.1-Quellen sowie offizielle Apple-Markdownseiten wurden gelesen.
Lokaler Abschlussbericht: `work/task155-ios-lifecycle-verification.json`.
