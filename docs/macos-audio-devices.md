# macOS: Audio-Geräteliste

Stand 08.11.2026 / TASK-0155 turn191. Der normale native Gerätepfad besitzt jetzt
einen schmalen CoreAudio-Adapter. Auf macOS liest „Geräte anzeigen“ aktive
Audioobjekte, stabile UIDs, Namen, Ein-/Ausgangsstreams und die beiden
Systemstandardgeräte. Ein einzelner Stream kann sein aktuelles virtuelles
LPCM-Format melden. Gerätewahl für Aufnahme und Wiedergabe bleibt auf macOS
gesperrt, bis deren Plattformadapter vorhanden sind. Kameras sind noch nicht
angebunden. Diese Liste ist keine vollständige macOS-Parität oder Geräteabnahme.

Die Abfrage verwendet die HAL-Eigenschaften über
[AudioObjectGetPropertyData](<https://developer.apple.com/documentation/coreaudio/audioobjectgetpropertydata(_:_:_:_:_:_:)>),
[Geräteobjekte](https://developer.apple.com/documentation/coreaudio/kaudiohardwarepropertydevices),
[Streams je Richtung](https://developer.apple.com/documentation/coreaudio/kaudiodevicepropertystreams)
und das
[virtuelle Streamformat](https://developer.apple.com/documentation/coreaudio/kaudiostreampropertyvirtualformat).
Sie öffnet keinen Stream, startet keinen Listener, ändert keine Route oder
Geräteeinstellung und fordert keine Systemfreigabe an. Die private ABI enthält
ausschließlich diese Lese- und CoreFoundation-Textfunktionen; neue Crates oder
Änderungen an Manifest und Cargo.lock sind dafür nicht erforderlich.

UIDs bleiben nur in der vorhandenen flüchtigen Geräteliste. Anzeigen, Fehlertexte
und der vorhandene `device_probe` geben keine UID aus; Profile, Raumprotokoll und
Diagnoseausgaben erhalten keine neue Gerätekennung. Anzeigenamen sind zur lokalen
Auswahl sichtbar, auf 256 Zeichen begrenzt und von Steuerzeichen bereinigt.
Native Fehler enthalten nur den Abfrageschritt und den numerischen OSStatus.

## Format und Freigabe

Das gemeldete Format beschreibt den aktuellen virtuellen Stream. Es ist weder
eine vollständige Liste angebotener Formate noch eine bestätigte Capture-
Aushandlung. Mehrere Streams werden nicht still zu einem gemeinsamen Format
addiert. Nicht vollständig darstellbare Formate bleiben mit einem Hinweis
unbestätigt. Das begrenzte Modell akzeptiert ganzzahlige 8–384-kHz-Raten,
1–32 Kanäle und gepacktes Little-Endian-LPCM: Float32/64 oder Integer8/16/24/32/64,
mit passender Frame-/Packetgeometrie. Nicht verschachtelte Kanäle werden dabei
mit Bytes je Kanal geprüft. Komprimierte, hoch ausgerichtete, Big-Endian- und
unbekannte Formate werden nicht als verfügbares Aufnahmeformat ausgegeben.

Die Liste bestätigt ausdrücklich keine Mikrofon-Systemfreigabe. Ein künftiger
Captureadapter muss die Berechtigung prüfen und erst nach bewusster Nutzeraktion
anfordern. Apple verlangt vor Capture die passende Autorisierung sowie die
Usage-Description-Schlüssel im App-Bundle. Das ist hier noch kein implementierter
TCC-/Capturepfad.
[Apple: Medienfreigaben unter macOS](https://developer.apple.com/documentation/bundleresources/requesting-authorization-for-media-capture-on-macos).

## Grenzen und Besitz

Höchstens 256 Audioobjekte, 32 Streams je Richtung/Objekt, 128 angezeigte Geräte
je Art und 4096 UTF-16-Einheiten je HAL-Text. Größen werden vor Allokation und
zurückgegebene Längen vor Verwendung geprüft. Nur ein Größenfehler während
Hot-Plug löst eine erneute Größenabfrage aus; nach drei Versuchen endet die
Abfrage mit einem sichtbaren Hinweis. Ein verschwundenes Gerät oder eine
fehlende UID erzeugt keine Ersatzidentität. Unlesbare Namen erhalten eine
generische Bezeichnung und einen Hinweis. Die Liste ist eine Momentaufnahme;
für Aktualisierung erneut „Geräte anzeigen“ verwenden.

Der vorhandene `QueryWorker` besitzt weiterhin genau einen Abfragethread und
einen begrenzten Ergebniskanal. Stop wird zwischen den HAL-Aufrufen geprüft;
Abbruch verwirft auch bereits gelesene Teilresultate. Zurückgegebene CF-Texte
werden vor Validierung in einen RAII-Besitzer übernommen und auf demselben
Thread freigegeben. Beim Schließen endet das UI-Polling; ein verspätetes Ergebnis
wird unterdrückt und der tatsächliche Threadabschluss abgewartet. Ein blockierter
nativer HAL-Aufruf hat dabei keine harte Abschlussfrist. Es gibt keinen Abort
oder abgetrennten Ersatzthread.

## Reproduzierbare Prüfung

Auf Windows können die synthetischen Prüfungen mit dem vorhandenen MSVC-/CMake-
Buildweg ausgeführt werden:

```powershell
cargo test -p localtake-native --bin localtake-native --locked --offline devices:: -- --test-threads=2
```

Die künstliche HAL prüft über dieselbe ABI-Funktionstabelle und denselben Reader
Listenwachstum/-schrumpfung, Budgets, fehlerhafte Längen, UTF-16 und CF-Typen,
CF-Freigabe, jedes HAL-Abbruchfenster, Teilfehler, Formate und private Identität.
Sie verwendet keine echten Geräte. Die Funktionstabelle ist privat; normale
Mac-Abfragen sind fest an CoreAudio/CoreFoundation gebunden. Diese Tests
kompilieren auf Windows den Reader und die Konvertierung, keinen Apple-Linkpfad.

Auf einem bereitgestellten Mac mit Xcode, Rust und den üblichen C-/CMake-
Voraussetzungen:

```sh
sh scripts/native-macos-devices-check.sh
# Mit bereits vorhandenem Cargo-Cache:
sh scripts/native-macos-devices-check.sh --offline
```

Das Skript protokolliert die Toolchain, prüft Strukturgrößen, Feldpositionen,
Selektoren und C-Funktionssignaturen gegen die tatsächlichen SDK-Header und
kompiliert anschließend die synthetischen Tests, den normalen Client und den
Geräte-Probetreiber für den Host. Es startet weder Client noch Probetreiber,
Sensoren, Ausgabe oder Signierung. Der bestehende `device_probe` behandelt die
expliziten Kamera-/Capture-Lücken als unvollständiges Inventar und endet daher
auf macOS derzeit auch bei erfolgreichen Audio-Lesezugriffen mit Fehlerstatus.

Ein tatsächlicher Mac-Build, SDK-ABI-Lauf und HAL-/Hot-Plug-/UI-Test stehen noch
aus. Windows-Cfg-Ausschluss ist dafür kein Beleg. Im Hive ist ein MacBook Air M4
genannt, aber kein erreichbarer Xcode-Host oder Signierungszugang nachgewiesen.
Das Skript installiert keine Apple-Toolchain und veröffentlicht nichts.

Der bestehende Slint-Winit-/Software-Renderer und AboutSlint-Hinweis bleiben
erhalten. Die aktuellen Primärquellen führen macOS als Desktop-Ziel und
beschreiben einen Mac mit Xcode sowie XcodeGen für ihren App-Bundle-Weg;
Rust unterscheidet ARM64 und Intel sowie SDK-/C-Linkanforderungen. Packaging,
Signierung, Kamera, Audio-Capture/-Ausgabe, Lifecycle und native Ordnerfreigaben
sind eigene offene Plattformarbeiten.
[Slint: macOS-Paketierung](https://docs.slint.dev/latest/docs/slint/guide/platforms/desktop/macos/packaging/),
[Rust: Apple-Darwin-Ziele](https://doc.rust-lang.org/rustc/platform-support/apple-darwin.html),
[Slint: versionsgebundene Lizenz](https://github.com/slint-ui/slint/blob/v1.18.1/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md).
